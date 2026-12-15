//! A pasta `projetos`: um projeto por repositório, cada um com as histórias e a baseline dele.
use crate::base::*;
use crate::conferencia::texto;
use crate::documento::*;
use crate::executor::Execucao;
use crate::simples;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

pub const CONFIG: &str = "prova.yaml";
/// Quanto esperar outra execução do mesmo projeto.
pub const ESPERA: Duration = Duration::from_secs(600);
const BASELINE: &str = "prova-baseline.json";
/// Onde ficam as cópias dos documentos que vêm de um repositório.
const PASTA: &str = "historias";
const FIM: &str = "-entendimento.md";

/// Um documento de regras e os arquivos que ficam ao lado dele.
pub struct Doc {
    pub nome: String,
    /// O nome dentro do projeto. Ganha a pasta na frente quando o documento está em uma subpasta.
    pub id: String,
    /// Pasta do prova.yaml.
    pub projeto: PathBuf,
    pub cenarios: PathBuf,
    pub relatorio: PathBuf,
    pub provas: PathBuf,
    pub regras: Vec<Regra>,
}

impl Doc {
    pub fn abrir(arquivo: &Path) -> Res<Doc> {
        let arquivo = absoluto(arquivo);
        let pasta = arquivo.parent().unwrap_or(Path::new(".")).to_path_buf();
        let Some(projeto) = config_acima(&pasta) else {
            return uso(format!(
                "este documento não é de um projeto cadastrado. Peça ao usuário os endereços do ambiente de teste e cadastre:\nprova projeto <nome> \"{}\" --tela http://localhost:3000 --api http://localhost:8080",
                raiz_do_git(&pasta).unwrap_or(pasta).display()
            ));
        };
        let regras = ler_regras(&ler(&arquivo)?)?;
        let nome = nome_da_historia(&arquivo);
        let ao_lado = |fim: &str| pasta.join(format!("{nome}{fim}"));
        let dentro = pasta.strip_prefix(&projeto).unwrap_or(Path::new("")).to_string_lossy().replace('\\', "/");
        let id = if ["", PASTA].contains(&dentro.as_str()) { nome.clone() } else { format!("{dentro}/{nome}") };
        // Os novos são JSON. Quem já tem o YAML continua nele.
        let (json, yaml) = (ao_lado("-cenarios.json"), ao_lado("-cenarios.yaml"));
        if json.exists() && yaml.exists() {
            return uso(format!("{nome} tem cenários em .json e em .yaml. Junte em um só e apague o outro"));
        }
        Ok(Doc { id, cenarios: if yaml.exists() { yaml } else { json }, relatorio: ao_lado("-provas.md"), provas: ao_lado("-provas"), projeto, regras, nome })
    }

    pub fn ler_cenarios(&self) -> Res<Vec<Value>> {
        if !self.cenarios.exists() {
            return Ok(vec![]);
        }
        let nome = self.cenarios.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ler_yaml(&ler(&self.cenarios)?, &nome)? {
            Value::Array(l) => simples::abrir_todos(&l).or_else(|e| uso(format!("{nome}: {}", e.msg))),
            Value::Null => Ok(vec![]),
            _ => uso(format!("{nome}: precisa ser uma lista de cenários")),
        }
    }

    /// Os cenários se somam: o de mesmo nome troca o antigo, `apagar` tira, e o resto fica como está.
    pub fn juntar(&self, novos: &[Value]) -> Res<Vec<Value>> {
        let mut todos = self.ler_cenarios()?;
        for n in novos {
            let lugar = todos.iter().position(|c| c["regra"] == n["regra"] && c["cenario"] == n["cenario"] && c.get("manual").is_some() == (n.get("manual").is_some() || n.get("cenario").is_none()));
            match (lugar, n.get("apagar").is_some()) {
                (Some(i), true) => drop(todos.remove(i)),
                (None, true) => return uso(format!("{} \"{}\": não existe para apagar", texto(&n["regra"]), n["cenario"].as_str().unwrap_or("manual"))),
                (Some(i), false) => todos[i] = n.clone(),
                (None, false) => todos.push(n.clone()),
            }
        }
        todos.sort_by_key(|c| self.regras.iter().position(|r| c["regra"] == r.id.as_str()));
        Ok(todos)
    }
    pub fn gravar_cenarios(&self, todos: &[Value]) -> Res<()> {
        let em_yaml = self.cenarios.extension().is_some_and(|e| e == "yaml");
        let texto = if em_yaml { serde_yaml_ng::to_string(&todos.iter().map(simples::fechar).collect::<Vec<_>>()).map_err(|e| falha(e.to_string()))? } else { simples::escrever(todos) };
        gravar(&self.cenarios, texto)
    }

