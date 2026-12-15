//! Um servidor de mentira e um cliente MCP, para testar o programa inteiro por fora.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Pedido {
    pub metodo: String,
    pub rota: String,
    pub cabecalhos: HashMap<String, String>,
    pub corpo: String,
}
pub struct Volta {
    pub status: u16,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: String,
}
pub fn html(c: &str) -> Volta {
    Volta { status: 200, cabecalhos: vec![("content-type".into(), "text/html; charset=utf-8".into())], corpo: format!("<!doctype html><html><head><meta name=viewport content='width=device-width'></head><body style='margin:0'>{c}</body></html>") }
}
pub fn dados(status: u16, v: Value) -> Volta {
    Volta { status, cabecalhos: vec![("content-type".into(), "application/json".into())], corpo: v.to_string() }
}

fn atender(s: TcpStream, app: &(dyn Fn(&Pedido) -> Volta + Send + Sync)) -> std::io::Result<()> {
    let (mut l, mut s) = (BufReader::new(s.try_clone()?), s);
    loop {
        let mut linha = String::new();
        if l.read_line(&mut linha)? == 0 {
            return Ok(());
        }
        let p: Vec<&str> = linha.split(' ').collect();
        let mut pedido = Pedido { metodo: p[0].into(), rota: p[1].into(), cabecalhos: HashMap::new(), corpo: String::new() };
        loop {
            let mut c = String::new();
            l.read_line(&mut c)?;
            let Some((k, v)) = c.trim().split_once(':') else { break };
            pedido.cabecalhos.insert(k.to_lowercase(), v.trim().into());
        }
        let n = pedido.cabecalhos.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
        l.by_ref().take(n).read_to_string(&mut pedido.corpo)?;
        let r = app(&pedido);
        let extras: String = r.cabecalhos.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
        write!(s, "HTTP/1.1 {} X\r\n{extras}content-length: {}\r\n\r\n{}", r.status, r.corpo.len(), r.corpo)?;
    }
}

/// Sobe o servidor e devolve o endereço.
pub fn servidor(app: impl Fn(&Pedido) -> Volta + Send + Sync + 'static) -> String {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let endereco = format!("http://{}", ouvinte.local_addr().unwrap());
    let app = Arc::new(app);
    std::thread::spawn(move || {
        for s in ouvinte.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || atender(s, &*app));
        }
    });
    endereco
}

pub fn pasta() -> PathBuf {
    let p = std::env::temp_dir().join(format!("prova-teste-{}-{:x}", std::process::id(), fastrand::u64(..)));
    std::fs::create_dir_all(&p).unwrap();
    p
}

pub fn programa(projetos: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_prova"));
    c.env("PROVA_PROJETOS", projetos).env("PROVA_SENHA", "segredo123").env_remove("PROVA_TRACO");
    c
}
pub fn cli(projetos: &Path, args: &[&str]) -> (String, i32) {
    let o = programa(projetos).args(args).output().unwrap();
    (String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr), o.status.code().unwrap_or(-1))
}

pub struct Mcp {
    filho: Child,
    entrada: Mutex<Option<ChildStdin>>,
    esperando: Arc<Mutex<HashMap<u64, Sender<Value>>>>,
    n: Mutex<u64>,
    pub projetos: PathBuf,
}
impl Mcp {
    pub fn abrir() -> Mcp {
        let projetos = pasta().join("projetos");
        std::fs::create_dir_all(&projetos).unwrap();
        Mcp::em(projetos)
    }
    pub fn em(projetos: PathBuf) -> Mcp {
        let mut filho = programa(&projetos).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let esperando: Arc<Mutex<HashMap<u64, Sender<Value>>>> = Default::default();
        let (saida, e) = (filho.stdout.take().unwrap(), esperando.clone());
        std::thread::spawn(move || {
            for l in BufReader::new(saida).lines().map_while(Result::ok) {
                let v: Value = serde_json::from_str(&l).unwrap();
                if let Some(tx) = v["id"].as_u64().and_then(|id| e.lock().unwrap().remove(&id)) {
                    let _ = tx.send(v);
                }
            }
        });
        let m = Mcp { entrada: Mutex::new(filho.stdin.take()), filho, esperando, n: Mutex::new(0), projetos };
        m.pedir("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}));
        m
    }
    pub fn crua(&self, linha: &[u8]) {
        let mut e = self.entrada.lock().unwrap();
        e.as_mut().unwrap().write_all(linha).unwrap();
        e.as_mut().unwrap().write_all(b"\n").unwrap();
    }
    pub fn pedir(&self, metodo: &str, params: Value) -> Value {
        let id = {
            let mut n = self.n.lock().unwrap();
            *n += 1;
            *n
        };
        let (tx, rx) = channel();
        self.esperando.lock().unwrap().insert(id, tx);
        self.crua(json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": params}).to_string().as_bytes());
        rx.recv_timeout(Duration::from_secs(120)).expect("o servidor MCP não respondeu")
    }
    /// (texto, deu erro)
    pub fn chamar(&self, nome: &str, args: Value) -> (String, bool) {
        let r = self.pedir("tools/call", json!({"name": nome, "arguments": args}));
        (r["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string(), r["result"]["isError"] == true)
    }
    pub fn pid(&self) -> u32 {
        self.filho.id()
    }
}
impl Drop for Mcp {
    fn drop(&mut self) {
        *self.entrada.lock().unwrap() = None;
        let _ = self.filho.wait();
    }
}
