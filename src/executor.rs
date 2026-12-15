//! Executa os cenários por fora da aplicação: navegador e HTTP, sem ler código.
use crate::base::*;
use crate::cenario::*;
use crate::chrome::{self, Aba, Chrome};
use crate::conferencia::{Resposta, caminho, conferir, descrever, recado, texto, tipo_da_falha};
use crate::documento::Cfg;
use crate::http::{self, Cookies, Pedido};
use crate::modulos::{Modulo, Modulos, do_cenario};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const LIMITE_CORPO: usize = 2000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Passo {
    pub texto: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detalhe: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Conferencia {
    pub chave: String,
    pub texto: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problema: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tipo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recusa: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Print {
    pub arquivo: String,
    pub legenda: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Execucao {
    pub regra: String,
    pub cenario: String,
    pub assinatura: String,
    pub quando: String,
    pub ms: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub intermitente: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modulo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erro: Option<String>,
    pub conferencias: Vec<Conferencia>,
    pub passos: Vec<Passo>,
    pub prints: Vec<Print>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub medidas: Option<Value>,
}

/// O que rodar: o cenário, a marca dele e o começo do nome dos prints.
pub struct Alvo<'a> {
    pub cenario: &'a Value,
    pub assinatura: String,
    pub prefixo: String,
}

// ---------- navegador compartilhado ----------

type Aberto = (Option<String>, bool, Arc<Chrome>, Instant);
static NAVEGADOR: Mutex<Option<Aberto>> = Mutex::new(None);

/// Um navegador só por processo. No MCP ele fica aberto entre as chamadas, que é o que mais economiza tempo.
fn navegador(qual_pede: Option<&str>, visivel_pede: bool) -> Res<Arc<Chrome>> {
    let mut n = NAVEGADOR.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((qual, visivel, c, usado)) = n.as_mut()
        && c.vivo()
        && qual.as_deref() == qual_pede
        && *visivel == visivel_pede
    {
        *usado = Instant::now();
        return Ok(c.clone());
    }
    *n = None;
    let c = Arc::new(Chrome::abrir(qual_pede, visivel_pede)?);
    *n = Some((qual_pede.map(String::from), visivel_pede, c.clone(), Instant::now()));
    Ok(c)
}
/// Fecha o navegador se ninguém usa há um tempo.
pub fn fechar_navegador(parado_ha: Duration) {
    let mut n = NAVEGADOR.lock().unwrap_or_else(|e| e.into_inner());
    if n.as_ref().is_some_and(|(_, _, c, usado)| Arc::strong_count(c) == 1 && usado.elapsed() >= parado_ha) {
        *n = None;
    }
}

// ---------- sessão ----------

/// O que cada tipo de elemento devolve vira uma frase que diz o que fazer.
pub mod tela {
    use super::*;
    pub const LIMITE: Duration = Duration::from_secs(10);
    pub const SEM_OPCAO: &str = "essa opção não existe na lista";

    pub fn explicar(acao: &str, nome: &str, r: &Value, espera: f64, avisos: impl Fn() -> String) -> String {
        match r["erro"].as_str().unwrap_or("") {
            "nada" => format!("não achei \"{nome}\" na tela{}", avisos()),
            "varios" => format!("\"{nome}\" aparece {} vezes na tela; use um nome mais específico ou css=", r["n"]),
            "desabilitado" => format!("{acao} \"{nome}\": está desabilitado na tela"),
            "frente" => format!("{acao} \"{nome}\": outro elemento está na frente ({}); feche o aviso ou a janela antes", r["quem"].as_str().unwrap_or("")),
            "mexendo" => format!("{acao} \"{nome}\": não parou de se mexer em {espera} s"),
            "use" => format!("\"{nome}\" é uma caixa de marcar; use {{\"{nome}\":true}}"),
            "formato" => format!("\"{nome}\" não aceitou o valor; um campo {} recebe o formato do HTML, como 2026-12-31 ou 08:30", r["tipo"].as_str().unwrap_or("")),
            "opcao" => format!("escolher \"{nome}\": {SEM_OPCAO}. Tem: {}", r["tem"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")),
            outro => format!("{acao} \"{nome}\": {outro}"),
        }
    }
}

struct Conferido {
    texto: String,
    problema: Option<String>,
    tipo: &'static str,
    recusa: Option<String>,
}

pub struct Sessao<'a> {
    pub cfg: &'a Cfg,
    pub vars: Vars,
    pub medidas: Option<Value>,
    aba: Option<Aba>,
    agente: &'a ureq::Agent,
    cookies: Cookies,
    guardados: Option<String>,
    ultima: Option<Resposta>,
    passos: Vec<Passo>,
    conferencias: Vec<Conferencia>,
    prints: Vec<Print>,
    destino: Option<(PathBuf, String)>,
    entrando: bool,
    fundo: u8,
}

impl<'a> Sessao<'a> {
    pub fn aba(&self) -> Res<&Aba> {
        self.aba.as_ref().ok_or_else(|| falha("este passo precisa de tela"))
    }
    fn espera(&self) -> Duration {
        Duration::from_secs_f64(self.cfg.espera)
    }
    fn js(&self, funcao: &str, args: Value) -> Res<Value> {
        self.aba()?.js(funcao, args, self.espera()).map_err(falha)
    }
    fn ms(&self) -> u64 {
        self.espera().as_millis() as u64
    }

    pub fn registrar(&mut self, texto: &str, detalhe: Option<String>) {
        self.passos.push(Passo { texto: self.cfg.ocultar(texto), detalhe: detalhe.map(|d| self.cfg.ocultar(&d)) });
    }
    /// Uma conferência. Sem problema, ela passou.
    pub fn anotar(&mut self, texto: &str, problema: Option<String>, tipo: &str) {
        self.anotar_como(texto.to_string(), texto, problema, tipo, None);
    }
    fn anotar_como(&mut self, chave: String, texto: &str, problema: Option<String>, tipo: &str, recusa: Option<String>) {
        let tipo = if problema.is_some() { tipo.to_string() } else { String::new() };
        self.conferencias.push(Conferencia {
            chave,
            texto: self.cfg.ocultar(texto),
            problema: problema.map(|p| self.cfg.ocultar(&p)),
            tipo,
            recusa: recusa.map(|r| self.cfg.ocultar(&r)),
        });
    }

    fn avisos(&self) -> String {
        let pega = |f: &str| self.aba.as_ref().and_then(|a| a.js(f, json!([]), Duration::from_secs(2)).ok()).and_then(|v| v.as_str().map(String::from)).filter(|s| !s.is_empty());
        if let Some(b) = pega("invalido") {
            return format!(" (o navegador não deixou enviar: {b}; use {{barrado:\"Rótulo\"}})");
        }
        pega("avisos").map_or(String::new(), |t| format!(" (na tela: {})", curto(&t, 120)))
    }
    /// Transforma a recusa do script da página em erro legível.
    fn certo(&self, acao: &str, nome: &str, r: Value) -> Res<Value> {
        if r.get("erro").is_none() {
            return Ok(r);
        }
        Err(falha(tela::explicar(acao, nome, &r, self.cfg.espera, || self.avisos())))
    }

    /// Clica de verdade, com o mouse, e espera o que o clique provocou.
    fn clicar(&mut self, acao: &str, tipo: &str, nome: &str) -> Res<Value> {
        let r = self.certo(acao, nome, self.js("alvo", json!([tipo, nome, self.ms()]))?)?;
        let aba = self.aba()?;
        let antes = aba.marca();
        aba.clicar(r["x"].as_f64().unwrap_or(0.0), r["y"].as_f64().unwrap_or(0.0)).map_err(falha)?;
        if let Some(j) = aba.assentar(&antes).map_err(falha)? {
            self.registrar(&format!("A página abriu o aviso \"{}\"", curto(&j, 120)), None);
        }
        Ok(r)
    }

    /// O endereço completo, com login e cabeçalhos do projeto.
    pub fn pedido(&self, passo: &Value) -> Res<Pedido> {
        let api = passo["api"].as_str().unwrap_or("");
        let Some((metodo, apelido, rota)) = ler_rota(api) else { return Err(falha(format!("{api}: api é \"METODO /rota\""))) };
        let base = match apelido {
            Some(a) => self.cfg.apis.get(a).and_then(Value::as_str).ok_or_else(|| falha(format!("a api {a} não existe no prova.yaml")))?.trim_end_matches('/'),
            None => &self.cfg.api,
        };
        let url = codificar(&format!("{base}{rota}"));
        let mut cabecalhos: Vec<(String, String)> = vec![];
        let do_passo = passo["cabecalhos"].as_object();
        let do_projeto = self.cfg.cabecalhos.iter().filter(|(k, _)| !do_passo.is_some_and(|p| p.keys().any(|x| x.eq_ignore_ascii_case(k))));
        for (nome, modelo) in do_projeto {
            if modelo.is_null() {
                continue;
            }
            match preencher(modelo, &self.vars) {
                Ok(v) => cabecalhos.push((nome.clone(), texto(&v))),
                // No login, o token configurado em cabecalhos do projeto ainda pode não existir.
                Err(_) if self.entrando => continue,
                Err(e) => return Err(e),
            }
        }
        for (nome, modelo) in do_passo.into_iter().flatten() {
            // null tira o cabeçalho, para provar o acesso sem login.
            if modelo.is_null() {
                continue;
            }
            cabecalhos.push((nome.clone(), texto(&preencher(modelo, &self.vars)?)));
        }
        let (corpo, tipo) = match (passo.get("formulario").and_then(Value::as_object), passo.get("corpo")) {
            (Some(f), _) => (Some(f.iter().map(|(k, v)| format!("{}={}", formulario(k), formulario(&texto(v)))).collect::<Vec<_>>().join("&").into_bytes()), "application/x-www-form-urlencoded"),
            // Texto vai byte a byte, para dar de propósito um JSON quebrado.
            (None, Some(Value::String(s))) => (Some(s.clone().into_bytes()), if s.trim_start().starts_with(['{', '[']) { "application/json" } else { "text/plain; charset=utf-8" }),
            (None, Some(Value::Null) | None) => (None, ""),
            (None, Some(v)) => (Some(v.to_string().into_bytes()), "application/json"),
        };
        let mut tem = |k: &str, v: String| {
            if !cabecalhos.iter().any(|(x, _)| x.eq_ignore_ascii_case(k)) {
                cabecalhos.push((k.into(), v));
            }
        };
        if corpo.is_some() {
            tem("content-type", tipo.into());
        }
        if let Some(c) = self.cookies.para(&url) {
            tem("cookie", c);
        }
        Ok(Pedido { api: api.into(), metodo: metodo.into(), url, cabecalhos, corpo })
    }

    fn chamar(&mut self, passo: &Value) -> Res<()> {
        if let Some(a) = &self.aba {
            self.cookies = Cookies(a.cookies().map_err(falha)?);
        }
        let p = self.pedido(passo)?;
        let r = http::chamar(self.agente, &p)?;
        if self.cookies.guardar(&p.url, &r.cabecalhos)
            && let Some(a) = &self.aba
        {
            a.por_cookies(&self.cookies.0).map_err(falha)?;
        }
        self.ultima = Some(r);
        Ok(())
    }

    fn registrar_chamada(&mut self, passo: &Value) {
        let Some(r) = &self.ultima else { return };
        let bonito = |v: &Value| v.as_str().map_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default(), String::from);
        let envio = passo.get("formulario").or(passo.get("corpo")).map_or(String::new(), |v| format!("\n{}", bonito(v)));
        let corpo = r.json.as_ref().filter(|_| r.texto.len() < 200_000).map_or_else(|| curto(&r.texto, LIMITE_CORPO * 4), bonito);
        // Oculta antes de cortar, para o corte não deixar metade de um segredo à mostra.
        let corpo = curto(&self.cfg.ocultar(&corpo), LIMITE_CORPO);
        let t = format!("{}{envio}\n\nHTTP {}\n{corpo}", r.api, r.status);
        self.registrar(&format!("Chamar {}", passo["api"].as_str().unwrap_or("")), Some(t));
    }

    fn arquivo_permitido(&self, informado: &str) -> Res<PathBuf> {
        let p = Path::new(informado);
        let alvo = if p.is_absolute() { p.to_path_buf() } else { self.cfg.pasta.join(p) };
        let real = std::fs::canonicalize(&alvo).map_err(|_| falha(format!("não encontrei o arquivo \"{informado}\"")))?;
        if !real.is_file() {
            return Err(falha(format!("\"{informado}\" não é um arquivo")));
        }
        let projeto = std::fs::canonicalize(&self.cfg.pasta).unwrap_or_else(|_| self.cfg.pasta.clone());
        let repo = self.cfg.repositorio.as_deref().and_then(|r| std::fs::canonicalize(r).ok());
        if !real.starts_with(&projeto) && !repo.as_ref().is_some_and(|r| real.starts_with(r)) {
            return Err(falha(format!("\"{informado}\": só é permitido enviar arquivos da pasta do projeto ou do repositório")));
        }
        Ok(crate::projeto::absoluto(&real))
    }

    fn escolher(&mut self, campo: &str, opcao: &str) -> Res<()> {
        let antes = self.aba()?.marca();
        let r = self.js("escolher", json!([campo, opcao, self.ms()]))?;
        if self.certo("escolher", campo, r)?["abrir"] == true {
            self.clicar("escolher", "campo", campo)?;
            self.clicar("escolher", "opcao", opcao)?;
        } else {
            self.aba()?.assentar(&antes).map_err(falha)?;
        }
        self.registrar(&format!("Escolher {opcao} em {campo}"), None);
        Ok(())
    }

    pub fn agir(&mut self, modelo: &Value, exigir: bool) -> Res<()> {
        let passo = preencher(modelo, &self.vars)?;
        let acao = acao_de(&passo).unwrap_or("").to_string();
        let v = passo[&acao].clone();
        let nome = v.as_str().unwrap_or("").to_string();
        match acao.as_str() {
            "abrir" => {
                let base = self.cfg.tela.as_deref().unwrap_or("");
                self.aba()?.abrir(&format!("{base}{nome}")).map_err(|e| falha(format!("abrir {nome}: {e}")))?;
                if let Some(id) = self.guardados.take() {
                    self.aba()?.tirar_guardados(&id).map_err(falha)?;
                }
                let status = self.aba()?.status();
                self.registrar(&format!("Abrir {nome}{}", if status >= 400 { format!(" (devolveu {status})") } else { String::new() }), None);
            }
            "clicar" => {
                let r = self.clicar("clicar", "clicavel", &nome)?;
                // Se o nome só bateu em parte, o documento mostra em que se clicou de verdade.
                let nomes: Vec<&str> = r["nomes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let parecido = nomes.iter().any(|n| n.to_lowercase().contains(&nome.to_lowercase()));
                let real = nomes.first().filter(|_| !parecido).map_or(String::new(), |n| format!(" ({})", curto(n, 60)));
                self.registrar(&format!("Clicar em {nome}{real}"), None);
            }
            "marcar" => {
                let r = self.js("alvo", json!(["campo", nome, self.ms()]))?;
                if self.certo("marcar", &nome, r)?["marcado"] != true {
                    self.clicar("marcar", "campo", &nome)?;
                    if self.js("marcado", json!([]))? != true {
                        return Err(falha(format!("marcar \"{nome}\": cliquei, mas não ficou marcado")));
                    }
                }
                self.registrar(&format!("Marcar {nome}"), None);
            }
            "preencher" => {
                for (campo, valor) in v.as_object().into_iter().flatten() {
                    let valor = texto(valor);
                    let r = self.js("preencher", json!([campo, valor, self.ms()]))?;
                    // No formato simples quem escreve não precisa saber se o campo é uma lista.
                    if r["acao"] == "escolher" {
                        self.escolher(campo, &valor)?;
                        continue;
                    }
                    let r = self.certo("preencher", campo, r)?;
                    if r["arquivo"] == true {
                        let caminho = self.arquivo_permitido(&valor)?;
                        self.aba()?.arquivo(&caminho).map_err(falha)?;
                        self.registrar(&format!("Enviar arquivo {valor} em {campo}"), None);
                        continue;
                    }
                    if r["digitar"] == true {
                        let aba = self.aba()?;
                        if !valor.is_empty() { aba.digitar(&valor).map_err(falha)? } else if r["vazio"] != true { aba.apagar().map_err(falha)? }
                    }
                    self.registrar(&format!("Preencher {campo} com {}", if r["senha"] == true { "•••" } else { &valor }), None);
                }
            }
            "escolher" => {
                for (campo, opcao) in v.as_object().into_iter().flatten() {
                    self.escolher(campo, &texto(opcao))?;
                }
            }
            "api" => {
                self.chamar(&passo)?;
                self.registrar_chamada(&passo);
                let r = self.ultima.as_ref();
                if let Some(p) = conferir(r, &passo) {
                    return Err(falha(format!("{nome}: {p}{}; esperado {}", recado(r), descrever(&passo))));
                }
                let status = r.map_or(0, |r| r.status);
                if exigir && passo.get("status").is_none() && status >= 400 {
                    return Err(falha(format!("{nome} devolveu {status}{}", recado(r))));
                }
            }
            "guardar" => {
                static SEGREDO: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)token|senha|password|secret").unwrap());
                for (var, rota) in v.as_object().into_iter().flatten() {
                    let rota = texto(rota);
                    let r = self.ultima.as_ref();
                    let Some(valor) = r.and_then(|r| r.json.as_ref()).and_then(|j| caminho(j, &rota)).cloned() else {
                        return Err(falha(format!("a última resposta (status {}) não tem \"{rota}\"{}", r.map_or("nenhum".into(), |r| r.status.to_string()), recado(r))));
                    };
                    if SEGREDO.is_match(var)
                        && let Some(s) = valor.as_str().filter(|s| s.len() >= 8)
                    {
                        self.cfg.segredo(s);
                    }
                    self.vars.insert(var.clone(), valor);
                }
            }
            "usar" => self.usar_bloco(&nome, passo["como"].as_str().unwrap_or(""))?,
            outra => return Err(falha(format!("a ação {outra} não existe aqui"))),
        }
        Ok(())
    }

    /// Roda um preparo do prova.yaml. No documento ele ocupa uma linha só.
    fn usar_bloco(&mut self, nome: &str, sufixo: &str) -> Res<()> {
        let cfg = self.cfg;
        let Some(bloco) = cfg.blocos.get(nome) else { return Err(falha(format!("o bloco {nome} não existe no prova.yaml"))) };
        if self.fundo >= FUNDO {
            return Err(falha(format!("o bloco {nome} chama a si mesmo")));
        }
        self.fundo += 1;
        let fora = self.vars.clone();
        let passos = std::mem::take(&mut self.passos);
        self.vars.extend(gerar_dados(bloco.get("dados")));
        let r = passos_do_bloco(bloco).iter().try_for_each(|p| self.agir(p, true));
        self.fundo -= 1;
        let dentro = std::mem::replace(&mut self.vars, fora);
        for (k, x) in dentro {
            if self.vars.get(&k) != Some(&x) {
                self.vars.insert(k + sufixo, x);
            }
        }
        self.passos = passos;
        self.ultima = None;
        r.map_err(|e| falha(format!("bloco {nome}: {}", e.msg)))?;
        self.registrar(&format!("Preparar: {nome}{}", if sufixo.is_empty() { String::new() } else { format!(" ({sufixo})") }), None);
        Ok(())
    }

    fn da_resposta(&self, texto: String, problema: Option<String>, pede: &Value) -> Conferido {
        let r = self.ultima.as_ref();
        let recusou = || {
            let s = pede.get("status")?;
            let l = s.as_array().map_or(std::slice::from_ref(s), Vec::as_slice);
            (pede.get("contem").is_none() && l.iter().all(|n| n.as_u64().unwrap_or(0) >= 400)).then(|| format!("{}{}", r.map_or(0, |r| r.status), recado(r)))
        };
        Conferido {
            texto,
            // Recusou, mas o cenário não disse por quê: pode ter sido por outro motivo.
            recusa: if problema.is_none() { recusou() } else { None },
            tipo: if problema.is_some() { tipo_da_falha(r, pede) } else { "" },
            problema: problema.map(|p| p + &recado(r)),
        }
    }

    fn conferir(&mut self, modelo: &Value) -> Res<Option<Conferido>> {
        let passo = preencher(modelo, &self.vars)?;
        let acao = acao_de(&passo).unwrap_or("");
        let v = &passo[acao];
        let nome = v.as_str().unwrap_or("");
        let simples = |texto: String, problema: Option<String>| Conferido { texto, problema, tipo: "resultado diferente", recusa: None };
        Ok(Some(match acao {
            "ver" => {
                let ok = self.js("ver", json!([nome, self.ms()]))? == true;
                simples(format!("Aparece \"{nome}\""), (!ok).then(|| format!("não apareceu{}", self.avisos())))
            }
            "nao_ver" => {
                let some = self.js("some", json!([nome]))? == true;
                simples(format!("Não aparece \"{nome}\""), (!some).then(|| "apareceu".into()))
            }
            "valor" => {
                let mut erros = vec![];
                let mut campos = vec![];
                for (campo, esperado) in v.as_object().into_iter().flatten() {
                    let esperado = texto(esperado);
                    let r = self.js("valor", json!([campo, esperado, self.ms()]))?;
                    if let Some(veio) = self.certo("valor", campo, r)?["veio"].as_str() {
                        erros.push(format!("{campo} tem \"{veio}\""));
                    }
                    campos.push(format!("{campo} = {esperado}"));
                }
                simples(format!("Campos: {}", campos.join(", ")), (!erros.is_empty()).then(|| erros.join("; ")))
            }
            "barrado" => {
                let r = self.js("barrado", json!([nome, self.ms()]))?;
                let ok = self.certo("barrado", nome, r)?["ok"] == true;
                Conferido { texto: format!("O navegador não deixa enviar: {nome}"), problema: (!ok).then(|| "deixou enviar".into()), tipo: "aceitou o que devia barrar", recusa: None }
            }
            "resposta" => {
                let onde = self.ultima.as_ref().map_or("Resposta".to_string(), |r| r.api.clone());
                self.da_resposta(format!("{onde}: {}", descrever(v)), conferir(self.ultima.as_ref(), v), v)
            }
            "api" => {
                let fim = Instant::now() + Duration::from_secs_f64(passo["ate"].as_f64().unwrap_or(0.0).clamp(0.0, 300.0));
                let problema = loop {
                    self.chamar(&passo)?;
                    let p = conferir(self.ultima.as_ref(), &passo);
                    if p.is_none() || Instant::now() >= fim {
                        break p;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                };
                self.registrar_chamada(&passo);
                self.da_resposta(format!("{nome}: {}", descrever(&passo)), problema, &passo)
            }
            _ => {
                self.agir(modelo, true)?;
                return Ok(None);
            }
        }))
    }

    pub fn foto(&mut self, nome: &str, legenda: &str, destacar: bool, inteira: bool) -> Res<()> {
        let Some((pasta, prefixo)) = &self.destino else { return Ok(()) };
        let arquivo = format!("{prefixo}-{nome}.png");
        let caminho = pasta.join(&arquivo);
        let aba = self.aba()?;
        if destacar {
            let _ = aba.js("destacar", json!([]), Duration::from_secs(2));
        }
        let png = aba.foto(inteira).map_err(|e| falha(format!("print: {e}")))?;
        std::fs::write(&caminho, png).map_err(|e| falha(format!("print: {e}")))?;
        self.prints.push(Print { arquivo, legenda: legenda.into() });
        Ok(())
    }
    fn na_tela(&self) -> bool {
        self.aba.as_ref().is_some_and(|a| !a.em_branco())
    }
}

/// Deixa o endereço válido sem mexer no que já está codificado.
fn codificar(url: &str) -> String {
    let mut s = String::with_capacity(url.len());
    for b in url.bytes() {
        if b <= b' ' || b >= 127 || b"\"<>\\^`{|}".contains(&b) { s += &format!("%{b:02X}") } else { s.push(b as char) }
    }
    s
}
fn formulario(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.*".contains(&b) { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect()
}

// ---------- execução ----------

#[derive(Default, Clone)]
struct Login {
    cookies: Cookies,
    vars: Vars,
    guardados: Option<Value>,
}

struct Ambiente<'a> {
    cfg: &'a Cfg,
    agente: ureq::Agent,
    login: Mutex<Option<Login>>,
    /// Abas que já estão sendo preparadas enquanto o cenário anterior roda.
    prontas: Mutex<Vec<JoinHandle<Res<Aba>>>>,
    /// Quantos cenários de tela ainda vêm.
    faltam: AtomicUsize,
}

impl Drop for Ambiente<'_> {
    fn drop(&mut self) {
        for p in self.prontas.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let _ = p.join();
        }
    }
}

