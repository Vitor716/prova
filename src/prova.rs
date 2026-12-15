//! As operações da ferramenta. As respostas são curtas de propósito: quem paga por elas é o contexto da IA.
use crate::base::*;
use crate::cenario::{guia, validar, validar_envio, validar_passos};
use crate::conferencia::texto;
use crate::documento::Cfg;
use crate::executor::{self, Alvo, Execucao};
use crate::projeto::{self, Baseline, Doc, Estado, Mudancas, Onde};
use crate::relatorio::{Linha, Marca, avaliar, escrever, guardar_resultados, ler_resultados};
use crate::{historico, modulos, painel, relatos, simples};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn uma(alvo: &str) -> Res<Doc> {
    match projeto::localizar(alvo)? {
        Onde::Historia(d) => Ok(*d),
        Onde::Pasta(p) => {
            let l: Vec<String> = projeto::historias(&p).iter().map(|h| projeto::nome_da_historia(h)).collect();
            uso(format!("{alvo} é um projeto. Escolha uma história: {}", if l.is_empty() { "nenhuma ainda; passe o caminho do documento de entendimento".into() } else { l.join(", ") }))
        }
    }
}

/// Só as regras, não o documento inteiro. As que já têm cenário saem em uma linha.
pub fn regras(alvo: &str) -> Res<String> {
    let doc = uma(alvo)?;
    let linhas = avaliar(&doc, &doc.ler_cenarios()?, &ler_resultados(&doc), &*Baseline::ler(&doc.projeto)?);
    let mut s: Vec<String> = linhas.iter().filter(|l| !l.sem_cenario).map(|l| format!("{} {}", l.regra.id, l.situacao)).collect();
    let faltam: Vec<&Linha> = linhas.iter().filter(|l| l.sem_cenario).collect();
    if !faltam.is_empty() {
        let cfg = Cfg::ler(&doc.projeto)?;
        for l in faltam {
            s.push(format!("{} {}", l.regra.id, l.regra.nome));
            s.extend(l.regra.pedido.iter().cloned());
        }
        s.push(String::new());
        s.push(guia(&cfg, &modulos::carregar(&cfg)?));
    }
    Ok(s.join("\n"))
}

pub fn tela(alvo: &str, passos: &Value) -> Res<String> {
    let passos = Value::Array(simples::passos(passos, "passos")?);
    validar_passos(Some(&passos), "passos", false)?;
    let cfg = Cfg::ler(&uma(alvo)?.projeto)?;
    if cfg.tela.is_none() {
        return uso("o prova.yaml não tem `tela`");
    }
    executor::olhar_tela(&cfg, passos.as_array().map_or(&[], Vec::as_slice))
}

/// Quais cenários rodar. Vazio quer dizer todos.
#[derive(Default, Clone)]
pub struct Escolha {
    pub regra: Option<String>,
    pub novos: bool,
    pub falhas: bool,
    /// Data no formato AAAA-MM-DD.
    pub desde: Option<String>,
}
impl Escolha {
    fn parcial(&self) -> bool {
        self.novos || self.falhas || self.desde.is_some()
    }
}
/// "hoje", "3d", "2026-12-01" ou "01/12/2026".
pub fn ler_desde(t: &str) -> Res<String> {
    let hoje = chrono::Local::now().date_naive();
    let d = match t {
        "hoje" => Some(hoje),
        "ontem" => hoje.pred_opt(),
        _ => t
            .strip_suffix('d')
            .and_then(|n| n.parse::<u64>().ok())
            .and_then(|n| hoje.checked_sub_days(chrono::Days::new(n)))
            .or_else(|| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok())
            .or_else(|| chrono::NaiveDate::parse_from_str(t, "%d/%m/%Y").ok()),
    };
    d.map_or_else(|| uso(format!("não entendi a data \"{t}\". Use hoje, 3d, 2026-12-01 ou 01/12/2026")), |d| Ok(d.to_string()))
}

#[derive(Default)]
pub struct Saida {
    pub texto: String,
    pub ok: bool,
    provadas: usize,
    regras: usize,
    mao: usize,
    conhecidas: usize,
    rodou: usize,
}

fn ressalvas(mao: usize, conhecidas: usize) -> String {
    let parte = |n: usize, t: &str| if n > 0 { format!(", {n} {t}") } else { String::new() };
    parte(mao, "à mão") + &parte(conhecidas, "com falha conhecida")
}