    pub fn regra(&self, id: &str) -> Option<&Regra> {
        self.regras.iter().find(|r| r.id == id)
    }
    /// Muda quando a regra ou o cenário muda: o resultado antigo deixa de valer.
    pub fn assinatura(&self, c: &Value) -> String {
        let r = self.regra(c["regra"].as_str().unwrap_or("")).map(Regra::assinatura).unwrap_or_default();
        assinar(&format!("{r}{c}"))[..12].to_string()
    }
}

pub fn nome_da_historia(arquivo: &Path) -> String {
    let n = arquivo.file_name().unwrap_or_default().to_string_lossy().into_owned();
    n.strip_suffix(FIM).or(n.strip_suffix(".md")).unwrap_or(&n).to_string()
}
/// Caminho completo, sem o prefixo `\\?\` do Windows, que atrapalha quem lê.
pub fn absoluto(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| std::path::absolute(p).unwrap_or(p.to_path_buf()));
    match c.to_string_lossy().strip_prefix(r"\\?\") {
        Some(s) if !s.starts_with("UNC") => PathBuf::from(s),
        _ => c,
    }
}
fn config_acima(pasta: &Path) -> Option<PathBuf> {
    pasta.ancestors().find(|p| p.join(CONFIG).is_file()).map(Path::to_path_buf)
}
fn raiz_do_git(pasta: &Path) -> Option<PathBuf> {
    pasta.ancestors().find(|p| p.join(".git").exists()).map(Path::to_path_buf)
}

/// Onde ficam os projetos: PROVA_PROJETOS, a pasta `projetos` junto da ferramenta, ou uma na pasta da pessoa.
pub fn raiz() -> PathBuf {
    if let Some(p) = std::env::var_os("PROVA_PROJETOS").filter(|p| !p.is_empty()) {
        return absoluto(Path::new(&p));
    }
    // Ao lado do programa, ou no código da própria prova. Subir mais que isso pegaria uma pasta `projetos` que é da pessoa.
    let da_prova = |p: &Path| std::fs::read_to_string(p.join("Cargo.toml")).is_ok_and(|t| t.contains("name = \"prova\""));
    let junto = std::env::current_exe().ok().and_then(|e| e.ancestors().skip(1).enumerate().find(|(i, p)| p.join("projetos").is_dir() && (*i == 0 || da_prova(p))).map(|(_, p)| p.join("projetos")));
    junto.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".prova").join("projetos"))
}

/// (nome, pasta) de cada projeto cadastrado.
pub fn projetos() -> Vec<(String, PathBuf)> {
    let pastas = std::fs::read_dir(raiz()).into_iter().flatten().flatten();
    let mut l: Vec<_> = pastas.map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).filter(|(_, p)| p.join(CONFIG).is_file()).collect();
    l.sort();
    l
}

/// Só o nome e o repositório, sem exigir as variáveis de ambiente do resto da configuração.
fn campo_da_config(pasta: &Path, campo: &str) -> Option<String> {
    let v = ler_yaml(&std::fs::read_to_string(pasta.join(CONFIG)).ok()?, CONFIG).ok()?;
    v.get(campo).filter(|x| !x.is_null()).map(texto)
}
pub fn nome_do_projeto(pasta: &Path) -> String {
    campo_da_config(pasta, "nome").unwrap_or_else(|| pasta.file_name().unwrap_or_default().to_string_lossy().into_owned())
}
pub fn repositorio(pasta: &Path) -> Option<PathBuf> {
    campo_da_config(pasta, "repositorio").map(|r| absoluto(&pasta.join(r)))
}

