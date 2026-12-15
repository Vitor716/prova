//! O que deu errado na própria ferramenta, guardado nesta máquina para melhorar a ferramenta depois.
use crate::base::*;
use crate::projeto;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::LazyLock;

#[derive(Serialize, Deserialize, Clone)]
pub struct Relato {
    pub quando: String,
    pub versao: String,
    /// uso, parou, intermitente, lento, defeito ou relato.
    pub tipo: String,
    pub onde: String,
    pub msg: String,
}

pub fn pasta() -> PathBuf {
    projeto::raiz().parent().map_or_else(|| "relatos".into(), |p| p.join("relatos"))
}

/// Nunca atrapalha quem chamou: se não der para gravar, segue em frente.
pub fn anotar(tipo: &str, onde: &str, msg: &str) {
    let r = Relato { quando: agora(), versao: env!("CARGO_PKG_VERSION").into(), tipo: tipo.into(), onde: onde.into(), msg: curto(msg, 500) };
    let p = pasta();
    let _ = std::fs::create_dir_all(&p);
    let arquivo = std::fs::OpenOptions::new().create(true).append(true).open(p.join(format!("{}.jsonl", &r.quando[..7])));
    if let (Ok(l), Ok(mut f)) = (serde_json::to_string(&r), arquivo) {
        let _ = f.write_all(format!("{l}\n").as_bytes());
    }
}

pub fn ler(dias: u32) -> Vec<Relato> {
    let desde = (chrono::Local::now() - chrono::TimeDelta::days(i64::from(dias))).to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    arquivos.sort();
    let mut l = vec![];
    for a in arquivos {
        let t = std::fs::read_to_string(a).unwrap_or_default();
        l.extend(t.lines().filter_map(|x| serde_json::from_str::<Relato>(x).ok()).filter(|r| r.quando >= desde));
    }
    l
}

/// Junta os parecidos, trocando nomes e números, e mostra primeiro o que mais se repete.
pub fn resumo(dias: u32) -> String {
    static VARIA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|“[^”]*”|https?://\S+|\b[A-Z]+-\d+\b|\d+"#).unwrap());
    let todos = ler(dias);
    if todos.is_empty() {
        return format!("nenhum relato nos últimos {dias} dias");
    }
    let mut grupos: HashMap<(String, String), Vec<&Relato>> = HashMap::new();
    for r in &todos {
        let igual = VARIA.replace_all(r.msg.lines().next().unwrap_or(""), "…").into_owned();
        grupos.entry((r.tipo.clone(), igual)).or_default().push(r);
    }
    let mut l: Vec<(usize, &Relato)> = grupos.values().filter_map(|g| Some((g.len(), *g.last()?))).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.quando.cmp(&a.1.quando)));
    let mut s = format!("{} em {dias} dias, em {}\n", plural(todos.len(), "relato", "relatos"), plural(l.len(), "grupo", "grupos"));
    for (n, u) in l.iter().take(30) {
        s += &format!("{n:>4}× {:<12} {}\n      último em {} · {} · v{}\n", u.tipo, curto(&espacos(&u.msg), 160), dia_hora(&u.quando), u.onde, u.versao);
    }
    s + &format!("arquivos: {}", pasta().display())
}
