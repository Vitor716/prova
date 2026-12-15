//! Compara o que o cenário pede com o que a aplicação respondeu.
use crate::base::*;
use crate::cenario::CHECA;
use regex::Regex;
use serde_json::Value;
use std::cmp::Ordering;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub struct Resposta {
    pub api: String,
    pub status: u16,
    pub texto: String,
    pub json: Option<Value>,
    pub cabecalhos: Vec<(String, String)>,
}

/// O valor como texto solto: 10 e "10" são iguais para quem compara.
pub fn texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            _ => n.to_string(),
        },
        outro => outro.to_string(),
    }
}

fn formato(nome: &str, v: &Value) -> Option<bool> {
    static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d\d-\d\d").unwrap());
    static UUID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$").unwrap());
    let t = v.as_str();
    Some(match nome {
        "<texto>" => t.is_some_and(|s| !s.trim().is_empty()),
        "<numero>" => v.is_number(),
        "<data>" => t.is_some_and(|s| DATA.is_match(s) && chrono::NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d").is_ok()),
        "<uuid>" => t.is_some_and(|s| UUID.is_match(s)),
        _ => return None,
    })
}

pub fn contem(real: &Value, esperado: &Value) -> bool {
    match esperado {
        Value::Array(l) => real.as_array().is_some_and(|r| l.iter().all(|e| r.iter().any(|x| contem(x, e)))),
        Value::Object(o) => match real {
            Value::Array(r) => r.iter().any(|x| contem(x, esperado)),
            Value::Object(r) => o.iter().all(|(k, v)| r.get(k).is_some_and(|x| contem(x, v))),
            _ => false,
        },
        Value::Null => real.is_null(),
        _ => match esperado.as_str().and_then(|s| formato(s, real)) {
            Some(ok) => ok,
            None => !real.is_null() && !real.is_object() && !real.is_array() && texto(real) == texto(esperado),
        },
    }
}

pub fn caminho<'a>(v: &'a Value, rota: &str) -> Option<&'a Value> {
    rota.split('.').try_fold(v, |o, k| match o {
        Value::Array(l) => l.get(k.parse::<usize>().ok()?),
        _ => o.get(k),
    })
}

/// Mostra só os campos pedidos, do item da lista que mais se parece com o esperado.
fn o_que_veio(alvo: &Value, esperado: &Value) -> String {
    let nada = || "não está na resposta".to_string();
    if alvo.as_array().is_some_and(Vec::is_empty) {
        return "a lista veio vazia".into();
    }
    if let (Value::Array(e), Value::Array(r)) = (esperado, alvo) {
        let falta: Vec<String> = e.iter().filter(|x| !r.iter().any(|y| contem(y, x))).map(Value::to_string).collect();
        return format!("faltou {}", falta.join(", "));
    }
    let Value::Object(pede) = esperado else { return nada() };
    let iguais = |o: &Value| pede.iter().filter(|(k, v)| o.get(*k).is_some_and(|x| contem(x, v))).count();
    let item = match alvo {
        Value::Array(l) => match l.iter().rev().max_by_key(|o| iguais(o)) {
            Some(m) if iguais(m) > 0 => m,
            _ => return format!("nenhum dos {} itens tem isso", l.len()),
        },
        Value::Object(_) => alvo,
        _ => return nada(),
    };
    pede.iter()
        .filter(|(k, v)| !item.get(*k).is_some_and(|x| contem(x, v)))
        .map(|(k, _)| format!("{k} = {}", item.get(k).map_or("não veio".into(), |x| curto(&x.to_string(), 160))))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Só acusa quando a ordem está errada tanto letra a letra quanto ignorando acento e maiúscula.
fn fora_de_ordem(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) {
        return x > y;
    }
    // "9" antes de "10" está certo para quem guarda número como texto.
    if let (Some(Ok(x)), Some(Ok(y))) = (a.as_str().map(str::parse::<f64>), b.as_str().map(str::parse::<f64>))
        && x <= y
    {
        return false;
    }
    fn simples(v: &Value) -> String {
        let sem = |c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ô' | 'õ' | 'ö' | 'ò' => 'o',
            'ú' | 'ü' | 'ù' | 'û' => 'u',
            'ç' => 'c',
            c => c,
        };
        texto(v).to_lowercase().chars().map(sem).collect()
    }
    texto(a) > texto(b) && simples(a).cmp(&simples(b)) == Ordering::Greater
}