pub fn criar(nome: &str, repositorio: &Path, tela: Option<&str>, api: Option<&str>) -> Res<PathBuf> {
    if !nome.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) || nome.starts_with('.') || nome.is_empty() {
        return uso("o nome do projeto usa só letras, números, - _ .");
    }
    if !repositorio.is_dir() {
        return uso(format!("não encontrei o repositório {}", repositorio.display()));
    }
    if tela.is_none() && api.is_none() {
        return uso("diga --tela ou --api com o endereço do ambiente de teste");
    }
    let pasta = raiz().join(nome);
    if pasta.join(CONFIG).exists() {
        return uso(format!("o projeto {nome} já existe. Para mudar, edite {}", pasta.join(CONFIG).display()));
    }
    let mut c = json!({"nome": nome, "repositorio": absoluto(repositorio)});
    for (k, v) in [("tela", tela), ("api", api)] {
        if let Some(v) = v {
            c[k] = v.into();
        }
    }
    gravar(&pasta.join(CONFIG), serde_yaml_ng::to_string(&c).map_err(|e| falha(e.to_string()))?)?;
    Ok(pasta)
}

/// Todos os documentos de regras de uma pasta e das pastas dentro dela.
pub fn historias(pasta: &Path) -> Vec<PathBuf> {
    fn anda(pasta: &Path, nivel: u8, saida: &mut Vec<PathBuf>) {
        let mut l: Vec<_> = std::fs::read_dir(pasta).into_iter().flatten().flatten().collect();
        l.sort_by_key(|e| e.file_name());
        for e in l {
            let nome = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if nivel < 6 && !nome.starts_with('.') && !nome.ends_with("-provas") && !["node_modules", "target"].contains(&nome.as_str()) {
                    anda(&e.path(), nivel + 1, saida);
                }
            } else if nome.ends_with(FIM) {
                saida.push(e.path());
            }
        }
    }
    let mut l = vec![];
    anda(pasta, 0, &mut l);
    l
}

/// O que a pessoa pediu: uma história ou uma pasta inteira.
pub enum Onde {
    Historia(Box<Doc>),
    Pasta(PathBuf),
}

/// Aceita caminho de arquivo, caminho de pasta, nome de projeto, `projeto/HISTORIA` ou só `HISTORIA`.
pub fn localizar(alvo: &str) -> Res<Onde> {
    let alvo = alvo.trim();
    if alvo.is_empty() {
        return uso("diga o caminho do documento de entendimento, a história ou o projeto");
    }
    let caminho = Path::new(alvo);
    if caminho.is_file() {
        return trazer(&absoluto(caminho)).map(|d| Onde::Historia(Box::new(d)));
    }
    let todos = projetos();
    if let Some((_, p)) = todos.iter().find(|(n, _)| n.eq_ignore_ascii_case(alvo)) {
        return Ok(Onde::Pasta(p.clone()));
    }
    if caminho.is_dir() {
        return Ok(Onde::Pasta(absoluto(caminho)));
    }
    let (projeto, historia) = alvo.split_once('/').map_or((None, alvo), |(p, h)| (Some(p), h));
    let achadas: Vec<PathBuf> = todos
        .iter()
        .filter(|(n, _)| projeto.is_none_or(|p| n.eq_ignore_ascii_case(p)))
        .flat_map(|(_, p)| historias(p))
        .filter(|h| nome_da_historia(h).eq_ignore_ascii_case(historia))
        .collect();
    match achadas.as_slice() {
        [h] => atualizar_copia(h).and_then(|_| Doc::abrir(h)).map(|d| Onde::Historia(Box::new(d))),
        [] if todos.is_empty() => uso(format!("não encontrei {alvo}, e nenhum projeto está cadastrado")),
        [] => uso(format!("não encontrei {alvo}. Projetos: {}", todos.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", "))),
        _ => uso(format!("{historia} existe em mais de um projeto. Use projeto/{historia}")),
    }
}