impl<'a> Ambiente<'a> {
    /// `telas` é quantos cenários vão precisar de navegador.
    fn novo(cfg: &'a Cfg, telas: usize) -> Self {
        let a = Ambiente { cfg, agente: http::agente(Duration::from_secs(30), 16), login: Mutex::new(None), prontas: Default::default(), faltam: AtomicUsize::new(telas) };
        (0..telas.min(cfg.paralelo)).for_each(|_| a.adiantar());
        a
    }

    fn adiantar(&self) {
        let (qual, visivel, idioma) = (self.cfg.navegador.clone(), self.cfg.visivel, self.cfg.idioma.clone());
        let l = std::thread::spawn(move || navegador(qual.as_deref(), visivel)?.aba(1280, 720, &idioma).map_err(falha));
        self.prontas.lock().unwrap().push(l);
    }

    fn aba(&self) -> Res<Aba> {
        let pronta = self.prontas.lock().unwrap().pop();
        if pronta.is_none() {
            self.adiantar();
        }
        let l = pronta.or_else(|| self.prontas.lock().unwrap().pop());
        let aba = l.map_or_else(|| Err(falha("não abriu a aba")), |l| l.join().unwrap_or_else(|_| Err(falha("não abriu a aba"))));
        let antes = self.faltam.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_sub(1))).unwrap_or(0);
        if antes > 1 + self.prontas.lock().unwrap().len() {
            self.adiantar();
        }
        // Uma aba preparada antes de o navegador cair não serve mais.
        match aba {
            Ok(a) if a.viva() && a.na_frente().is_ok() => Ok(a),
            Err(e) if !e.msg.contains(chrome::FECHOU) => Err(e),
            _ => navegador(self.cfg.navegador.as_deref(), self.cfg.visivel)?.aba(1280, 720, &self.cfg.idioma).map_err(falha),
        }
    }

    fn sessao(&self, com_tela: bool, login: &Login) -> Res<Sessao<'_>> {
        let aba = if com_tela { Some(self.aba()?) } else { None };
        let mut guardados = None;
        if let Some(a) = &aba {
            a.por_cookies(&login.cookies.0).map_err(falha)?;
            if let Some(g) = &login.guardados {
                guardados = Some(a.por_guardados(g).map_err(falha)?);
            }
        }
        Ok(Sessao {
            cfg: self.cfg,
            vars: login.vars.clone(),
            medidas: None,
            aba,
            agente: &self.agente,
            cookies: login.cookies.clone(),
            guardados,
            ultima: None,
            passos: vec![],
            conferencias: vec![],
            prints: vec![],
            destino: None,
            entrando: false,
            fundo: 0,
        })
    }

    /// Entra uma vez só e aproveita o login nos outros cenários.
    fn entrar(&self) -> Res<Login> {
        let mut pronto = self.login.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = pronto.as_ref() {
            return Ok(l.clone());
        }
        let passos = &self.cfg.login;
        let mut novo = Login::default();
        if !passos.is_empty() {
            let mut s = self.sessao(passos.iter().any(usa_tela), &novo)?;
            s.entrando = true;
            for p in passos {
                let r = match p.get("ver") {
                    Some(_) => s.conferir(p).and_then(|c| c.and_then(|c| c.problema.map(|m| format!("{}: {m}", c.texto))).map_or(Ok(()), |m| Err(falha(m)))),
                    None => s.agir(p, true),
                };
                r.or_else(|e| uso(format!("o login do prova.yaml falhou: {}", self.cfg.ocultar(&curto(&e.msg, 200)))))?;
            }
            if let Some(a) = &s.aba {
                s.cookies = Cookies(a.cookies().map_err(falha)?);
                novo.guardados = Some(s.js("guardados", json!([]))?).filter(Value::is_object);
            }
            novo.vars = std::mem::take(&mut s.vars);
            novo.cookies = std::mem::take(&mut s.cookies);
        }
        *pronto = Some(novo.clone());
        Ok(novo)
    }

    fn cenario(&self, a: &Alvo, modulo: Option<&dyn Modulo>, prints: Option<&Path>) -> Res<Execucao> {
        let c = a.cenario;
        let inicio = Instant::now();
        let precisa = precisa_de_tela(self.cfg, c, modulo);
        let login = self.entrar()?;
        let mut s = self.sessao(precisa, &login)?;
        s.destino = prints.map(|p| (p.to_path_buf(), a.prefixo.clone()));
        let mut etapa = "dado".to_string();
        let r = passos_do_cenario(&mut s, c, modulo, &mut etapa);
        let erro = r.err().map(|e| self.cfg.ocultar(&format!("{etapa}: {}", curto(e.msg.lines().next().unwrap_or(""), 240))));
        if erro.is_some() && s.na_tela() {
            let _ = s.foto("erro", "Onde parou", false, false);
        }
        Ok(Execucao {
            regra: c["regra"].as_str().unwrap_or("").into(),
            cenario: c["cenario"].as_str().unwrap_or("").into(),
            assinatura: a.assinatura.clone(),
            quando: agora(),
            ms: inicio.elapsed().as_millis() as u64,
            ok: erro.is_none() && !s.conferencias.is_empty() && s.conferencias.iter().all(|x| x.problema.is_none()),
            intermitente: false,
            modulo: modulo.map(|m| m.nome().to_string()),
            erro,
            conferencias: s.conferencias,
            passos: s.passos,
            prints: s.prints,
            medidas: s.medidas,
        })
    }

    fn com_repeticao(&self, a: &Alvo, modulos: &Modulos, prints: &Path) -> Res<Execucao> {
        let modulo = do_cenario(a.cenario, modulos);
        // O navegador cair é problema nosso, não da aplicação: abre outro e faz de novo.
        let mut r = match self.cenario(a, modulo, Some(prints)) {
            Ok(r) if !r.erro.as_deref().is_some_and(|e| e.contains(chrome::FECHOU)) => r,
            Err(e) if !e.msg.contains(chrome::FECHOU) => return Err(e),
            _ => self.cenario(a, modulo, Some(prints))?,
        };
        // Falhou: roda mais uma vez, sem prints. Se passar, a falha vai e volta, e isso é outro tipo de problema.
        // Aceitar ou mostrar o que não devia uma única vez já é defeito, e repetir com o dado gravado o esconderia.
        let certeza = r.conferencias.iter().any(|x| x.problema.is_some() && (x.tipo.starts_with("aceitou") || x.tipo.starts_with("mostrou")));
        // Repetir não muda nada se a opção não existe, e quem não respondeu em 30 s faria a pessoa esperar mais 30.
        let inutil = r.erro.as_deref().is_some_and(|e| e.contains(http::MUDO) || e.contains(tela::SEM_OPCAO));
        if !r.ok && modulo.is_none() && !certeza && !inutil && self.cfg.repetir && self.cenario(a, modulo, None)?.ok {
            r.intermitente = true;
            if let Some(e) = r.erro.take() {
                r.conferencias.push(Conferencia { chave: "entao".into(), texto: "Chega ao fim".into(), problema: Some(e), ..Default::default() });
            }
            for x in r.conferencias.iter_mut() {
                if let Some(p) = &mut x.problema {
                    p.push_str("; na segunda vez passou");
                    x.tipo = "falha intermitente".into();
                }
            }
        }
        Ok(r)
    }
}

