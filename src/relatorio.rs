//! Situação de cada regra e o documento que a pessoa lê para validar.
use crate::base::*;
use crate::conferencia::texto;
use crate::documento::Regra;
use crate::executor::Execucao;
use crate::projeto::{Baseline, Doc, Estado};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Resultados por (regra, cenário).
type Indice<'a> = HashMap<(&'a str, &'a str), &'a Execucao>;
fn indice(l: &[Execucao]) -> Indice<'_> {
    l.iter().map(|e| ((e.regra.as_str(), e.cenario.as_str()), e)).collect()
}
fn par(c: &Value) -> (&str, &str) {
    (c["regra"].as_str().unwrap_or(""), c["cenario"].as_str().unwrap_or(""))
}

pub fn ler_resultados(doc: &Doc) -> Vec<Execucao> {
    std::fs::read_to_string(doc.provas.join("resultados.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Junta o que rodou agora com o que já havia, e tira o que não existe mais.
pub fn guardar_resultados(doc: &Doc, todos: &[Value], novas: &[Execucao]) -> Res<Vec<Execucao>> {
    let antigas = ler_resultados(doc);
    let (n, a) = (indice(novas), indice(&antigas));
    let juntas: Vec<Execucao> = todos.iter().filter_map(|c| n.get(&par(c)).or_else(|| a.get(&par(c)))).map(|e| (*e).clone()).collect();
    gravar(&doc.provas.join("resultados.json"), serde_json::to_string(&juntas).map_err(|e| falha(e.to_string()))?)?;
    Ok(juntas)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Marca {
    Provada,
    Falta,
    Mao,
    Conhecida,
}
impl Marca {
    pub fn icone(self) -> &'static str {
        match self {
            Marca::Provada => "✅",
            Marca::Falta => "❌",
            Marca::Mao => "👀",
            Marca::Conhecida => "⚠️",
        }
    }
}

pub struct Linha {
    pub regra: Regra,
    pub marca: Marca,
    pub situacao: String,
    pub assinatura: String,
    pub quando: String,
    pub sem_cenario: bool,
    /// Os resultados que ainda valem.
    pub execucoes: Vec<Execucao>,
    /// Destes, os que falham e ninguém aceitou.
    pub pendentes: Vec<Execucao>,
}

pub fn avaliar(doc: &Doc, cenarios: &[Value], resultados: &[Execucao], base: &Baseline) -> Vec<Linha> {
    let feitos = indice(resultados);
    let mut por_regra: HashMap<&str, Vec<&Value>> = HashMap::new();
    for c in cenarios {
        por_regra.entry(par(c).0).or_default().push(c);
    }
    doc.regras.iter().map(|r| avaliar_regra(doc, r, por_regra.get(r.id.as_str()).map_or(&[], Vec::as_slice), &feitos, base)).collect()
}

fn avaliar_regra(doc: &Doc, regra: &Regra, meus: &[&Value], feitos: &Indice, base: &Baseline) -> Linha {
    let assinatura = assinar(&format!("{}{}", regra.assinatura(), meus.iter().map(|c| c.to_string()).collect::<String>()))[..12].to_string();
    let mut l = Linha {
        regra: regra.clone(),
        marca: Marca::Falta,
        situacao: "sem cenário".into(),
        assinatura,
        quando: String::new(),
        sem_cenario: meus.is_empty(),
        execucoes: vec![],
        pendentes: vec![],
    };
    if meus.is_empty() {
        return l;
    }
    let manual = meus.iter().find_map(|c| c.get("manual")).map(|m| format!("conferir à mão: {}", texto(m)));
    let automaticos = meus.iter().filter(|c| c.get("manual").is_none()).count();
    if let Some(m) = manual.clone().filter(|_| automaticos == 0) {
        (l.marca, l.situacao) = (Marca::Mao, m);
        return l;
    }
    let (mut faltam, mut mudaram, mut conhecidas) = (0, 0, 0);
    for c in meus.iter().filter(|c| c.get("manual").is_none()) {
        let Some(e) = feitos.get(&par(c)) else {
            faltam += 1;
            continue;
        };
        if e.assinatura != doc.assinatura(c) {
            mudaram += 1;
            continue;
        }
        if !e.ok {
            if base.marco(doc, c).is_some_and(|m| m.estado == Estado::Conhecida && m.assinatura == e.assinatura) {
                conhecidas += 1;
            } else {
                l.pendentes.push((*e).clone());
            }
        }
        l.quando = std::mem::take(&mut l.quando).max(e.quando.clone());
        l.execucoes.push((*e).clone());
    }
    (l.marca, l.situacao) = if !l.pendentes.is_empty() {
        (Marca::Falta, "não passou".into())
    } else if mudaram > 0 {
        (Marca::Falta, "a regra ou o cenário mudou; rode de novo".into())
    } else if faltam == automaticos {
        (Marca::Falta, "ainda não rodou".into())
    } else if faltam > 0 {
        (Marca::Falta, format!("falta rodar {}", plural(faltam, "cenário", "cenários")))
    } else if conhecidas > 0 {
        (Marca::Conhecida, "falha conhecida, aceita por enquanto".into())
    } else if let Some(m) = manual {
        (Marca::Mao, m)
    } else {
        (Marca::Provada, "provada".into())
    };
    l
}

fn secao(doc: &Doc, l: &Linha, marcadas: &HashSet<String>, s: &mut String) {
    let mut p = |t: &str| {
        s.push_str(t);
        s.push('\n');
    };
    let r = &l.regra;
    p(&format!("## {} {} — {}\n\n**O que foi pedido**\n", l.marca.icone(), r.id, r.nome));
    if r.pedido.is_empty() {
        p(&r.nome);
    }
    for x in &r.pedido {
        p(x);
    }
    p("");
    if l.execucoes.is_empty() {
        p(&format!("**Sem evidência:** {}.\n", l.situacao));
    }
    for c in &l.execucoes {
        p(&format!("### Cenário: {}\n\n**O que foi conferido**\n", c.cenario));
        for x in &c.conferencias {
            p(&match (&x.problema, &x.recusa) {
                (Some(e), _) => format!("- ❌ {} → **{}**: {e}", x.texto, x.tipo),
                (_, Some(m)) => format!("- ✅ {} (recusou com {m})", x.texto),
                _ => format!("- ✅ {}", x.texto),
            });
        }
        if let Some(e) = &c.erro {
            p(&format!("- ❌ Parou em {e}"));
        }
        p("\n**O que aconteceu**\n");
        for (i, x) in c.passos.iter().enumerate() {
            p(&format!("{}. {}", i + 1, x.texto));
            if let Some(d) = &x.detalhe {
                p(&format!("\n````text\n{d}\n````\n"));
            }
        }
        p("");
        let pasta = doc.provas.file_name().unwrap_or_default().to_string_lossy();
        for x in &c.prints {
            p(&format!("{}:\n\n![{}](<{pasta}/{}>)\n", x.legenda, r.id, x.arquivo));
        }
    }
    if !l.quando.is_empty() {
        p(&format!("Executado em {}.\n", dia_hora(&l.quando)));
    }
    if matches!(l.marca, Marca::Provada | Marca::Mao) {
        let chave = format!("{}:{}", r.id, l.assinatura);
        let frase = if l.marca == Marca::Provada { "Conferi: o que aconteceu é o que a regra pede" } else { "Conferi à mão" };
        p(&format!("- [{}] {frase} <!-- {chave} -->\n", if marcadas.contains(&chave) { "x" } else { " " }));
    }
}

/// A marcação da pessoa continua enquanto a regra e os cenários forem os mesmos e a prova passar.
pub fn escrever(doc: &Doc, linhas: &[Linha], commit: Option<&(String, String)>) -> Res<()> {
    static MARCA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^- \[x\] .*<!-- (\S+) -->\s*$").unwrap());
    let anterior = std::fs::read_to_string(&doc.relatorio).unwrap_or_default();
    let marcadas: HashSet<String> = MARCA.captures_iter(&anterior).map(|m| m[1].to_string()).collect();
    let provadas = linhas.iter().filter(|l| l.marca == Marca::Provada).count();
    let mut s = format!(
        "# {} — Provas das regras\n\n**{provadas} de {} regras provadas.** Compare o que foi pedido com o que aconteceu e marque cada uma.\n\n",
        doc.nome,
        linhas.len()
    );
    if let Some((ramo, id)) = commit {
        s += &format!("Última execução no ramo `{ramo}`, commit `{id}`.\n\n");
    }
    s += "| Regra | O que garante | Situação |\n|---|---|---|\n";
    for l in linhas {
        s += &format!("| {} | {} | {} {} |\n", l.regra.id, l.regra.nome.replace('|', "\\|"), l.marca.icone(), l.situacao.replace('|', "\\|"));
    }
    s.push('\n');
    for l in linhas {
        secao(doc, l, &marcadas, &mut s);
    }
    if s == anterior { Ok(()) } else { gravar(&doc.relatorio, s) }
}