/// Se o documento é de um repositório cadastrado, guarda uma cópia no projeto e trabalha nela.
/// O repositório da pessoa não recebe nenhum arquivo.
fn trazer(arquivo: &Path) -> Res<Doc> {
    let mut donos: Vec<(PathBuf, PathBuf)> = vec![];
    if !arquivo.starts_with(raiz()) {
        donos = projetos().into_iter().filter_map(|(_, p)| repositorio(&p).map(|r| (r, p))).filter(|(r, _)| arquivo.starts_with(r)).collect();
    }
    let Some((_, pasta)) = donos.into_iter().max_by_key(|(r, _)| r.as_os_str().len()) else {
        atualizar_copia(arquivo)?;
        return Doc::abrir(arquivo);
    };
    let nome = nome_da_historia(arquivo);
    let copia = pasta.join(PASTA).join(format!("{nome}{FIM}"));
    let origem = arquivo.to_string_lossy().into_owned();
    let antiga = Baseline::ler(&pasta)?.origens.get(&nome).cloned();
    if let Some(outra) = antiga.as_ref().filter(|o| **o != origem && Path::new(o.as_str()).exists()) {
        return uso(format!("já existe a história {nome}, vinda de {outra}. Dê outro nome a este documento"));
    }
    let conteudo = ler(arquivo)?;
    ler_regras(&conteudo)?;
    if std::fs::read_to_string(&copia).ok().as_deref() != Some(&conteudo) {
        gravar(&copia, &conteudo)?;
    }
    if antiga.as_ref() != Some(&origem) {
        let _trava = travar(&pasta, ESPERA)?;
        let mut b = Baseline::ler(&pasta)?.as_ref().clone();
        b.origens.insert(nome, origem);
        b.gravar(&pasta)?;
    }
    Doc::abrir(&copia)
}

/// O documento pode ter mudado no repositório desde a última vez.
pub fn atualizar_copia(copia: &Path) -> Res<()> {
    let Some(pasta) = copia.parent().and_then(config_acima) else { return Ok(()) };
    // Só a cópia que está em `historias` acompanha o repositório.
    if copia.parent() != Some(pasta.join(PASTA).as_path()) {
        return Ok(());
    }
    let b = Baseline::ler(&pasta)?;
    let Some(novo) = b.origens.get(&nome_da_historia(copia)).and_then(|o| std::fs::read_to_string(o).ok()) else { return Ok(()) };
    if ler_regras(&novo).is_ok() && std::fs::read_to_string(copia).ok().as_deref() != Some(&novo) {
        gravar(copia, novo)?;
    }
    Ok(())
}