fn precisa_de_tela(cfg: &Cfg, c: &Value, modulo: Option<&dyn Modulo>) -> bool {
    fn no_bloco(cfg: &Cfg, p: &Value, nivel: u8) -> bool {
        let Some(b) = p["usar"].as_str().and_then(|n| cfg.blocos.get(n)).filter(|_| nivel < 8) else { return false };
        passos_do_bloco(b).iter().any(|p| usa_tela(p) || no_bloco(cfg, p, nivel + 1))
    }
    modulo.is_some_and(|m| m.usa_tela()) || ["dado", "quando", "entao"].iter().flat_map(|k| lista(c, k)).any(|p| usa_tela(p) || no_bloco(cfg, p, 0))
}

fn passos_do_cenario(s: &mut Sessao, c: &Value, modulo: Option<&dyn Modulo>, etapa: &mut String) -> Res<()> {
    let (quando, entao) = (lista(c, "quando"), lista(c, "entao"));
    s.vars.extend(gerar_dados(c.get("dados")));
    for p in lista(c, "dado") {
        s.agir(p, true)?;
    }
    if let Some(m) = modulo {
        *etapa = m.nome().into();
        m.rodar(&c[m.nome()], s)?;
    } else {
        *etapa = "quando".into();
    }
    let mut recusadas = vec![];
    let ultimo_clique = quando.iter().rposition(|p| p.get("clicar").is_some());
    for (i, p) in quando.iter().enumerate() {
        if Some(i) == ultimo_clique && s.na_tela() {
            s.foto("antes", "Antes de confirmar", false, false)?;
        }
        s.agir(p, false)?;
        if p.get("api").is_some()
            && p.get("status").is_none()
            && let Some(r) = s.ultima.clone().filter(|r| r.status >= 400)
        {
            recusadas.push((i, r));
        }
    }
    *etapa = "entao".into();
    // Um erro que o cenário não confere é a causa do que vem depois, então aparece primeiro.
    let confere = entao.iter().position(|p| p.get("resposta").is_some());
    let outra_api = entao.iter().position(|p| p.get("api").is_some());
    let conferida = confere.filter(|c| outra_api.is_none_or(|o| *c < o)).and_then(|_| quando.iter().rposition(|p| p.get("api").is_some()));
    for (i, r) in recusadas.iter().filter(|(i, _)| Some(*i) != conferida) {
        let problema = format!("status {}{}", r.status, recado(Some(r)));
        s.anotar_como(format!("entao q{i}"), &format!("{}: aceito", r.api), Some(problema), tipo_da_falha(Some(r), &json!({})), None);
    }
    // O print sai logo após a última conferência de tela, antes que um aviso temporário suma.
    let ultima_tela = entao.iter().rposition(usa_tela);
    for (i, p) in entao.iter().enumerate() {
        if let Some(x) = s.conferir(p)? {
            s.anotar_como(format!("entao {i}"), &x.texto, x.problema, x.tipo, x.recusa);
        }
        if Some(i) == ultima_tela {
            s.foto("depois", "Resultado", true, false)?;
        }
    }
    Ok(())
}

