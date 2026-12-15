//! Prova regras de negócio por fora da aplicação. Sai com 0 se tudo passou, 1 se falta prova e 2 se o uso está errado.
mod base;
mod cenario;
mod chrome;
mod conferencia;
mod contexto;
mod documento;
mod executor;
mod exemplo;
mod historico;
mod http;
mod mcp;
mod modulos;
mod painel;
mod projeto;
mod prova;
mod relatorio;
mod relatos;
mod simples;

use base::*;
use clap::{Parser, Subcommand};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "prova", version, about = "Prova regras de negócio por fora da aplicação: tela, API, carga e responsividade.")]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Conecta na IA (Claude Code, Codex, Antigravity)
    Mcp,
    /// Lista os projetos, ou cadastra um: prova projeto loja C:\repos\loja --tela http://localhost:3000
    Projeto {
        nome: Option<String>,
        repositorio: Option<PathBuf>,
        #[arg(long)]
        tela: Option<String>,
        #[arg(long)]
        api: Option<String>,
    },
    /// Mostra as regras de uma história e o formato dos cenários
    Regras { historia: String },
    /// Roda tudo, um projeto, uma história ou só uma parte
    Rodar {
        /// Projeto, história, projeto/história, arquivo ou pasta. Sem nada, roda todos os projetos
        alvo: Option<String>,
        /// Só esta regra, como RN-01
        regra: Option<String>,
        /// Só os cenários criados ou mudados hoje
        #[arg(long)]
        novos: bool,
        /// Só o que falhou ou ainda não rodou
        #[arg(long)]
        falhas: bool,
        /// Só os cenários criados ou mudados desde: hoje, 3d, 2026-12-01
        #[arg(long)]
        desde: Option<String>,
        /// Soma estes cenários à história antes de rodar: arquivo JSON ou YAML, ou - para ler da entrada
        #[arg(long)]
        cenarios: Option<String>,
    },
    /// Lista os campos e botões de uma tela: prova tela LOJA-7 '[{"abrir":"/carros/novo"}]'
    Tela { historia: String, passos: String },
    /// Mostra as instruções para agentes de IA; com --gravar, põe no AGENTS.md e no CLAUDE.md do repositório
    Contexto {
        #[arg(long, value_name = "REPOSITORIO")]
        gravar: Option<PathBuf>,
    },
    /// Mostra a baseline de um projeto; com --aceitar, as falhas de agora deixam de reprovar
    Baseline {
        alvo: String,
        regra: Option<String>,
        #[arg(long)]
        aceitar: bool,
    },
    /// Junta os projetos em uma página. Sem nada, junta todos
    Painel { alvo: Option<String> },
    /// Mostra o que deu errado na própria ferramenta
    Relatos {
        #[arg(long, default_value_t = 30)]
        dias: i64,
    },
    /// Anota um problema ou uma ideia sobre a ferramenta
    Relatar { texto: Vec<String> },
    /// Sobe uma aplicação de demonstração para experimentar
    Exemplo {
        #[arg(long, default_value_t = 4890)]
        porta: u16,
    },
    /// Mostra como conectar em claude, codex ou antigravity
    Integrar { cliente: String },
}

fn integrar(cliente: &str) -> Res<String> {
    let exe = std::env::current_exe().map_or("prova".into(), |e| e.display().to_string());
    Ok(match cliente {
        "claude" => format!("claude mcp add --scope user prova -- \"{exe}\" mcp"),
        "codex" => format!("Em ~/.codex/config.toml:\n\n[mcp_servers.prova]\ncommand = '{exe}'\nargs = [\"mcp\"]\ntool_timeout_sec = 600"),
        "antigravity" | "agy" => {
            let c = serde_json::json!({"mcpServers": {"prova": {"command": exe, "args": ["mcp"]}}});
            format!("agy mcp add prova -- \"{exe}\" mcp\n\nOu só em um repositório, em .agents/mcp_config.json:\n\n{}", serde_json::to_string_pretty(&c).unwrap_or_default())
        }
        _ => return uso("use claude, codex ou antigravity"),
    })
}