/// Nome de arquivo legível e único para os prints de um cenário.
fn prefixo(regra: &str, cenario: &str) -> String {
    let limpo: String = cenario.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let partes: Vec<&str> = limpo.split('-').filter(|p| !p.is_empty()).collect();
    let curto: String = partes.join("-").chars().take(40).collect();
    format!("{regra}-{}-{}", curto.trim_end_matches('-'), &assinar(cenario)[..4])
}

pub fn provar(alvo: &str, novos: Option<&[Value]>, escolha: &Escolha) -> Res<Saida> {
    match projeto::localizar(alvo)? {
        Onde::Historia(d) => provar_historia(&d, novos, escolha, true),
        Onde::Pasta(_) if novos.is_some() => uso("cenários novos são de uma história. Passe o documento de entendimento, não o projeto"),
        Onde::Pasta(p) => provar_pastas(&[p], escolha),
    }
}

fn provar_historia(doc: &Doc, novos: Option<&[Value]>, escolha: &Escolha, com_painel: bool) -> Res<Saida> {
    let inicio = Instant::now();
    if let Some(r) = escolha.regra.as_ref().filter(|r| doc.regra(r).is_none()) {
        return uso(format!("regra {r} não existe no documento"));
    }
    let cfg = Cfg::ler(&doc.projeto)?;
    let mods = modulos::carregar(&cfg)?;
    let novos = novos.filter(|n| !n.is_empty()).map(simples::abrir_todos).transpose()?;
    let novos = novos.as_deref();
    if let Some(n) = novos {
        validar_envio(n)?;
        validar(&n.iter().filter(|c| c.get("apagar").is_none()).cloned().collect::<Vec<_>>(), &doc.regras, &mods, &cfg)?;
    }
    // Uma execução por projeto de cada vez: duas ao mesmo tempo mexeriam nos mesmos dados da aplicação.
    let _trava = travar(&doc.projeto, projeto::ESPERA)?;
    let esperou = inicio.elapsed();
    let todos = novos.map_or_else(|| doc.ler_cenarios(), |n| doc.juntar(n))?;
    validar(&todos, &doc.regras, &mods, &cfg)?;
    let mut base = Baseline::ler(&doc.projeto)?;
    if novos.is_some() {
        doc.gravar_cenarios(&todos)?;
    }
    let antigos = ler_resultados(doc);
    let hoje = chrono::Local::now().date_naive().to_string();
    let entra = |c: &&Value| {
        let regra = texto(&c["regra"]);
        if c.get("manual").is_some() || escolha.regra.as_ref().is_some_and(|r| *r != regra) {
            return false;
        }
        // Com cenários novos, roda só as regras deles.
        if let Some(n) = novos.filter(|_| escolha.regra.is_none()) {
            return n.iter().any(|x| x["regra"] == c["regra"]);
        }
        if !escolha.parcial() {
            return true;
        }
        let assinatura = doc.assinatura(c);
        let marco = base.marco(doc, c).filter(|m| m.assinatura == assinatura);
        let criado = |d: &str| marco.is_none_or(|m| m.criado.get(..10).unwrap_or("") >= d);
        let falhou = || antigos.iter().find(|e| c["regra"] == e.regra.as_str() && c["cenario"] == e.cenario.as_str()).is_none_or(|e| !e.ok || e.assinatura != assinatura);
        (escolha.novos && criado(&hoje)) || (escolha.falhas && falhou()) || escolha.desde.as_deref().is_some_and(criado)
    };
    let alvos: Vec<Alvo> = todos
        .iter()
        .filter(entra)
        .map(|c| Alvo { cenario: c, assinatura: doc.assinatura(c), prefixo: prefixo(&texto(&c["regra"]), &texto(&c["cenario"])) })
        .collect();
    std::fs::create_dir_all(&doc.provas).map_err(|e| falha(e.to_string()))?;
    let mut mudou = Mudancas::default();
    let commit = cfg.repositorio.as_deref().and_then(projeto::commit);
    let mut resultados = antigos;
    let mut soma = 0;
    if !alvos.is_empty() {
        let execucoes = executor::rodar(&cfg, &mods, &alvos, &doc.provas)?;
        soma = execucoes.iter().map(|e| e.ms).sum();
        anotar_relatos(doc, &execucoes);
        resultados = guardar_resultados(doc, &todos, &execucoes)?;
        let id = commit.as_ref().map(|c| c.1.as_str());
        let mexeu;
        (mudou, mexeu) = Arc::make_mut(&mut base).somar(doc, &todos, &execucoes, id);
        if mexeu {
            base.gravar(&doc.projeto)?;
        }
        historico::registrar(doc, &execucoes, id.map(String::from))?;
        limpar_prints(doc, &todos);
    } else if novos.is_some() {
        resultados = guardar_resultados(doc, &todos, &[])?;
        let (_, mexeu) = Arc::make_mut(&mut base).somar(doc, &todos, &[], None);
        if mexeu {
            base.gravar(&doc.projeto)?;
        }
        limpar_prints(doc, &todos);
    }
    let linhas = avaliar(doc, &todos, &resultados, &base);
    escrever(doc, &linhas, commit.as_ref())?;
    if com_painel {
        painel::gerar(&cfg.pasta)?;
    }
    // O que passou do tempo dos cenários é peso da ferramenta, não da aplicação.
    let nosso = inicio.elapsed().saturating_sub(esperou).as_millis() as u64;
    if cfg.paralelo == 1 && nosso > soma + 3000 {
        relatos::anotar("lento", &doc.nome, &format!("a ferramenta gastou {} ms além dos cenários", nosso - soma));
    }
    Ok(resumir(doc, &linhas, &mudou, &alvos, novos.is_some(), com_painel))
}

