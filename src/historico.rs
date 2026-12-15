//! Guarda cada execução e calcula, sem IA, o que foi pego, o que foi corrigido e o que segue aberto.
use crate::base::*;
use crate::executor::{Conferencia, Execucao};
use crate::projeto::Doc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;

const MAXIMO: usize = 500;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Falha {
    pub chave: String,
    pub texto: String,
    pub problema: String,
    pub tipo: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tambem: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rodada {
    pub regra: String,
    pub cenario: String,
    pub assinatura: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parou: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub falhas: Vec<Falha>,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Vez {
    pub quando: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub cenarios: Vec<Rodada>,
}

/// As conferências de um `entao` costumam cair juntas pela mesma causa, então valem um ponto só: o da primeira.
/// As de um módulo são independentes (largura, carga, tempo) e contam uma a uma.
fn falhas_de(e: &Execucao) -> Vec<Falha> {
    let (do_entao, soltas): (Vec<&Conferencia>, Vec<&Conferencia>) = e.conferencias.iter().filter(|c| c.problema.is_some()).partition(|c| c.chave.starts_with("entao"));
    let ponto = |c: &Conferencia| Falha { chave: c.chave.clone(), texto: c.texto.clone(), problema: c.problema.clone().unwrap_or_default(), tipo: c.tipo.clone(), tambem: vec![] };
    let mut l: Vec<Falha> = soltas.into_iter().map(ponto).collect();
    if let Some((primeira, resto)) = do_entao.split_first() {
        let tambem = resto.iter().map(|c| format!("{}: {}", c.texto, c.problema.as_deref().unwrap_or(""))).collect();
        l.push(Falha { chave: "entao".into(), tambem, ..ponto(primeira) });
    }
    l
}

pub fn ler(doc: &Doc) -> Vec<Vez> {
    std::fs::read_to_string(doc.provas.join("historico.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

pub fn registrar(doc: &Doc, execucoes: &[Execucao], commit: Option<String>) -> Res<()> {
    let cenarios = execucoes
        .iter()
        .map(|e| Rodada { regra: e.regra.clone(), cenario: e.cenario.clone(), assinatura: e.assinatura.clone(), ok: e.ok, parou: e.erro.is_some(), falhas: falhas_de(e) })
        .collect();
    let linha = serde_json::to_string(&Vez { quando: agora(), commit, cenarios }).map_err(|e| falha(e.to_string()))?;
    let arquivo = doc.provas.join("historico.jsonl");
    let antigo = std::fs::read_to_string(&arquivo).unwrap_or_default();
    let total = antigo.lines().count();
    if total >= MAXIMO * 2 {
        let resto: Vec<&str> = antigo.lines().skip(total - MAXIMO).collect();
        return gravar(&arquivo, format!("{}\n{linha}\n", resto.join("\n")));
    }
    let abrir = std::fs::OpenOptions::new().create(true).append(true).open(&arquivo);
    abrir.and_then(|mut f| f.write_all(format!("{linha}\n").as_bytes())).map_err(|e| falha(format!("histórico: {e}")))
}

#[derive(Clone, Debug)]
pub struct Ponto {
    pub regra: String,
    pub cenario: String,
    assinatura: String,
    pub desde: String,
    pub corrigido_em: Option<String>,
    pub voltou: bool,
    passou: u8,
    pub falha: Falha,
}

/// Um ponto só vira "corrigido" se o MESMO cenário passou depois de ter falhado.
/// Se a regra ou o cenário mudou no meio, ele é descartado: não dá para saber se foi a aplicação que melhorou.
pub fn pontos(historico: &[Vez]) -> Vec<Ponto> {
    let mut todos: Vec<Ponto> = vec![];
    for vez in historico {
        for r in &vez.cenarios {
            let agora: HashSet<&str> = r.falhas.iter().map(|f| f.chave.as_str()).collect();
            let meu = |p: &Ponto| p.regra == r.regra && p.cenario == r.cenario;
            todos.retain(|p| !(meu(p) && p.corrigido_em.is_none() && p.assinatura != r.assinatura));
            for p in todos.iter_mut().filter(|p| meu(p) && p.corrigido_em.is_none() && !agora.contains(p.falha.chave.as_str()) && !r.parou) {
                p.passou += 1;
                // Falha que vai e volta passa de vez em quando; só vale como corrigida depois de três vezes seguidas.
                if p.falha.tipo != "falha intermitente" || p.passou >= 3 {
                    p.corrigido_em = Some(vez.quando.clone());
                }
            }
            for f in &r.falhas {
                if let Some(p) = todos.iter_mut().find(|p| meu(p) && p.assinatura == r.assinatura && p.falha.chave == f.chave) {
                    p.voltou |= p.corrigido_em.take().is_some();
                    p.passou = 0;
                    p.falha = f.clone();
                    continue;
                }
                todos.push(Ponto {
                    regra: r.regra.clone(),
                    cenario: r.cenario.clone(),
                    assinatura: r.assinatura.clone(),
                    desde: vez.quando.clone(),
                    corrigido_em: None,
                    voltou: false,
                    passou: 0,
                    falha: f.clone(),
                });
            }
        }
    }
    todos
}

/// Quantas regras passavam na primeira vez em que cada uma rodou.
pub fn passavam_no_inicio(historico: &[Vez]) -> usize {
    let mut primeira: HashMap<&str, bool> = HashMap::new();
    for vez in historico {
        let mut desta: HashMap<&str, bool> = HashMap::new();
        for r in &vez.cenarios {
            *desta.entry(&r.regra).or_insert(true) &= r.ok;
        }
        for (regra, ok) in desta {
            primeira.entry(regra).or_insert(ok);
        }
    }
    primeira.values().filter(|ok| **ok).count()
}