fn executar(c: Comando) -> Res<(String, bool)> {
    let certo = |t: String| Ok((t, true));
    match c {
        Comando::Mcp => {
            mcp::servir();
            certo(String::new())
        }
        Comando::Projeto { nome: None, .. } => certo(prova::listar_projetos()),
        Comando::Projeto { nome: Some(_), repositorio: None, .. } => uso("uso: prova projeto <nome> <repositório> --tela URL --api URL"),
        Comando::Projeto { nome: Some(n), repositorio: Some(r), tela, api } => {
            let pasta = projeto::criar(&n, &r, tela.as_deref(), api.as_deref())?;
            certo(format!("criado {}", pasta.join(projeto::CONFIG).display()))
        }
        Comando::Regras { historia } => certo(prova::regras(&historia)?),
        Comando::Tela { historia, passos } => certo(prova::tela(&historia, &documento::ler_yaml(&passos, "passos")?)?),
        Comando::Contexto { gravar: None } => certo(contexto::texto().into()),
        Comando::Contexto { gravar: Some(r) } => certo(contexto::gravar_em(&r)?),
        Comando::Rodar { alvo: None, cenarios: Some(_), .. } => uso("diga a história dos cenários: prova rodar <história> --cenarios arquivo.json"),
        Comando::Rodar { alvo, regra, novos, falhas, desde, cenarios } => {
            let enviados = match cenarios.as_deref() {
                None => None,
                Some(c) => {
                    let t = if c == "-" { std::io::read_to_string(std::io::stdin()).or_else(|e| uso(format!("não consegui ler a entrada: {e}")))? } else { ler(std::path::Path::new(c))? };
                    match documento::ler_yaml(&t, c)? {
                        serde_json::Value::Array(l) => Some(l),
                        _ => return uso("os cenários precisam ser uma lista"),
                    }
                }
            };
            let e = prova::Escolha { regra, novos, falhas, desde: desde.as_deref().map(prova::ler_desde).transpose()? };
            let r = match alvo {
                Some(a) => prova::provar(&a, enviados.as_deref(), &e)?,
                None => {
                    let pastas: Vec<PathBuf> = projeto::projetos().into_iter().map(|p| p.1).collect();
                    let r = prova::provar_pastas(&pastas, &e)?;
                    let _ = painel::gerar(&projeto::raiz());
                    r
                }
            };
            Ok((r.texto, r.ok))
        }
        Comando::Baseline { alvo, regra, aceitar } => certo(prova::baseline(&alvo, regra.as_deref(), aceitar)?),
        Comando::Painel { alvo } => {
            let pasta = match alvo.as_deref().map(projeto::localizar).transpose()? {
                None => projeto::raiz(),
                Some(projeto::Onde::Pasta(p)) => p,
                Some(projeto::Onde::Historia(d)) => d.projeto,
            };
            let r = painel::gerar(&pasta)?;
            certo(format!("{}\n{} abertos, {} corrigidos", r.arquivo.display(), r.abertos, r.corrigidos))
        }
        Comando::Relatos { dias } => certo(relatos::resumo(dias)),
        Comando::Relatar { texto } if texto.is_empty() => uso("uso: prova relatar \"o que aconteceu\""),
        Comando::Relatar { texto } => {
            relatos::anotar("relato", "pessoa", &texto.join(" "));
            certo("anotado".into())
        }
        Comando::Exemplo { porta } => {
            exemplo::servir(porta)?;
            certo(String::new())
        }
        Comando::Integrar { cliente } => certo(integrar(&cliente)?),
    }
}

fn colorir(t: &str) -> String {
    let linha = |l: &str| {
        if l.starts_with('✗') || l.starts_with("REGREDIU") {
            format!("\x1b[31m{l}\x1b[0m")
        } else if l.starts_with('✓') {
            format!("\x1b[32m{l}\x1b[0m")
        } else {
            l.replacen('[', "\x1b[33m[", 1).replacen(']', "]\x1b[0m", 1)
        }
    };
    t.lines().map(linha).collect::<Vec<_>>().join("\n")
}

fn main() -> ExitCode {
    let padrao = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let onde = p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        relatos::anotar("defeito", &onde, &p.to_string());
        padrao(p);
    }));
    let c = Cli::parse().comando;
    let cor = matches!(c, Comando::Rodar { .. }) && std::io::stdout().is_terminal();
    let onde = std::env::args().skip(1).take(2).collect::<Vec<_>>().join(" ");
    let codigo = match executar(c) {
        Ok((t, ok)) => {
            if !t.is_empty() {
                println!("{}", if cor { colorir(&t) } else { t });
            }
            !ok as u8
        }
        Err(e) => {
            relatos::anotar(if e.uso { "uso" } else { "defeito" }, &onde, &e.msg);
            eprintln!("{}", e.msg);
            2
        }
    };
    executor::fechar_navegador(std::time::Duration::ZERO);
    ExitCode::from(codigo)
}