fn conferir_lista(alvo: Option<&Value>, pede: &Value) -> Option<String> {
    let Some(l) = alvo.and_then(Value::as_array) else { return Some("a resposta não é uma lista; indique o caminho em `em`".into()) };
    if let Some(q) = pede.get("quantidade")
        && texto(q) != l.len().to_string()
    {
        return Some(format!("{} na lista", l.len()));
    }
    if let Some(t) = pede.get("todos") {
        if l.is_empty() {
            return Some("a lista veio vazia".into());
        }
        let ruins: Vec<&Value> = l.iter().filter(|o| !contem(o, t)).collect();
        if let Some(r) = ruins.first() {
            return Some(format!("{} de {} diferentes, como {}", ruins.len(), l.len(), o_que_veio(r, t)));
        }
    }
    if let Some(ordem) = pede["ordem"].as_str() {
        if l.len() < 2 {
            return Some(format!("só {} na lista; não dá para ver a ordem", l.len()));
        }
        let campo = ordem.trim_start_matches('-');
        let Some(v) = l.iter().map(|o| caminho(o, campo)).collect::<Option<Vec<_>>>() else { return Some(format!("há item sem {campo}")) };
        for par in v.windows(2) {
            let errado = if ordem.starts_with('-') { fora_de_ordem(par[1], par[0]) } else { fora_de_ordem(par[0], par[1]) };
            if errado {
                return Some(format!("{} veio antes de {}", par[0], par[1]));
            }
        }
    }
    None
}