/// O que a ferramenta precisa contar para melhorar depois.
fn anotar_relatos(doc: &Doc, execucoes: &[Execucao]) {
    for e in execucoes {
        let onde = format!("{} {}", doc.nome, e.regra);
        if let Some(m) = &e.erro {
            relatos::anotar("parou", &onde, m);
        }
        if e.intermitente {
            let motivo = e.conferencias.iter().find_map(|c| c.problema.as_deref()).unwrap_or("");
            relatos::anotar("intermitente", &onde, motivo);
        }
    }
}

fn limpar_prints(doc: &Doc, todos: &[Value]) {
    let vivos: Vec<String> = todos.iter().map(|c| prefixo(&texto(&c["regra"]), &texto(&c["cenario"])) + "-").collect();
    for f in std::fs::read_dir(&doc.provas).into_iter().flatten().flatten() {
        let nome = f.file_name().to_string_lossy().into_owned();
        if nome.ends_with(".png") && !vivos.iter().any(|v| nome.starts_with(v)) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn falha_em_uma_linha(id: &str, e: &Execucao) -> String {
    let l: Vec<String> = e.conferencias.iter().filter_map(|x| x.problema.as_ref().map(|p| format!("[{}] {}: {p}", x.tipo, x.texto))).chain(e.erro.clone()).collect();
    format!("{id} \"{}\" {}", e.cenario, l.join("; "))
}

fn resumir(doc: &Doc, linhas: &[Linha], mudou: &Mudancas, alvos: &[Alvo], enviou: bool, com_painel: bool) -> Saida {
    let mut voltaram = vec![];
    let mut outras = vec![];
    let mut paradas: Vec<(&String, Vec<&str>)> = vec![];
    for l in linhas.iter().filter(|l| l.marca == Marca::Falta) {
        if l.pendentes.is_empty() {
            match paradas.iter_mut().find(|(s, _)| **s == l.situacao) {
                Some((_, ids)) => ids.push(&l.regra.id),
                None => paradas.push((&l.situacao, vec![&l.regra.id])),
            }
        }
        for e in &l.pendentes {
            let linha = falha_em_uma_linha(&l.regra.id, e);
            match mudou.regrediram.iter().find(|(r, c, _)| *r == e.regra && *c == e.cenario) {
                Some((_, _, desde)) => voltaram.push(format!("REGREDIU (passava desde {}) {linha}", dia(desde))),
                None => outras.push(linha),
            }
        }
    }
    let conta = |m: Marca| linhas.iter().filter(|l| l.marca == m).count();
    let (provadas, faltam) = (conta(Marca::Provada), conta(Marca::Falta));
    let mut t = vec![];
    // Recusa que o cenário não explicou: uma linha para quem escreveu conferir se foi pelo motivo certo.
    if enviou {
        let mut r: Vec<String> = vec![];
        for l in linhas.iter().filter(|l| l.marca == Marca::Provada && alvos.iter().any(|a| a.cenario["regra"] == l.regra.id)) {
            for m in l.execucoes.iter().flat_map(|e| &e.conferencias).filter_map(|c| c.recusa.as_ref()).filter(|m| m.contains('"')) {
                let x = format!("{} {}", l.regra.id, curto(m, 80));
                if !r.contains(&x) {
                    r.push(x);
                }
            }
        }
        if !r.is_empty() {
            t.push(format!("Confira se a recusa foi pelo motivo da regra: {}{}", r[..r.len().min(6)].join("; "), if r.len() > 6 { format!("; +{} no documento", r.len() - 6) } else { String::new() }));
        }
    }
    t.extend(voltaram);
    t.extend(outras);
    t.extend(paradas.iter().map(|(s, ids)| format!("{} {s}", ids.join(", "))));
    let mut fim = format!("{} {provadas} de {} provadas", if faltam > 0 { "✗" } else { "✓" }, linhas.len());
    let (mao, conhecidas) = (conta(Marca::Mao), conta(Marca::Conhecida));
    fim += &ressalvas(mao, conhecidas);
    if mudou.corrigidos > 0 {
        fim += &format!(", {}", plural(mudou.corrigidos, "cenário voltou a passar", "cenários voltaram a passar"));
    }
    if mudou.alterados > 0 {
        fim += &format!(" · {}", plural(mudou.alterados, "cenário alterado", "cenários alterados"));
    }
    if mudou.novos > 0 {
        fim += &format!(" · +{} na baseline", mudou.novos);
    }
    fim += &format!(" · {}", doc.relatorio.file_name().unwrap_or_default().to_string_lossy());
    if com_painel {
        fim += &format!(" · {}", painel::ARQUIVO);
    }
    t.push(fim);
    Saida { texto: t.join("\n"), ok: faltam == 0, provadas, regras: linhas.len(), mao, conhecidas, rodou: alvos.len() }
}

/// Roda tudo de uma ou mais pastas. Projetos diferentes rodam ao mesmo tempo.
pub fn provar_pastas(pastas: &[std::path::PathBuf], escolha: &Escolha) -> Res<Saida> {
    let inicio = Instant::now();
    let mut grupos: Vec<(std::path::PathBuf, Vec<std::path::PathBuf>)> = vec![];
    for h in pastas.iter().flat_map(|p| projeto::historias(p)) {
        let dono = h.ancestors().skip(1).find(|p| p.join(projeto::CONFIG).is_file()).unwrap_or(Path::new("")).to_path_buf();
        match grupos.iter_mut().find(|g| g.0 == dono) {
            Some(g) => g.1.push(h),
            None => grupos.push((dono, vec![h])),
        }
    }
    if grupos.is_empty() {
        return uso("nenhuma história aqui ainda. Comece com: prova regras <caminho do documento de entendimento>");
    }
    if let Some(r) = escolha.regra.as_ref().filter(|r| !grupos.iter().flat_map(|g| &g.1).any(|h| Doc::abrir(h).is_ok_and(|d| d.regra(r).is_some()))) {
        return uso(format!("regra {r} não existe em nenhuma história daqui"));
    }
    let um_grupo = |(pasta, historias): &(std::path::PathBuf, Vec<std::path::PathBuf>)| {
        let mut l = vec![];
        for h in historias {
            // Uma história com problema não impede as outras de rodar.
            let r = projeto::atualizar_copia(h).and_then(|_| Doc::abrir(h)).and_then(|d| {
                let tem = escolha.regra.as_ref().is_none_or(|r| d.regra(r).is_some());
                if tem { provar_historia(&d, None, escolha, false) } else { Ok(Saida { ok: true, ..Default::default() }) }
            });
            let parar = matches!(&r, Err(e) if e.uso && e.msg.starts_with("a aplicação não respondeu"));
            let s = r.unwrap_or_else(|e| {
                relatos::anotar(if e.uso { "uso" } else { "defeito" }, &projeto::nome_da_historia(h), &e.msg);
                Saida { texto: format!("✗ não rodou: {}", e.msg), ..Default::default() }
            });
            l.push((format!("{}/{}", projeto::nome_do_projeto(pasta), projeto::nome_da_historia(h)), s));
            if parar {
                break;
            }
        }
        let _ = painel::gerar(pasta);
        l
    };
    let partes: Vec<(String, Saida)> = std::thread::scope(|e| {
        let l: Vec<_> = grupos.iter().map(|g| (projeto::nome_do_projeto(&g.0), e.spawn(|| um_grupo(g)))).collect();
        // Um defeito nosso no meio do projeto não pode sumir e deixar o resto verde.
        l.into_iter().flat_map(|(n, l)| l.join().unwrap_or_else(|_| vec![(n, Saida { texto: "✗ não rodou: a prova teve um defeito interno; ele está em `prova relatos`".into(), ..Default::default() })])).collect()
    });
    let soma = |f: fn(&Saida) -> usize| partes.iter().map(|p| f(&p.1)).sum::<usize>();
    let rodou = soma(|s| s.rodou);
    let mut t: Vec<String> = partes.iter().filter(|(_, s)| !s.ok).map(|(n, s)| format!("{n}\n{}", s.texto)).collect();
    let ruins = t.len();
    t.push(format!(
        "{} {} de {} provadas{} em {}, {} · {} em {:.1} s",
        if ruins > 0 { "✗" } else { "✓" },
        soma(|s| s.provadas),
        soma(|s| s.regras),
        ressalvas(soma(|s| s.mao), soma(|s| s.conhecidas)),
        plural(partes.len(), "história", "histórias"),
        plural(grupos.len(), "projeto", "projetos"),
        plural(rodou, "cenário", "cenários"),
        inicio.elapsed().as_secs_f64()
    ));
    Ok(Saida { texto: t.join("\n\n"), ok: ruins == 0, ..Default::default() })
}

/// Sem `aceitar`, conta como está. Com, as falhas de agora deixam de reprovar.
pub fn baseline(alvo: &str, regra: Option<&str>, aceitar: bool) -> Res<String> {
    let (pasta, docs) = match projeto::localizar(alvo)? {
        Onde::Historia(d) => (d.projeto.clone(), vec![*d]),
        Onde::Pasta(p) => (p.clone(), projeto::historias(&p).iter().map(|h| Doc::abrir(h)).collect::<Res<Vec<_>>>()?),
    };
    let _trava = travar(&pasta, projeto::ESPERA)?;
    let mut b = Baseline::ler(&pasta)?.as_ref().clone();
    let mut s = vec![];
    if aceitar {
        for d in &docs {
            for e in ler_resultados(d).iter().filter(|e| !e.ok && regra.is_none_or(|r| r == e.regra)) {
                let Some(m) = b.cenarios.get_mut(&projeto::chave(&d.id, &e.regra, &e.cenario)).filter(|m| m.assinatura == e.assinatura) else { continue };
                if m.estado != Estado::Conhecida {
                    (m.estado, m.desde) = (Estado::Conhecida, agora());
                    s.push(format!("aceita por enquanto: {} {} \"{}\"", d.id, e.regra, e.cenario));
                }
            }
        }
        b.gravar(&pasta)?;
        for d in &docs {
            escrever(d, &avaliar(d, &d.ler_cenarios()?, &ler_resultados(d), &b), None)?;
        }
        if s.is_empty() {
            s.push("nenhuma falha para aceitar".into());
        }
    }
    let conta = |e: Estado| b.cenarios.values().filter(|m| m.estado == e).count();
    s.push(format!("baseline de {}: {} passando, {} falhando, {} aceitas por enquanto", projeto::nome_do_projeto(&pasta), conta(Estado::Passa), conta(Estado::Falha), conta(Estado::Conhecida)));
    Ok(s.join("\n"))
}

pub fn listar_projetos() -> String {
    let l: Vec<String> = projeto::projetos()
        .iter()
        .map(|(nome, p)| {
            let b = match Baseline::ler(p) {
                Ok(b) => b,
                Err(e) => return format!("{nome}: {}", e.msg),
            };
            let passa = b.cenarios.values().filter(|m| m.estado == Estado::Passa).count();
            let onde = projeto::repositorio(p).map_or("sem repositório".into(), |r| r.display().to_string());
            format!("{nome}: {}, {} de {} passando · {onde}", plural(projeto::historias(p).len(), "história", "histórias"), passa, plural(b.cenarios.len(), "cenário", "cenários"))
        })
        .collect();
    if l.is_empty() { format!("nenhum projeto em {}. Cadastre: prova projeto <nome> <repositório> --tela URL --api URL", projeto::raiz().display()) } else { l.join("\n") }
}
