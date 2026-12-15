//! O que todos os módulos usam: erro, texto curto e gravação segura de arquivo.
use std::fs;
use std::path::Path;

/// `uso` separa o que a pessoa ou a IA precisa corrigir do que é defeito nosso ou do ambiente.
#[derive(Debug, Clone)]
pub struct Erro {
    pub uso: bool,
    pub msg: String,
}
pub type Res<T> = Result<T, Erro>;

pub fn uso<T>(msg: impl Into<String>) -> Res<T> {
    Err(Erro { uso: true, msg: msg.into() })
}
pub fn falha(msg: impl Into<String>) -> Erro {
    Erro { uso: false, msg: msg.into() }
}
impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.msg)
    }
}

pub fn curto(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

pub fn espacos(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

/// FNV-1a: muda quando o texto muda e é igual em qualquer máquina.
pub fn assinar(s: &str) -> String {
    let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

pub fn ler(arquivo: &Path) -> Res<String> {
    fs::read_to_string(arquivo).or_else(|e| uso(format!("não consegui ler {}: {e}", arquivo.display())))
}

/// Grava ao lado e troca de uma vez, para ninguém ler um arquivo pela metade.
pub fn gravar(arquivo: &Path, conteudo: impl AsRef<[u8]>) -> Res<()> {
    let erro = |e: std::io::Error| falha(format!("não consegui gravar {}: {e}", arquivo.display()));
    if let Some(p) = arquivo.parent() {
        fs::create_dir_all(p).map_err(erro)?;
    }
    let tmp = arquivo.with_extension(format!("{}-{:x}.tmp", std::process::id(), fastrand::u32(..)));
    fs::write(&tmp, conteudo).map_err(erro)?;
    // No Windows a troca falha se alguém está lendo o destino naquele instante.
    let mut resultado = Ok(());
    for i in 0..40 {
        resultado = fs::rename(&tmp, arquivo);
        if resultado.is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5 + i));
    }
    let _ = fs::remove_file(&tmp);
    resultado.map_err(erro)
}

/// Trava entre processos. O sistema solta sozinho se o processo morrer.
pub struct Trava(#[allow(dead_code)] fs::File);
pub fn travar(pasta: &Path, limite: std::time::Duration) -> Res<Trava> {
    let erro = |e: std::io::Error| falha(format!("não consegui travar {}: {e}", pasta.display()));
    fs::create_dir_all(pasta).map_err(erro)?;
    let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(pasta.join(".prova-trava")).map_err(erro)?;
    let fim = std::time::Instant::now() + limite;
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(Trava(f)),
            Err(fs::TryLockError::Error(e)) => return Err(erro(e)),
            Err(_) if std::time::Instant::now() > fim => return uso("outra execução está usando este projeto; tente de novo quando ela terminar"),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

pub fn agora() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}
/// "2026-12-14T16:30:00-03:00" vira "14/12/2026".
pub fn dia(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) {
        (Some(a), Some(m), Some(d)) => format!("{d}/{m}/{a}"),
        _ => iso.to_string(),
    }
}
pub fn dia_hora(iso: &str) -> String {
    format!("{} {}", dia(iso), iso.get(11..16).unwrap_or(""))
}