/// Texto como a pessoa lê: sem os códigos que o HTML usa para acento e aspas.
fn sem_codigo(t: &str) -> String {
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&#(x[0-9a-fA-F]{1,5}|\d{1,6});").unwrap());
    let t = NUM.replace_all(t, |m: &regex::Captures| {
        let n = m[1].strip_prefix('x').map_or_else(|| m[1].parse().ok(), |h| u32::from_str_radix(h, 16).ok());
        n.and_then(char::from_u32).map_or_else(|| m[0].to_string(), String::from)
    });
    t.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Devolve o problema, ou nada se conferiu.
pub fn conferir(r: Option<&Resposta>, pede: &Value) -> Option<String> {
    let Some(r) = r else { return Some("nenhuma chamada de api antes desta conferência".into()) };
    let em = pede["em"].as_str();
    let alvo = match em {
        Some(e) => r.json.as_ref().and_then(|j| caminho(j, e)),
        None => r.json.as_ref(),
    };
    let tem = |x: &Value| match x.as_str() {
        Some(s) if formato(s, &Value::Null).is_some() => alvo.is_some_and(|a| contem(a, x)),
        Some(s) if em.is_some() => alvo.is_some_and(|a| a.as_str().map_or_else(|| a.to_string(), String::from).contains(s)),
        Some(s) => r.texto.contains(s) || r.json.as_ref().map_or_else(|| sem_codigo(&r.texto), Value::to_string).contains(s),
        None => alvo.is_some_and(|a| contem(a, x)),
    };
    if let Some(s) = pede.get("status") {
        let status = r.status.to_string();
        if !s.as_array().map_or_else(|| texto(s) == status, |l| l.iter().any(|x| texto(x) == status)) {
            return Some(format!("status {status}"));
        }
    }
    // Sem `status`, uma resposta de erro não prova nada: "não contém" passaria com a aplicação quebrada.
    let pediu = CHECA.iter().any(|k| pede.get(*k).is_some());
    if pediu && pede.get("status").is_none() && (r.status >= 500 || r.status >= 400 && pede.get("contem").is_none()) {
        return Some(format!("status {}", r.status));
    }
    if let Some(e) = em.filter(|_| pediu && alvo.is_none()) {
        return Some(format!("a resposta não tem \"{e}\""));
    }
    if let Some(x) = pede.get("contem")
        && !tem(x)
    {
        return Some(alvo.map_or("não está na resposta".into(), |a| o_que_veio(a, x)));
    }
    if let Some(x) = pede.get("nao_contem") {
        let precisa_json = x.as_str().is_none_or(|s| formato(s, &Value::Null).is_some());
        if precisa_json && alvo.is_none() {
            return Some("a resposta não é JSON".into());
        }
        if tem(x) {
            return Some("está na resposta".into());
        }
    }
    for (nome, valor) in pede["cabecalhos_recebidos"].as_object().into_iter().flatten() {
        let veio: Vec<&str> = r.cabecalhos.iter().filter(|(k, _)| k.eq_ignore_ascii_case(nome)).map(|(_, v)| v.as_str()).collect();
        let errado = if valor.is_null() { !veio.is_empty() } else { veio.is_empty() || !veio.join(", ").contains(&texto(valor)) };
        if errado {
            return Some(format!("cabeçalho {nome} = {}", if veio.is_empty() { "não veio".into() } else { veio.join(", ") }));
        }
    }
    if ["quantidade", "todos", "ordem"].iter().any(|k| pede.get(k).is_some()) { conferir_lista(alvo, pede) } else { None }
}

/// Diz em palavras simples que tipo de defeito apareceu. Só compara os números; não usa IA.
pub fn tipo_da_falha(r: Option<&Resposta>, pede: &Value) -> &'static str {
    let Some(r) = r else { return "resultado diferente" };
    if r.status >= 500 {
        return "erro interno";
    }
    let s = pede.get("status").map(|s| s.get(0).unwrap_or(s)).and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(200);
    if s >= 400 && r.status < 400 {
        return "aceitou o que devia barrar";
    }
    if s < 400 && r.status >= 400 {
        return "barrou o que devia aceitar";
    }
    if let Some(x) = pede.get("nao_contem") {
        let mut inverso = serde_json::json!({ "contem": x });
        if let Some(e) = pede.get("em") {
            inverso["em"] = e.clone();
        }
        if conferir(Some(r), &inverso).is_none() {
            return "mostrou o que não devia";
        }
    }
    "resultado diferente"
}

/// A mensagem que a aplicação deu, para a pessoa não precisar abrir a resposta inteira.
fn mensagem(r: &Resposta) -> String {
    static TITULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<title[^>]*>([^<]*)").unwrap());
    let Some(json) = &r.json else {
        let t = match TITULO.captures(&r.texto) {
            Some(m) => m[1].to_string(),
            None if r.texto.trim_start().starts_with('<') => String::new(),
            None => curto(&r.texto, 500),
        };
        return espacos(&sem_codigo(&t));
    };
    let texto_de = |x: Option<&Value>| -> Option<String> {
        let x = x?;
        x.as_str().or_else(|| ["mensagem", "message", "defaultMessage", "detail", "msg"].iter().find_map(|k| x[*k].as_str())).map(String::from)
    };
    let o = json.get(0).unwrap_or(json);
    let geral = texto_de(Some(o)).or_else(|| ["erro", "error", "title"].iter().find_map(|k| texto_de(o.get(*k))));
    let detalhe = ["errors", "erros", "detalhes", "details"]
        .iter()
        .filter_map(|k| o.get(*k))
        .find_map(|v| v.as_array().map_or_else(|| texto_de(Some(v)), |l| l.iter().find_map(|x| texto_de(Some(x)))));
    let mut partes: Vec<String> = [geral, detalhe].into_iter().flatten().filter(|s| !s.trim().is_empty()).collect();
    partes.dedup();
    espacos(&partes.join(": "))
}
pub fn recado(r: Option<&Resposta>) -> String {
    r.map(mensagem).filter(|m| !m.is_empty()).map_or(String::new(), |m| format!(" (\"{}\")", curto(&m, 110)))
}

