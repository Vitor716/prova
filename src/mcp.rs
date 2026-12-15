//! Servidor MCP por stdio: uma mensagem JSON-RPC por linha. Cada chamada roda na sua própria linha de execução.
use crate::base::*;
use crate::prova::{self, Escolha};
use crate::simples::Estrito;
use crate::{executor, relatos};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::time::Duration;

const PARADO: Duration = Duration::from_secs(300);
const MAIOR_LINHA: u64 = 64 * 1024 * 1024;

/// Da mais nova para a mais antiga.
const VERSOES: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub fn ferramentas() -> Value {
    let texto = json!({"type": "string"});
    let lista = json!({"type": "array", "items": {"type": "object"}});
    let f = |nome: &str, descricao: &str, props: Value, exige: Value| json!({"name": nome, "description": descricao, "inputSchema": {"type": "object", "properties": props, "required": exige}});
    json!([
        f(
            "regras",
            "Regras do documento de entendimento e o formato dos cenários. Comece por aqui; não leia o documento inteiro.",
            json!({"entendimento": {"type": "string", "description": "caminho do .md ou código da história"}}),
            json!(["entendimento"])
        ),
        f(
            "tela",
            "Lista os campos e botões de uma tela depois dos passos. Use só se não souber os rótulos.",
            json!({"entendimento": texto, "passos": lista}),
            json!(["entendimento", "passos"])
        ),
        f(
            "provar",
            "Salva cenários (opcional), roda e gera o documento com evidências e o painel. Devolve só o que falhou.",
            json!({
                "entendimento": {"type": "string", "description": "história, ou projeto inteiro"},
                "cenarios": lista,
                "regra": {"type": "string", "description": "roda só esta"},
                "quais": {"type": "string", "enum": ["todos", "novos", "falhas"]},
            }),
            json!(["entendimento"])
        ),
    ])
}

fn chamar(nome: &str, a: &Value) -> Res<String> {
    let doc = a["entendimento"].as_str().unwrap_or("");
    // Alguns clientes mandam a lista como texto.
    let lista = |k: &str| match &a[k] {
        Value::String(s) => serde_json::from_str::<Estrito>(s).map(|e| e.0).or_else(|e| uso(format!("{k}: {e}"))),
        v => Ok(v.clone()),
    };
    match nome {
        "regras" => prova::regras(doc),
        "tela" => prova::tela(doc, &lista("passos")?),
        "provar" => {
            let c = lista("cenarios")?;
            if !a["cenarios"].is_null() && !c.is_array() {
                return uso("cenarios é uma lista");
            }
            let quais = a["quais"].as_str().unwrap_or("todos");
            if !["todos", "novos", "falhas"].contains(&quais) {
                return uso("quais é todos, novos ou falhas");
            }
            let regra = a["regra"].as_str().filter(|r| !r.is_empty()).map(String::from);
            let e = Escolha { regra, novos: quais == "novos", falhas: quais == "falhas", desde: None };
            prova::provar(doc, c.as_array().map(Vec::as_slice), &e).map(|s| enxugar(&s.texto))
        }
        _ => uso(format!("ferramenta {nome} não existe")),
    }
}

/// Cada letra devolvida fica no contexto da IA até o fim da conversa. O resto está no documento de provas.
fn enxugar(t: &str) -> String {
    const LINHAS: usize = 30;
    const TUDO: usize = 6000;
    let l: Vec<&str> = t.lines().filter(|l| !l.is_empty()).collect();
    let Some((fim, meio)) = l.split_last() else { return String::new() };
    let mut s = String::new();
    let mut foram = 0;
    for x in meio.iter().take(LINHAS).map(|x| curto(x, 600)) {
        if foram > 0 && s.len() + x.len() > TUDO {
            break;
        }
        s += &(x + "\n");
        foram += 1;
    }
    if foram < meio.len() {
        s += &format!("+{} linhas com falhas a mais, no documento de provas\n", meio.len() - foram);
    }
    s + fim
}

