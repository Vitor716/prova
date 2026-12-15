//! Lê as regras do documento de entendimento e a configuração do projeto.
use crate::base::*;
use crate::simples::{self, Estrito};
use regex::{Regex, RegexBuilder};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

static TITULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#+\s+\**(?:[A-Z][A-Z0-9]*-\d+-)?(RNF?-?\d+)\**\s*[:—–|-]?\s*(.*)$").unwrap());
static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:[-*]\s+|\|\s*)\**(?:[A-Z][A-Z0-9]*-\d+-)?(RNF?-?\d+)\**\s*[:—–|-]\s*(.*)$").unwrap());
static BARRAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\|\s*").unwrap());

#[derive(Debug, Clone)]
pub struct Regra {
    pub id: String,
    pub nome: String,
    pub pedido: Vec<String>,
}
impl Regra {
    /// Muda quando a regra muda. É ela que derruba o "conferido" antigo.
    pub fn assinatura(&self) -> String {
        assinar(&format!("{}\n{}", self.nome, self.pedido.join("\n")))[..12].to_string()
    }
}

pub fn ler_regras(texto: &str) -> Res<Vec<Regra>> {
    let padrao: &Regex = if texto.lines().any(|l| TITULO.is_match(l)) { &TITULO } else { &ITEM };
    let mut regras: Vec<Regra> = vec![];
    let mut dentro = false;
    for linha in texto.lines() {
        if let Some(m) = padrao.captures(linha) {
            let nome = m[2].replace("**", "");
            let nome = BARRAS.replace_all(nome.trim_end().trim_end_matches('|').trim_end(), "; ").trim().to_string();
            if regras.iter().any(|r| r.id == m[1]) {
                return uso(format!("{} aparece mais de uma vez no documento", &m[1]));
            }
            regras.push(Regra { id: m[1].to_string(), nome, pedido: vec![] });
            dentro = true;
        } else if linha.starts_with('#') && linha.trim_start_matches('#').starts_with(char::is_whitespace) {
            dentro = false;
        } else if dentro && !linha.trim().is_empty() {
            regras.last_mut().unwrap().pedido.push(linha.trim_end().to_string());
        }
    }
    if regras.is_empty() {
        return uso("nenhuma regra no documento. Use títulos como \"### RN-01 — nome da regra\"");
    }
    Ok(regras)
}

/// Lê YAML ou JSON, que é um YAML também. Chave repetida é erro.
pub fn ler_yaml(texto: &str, nome: &str) -> Res<Value> {
    // O leitor de JSON é bem mais rápido. O de YAML fica para o que ele não aceita, como vírgula sobrando.
    if nome.ends_with(".json")
        && let Ok(Estrito(v)) = serde_json::from_str(texto)
    {
        return Ok(v);
    }
    serde_yaml_ng::from_str::<Estrito>(texto).map(|e| e.0).or_else(|e| uso(format!("{nome}: {}", e.to_string().lines().next().unwrap_or(""))))
}

/// Configuração de um projeto (`prova.yaml`).
pub struct Cfg {
    pub pasta: PathBuf,
    pub repositorio: Option<PathBuf>,
    pub tela: Option<String>,
    pub api: String,
    pub apis: Map<String, Value>,
    pub cabecalhos: Map<String, Value>,
    pub login: Vec<Value>,
    pub blocos: Map<String, Value>,
    pub modulos: Map<String, Value>,
    pub permitir_carga: Vec<String>,
    pub espera: f64,
    pub navegador: Option<String>,
    pub visivel: bool,
    pub idioma: String,
    pub repetir: bool,
    pub paralelo: usize,
    /// Senhas e tokens que nunca podem sair em documento.
    pub segredos: Mutex<Vec<String>>,
    esconder: Vec<Regex>,
}

const CHAVES: [&str; 17] = [
    "nome", "repositorio", "tela", "api", "apis", "cabecalhos", "login", "blocos", "modulos", "permitir_carga", "espera", "navegador", "visivel", "idioma",
    "repetir", "paralelo", "ocultar",
];
const SEMPRE_OCULTAR: [&str; 8] = ["senha", "password", "token", "access_token", "refresh_token", "accessToken", "refreshToken", "secret"];