// ---------- baseline ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Estado {
    /// Já passou: se falhar sem ninguém mexer no cenário, é regressão.
    Passa,
    Falha,
    /// Falha que a pessoa aceitou por enquanto: aparece, mas não reprova.
    Conhecida,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Marco {
    /// Quando o cenário entrou ou mudou pela última vez.
    pub criado: String,
    pub desde: String,
    pub estado: Estado,
    pub assinatura: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Baseline {
    /// De onde veio cada documento.
    pub origens: BTreeMap<String, String>,
    pub cenarios: BTreeMap<String, Marco>,
}

#[derive(Default, Clone)]
pub struct Mudancas {
    pub novos: usize,
    pub corrigidos: usize,
    /// O cenário ou a regra mudou: o resultado novo não se compara com o antigo.
    pub alterados: usize,
    /// (regra, cenário, desde quando passava)
    pub regrediram: Vec<(String, String, String)>,
}

pub fn chave(historia: &str, regra: &str, cenario: &str) -> String {
    format!("{historia} · {regra} · {cenario}")
}
fn chave_do(doc: &Doc, c: &Value) -> String {
    chave(&doc.id, &texto(&c["regra"]), &texto(&c["cenario"]))
}

/// A última leitura de cada baseline, com a data e o tamanho do arquivo. Um projeto grande relê a mesma muitas vezes.
type Lidas = HashMap<PathBuf, (SystemTime, u64, Arc<Baseline>)>;
static LIDAS: LazyLock<Mutex<Lidas>> = LazyLock::new(Default::default);

impl Baseline {
    /// Um arquivo que existe e não dá para ler é erro: tratar como vazio apagaria a história do projeto.
    pub fn ler(pasta: &Path) -> Res<Arc<Baseline>> {
        let arquivo = pasta.join(BASELINE);
        let Ok(m) = std::fs::metadata(&arquivo) else { return Ok(Default::default()) };
        let marca = (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len());
        if let Some(x) = LIDAS.lock().unwrap().get(&arquivo).filter(|x| (x.0, x.1) == marca) {
            return Ok(x.2.clone());
        }
        let b: Baseline = serde_json::from_str(&ler(&arquivo)?).or_else(|e| uso(format!("{} está com problema: {e}. Corrija ou apague o arquivo", arquivo.display())))?;
        let b = Arc::new(b);
        LIDAS.lock().unwrap().insert(arquivo, (marca.0, marca.1, b.clone()));
        Ok(b)
    }
    pub fn gravar(&self, pasta: &Path) -> Res<()> {
        let arquivo = pasta.join(BASELINE);
        gravar(&arquivo, serde_json::to_string_pretty(self).map_err(|e| falha(e.to_string()))?)?;
        LIDAS.lock().unwrap().remove(&arquivo);
        Ok(())
    }
    pub fn marco(&self, doc: &Doc, c: &Value) -> Option<&Marco> {
        self.cenarios.get(&chave_do(doc, c))
    }

    /// Cresce sozinha: o que passa entra; o que já passava e falhou continua lá, marcado como regressão.
    /// Devolve também se algo mudou, para não regravar à toa.
    pub fn somar(&mut self, doc: &Doc, todos: &[Value], execucoes: &[Execucao], commit: Option<&str>) -> (Mudancas, bool) {
        let mut m = Mudancas::default();
        let mut mexeu = false;
        let vivos: HashSet<String> = todos.iter().map(|c| chave_do(doc, c)).collect();
        let inicio = format!("{} · ", doc.id);
        self.cenarios.retain(|k, _| {
            let fica = !k.starts_with(&inicio) || vivos.contains(k);
            mexeu |= !fica;
            fica
        });
        for e in execucoes {
            let k = chave(&doc.id, &e.regra, &e.cenario);
            let quando = agora();
            let estado = if e.ok { Estado::Passa } else { Estado::Falha };
            let marco = |criado: String| Marco { criado, desde: quando.clone(), estado, assinatura: e.assinatura.clone(), commit: commit.map(String::from) };
            let antes = self.cenarios.get(&k);
            let mudou = antes.is_some_and(|a| a.assinatura != e.assinatura);
            let anterior = antes.filter(|_| !mudou).cloned();
            match anterior {
                None => {
                    mexeu = true;
                    if mudou { m.alterados += 1 } else { m.novos += e.ok as usize }
                    self.cenarios.insert(k, marco(quando.clone()));
                }
                Some(a) if a.estado == Estado::Passa => {
                    if !e.ok && !e.intermitente {
                        m.regrediram.push((e.regra.clone(), e.cenario.clone(), a.desde));
                    }
                }
                Some(a) => {
                    if e.ok {
                        mexeu = true;
                        m.corrigidos += 1;
                        self.cenarios.insert(k, marco(a.criado));
                    }
                }
            }
        }
        (m, mexeu)
    }
}

/// Ramo e commit do repositório, lidos direto dos arquivos do git.
pub fn commit(repositorio: &Path) -> Option<(String, String)> {
    let git = raiz_do_git(repositorio)?.join(".git");
    let git = if git.is_file() { git.parent()?.join(std::fs::read_to_string(&git).ok()?.trim().strip_prefix("gitdir: ")?) } else { git };
    let cabeca = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let Some(nome) = cabeca.trim().strip_prefix("ref: ") else { return Some(("sem ramo".into(), cabeca.trim().get(..7)?.into())) };
    let comum = std::fs::read_to_string(git.join("commondir")).map_or(git.clone(), |c| git.join(c.trim()));
    let solto = [&git, &comum].iter().find_map(|g| std::fs::read_to_string(g.join(nome)).ok());
    let empacotado = || {
        std::fs::read_to_string(comum.join("packed-refs"))
            .ok()?
            .lines()
            .filter_map(|l| l.trim().split_once(' '))
            .find(|(h, r)| !h.starts_with('#') && !h.starts_with('^') && *r == nome)
            .map(|(h, _)| h.to_string())
    };
    let id = solto.or_else(empacotado)?;
    Some((nome.trim_start_matches("refs/heads/").into(), id.trim().get(..7)?.into()))
}