/// Confere, de uma vez só, se os endereços do projeto respondem.
fn conferir_no_ar(cfg: &Cfg) -> Res<()> {
    let mut urls: Vec<&str> = [cfg.tela.as_deref(), Some(cfg.api.as_str())].into_iter().flatten().chain(cfg.apis.values().filter_map(Value::as_str)).collect();
    urls.sort();
    urls.dedup();
    let fora = std::thread::scope(|e| {
        let l: Vec<_> = urls.iter().map(|u| e.spawn(move || (!http::esta_no_ar(u)).then(|| u.to_string()))).collect();
        l.into_iter().filter_map(|l| l.join().ok().flatten()).collect::<Vec<_>>()
    });
    if fora.is_empty() { Ok(()) } else { uso(cfg.ocultar(&format!("a aplicação não respondeu em {}. Suba o ambiente de teste e rode de novo", fora.join(" e ")))) }
}

pub fn rodar(cfg: &Cfg, modulos: &Modulos, alvos: &[Alvo], prints: &Path) -> Res<Vec<Execucao>> {
    let telas = alvos.iter().filter(|a| precisa_de_tela(cfg, a.cenario, do_cenario(a.cenario, modulos))).count();
    // O navegador começa a abrir enquanto a ferramenta vê se a aplicação está no ar.
    let ambiente = Ambiente::novo(cfg, telas + cfg.login.iter().any(usa_tela) as usize);
    conferir_no_ar(cfg)?;
    std::fs::create_dir_all(prints).map_err(|e| falha(e.to_string()))?;
    for f in std::fs::read_dir(prints).into_iter().flatten().flatten() {
        let nome = f.file_name().to_string_lossy().into_owned();
        if nome.ends_with(".png") && alvos.iter().any(|a| nome.strip_prefix(&a.prefixo).is_some_and(|r| r.starts_with('-'))) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let saidas: Vec<Mutex<Option<Res<Execucao>>>> = alvos.iter().map(|_| Mutex::new(None)).collect();
    let parou = AtomicBool::new(false);
    // O que mede tempo roda depois, sozinho.
    let (sozinhos, juntos): (Vec<usize>, Vec<usize>) = (0..alvos.len()).partition(|i| cfg.paralelo > 1 && do_cenario(alvos[*i].cenario, modulos).is_some_and(|m| m.exclusivo()));
    for (grupo, linhas) in [(&juntos, cfg.paralelo.min(juntos.len())), (&sozinhos, 1)] {
        if parou.load(Ordering::Acquire) {
            break;
        }
        let proximo = AtomicUsize::new(0);
        let trabalhar = || {
            while !parou.load(Ordering::Acquire) {
                let Some(i) = grupo.get(proximo.fetch_add(1, Ordering::Relaxed)) else { break };
                let r = ambiente.com_repeticao(&alvos[*i], modulos, prints);
                if r.is_err() {
                    parou.store(true, Ordering::Release);
                }
                *saidas[*i].lock().unwrap() = Some(r);
            }
        };
        if linhas <= 1 {
            trabalhar();
        } else {
            std::thread::scope(|e| (0..linhas).for_each(|_| drop(e.spawn(trabalhar))));
        }
    }
    let mut l = vec![];
    let mut faltou = false;
    for s in saidas {
        match s.into_inner().unwrap_or_else(|e| e.into_inner()) {
            Some(Ok(e)) => l.push(e),
            Some(Err(e)) => return Err(e),
            None => faltou = true,
        }
    }
    if faltou {
        return Err(falha("um cenário parou antes de terminar"));
    }
    Ok(l)
}

/// Lista enxuta do que dá para usar na tela; nunca devolve a página nem a imagem.
pub fn olhar_tela(cfg: &Cfg, passos: &[Value]) -> Res<String> {
    let ambiente = Ambiente::novo(cfg, 1);
    conferir_no_ar(cfg)?;
    let login = ambiente.entrar()?;
    let mut s = ambiente.sessao(true, &login)?;
    for p in passos {
        s.agir(p, true).or_else(|e| uso(cfg.ocultar(&curto(&e.msg, 240))))?;
    }
    s.aba()?.quieta(Duration::from_secs(3)).map_err(falha)?;
    let t = s.js("tela", json!([40]))?;
    Ok(cfg.ocultar(t.as_str().filter(|t| !t.is_empty()).unwrap_or("nenhum elemento utilizável")))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn endereco_e_formulario() {
        assert_eq!(codificar("http://x/a b?n=José&p=%20{1}"), "http://x/a%20b?n=Jos%C3%A9&p=%20%7B1%7D");
        assert_eq!(formulario("a b&c=é"), "a+b%26c%3D%C3%A9");
    }
}