/// Um defeito nosso vira relato e resposta de erro; nunca derruba o servidor.
fn chamar_com_cuidado(p: &Value, repetida: Option<String>) -> Value {
    let nome = p["name"].as_str().unwrap_or("");
    let a = &p["arguments"];
    let onde = format!("{nome} {}", curto(a["entendimento"].as_str().unwrap_or(""), 120));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| repetida.map_or_else(|| chamar(nome, a), uso)));
    let (texto, erro) = match r {
        Ok(Ok(t)) => (t, false),
        Ok(Err(e)) => {
            relatos::anotar(if e.uso { "uso" } else { "defeito" }, &onde, &e.msg);
            (e.msg.lines().take(4).collect::<Vec<_>>().join("\n"), true)
        }
        Err(_) => ("a prova teve um defeito interno; ele ficou registrado em `prova relatos`".to_string(), true),
    };
    let mut r = json!({"content": [{"type": "text", "text": texto}]});
    if erro {
        r["isError"] = true.into();
    }
    r
}

fn responder(id: &Value, r: Result<Value, (i64, String)>) {
    let m = match r {
        Ok(x) => json!({"jsonrpc": "2.0", "id": id, "result": x}),
        Err((c, t)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": c, "message": t}}),
    };
    let mut s = std::io::stdout().lock();
    let _ = s.write_all(format!("{m}\n").as_bytes()).and_then(|_| s.flush());
}

fn atender(m: Value, linha: &[u8], chamadas: &mut Vec<std::thread::JoinHandle<()>>) {
    let id = m.get("id").cloned();
    let Some(metodo) = m["method"].as_str() else {
        // Uma resposta a um pedido que nunca fizemos não precisa de nada.
        if m.get("result").is_none() && m.get("error").is_none() {
            responder(&id.unwrap_or(Value::Null), Err((-32600, "pedido sem método".into())));
        }
        return;
    };
    let Some(id) = id else { return };
    let r = match metodo {
        "initialize" => Ok(json!({
            "protocolVersion": m["params"]["protocolVersion"].as_str().filter(|v| VERSOES.contains(v)).unwrap_or(VERSOES[0]),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "prova", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Prova regras de negócio por fora, sem ler código. Ordem: regras, tela se precisar, provar. Os prints são para o usuário: não os abra.",
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": ferramentas()})),
        "tools/call" => {
            let p = m["params"].clone();
            let repetida = serde_json::from_slice::<Estrito>(linha).err().map(|e| e.to_string());
            chamadas.retain(|c| !c.is_finished());
            chamadas.push(std::thread::spawn(move || responder(&id, Ok(chamar_com_cuidado(&p, repetida)))));
            return;
        }
        outro => Err((-32601, format!("método {outro} não existe"))),
    };
    responder(&id, r);
}

pub fn servir() {
    // O navegador fica aberto entre as chamadas e fecha depois de um tempo sem uso.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            executor::fechar_navegador(PARADO);
        }
    });
    let mut entrada = std::io::stdin().lock();
    let mut linha = vec![];
    let mut chamadas = vec![];
    loop {
        linha.clear();
        match entrada.by_ref().take(MAIOR_LINHA).read_until(b'\n', &mut linha) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if linha.len() as u64 == MAIOR_LINHA && linha.last() != Some(&b'\n') {
            // Joga fora o resto da linha gigante e segue atendendo.
            let _ = entrada.skip_until(b'\n');
            responder(&Value::Null, Err((-32600, "mensagem maior que 64 MB".into())));
            continue;
        }
        if linha.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<Value>(&linha) {
            Ok(Value::Array(l)) => l.into_iter().for_each(|m| atender(m, &linha, &mut chamadas)),
            Ok(m) => atender(m, &linha, &mut chamadas),
            Err(_) => responder(&Value::Null, Err((-32700, "JSON inválido".into()))),
        }
    }
    // A entrada fechou: termina o que já começou, para não deixar arquivo pela metade.
    for c in chamadas {
        let _ = c.join();
    }
}
