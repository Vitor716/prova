//! Aplicação de demonstração: tela e API de cadastro de carros. Tem um defeito de propósito na RN-03.
use crate::base::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

const PAGINA: &str = r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Carros</title>
<style>body{font:16px sans-serif;max-width:480px;margin:40px auto;padding:0 16px}label{display:block;margin:12px 0}input,select{display:block;width:100%;padding:8px;box-sizing:border-box}button{padding:10px 20px}</style></head><body>
<h1>Cadastrar carro</h1>
<form><label>Placa<input name="placa"></label><label>Modelo<input name="modelo"></label><label>Cor<select name="cor"><option>Branco</option><option>Preto</option></select></label>
<input id="obs"><button>Salvar</button></form><p role="status"></p>
<script>document.querySelector("form").onsubmit=async e=>{e.preventDefault();
const r=await fetch("/api/carros",{method:"POST",body:JSON.stringify(Object.fromEntries(new FormData(e.target)))});
document.querySelector("[role=status]").textContent=r.ok?"Carro cadastrado":(await r.json()).erro}</script></body></html>"#;

fn atender(s: TcpStream, carros: &Mutex<Vec<Value>>) -> std::io::Result<()> {
    let mut leitor = BufReader::new(s.try_clone()?);
    let mut s = s;
    loop {
        let mut linha = String::new();
        if leitor.read_line(&mut linha)? == 0 {
            return Ok(());
        }
        let partes: Vec<&str> = linha.split(' ').collect();
        let (metodo, rota) = (partes[0].to_string(), partes.get(1).unwrap_or(&"/").to_string());
        let mut tamanho = 0;
        loop {
            let mut c = String::new();
            if leitor.read_line(&mut c)? == 0 || c.trim().is_empty() {
                break;
            }
            if let Some((_, v)) = c.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length")) {
                tamanho = v.trim().parse().unwrap_or(0);
            }
        }
        let mut corpo = vec![];
        leitor.by_ref().take(tamanho).read_to_end(&mut corpo)?;
        let (caminho, busca) = rota.split_once('?').unwrap_or((&rota, ""));
        let (status, tipo, resposta) = match (metodo.as_str(), caminho) {
            (_, "/carros/novo") => (200, "text/html", PAGINA.to_string()),
            ("GET", "/api/carros") => {
                let l = carros.lock().unwrap();
                let placa = busca.split('&').find_map(|p| p.strip_prefix("placa="));
                let achados: Vec<&Value> = l.iter().filter(|c| placa.is_none_or(|p| c["placa"] == p)).collect();
                (200, "application/json", json!(achados).to_string())
            }
            ("POST", "/api/carros") => {
                let mut l = carros.lock().unwrap();
                match serde_json::from_slice::<Value>(&corpo) {
                    Ok(mut c) if c.is_object() => {
                        if l.iter().any(|x| x["placa"] == c["placa"]) {
                            (409, "application/json", json!({"erro": "Placa já cadastrada"}).to_string())
                        } else {
                            // Defeito de propósito: aceita placa inválida.
                            c["id"] = (l.len() + 1).into();
                            l.push(c.clone());
                            c["token"] = "abc-secreto".into();
                            (201, "application/json", c.to_string())
                        }
                    }
                    _ => (400, "application/json", json!({"erro": "corpo inválido"}).to_string()),
                }
            }
            _ => (404, "application/json", json!({"erro": "não existe"}).to_string()),
        };
        write!(s, "HTTP/1.1 {status} X\r\nContent-Type: {tipo}; charset=utf-8\r\nContent-Length: {}\r\n\r\n{resposta}", resposta.len())?;
    }
}

pub fn servir(porta: u16) -> Res<()> {
    let ouvinte = TcpListener::bind(("127.0.0.1", porta)).or_else(|e| uso(format!("não consegui usar a porta {porta}: {e}")))?;
    println!("aplicação de exemplo em http://127.0.0.1:{porta}/carros/novo\nem outro terminal: prova rodar exemplo\nCtrl+C encerra");
    let carros = Mutex::new(vec![]);
    std::thread::scope(|e| {
        for s in ouvinte.incoming().flatten() {
            e.spawn(|| atender(s, &carros));
        }
    });
    Ok(())
}
