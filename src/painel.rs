//! A página que mostra o que a prova pegou. Tudo sai dos arquivos de resultado; nenhuma IA participa.
use crate::base::*;
use crate::conferencia::texto;
use crate::documento::Regra;
use crate::executor::Execucao;
use crate::historico::{self, Ponto, Vez};
use crate::projeto::{self, Baseline, Doc, Estado};
use crate::relatorio::{Linha, Marca, avaliar, ler_resultados};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const ARQUIVO: &str = "prova-painel.html";
const CSS: &str = include_str!("painel.css");

/// Do mais grave para o menos grave.
const TIPOS: [(&str, &str); 9] = [
    ("mostrou o que não devia", "critico"),
    ("aceitou o que devia barrar", "critico"),
    ("barrou o que devia aceitar", "serio"),
    ("erro interno", "serio"),
    ("não aguentou a carga", "serio"),
    ("falha intermitente", "serio"),
    ("ficou lento", "atencao"),
    ("quebrou a tela", "atencao"),
    ("resultado diferente", "atencao"),
];
fn gravidade(t: &str) -> &'static str {
    TIPOS.iter().find(|x| x.0 == t).map_or("atencao", |x| x.1)
}
fn ordem(t: &str) -> usize {
    TIPOS.iter().position(|x| x.0 == t).unwrap_or(99)
}