impl Cfg {
    pub fn ler(pasta: &Path) -> Res<Cfg> {
        let arquivo = pasta.join("prova.yaml");
        let texto = std::fs::read_to_string(&arquivo).or_else(|_| uso(format!("falta o {}", arquivo.display())))?;
        let mut segredos = vec![];
        let Value::Object(o) = resolver_ambiente(ler_yaml(&texto, "prova.yaml")?, &mut segredos)? else { return uso("prova.yaml está vazio") };
        if let Some(k) = o.keys().find(|k| !CHAVES.contains(&k.as_str())) {
            return uso(format!("prova.yaml: \"{k}\" não existe. Opções: {}", CHAVES.join(", ")));
        }
        let txt = |k: &str| o.get(k).and_then(Value::as_str).map(|s| s.trim_end_matches('/').to_string());
        let mapa = |k: &str| o.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
        let lista = |k: &str| o.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let textos = |k: &str| lista(k).iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>();
        let tela = txt("tela");
        let Some(api) = txt("api").or_else(|| tela.clone()) else { return uso("prova.yaml precisa de `tela` ou `api`") };
        let login = o.get("login").map_or(Ok(vec![]), |v| simples::passos(v, "prova.yaml login"))?;
        let mut blocos = mapa("blocos");
        for (nome, b) in &mut blocos {
            let onde = format!("prova.yaml bloco {nome}");
            match b.get_mut("passos") {
                Some(p) => *p = simples::passos(p, &onde)?.into(),
                None => *b = simples::passos(b, &onde)?.into(),
            }
        }
        if let Some(m) = o.get("modulos").filter(|m| !m.is_object()) {
            return uso(format!("prova.yaml: modulos recebe {{nome: {{comando, guia}}}}, não {m}"));
        }
        let esconder = SEMPRE_OCULTAR
            .iter()
            .map(|s| s.to_string())
            .chain(textos("ocultar"))
            .map(|c| RegexBuilder::new(&format!(r#"("{}"\s*:\s*)("(?:[^"\\]|\\.)*"|[^,}}\]\s]+)"#, regex::escape(&c))).case_insensitive(true).build().unwrap())
            .collect();
        Ok(Cfg {
            pasta: pasta.to_path_buf(),
            repositorio: txt("repositorio").map(|r| pasta.join(r)),
            tela,
            api,
            apis: mapa("apis"),
            cabecalhos: mapa("cabecalhos"),
            login,
            blocos,
            modulos: mapa("modulos"),
            permitir_carga: textos("permitir_carga"),
            espera: o.get("espera").and_then(Value::as_f64).unwrap_or(5.0).clamp(0.1, 120.0),
            navegador: txt("navegador"),
            visivel: o.get("visivel") == Some(&Value::Bool(true)),
            idioma: txt("idioma").unwrap_or_else(|| "pt-BR".into()),
            repetir: o.get("repetir") != Some(&Value::Bool(false)),
            paralelo: o.get("paralelo").and_then(Value::as_u64).unwrap_or(1).clamp(1, 16) as usize,
            segredos: Mutex::new(segredos),
            esconder,
        })
    }

    pub fn segredo(&self, s: &str) {
        let mut l = self.segredos.lock().unwrap();
        // Texto muito curto apagaria pedaço de palavra comum.
        if s.chars().count() >= 6 && !l.iter().any(|x| x == s) {
            l.push(s.to_string());
        }
    }

    pub fn ocultar(&self, texto: &str) -> String {
        let mut t = texto.to_string();
        let mut lista: Vec<String> = self.segredos.lock().unwrap().iter().filter(|s| !s.is_empty()).cloned().collect();
        lista.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for s in &lista {
            if t.contains(s.as_str()) {
                t = t.replace(s.as_str(), "•••");
            }
        }
        for r in &self.esconder {
            if let std::borrow::Cow::Owned(n) = r.replace_all(&t, "$1\"•••\"") {
                t = n;
            }
        }
        t
    }
}

/// `${VARIAVEL}` só vale no prova.yaml, que é escrito por uma pessoa.
fn resolver_ambiente(v: Value, segredos: &mut Vec<String>) -> Res<Value> {
    static VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{(\w+)\}").unwrap());
    Ok(match v {
        Value::String(s) => {
            let mut falta = None;
            let novo = VAR.replace_all(&s, |m: &regex::Captures| match std::env::var(&m[1]) {
                Ok(x) if !x.is_empty() => {
                    // Com uma ou duas letras, esconder apagaria essas letras de todo texto.
                    if x.chars().count() >= 3 {
                        segredos.push(x.clone());
                    }
                    x
                }
                _ => {
                    falta = Some(m[1].to_string());
                    String::new()
                }
            });
            let novo = novo.into_owned();
            if let Some(n) = falta {
                return uso(format!("prova.yaml usa ${{{n}}}, mas essa variável de ambiente não existe"));
            }
            Value::String(novo)
        }
        Value::Array(l) => Value::Array(l.into_iter().map(|x| resolver_ambiente(x, segredos)).collect::<Res<_>>()?),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| Ok((k, resolver_ambiente(x, segredos)?))).collect::<Res<_>>()?),
        outro => outro,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn par(t: &str) -> Vec<(String, String)> {
        ler_regras(t).unwrap().into_iter().map(|r| (r.id, r.nome)).collect()
    }
    #[test]
    fn le_regras_em_titulo_lista_e_tabela() {
        let um = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(par("### ABC-1-RN-01 — a\n- x\n## Outro\n- RN-02: citação"), [um("RN-01", "a")]);
        assert_eq!(par("- **RN-01**: a\r\n- RN-02: b"), [um("RN-01", "a"), um("RN-02", "b")]);
        assert_eq!(par("| ID | Regra |\n|---|---|\n| RN-01 | a | b |"), [um("RN-01", "a; b")]);
        assert_eq!(par("### RNF-01 — carga"), [um("RNF-01", "carga")]);
        assert!(ler_regras("### RN-01 a\n### RN-01 b").unwrap_err().msg.contains("mais de uma vez"));
    }
    #[test]
    fn oculta_segredo_maior_antes_do_menor() {
        let cfg = Cfg {
            pasta: PathBuf::new(),
            repositorio: None,
            tela: None,
            api: String::new(),
            apis: Map::new(),
            cabecalhos: Map::new(),
            login: vec![],
            blocos: Map::new(),
            modulos: Map::new(),
            permitir_carga: vec![],
            espera: 1.0,
            navegador: None,
            visivel: false,
            idioma: "pt-BR".into(),
            repetir: false,
            paralelo: 1,
            segredos: Mutex::new(vec!["segredo".into(), "segredo-completo".into()]),
            esconder: vec![],
        };
        assert_eq!(cfg.ocultar("valor=segredo-completo"), "valor=•••");
    }
}
