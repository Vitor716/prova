//! As instruções que fazem um agente de IA usar a prova do jeito certo, dentro do repositório em que ele trabalha.
use crate::base::*;
use std::path::Path;

const TEXTO: &str = include_str!("contexto.md");
const INICIO: &str = "<!-- prova:inicio -->";
const FIM: &str = "<!-- prova:fim -->";

pub fn texto() -> &'static str {
    TEXTO.trim_end()
}

/// Põe o trecho no fim, ou troca o que já estava lá. O resto do arquivo fica como a pessoa escreveu.
fn encaixar(antigo: &str) -> String {
    match (antigo.find(INICIO), antigo.find(FIM)) {
        (Some(a), Some(b)) if a < b => format!("{}{}{}", &antigo[..a], texto(), &antigo[b + FIM.len()..]),
        _ if antigo.trim().is_empty() => format!("{}\n", texto()),
        _ => format!("{}\n\n{}\n", antigo.trim_end(), texto()),
    }
}

/// O AGENTS.md é lido pelo Codex e pelo Antigravity; o Claude Code lê o CLAUDE.md, que aponta para ele.
pub fn gravar_em(repositorio: &Path) -> Res<String> {
    if !repositorio.is_dir() {
        return uso(format!("não encontrei a pasta {}", repositorio.display()));
    }
    let (agentes, claude) = (repositorio.join("AGENTS.md"), repositorio.join("CLAUDE.md"));
    let ler_se_houver = |p: &Path| if p.exists() { ler(p) } else { Ok(String::new()) };
    let (a, c) = (ler_se_houver(&agentes)?, ler_se_houver(&claude)?);
    let mut feito = vec![];
    let novo = encaixar(&a);
    if novo != a {
        gravar(&agentes, novo)?;
        feito.push("AGENTS.md");
    }
    if !c.contains("@AGENTS.md") {
        gravar(&claude, if c.trim().is_empty() { "@AGENTS.md\n".to_string() } else { format!("{}\n\n@AGENTS.md\n", c.trim_end()) })?;
        feito.push("CLAUDE.md");
    }
    Ok(if feito.is_empty() { "já estava em dia".into() } else { format!("atualizado: {}", feito.join(", ")) })
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nao_mexe_no_que_a_pessoa_escreveu() {
        let um = encaixar("# Meu projeto\n\nregra minha\n");
        assert!(um.starts_with("# Meu projeto\n\nregra minha\n\n<!-- prova:inicio -->"));
        assert_eq!(encaixar(&um), um);
        let velho = "antes\n<!-- prova:inicio -->\nvelho\n<!-- prova:fim -->\ndepois\n";
        let novo = encaixar(velho);
        assert!(novo.starts_with("antes\n") && novo.ends_with("\ndepois\n") && !novo.contains("velho"));
    }
}
