//! Módulo de fora: qualquer programa que leia um JSON na entrada e escreva uma linha JSON por resultado.
use super::Modulo;
use crate::base::*;
use crate::cenario::preencher;
use crate::executor::Sessao;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct Externo {
    nome: String,
    guia: String,
    comando: Vec<String>,
    segundos: u64,
}

impl Externo {
    pub fn ler(nome: &str, m: &Value) -> Res<Externo> {
        let comando: Vec<String> = match &m["comando"] {
            Value::String(s) => s.split_whitespace().map(String::from).collect(),
            Value::Array(l) => l.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            _ => vec![],
        };
        let guia = m["guia"].as_str().unwrap_or("").to_string();
        if comando.is_empty() || guia.is_empty() || !nome.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return uso(format!("módulo {nome}: precisa de nome em minúsculas, comando e guia"));
        }
        Ok(Externo { nome: nome.into(), guia, comando, segundos: m["segundos"].as_u64().unwrap_or(60).clamp(1, 600) })
    }
}

impl Modulo for Externo {
    fn nome(&self) -> &str {
        &self.nome
    }
    fn guia(&self) -> &str {
        &self.guia
    }

    fn rodar(&self, v: &Value, s: &mut Sessao) -> Res<()> {
        let valor = preencher(v, &s.vars)?;
        let cabecalhos = s.pedido(&json!({"api": "GET /"}))?.cabecalhos;
        let entrada = json!({
            "valor": valor, "tela": s.cfg.tela, "api": s.cfg.api, "dados": s.vars,
            "cabecalhos": cabecalhos.into_iter().collect::<std::collections::BTreeMap<_, _>>(),
        });
        let erro = |e: String| falha(format!("módulo {}: {e}", self.nome));
        let mut filho = Command::new(&self.comando[0])
            .args(&self.comando[1..])
            .current_dir(&s.cfg.pasta)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| erro(format!("não abriu {}: {e}", self.comando[0])))?;
        // Se o programa não ler a entrada, a saída dele já conta o motivo.
        let _ = filho.stdin.take().unwrap().write_all(entrada.to_string().as_bytes());
        let (tx, rx) = std::sync::mpsc::channel();
        let (saida, erros) = (filho.stdout.take().unwrap(), filho.stderr.take().unwrap());
        std::thread::spawn(move || {
            for l in BufReader::new(saida).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
        let erros = std::thread::spawn(move || {
            // Lê até o fim: parar no meio interromperia o programa.
            let mut t = vec![];
            let _ = { erros }.read_to_end(&mut t);
            String::from_utf8_lossy(&t[..t.len().min(4000)]).into_owned()
        });
        let fim = std::time::Instant::now() + Duration::from_secs(self.segundos);
        let mut conferiu = false;
        loop {
            match rx.recv_timeout(fim.saturating_duration_since(std::time::Instant::now())) {
                Ok(l) if l.trim().is_empty() => {}
                Ok(l) => {
                    let m: Value = serde_json::from_str(&l).map_err(|_| erro(format!("a saída precisa ser JSON, uma por linha: {}", curto(&l, 80))))?;
                    if let Some(t) = m["conferir"].as_str() {
                        conferiu = true;
                        s.anotar(t, m["problema"].as_str().map(String::from), m["tipo"].as_str().unwrap_or("resultado diferente"));
                    } else if let Some(t) = m["passo"].as_str() {
                        s.registrar(t, m["detalhe"].as_str().map(String::from));
                    } else if m["medidas"].is_object() {
                        s.medidas = Some(m["medidas"].clone());
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(erro(format!("não terminou em {} s", self.segundos)));
                }
            }
        }
        let status = filho.wait().map_err(|e| erro(e.to_string()))?;
        if !status.success() || !conferiu {
            let motivo = erros.join().unwrap_or_default();
            let linha = motivo.lines().find(|l| !l.trim().is_empty()).unwrap_or("não conferiu nada").to_string();
            return Err(erro(curto(&linha, 160)));
        }
        Ok(())
    }
}