pub fn descrever(p: &Value) -> String {
    let mut s = vec![];
    if let Some(x) = p.get("status") {
        s.push(format!("status {}", x.as_array().map_or_else(|| texto(x), |l| l.iter().map(texto).collect::<Vec<_>>().join(" ou "))));
    }
    for (k, t) in [("contem", "contém"), ("nao_contem", "não contém"), ("todos", "todos com"), ("cabecalhos_recebidos", "cabeçalhos")] {
        if let Some(x) = p.get(k) {
            s.push(x.as_str().map_or_else(|| format!("{t} {x}"), |x| format!("{t} “{x}”")));
        }
    }
    if let Some(x) = p.get("quantidade") {
        s.push(format!("{} na lista", texto(x)));
    }
    if let Some(o) = p["ordem"].as_str() {
        s.push(format!("em ordem {} de {}", if o.starts_with('-') { "decrescente" } else { "crescente" }, o.trim_start_matches('-')));
    }
    s.join(", ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    fn r(status: u16, j: Value) -> Resposta {
        Resposta { api: "GET /x".into(), status, texto: j.to_string(), json: Some(j), cabecalhos: vec![("X-Total".into(), "3".into())] }
    }
    #[test]
    fn confere_tipo_todos_ordem_e_cabecalho() {
        let x = r(200, json!([{"id": 1, "n": 3, "uf": "PE"}, {"id": "b", "n": 2, "uf": "SP"}, {"id": "c", "n": 5, "uf": "PE"}]));
        let c = |p: Value| conferir(Some(&x), &p);
        assert_eq!(c(json!({"todos": {"n": "<numero>", "uf": "<texto>"}, "cabecalhos_recebidos": {"x-total": "3"}})), None);
        assert_eq!(c(json!({"todos": {"id": "<texto>"}})).unwrap(), "1 de 3 diferentes, como id = 1");
        assert_eq!(c(json!({"todos": {"uf": "PE"}})).unwrap(), "1 de 3 diferentes, como uf = \"SP\"");
        assert_eq!(c(json!({"ordem": "n"})).unwrap(), "3 veio antes de 2");
        assert_eq!(c(json!({"cabecalhos_recebidos": {"X-TOTAL": null}})).unwrap(), "cabeçalho X-TOTAL = 3");
        assert_eq!(c(json!({"contem": [{"id": "b"}, {"id": "z"}]})).unwrap(), "faltou {\"id\":\"z\"}");
        assert_eq!(c(json!({"contem": {"uf": "SP", "n": 9}})).unwrap(), "n = 2");
        assert_eq!(c(json!({"quantidade": 3, "contem": {"id": "1"}})), None);
        assert_eq!(conferir(Some(&r(200, json!([]))), &json!({"todos": {"a": 1}})).unwrap(), "a lista veio vazia");
        assert_eq!(conferir(Some(&r(200, json!({"v": 10.0}))), &json!({"contem": {"v": 10}})), None);
    }
    #[test]
    fn tipos_e_recado() {
        let e = json!({"message": "Validation error", "errors": [{"message": "email must be unique"}]});
        assert_eq!(recado(Some(&r(400, e))), " (\"Validation error: email must be unique\")");
        assert_eq!(tipo_da_falha(Some(&r(201, json!({}))), &json!({"status": [400, 409]})), "aceitou o que devia barrar");
        assert_eq!(tipo_da_falha(Some(&r(404, json!({}))), &json!({"status": 200})), "barrou o que devia aceitar");
        assert_eq!(tipo_da_falha(Some(&r(500, json!({}))), &json!({"status": 400})), "erro interno");
        assert_eq!(tipo_da_falha(Some(&r(200, json!({"a": 1}))), &json!({"nao_contem": {"a": 1}})), "mostrou o que não devia");
        let html = Resposta { texto: "Jos&#233; &amp; Cia".into(), json: None, ..r(200, json!(0)) };
        assert_eq!(conferir(Some(&html), &json!({"contem": "José & Cia"})), None);
    }
}