fn h(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
fn link(base: &Path, para: &Path) -> String {
    let r = para.strip_prefix(base).unwrap_or(para).to_string_lossy().replace('\\', "/");
    r.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn urgente(r: &Regra) -> bool {
    static U: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*[-*]?\s*gravidade:\s*alta").unwrap());
    r.pedido.iter().any(|l| U.is_match(l))
}
fn limpar(md: &str) -> String {
    let t = md.trim_start();
    let t = t.strip_prefix("- ").or(t.strip_prefix("* ")).unwrap_or(md);
    t.trim().replace("**", "")
}
/// O que a regra promete: da linha do Então em diante, sem a fonte.
fn promessa(r: &Regra) -> String {
    static ENTAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*[-*]?\s*\**ent[aã]o,?\s*").unwrap());
    static FORA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*[-*]?\s*(fonte|gravidade):").unwrap());
    let Some(i) = r.pedido.iter().position(|l| ENTAO.is_match(l)) else { return String::new() };
    let t = r.pedido[i..].iter().filter(|l| !FORA.is_match(l)).map(|l| limpar(l)).collect::<Vec<_>>().join("; ");
    let t = ENTAO.replace(&t, "");
    let mut c = t.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().collect::<String>() + c.as_str())
}
fn etiqueta(t: &str) -> String {
    let g = gravidade(t);
    let icone = match g {
        "critico" => "⛔",
        "serio" => "▲",
        _ => "●",
    };
    format!(r#"<span class="tipo {g}"><i aria-hidden="true">{icone}</i>{}</span>"#, h(t))
}

struct Dados {
    doc: Doc,
    projeto: String,
    linhas: Vec<Linha>,
    ativos: HashSet<(String, String)>,
    conhecidas: HashSet<(String, String)>,
    historico: Vec<Vez>,
    evidencia: String,
    provas: String,
    na_baseline: usize,
}

fn ler(arquivo: &Path, pasta: &Path) -> Res<Dados> {
    let doc = Doc::abrir(arquivo)?;
    let base = Baseline::ler(&doc.projeto)?;
    let cenarios = doc.ler_cenarios()?;
    let ativos: HashSet<(String, String)> = cenarios.iter().map(|c| (texto(&c["regra"]), texto(&c["cenario"]))).collect();
    let conhecidas: HashSet<(String, String)> = cenarios
        .iter()
        .filter(|c| base.marco(&doc, c).is_some_and(|m| m.estado == Estado::Conhecida && m.assinatura == doc.assinatura(c)))
        .map(|c| (texto(&c["regra"]), texto(&c["cenario"])))
        .collect();
    let linhas = avaliar(&doc, &cenarios, &ler_resultados(&doc), &base);
    let na_baseline = cenarios.iter().filter(|c| base.marco(&doc, c).is_some_and(|m| m.estado == Estado::Passa)).count();
    Ok(Dados { projeto: projeto::nome_do_projeto(&doc.projeto), linhas, ativos, conhecidas, historico: historico::ler(&doc), evidencia: link(pasta, &doc.relatorio), provas: link(pasta, &doc.provas), na_baseline, doc })
}

fn passos(e: Option<&Execucao>) -> String {
    let Some(e) = e.filter(|e| !e.passos.is_empty()) else { return String::new() };
    let l: String = e.passos.iter().map(|p| format!("<li>{}{}</li>", h(&p.texto), p.detalhe.as_ref().map_or(String::new(), |d| format!("<pre>{}</pre>", h(d))))).collect();
    format!("<details><summary>Ver o que aconteceu</summary><ol>{l}</ol></details>")
}

struct Achado<'a> {
    p: Ponto,
    d: &'a Dados,
    linha: Option<&'a Linha>,
}
impl Achado<'_> {
    fn urgente(&self) -> bool {
        self.linha.is_some_and(|l| urgente(&l.regra))
    }
    fn conhecida(&self) -> bool {
        self.d.conhecidas.contains(&(self.p.regra.clone(), self.p.cenario.clone()))
    }
    fn nome(&self) -> &str {
        self.linha.map_or("", |l| &l.regra.nome)
    }
    fn cartao(&self) -> String {
        let (p, f) = (&self.p, &self.p.falha);
        let campo = |nome: &str, classe: &str, valor: String| if valor.is_empty() { valor } else { format!("<div><dt>{nome}</dt><dd{classe}>{valor}</dd></div>") };
        let execucao = self.linha.and_then(|l| l.execucoes.iter().find(|e| e.cenario == p.cenario));
        let regra: String = self.linha.map_or(String::new(), |l| l.regra.pedido.iter().map(|x| format!("<li>{}</li>", h(&limpar(x)))).collect());
        format!(
            r#"<li class="erro {}{}"><p class="topo">{}{}{}{}<span class="onde">{} · {}</span></p><h3>{}</h3><dl>{}{}{}{}</dl><details><summary>Ver a regra</summary><ul>{regra}</ul></details>{}<p class="rodape">Cenário “{}” · desde {} · <a href="{}">documento de provas</a></p></li>"#,
            gravidade(&f.tipo),
            if self.conhecida() { " aceita" } else { "" },
            etiqueta(&f.tipo),
            if self.conhecida() { r#"<span class="conhecida">aceita por enquanto</span>"# } else { "" },
            if p.voltou { r#"<span class="voltou">voltou a falhar</span>"# } else { "" },
            if self.urgente() { r#"<span class="voltou">gravidade alta</span>"# } else { "" },
            h(&self.d.projeto),
            h(&p.regra),
            h(self.nome()),
            campo("Pedido", "", self.linha.map_or(String::new(), |l| h(&promessa(&l.regra)))),
            campo("Esperado", "", h(&f.texto)),
            campo("Veio", r#" class="veio""#, h(&f.problema)),
            campo("Também", "", f.tambem.iter().map(|t| h(t)).collect::<Vec<_>>().join("<br>")),
            passos(execucao),
            h(&p.cenario),
            dia(&p.desde),
            self.d.evidencia,
        )
    }
}

fn secao_projeto(d: &Dados) -> String {
    let ok = d.linhas.iter().filter(|l| l.marca == Marca::Provada).count();
    let regras: String = d
        .linhas
        .iter()
        .map(|l| {
            let (c, i) = match l.marca {
                Marca::Provada => ("ok", "✓"),
                Marca::Mao | Marca::Conhecida => ("mao", "◐"),
                Marca::Falta => ("nao", "✕"),
            };
            format!(r#"<li class="{c}"><b aria-hidden="true">{i}</b><span><strong>{}</strong> {}</span><em>{}</em></li>"#, h(&l.regra.id), h(&l.regra.nome), h(&l.situacao))
        })
        .collect();
    let antes = if d.historico.len() > 1 { format!(" · na primeira execução eram {}", historico::passavam_no_inicio(&d.historico)) } else { String::new() };
    format!(
        r#"<section class="projeto"><h3>{} <small>{}</small></h3><p class="medidor"><span style="width:{:.0}%"></span></p><p class="sub">{ok} de {}{antes} · <a href="{}">documento de provas</a></p><ul class="regras">{regras}</ul></section>"#,
        h(&d.projeto),
        h(&d.doc.nome),
        ok as f64 * 100.0 / d.linhas.len().max(1) as f64,
        plural(d.linhas.len(), "regra provada", "regras provadas"),
        d.evidencia,
    )
}

pub struct Resumo {
    pub arquivo: PathBuf,
    pub abertos: usize,
    pub corrigidos: usize,
}

pub fn gerar(onde: &Path) -> Res<Resumo> {
    let pasta = projeto::absoluto(onde);
    let docs: Vec<Dados> = projeto::historias(&pasta).iter().filter_map(|a| ler(a, &pasta).ok()).filter(|d| !d.historico.is_empty()).collect();
    if docs.is_empty() {
        return uso("nenhuma prova rodou nesta pasta ainda");
    }
    let mut achados: Vec<Achado> = docs
        .iter()
        .flat_map(|d| {
            historico::pontos(&d.historico)
                .into_iter()
                .filter(|p| p.corrigido_em.is_some() || d.ativos.contains(&(p.regra.clone(), p.cenario.clone())))
                .map(move |p| Achado { linha: d.linhas.iter().find(|l| l.regra.id == p.regra), d, p })
        })
        .collect();
    achados.sort_by_key(|a| (a.conhecida(), !a.urgente(), ordem(&a.p.falha.tipo)));
    let (abertos, corrigidos): (Vec<&Achado>, Vec<&Achado>) = achados.iter().partition(|a| a.p.corrigido_em.is_none());
    let aceitas = abertos.iter().filter(|a| a.conhecida()).count();
    let linhas = || docs.iter().flat_map(|d| &d.linhas);
    let provadas = linhas().filter(|l| l.marca == Marca::Provada).count();
    let execucoes: Vec<(&Dados, &Linha, &Execucao)> = docs.iter().flat_map(|d| d.linhas.iter().flat_map(move |l| l.execucoes.iter().map(move |e| (d, l, e)))).collect();
    let mut nomes: Vec<&str> = docs.iter().map(|d| d.projeto.as_str()).collect();
    nomes.sort();
    nomes.dedup();
    let ultima = docs.iter().flat_map(|d| d.historico.last()).map(|v| v.quando.as_str()).max().unwrap_or("");

    let numero = |n: String, t: &str| format!("<li><b>{n}</b><span>{t}</span></li>");
    let bloco = |titulo: &str, corpo: String| if corpo.is_empty() { corpo } else { format!("<h2>{titulo}</h2>{corpo}") };
    let lista = |classe: &str, corpo: String| if corpo.is_empty() { corpo } else { format!(r#"<ul class="{classe}">{corpo}</ul>"#) };

    let por_tipo: String = TIPOS
        .iter()
        .map(|(t, _)| (t, abertos.iter().filter(|a| a.p.falha.tipo == *t).count()))
        .filter(|(_, n)| *n > 0)
        .map(|(t, n)| format!("<li><b>{n}</b>{}</li>", etiqueta(t)))
        .collect();
    let corrigidos_html: String = corrigidos
        .iter()
        .map(|a| {
            format!(
                "<li>{} <strong>{}</strong> {}<br><small>{} · pego em {}, corrigido em {}</small></li>",
                etiqueta(&a.p.falha.tipo),
                h(&a.p.regra),
                h(a.nome()),
                h(&a.d.projeto),
                dia(&a.p.desde),
                dia(a.p.corrigido_em.as_deref().unwrap_or(""))
            )
        })
        .collect();
    let paradas: String = execucoes
        .iter()
        .filter_map(|(d, l, e)| e.erro.as_ref().map(|m| format!("<li><strong>{}</strong> “{}” <small>{}</small><br>{}{}</li>", h(&l.regra.id), h(&e.cenario), h(&d.projeto), h(m), passos(Some(e)))))
        .collect();
    let cargas: String = execucoes
        .iter()
        .filter_map(|(d, l, e)| {
            let m = e.medidas.as_ref().filter(|m| m["chamadas"].is_number())?;
            let campos: String = [("Pessoas ao mesmo tempo", "pessoas", ""), ("Chamadas", "chamadas", ""), ("Chamadas por segundo", "porSegundo", ""), ("Metade responde em até", "p50", " ms"), ("95% respondem em até", "p95", " ms"), ("Falhas", "falhas", "")]
                .iter()
                .map(|(t, k, u)| format!("<div><dt>{t}</dt><dd>{}{u}</dd></div>", h(&texto(&m[*k]))))
                .collect();
            Some(format!("<li>{} <strong>{}</strong><br><small>{} · {}</small><dl>{campos}</dl></li>", if e.ok { "✓" } else { "✕" }, h(&l.regra.nome), h(&d.projeto), h(&e.cenario)))
        })
        .collect();
    let telas: String = execucoes
        .iter()
        .filter(|(_, _, e)| e.modulo.as_deref() == Some("responsivo") && !e.prints.is_empty())
        .map(|(d, l, e)| {
            let fotos: String = e
                .prints
                .iter()
                .map(|p| {
                    let u = format!("{}/{}", d.provas, link(Path::new(""), Path::new(&p.arquivo)));
                    format!(r#"<figure><a href="{u}"><img loading="lazy" src="{u}" alt="{}, {}"></a><figcaption>{}</figcaption></figure>"#, h(&l.regra.nome), h(&p.legenda), h(&p.legenda))
                })
                .collect();
            format!(r#"<h3>{} <small>{} · {}</small></h3><div class="telas">{fotos}</div>"#, h(&e.cenario), h(&d.projeto), h(&l.regra.id))
        })
        .collect();

    let html = format!(
        r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>O que a prova pegou</title><style>{CSS}</style></head><body><main>
<h1>{titulo}</h1>
<p class="sub">{projetos} · última execução em {quando}</p>
<ul class="numeros">{numeros}</ul>
{por_tipo}{abertos_html}{corrigidos_html}{paradas}{cargas}{telas}{regras}
<footer>Página montada a partir dos resultados gravados, sem IA. Um ponto só conta como corrigido quando o mesmo cenário passa depois de ter falhado. Dois pontos podem ter a mesma causa.</footer>
</main></body></html>"#,
        titulo = if achados.is_empty() { "Nenhum ponto pego".into() } else { format!("A prova pegou {}", plural(achados.len(), "ponto", "pontos")) },
        projetos = plural(nomes.len(), "projeto", "projetos"),
        quando = h(&dia_hora(ultima)),
        numeros = [
            numero(
                abertos.len().to_string(),
                &if aceitas > 0 { format!("abertos agora ({})", plural(aceitas, "aceito", "aceitos")) } else { "abertos agora".into() },
            ),
            numero(corrigidos.len().to_string(), "corrigidos"),
            numero(format!("{provadas}/{}", linhas().count()), "regras provadas"),
            numero(docs.iter().map(|d| d.na_baseline).sum::<usize>().to_string(), "cenários na baseline"),
        ]
        .concat(),
        por_tipo = lista("resumo", por_tipo),
        abertos_html = bloco("O que está errado agora", if abertos.is_empty() { "<p>Nada em aberto.</p>".into() } else { lista("erros", abertos.iter().map(|a| a.cartao()).collect()) }),
        corrigidos_html = bloco("O que já foi corrigido", lista("simples", corrigidos_html)),
        paradas = bloco("Cenários que não chegaram ao fim", if paradas.is_empty() { paradas } else { format!(r#"<p class="sub">Aqui pode ser a aplicação, o ambiente ou o próprio cenário. Por isso não contam como ponto pego.</p>{}"#, lista("simples", paradas)) }),
        cargas = bloco("Carga", lista("cargas", cargas)),
        telas = bloco("Telas", telas),
        regras = bloco("Todas as regras", docs.iter().map(secao_projeto).collect()),
    );
    let arquivo = pasta.join(ARQUIVO);
    gravar(&arquivo, html)?;
    Ok(Resumo { arquivo, abertos: abertos.len(), corrigidos: corrigidos.len() })
}
