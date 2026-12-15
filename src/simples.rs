//! O formato simples: um JSON em que cada chave é um passo, na ordem em que foi escrita.
//! `abrir` troca isso pela lista de passos que o resto da ferramenta usa; `fechar` faz o caminho de volta para gravar.
use crate::base::*;
use crate::cenario::{ACOES, CHECA, CONFERENCIAS, acao_de, ler_rota};
use regex::Regex;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

/// A ordem em que se lê um cenário. O que não está aqui é módulo, que entra no lugar de quando.
const ANTES: [&str; 5] = ["regra", "cenario", "manual", "dados", "dado"];
const PARTES: [&str; 3] = ["dado", "quando", "entao"];
/// Estas aceitam uma lista, para repetir: {"clicar": ["Salvar", "Confirmar"]}.
const REPETE: [&str; 7] = ["abrir", "clicar", "marcar", "usar", "ver", "nao_ver", "barrado"];
static METODO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(get|post|put|patch|delete)\s").unwrap());
static COMO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+) como (\w+)$").unwrap());

/// O que aconteceu por último. Diz se um campo solto em `entao` é da resposta ou da tela.
#[derive(Clone, Copy, PartialEq)]
enum Fim {
    Api,
    Tela,
    Nada,
}
impl Fim {
    fn depois(self, passo: &Value) -> Fim {
        match acao_de(passo) {
            Some("api") => Fim::Api,
            Some("abrir" | "clicar" | "marcar" | "preencher" | "escolher") => Fim::Tela,
            Some("usar") => Fim::Nada,
            _ => self,
        }
    }
}

fn um(chave: &str, v: Value) -> Value {
    Value::Object(Map::from_iter([(chave.to_string(), v)]))
}
fn escalar(v: &Value) -> bool {
    v.is_string() || v.is_number()
}
/// Palavra que confere a resposta. `status: "ABERTO"` e `ordem: 3` são campos da aplicação, não conferências.
fn confere(k: &str, v: &Value) -> bool {
    match k {
        "status" => v.is_number() || v.as_array().is_some_and(|l| !l.is_empty() && l.iter().all(Value::is_number)),
        "ordem" => v.is_string(),
        _ => k == "em" || CHECA.contains(&k),
    }
}
/// Nome que não pode ser usado solto, porque já quer dizer outra coisa.
fn reservado(k: &str) -> bool {
    ACOES.contains(&k) || CONFERENCIAS.contains(&k) || CHECA.contains(&k) || ["em", "ate", "cabecalhos", "como"].contains(&k) || METODO.is_match(k)
}

/// Separa as conferências dos campos soltos, que viram `contem`.
fn conferencias<'a>(o: impl Iterator<Item = (&'a String, &'a Value)>, tambem: &[&str]) -> Res<Map<String, Value>> {
    let mut m = Map::new();
    let mut soltos = false;
    for (k, v) in o {
        if confere(k, v) || tambem.contains(&k.as_str()) {
            if k == "contem" && soltos {
                return uso("use `contem` ou os campos soltos, não os dois");
            }
            m.insert(k.clone(), v.clone());
        } else {
            if !soltos && m.contains_key("contem") {
                return uso(format!("\"{k}\": use `contem` ou os campos soltos, não os dois"));
            }
            soltos = true;
            if let Some(c) = m.entry("contem").or_insert_with(|| json!({})).as_object_mut() {
                c.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(m)
}

fn chamada(rota: &str, v: &Value, conferindo: bool) -> Res<Value> {
    let Some((metodo, ..)) = ler_rota(rota) else { return uso(format!("\"{rota}\": escreva o método em maiúsculas e a rota começando com /, como \"GET /carros\"")) };
    let mut p = Map::from_iter([("api".to_string(), json!(rota))]);
    let vazio = v.is_null() || v.as_object().is_some_and(Map::is_empty);
    match v {
        _ if !conferindo && (v.is_null() || (metodo == "GET" && vazio)) => {}
        _ if !conferindo && metodo == "GET" => return uso(format!("\"{rota}\": GET não leva corpo. Ponha os filtros na rota, como GET /carros?placa=X")),
        _ if !conferindo => drop(p.insert("corpo".into(), v.clone())),
        _ if confere("status", v) => drop(p.insert("status".into(), v.clone())),
        _ if metodo != "GET" => return uso(format!("\"{rota}\": em entao, para chamar e conferir use {{\"api\":\"{rota}\",\"corpo\":{{}},\"status\":200}}")),
        Value::String(_) => drop(p.insert("contem".into(), v.clone())),
        Value::Object(o) if !o.is_empty() => p.extend(conferencias(o.iter(), &["ate", "cabecalhos"])?),
        _ => return uso(format!("\"{rota}\": diga o que conferir, como {{\"quantidade\":1}} ou {{\"modelo\":\"Onix\"}}")),
    }
    Ok(Value::Object(p))
}

const EMBARALHADO: &str = "as chaves vieram em ordem alfabética, e a ordem dos passos se perdeu. Mande uma lista, com um passo em cada item: [{\"abrir\":\"/rota\"},{\"Campo\":\"valor\"},{\"clicar\":\"Botão\"}]";
/// Há clientes MCP que ordenam as chaves de todo objeto antes de enviar. O próprio cenário denuncia: `cenario` antes de `regra`, tudo em ordem.
fn embaralhado(c: &Map<String, Value>) -> bool {
    c.len() > 2 && c.keys().is_sorted()
}

/// Campos seguidos formam um passo só, escritos no mesmo objeto ou não.
fn juntar_campos(passos: Vec<Value>) -> Vec<Value> {
    let mut l: Vec<Value> = vec![];
    for p in passos {
        let acao = acao_de(&p).filter(|a| ["preencher", "valor"].contains(a)).unwrap_or("").to_string();
        let atual = l.last_mut().and_then(|u| u.get_mut(&acao)).and_then(Value::as_object_mut);
        match (atual, p.get(&acao).and_then(Value::as_object)) {
            (Some(a), Some(n)) if !n.keys().any(|k| a.contains_key(k)) => a.extend(n.clone()),
            _ => l.push(p),
        }
    }
    l
}

fn bloco(o: &Map<String, Value>, conferindo: bool, fim: &mut Fim) -> Res<Vec<Value>> {
    // O jeito comprido, com cabeçalho, formulário ou sufixo, é um passo só.
    if o.contains_key("api") || (o.contains_key("usar") && o.contains_key("como")) {
        let p = Value::Object(o.clone());
        *fim = fim.depois(&p);
        return Ok(vec![p]);
    }
    let antes = *fim;
    let mut passos: Vec<Value> = vec![];
    let mut da_resposta: Vec<(&String, &Value)> = vec![];
    for (k, v) in o {
        if METODO.is_match(k) {
            passos.push(chamada(k, v, conferindo)?);
        } else if ACOES.contains(&k.as_str()) || CONFERENCIAS.contains(&k.as_str()) {
            let l = v.as_array().filter(|l| !l.is_empty() && REPETE.contains(&k.as_str())).map_or(std::slice::from_ref(v), Vec::as_slice);
            for x in l {
                passos.push(match x.as_str().and_then(|s| COMO.captures(s)).filter(|_| k == "usar") {
                    Some(m) => json!({"usar": m[1], "como": m[2]}),
                    None => um(k, x.clone()),
                });
            }
        } else if let Some(certa) = ACOES.iter().find(|a| k.trim().to_lowercase() == **a) {
            return uso(format!("\"{k}\": escreva \"{certa}\""));
        } else if !conferindo && CHECA.contains(&k.as_str()) {
            return uso(format!("\"{k}\" só vale em entao. Se for um campo da tela, use {{\"preencher\":{{\"{k}\":…}}}}"));
        } else if conferindo && (confere(k, v) || antes == Fim::Api) {
            da_resposta.push((k, v));
        } else if conferindo && antes == Fim::Nada {
            return uso(format!("\"{k}\": não sei se é da resposta ou da tela. Use \"contem\":{{\"{k}\":…}} ou \"valor\":{{\"{k}\":…}}"));
        } else if !conferindo && *v == true {
            passos.push(um("marcar", json!(k)));
        } else if !(escalar(v) || (conferindo && v.is_boolean())) {
            return uso(format!("\"{k}\": um campo da tela recebe texto, número{}", if conferindo { " ou true/false" } else { " ou true para marcar" }));
        } else {
            passos.push(um(if conferindo { "valor" } else { "preencher" }, um(k, v.clone())));
        }
    }
    let mut passos = juntar_campos(passos);
    // Preencher e só depois abrir a tela, no mesmo objeto, é sinal de chaves ordenadas no caminho.
    if !conferindo && passos.first().is_some_and(|p| matches!(acao_de(p), Some("preencher" | "marcar"))) && passos.iter().any(|p| acao_de(p) == Some("abrir")) {
        return uso(EMBARALHADO);
    }
    // O que fala da resposta vale para a última chamada de antes, não para uma consulta deste mesmo bloco.
    if !da_resposta.is_empty() {
        passos.insert(0, um("resposta", Value::Object(conferencias(da_resposta.into_iter(), &[])?)));
    }
    *fim = passos.iter().fold(*fim, |f, p| f.depois(p));
    Ok(passos)
}

fn parte(v: &Value, conferindo: bool, fim: &mut Fim) -> Res<Vec<Value>> {
    match v {
        Value::Object(o) if o.is_empty() => uso("está vazio"),
        Value::Object(o) => bloco(o, conferindo, fim),
        Value::String(s) if !conferindo && METODO.is_match(s) => {
            *fim = Fim::Api;
            Ok(vec![chamada(s, &Value::Null, false)?])
        }
        Value::Array(l) => {
            let mut passos = vec![];
            for x in l {
                if x.is_array() {
                    return uso("uma lista de passos não tem outra lista dentro");
                }
                passos.extend(parte(x, conferindo, fim)?);
            }
            Ok(passos)
        }
        _ => uso(if conferindo { "recebe {\"ver\":\"texto\"}, {\"status\":200} ou {\"GET /rota\":{…}}" } else { "recebe {\"abrir\":\"/rota\"}, {\"Campo\":\"valor\"}, {\"clicar\":\"Botão\"} ou {\"POST /rota\":{…}}" }),
    }
}

/// Os passos do login, de um bloco ou da ferramenta `tela`.
pub fn passos(v: &Value, onde: &str) -> Res<Vec<Value>> {
    // `ver` no login espera a tela de dentro; quem diz se pode é a validação.
    parte(v, false, &mut Fim::Nada).map(juntar_campos).or_else(|e| uso(format!("{onde}: {}", e.msg)))
}

fn fim_do(quando: &[Value]) -> Fim {
    quando.iter().fold(Fim::Nada, |f, p| f.depois(p))
}

/// Algum objeto tem mais de um passo em que a ordem muda o resultado? Conferências podem vir em qualquer ordem.
fn depende_da_ordem(v: &Value, conferindo: bool, fim: Fim) -> bool {
    let itens = v.as_array().map_or(std::slice::from_ref(v), Vec::as_slice);
    itens.iter().filter(|x| x.is_object()).any(|x| {
        parte(x, conferindo, &mut fim.clone()).is_ok_and(|p| p.len() > 1 && (!conferindo || p.iter().any(|p| acao_de(p).is_some_and(|a| a != "api" && ACOES.contains(&a)))))
    })
}

pub fn abrir(c: &Value) -> Res<Value> {
    let Some(o) = c.as_object() else { return uso("cada cenário é um objeto: {\"regra\":…,\"cenario\":…,\"quando\":…,\"entao\":…}") };
    let ultimos = ["quando", "entao", "apagar"];
    let no_meio = o.keys().map(String::as_str).filter(|k| !ANTES.contains(k) && !ultimos.contains(k));
    let ordem: Vec<&str> = ANTES.into_iter().chain(no_meio).chain(ultimos).collect();
    let mut novo: Map<String, Value> = ordem.into_iter().filter_map(|k| Some((k.to_string(), o.get(k)?.clone()))).collect();
    for k in PARTES {
        let Some(v) = o.get(k) else { continue };
        let mut fim = if k == "entao" { fim_do(novo.get("quando").and_then(Value::as_array).map_or(&[], Vec::as_slice)) } else { Fim::Nada };
        let p = if embaralhado(o) && depende_da_ordem(v, k == "entao", fim) { uso(EMBARALHADO) } else { parte(v, k == "entao", &mut fim).map(juntar_campos) }
            .or_else(|e| uso(format!("{} \"{}\" {k}: {}", o.get("regra").and_then(Value::as_str).unwrap_or("(sem regra)"), o.get("cenario").and_then(Value::as_str).unwrap_or(""), e.msg)))?;
        novo.insert(k.into(), Value::Array(p));
    }
    Ok(Value::Object(novo))
}
pub fn abrir_todos(l: &[Value]) -> Res<Vec<Value>> {
    l.iter().map(abrir).collect()
}

// ---------- caminho de volta ----------

type Pares = Vec<(String, Value)>;

fn soltar(contem: &Map<String, Value>, tela: bool, booleano: bool) -> Option<Pares> {
    (!contem.is_empty() && contem.iter().all(|(k, v)| !reservado(k) && (!tela || escalar(v) || (booleano && v.is_boolean())))).then(|| contem.clone().into_iter().collect())
}
fn fechar_conferencias(o: &Map<String, Value>, fim: Fim) -> Pares {
    o.iter()
        .filter(|(k, _)| *k != "api")
        .flat_map(|(k, v)| match v.as_object().filter(|_| k == "contem" && fim == Fim::Api).and_then(|c| soltar(c, false, false)) {
            Some(p) => p,
            None => vec![(k.clone(), v.clone())],
        })
        .collect()
}
/// O passo como chaves soltas, ou nada se ele só existe no jeito comprido.
fn fechar_passo(p: &Value, conferindo: bool, fim: Fim) -> Option<Pares> {
    let o = p.as_object()?;
    let acao = acao_de(p)?;
    let v = &o[acao];
    Some(match acao {
        "api" => {
            let rota = v.as_str()?.to_string();
            let valor = if conferindo {
                match (o.len(), o.get("status"), o.get("contem")) {
                    (2, Some(s), _) => s.clone(),
                    (2, _, Some(t @ Value::String(_))) => t.clone(),
                    _ => Value::Object(fechar_conferencias(o, Fim::Api).into_iter().collect()),
                }
            } else {
                match (o.len(), o.get("corpo")) {
                    (1, _) => Value::Null,
                    (2, Some(c)) => c.clone(),
                    _ => return None,
                }
            };
            vec![(rota, valor)]
        }
        "resposta" => fechar_conferencias(v.as_object()?, fim),
        "usar" if o.len() == 2 => vec![("usar".into(), json!(format!("{} como {}", v.as_str()?, o.get("como")?.as_str()?)))],
        "marcar" if v.as_str().is_some_and(|k| !reservado(k)) => vec![(v.as_str()?.into(), json!(true))],
        "preencher" => soltar(v.as_object()?, true, false).unwrap_or_else(|| vec![(acao.into(), v.clone())]),
        "valor" => soltar(v.as_object()?, true, true).unwrap_or_else(|| vec![(acao.into(), v.clone())]),
        _ => vec![(acao.into(), v.clone())],
    })
}

fn fechar_parte(l: &[Value], conferindo: bool, inicio: Fim) -> Option<Value> {
    let mut fim = inicio;
    let mut blocos: Vec<Map<String, Value>> = vec![Map::new()];
    let mut anterior = "";
    for p in l {
        let acao = acao_de(p)?;
        match fechar_passo(p, conferindo, fim) {
            None => {
                blocos.push(p.as_object()?.clone());
                blocos.push(Map::new());
            }
            Some(pares) => {
                let b = blocos.last_mut()?;
                if anterior == acao && pares.len() == 1 && REPETE.contains(&acao) && pares[0].0 == acao && b.contains_key(acao) {
                    match &mut b[acao] {
                        Value::Array(l) => l.push(pares[0].1.clone()),
                        v => *v = json!([v.take(), pares[0].1]),
                    }
                } else {
                    if !b.is_empty() && (acao == "resposta" || pares.iter().any(|(k, _)| b.contains_key(k))) {
                        blocos.push(Map::new());
                    }
                    blocos.last_mut()?.extend(pares);
                }
            }
        }
        anterior = acao;
        fim = fim.depois(p);
    }
    let mut blocos: Vec<Value> = blocos.into_iter().filter(|b| !b.is_empty()).map(Value::Object).collect();
    if blocos.len() > 1 {
        return Some(Value::Array(blocos));
    }
    let b = blocos.pop()?;
    // Uma chamada sem corpo cabe em um texto: "quando": "GET /carros".
    match b.as_object()?.iter().next() {
        Some((k, Value::Null)) if b.as_object()?.len() == 1 => Some(json!(k)),
        _ => Some(b),
    }
}

/// Escreve no formato simples. Se a volta não der exatamente o mesmo cenário, a parte fica como estava.
pub fn fechar(c: &Value) -> Value {
    let mut novo = c.clone();
    let quando = c["quando"].as_array().map_or(&[][..], Vec::as_slice);
    for k in PARTES {
        let Some(l) = c[k].as_array() else { continue };
        let inicio = if k == "entao" { fim_do(quando) } else { Fim::Nada };
        // Compara o texto, e não o valor: a ordem das chaves também conta na assinatura.
        let era = c[k].to_string();
        if let Some(s) = fechar_parte(l, k == "entao", inicio)
            && let Ok(volta) = parte(&s, k == "entao", &mut inicio.clone()).map(juntar_campos)
            && serde_json::to_string(&volta).is_ok_and(|v| v == era)
        {
            novo[k] = s;
        }
    }
    novo
}

/// JSON para gente ler: cada passo em uma linha, e o que é curto fica inteiro nela.
pub fn escrever(cenarios: &[Value]) -> String {
    fn curta(v: &Value) -> String {
        match v {
            Value::Object(o) if o.is_empty() => "{}".into(),
            Value::Object(o) => format!("{{ {} }}", o.iter().map(|(k, v)| format!("{}: {}", json!(k), curta(v))).collect::<Vec<_>>().join(", ")),
            Value::Array(l) => format!("[{}]", l.iter().map(curta).collect::<Vec<_>>().join(", ")),
            v => v.to_string(),
        }
    }
    // Nível 1 é o cenário; 2 são as partes dele.
    fn linha(v: &Value, nivel: usize) -> String {
        let c = curta(v);
        let varios = nivel == 2 && v.as_object().is_some_and(|o| o.len() > 1) && c.len() > 50;
        if nivel > 1 && !varios && c.chars().count() + nivel * 2 <= 110 {
            return c;
        }
        let (a, b) = ("  ".repeat(nivel + 1), "  ".repeat(nivel));
        match v {
            Value::Object(o) if !o.is_empty() => format!("{{\n{}\n{b}}}", o.iter().map(|(k, v)| format!("{a}{}: {}", json!(k), linha(v, nivel + 1))).collect::<Vec<_>>().join(",\n")),
            Value::Array(l) if !l.is_empty() => format!("[\n{}\n{b}]", l.iter().map(|v| format!("{a}{}", linha(v, nivel + 1))).collect::<Vec<_>>().join(",\n")),
            _ => c,
        }
    }
    if cenarios.is_empty() {
        return "[]\n".into();
    }
    format!("[\n{}\n]\n", cenarios.iter().map(|c| format!("  {}", linha(&fechar(c), 1))).collect::<Vec<_>>().join(",\n"))
}

/// Um valor lido sem perder nada: em JSON e YAML, a segunda chave igual apagaria a primeira em silêncio, e um passo sumiria.
pub struct Estrito(pub Value);
impl<'de> Deserialize<'de> for Estrito {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Value;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("um valor")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
                Ok(v.into())
            }
            fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
                Ok(v.into())
            }
            fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
                Ok(v.into())
            }
            fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
                Ok(v.into())
            }
            fn visit_str<E>(self, v: &str) -> Result<Value, E> {
                Ok(v.into())
            }
            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_none<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
                Estrito::deserialize(d).map(|e| e.0)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Value, A::Error> {
                let mut l = vec![];
                while let Some(Estrito(v)) = s.next_element()? {
                    l.push(v);
                }
                Ok(Value::Array(l))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Value, A::Error> {
                let mut o = Map::new();
                while let Some(k) = m.next_key::<String>()? {
                    if o.contains_key(&k) {
                        let dica = if REPETE.contains(&k.as_str()) { format!(". Use {{\"{k}\":[\"um\",\"dois\"]}} ou uma lista de passos") } else { ". Use uma lista de passos: [{…},{…}]".into() };
                        return Err(de::Error::custom(format!("\"{k}\" aparece duas vezes no mesmo lugar, e só a última valeria{dica}")));
                    }
                    let Estrito(v) = m.next_value()?;
                    o.insert(k, v);
                }
                Ok(Value::Object(o))
            }
        }
        d.deserialize_any(V).map(Estrito)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn aberto(quando: Value, entao: Value) -> Value {
        abrir(&json!({"regra": "RN-01", "cenario": "x", "quando": quando, "entao": entao})).unwrap()
    }
    fn erro(quando: Value, entao: Value) -> String {
        abrir(&json!({"regra": "RN-01", "cenario": "x", "quando": quando, "entao": entao})).unwrap_err().msg
    }

    #[test]
    fn cada_chave_e_um_passo() {
        let c = aberto(
            json!({"abrir": "/novo", "Placa": "A1", "Cor": "Preto", "Aceito": true, "clicar": ["Salvar", "Sim"]}),
            json!({"ver": "ok", "Valor": "10", "GET /c?p=1": {"quantidade": 1, "modelo": "Onix", "status": "ABERTO"}, "GET /c/9": 404, "GET /t": "texto"}),
        );
        assert_eq!(
            c["quando"],
            json!([{"abrir": "/novo"}, {"preencher": {"Placa": "A1", "Cor": "Preto"}}, {"marcar": "Aceito"}, {"clicar": "Salvar"}, {"clicar": "Sim"}])
        );
        assert_eq!(
            c["entao"],
            json!([{"ver": "ok"}, {"valor": {"Valor": "10"}}, {"api": "GET /c?p=1", "quantidade": 1, "contem": {"modelo": "Onix", "status": "ABERTO"}}, {"api": "GET /c/9", "status": 404}, {"api": "GET /t", "contem": "texto"}])
        );
    }
    /// Se o status valesse para a consulta, um POST que deu erro passaria.
    #[test]
    fn o_status_e_da_acao_e_nao_da_consulta_ao_lado() {
        let c = aberto(json!({"POST /c": {"a": 1}}), json!({"GET /c": {"quantidade": 1}, "status": 201, "mensagem": "ok"}));
        assert_eq!(c["quando"], json!([{"api": "POST /c", "corpo": {"a": 1}}]));
        assert_eq!(c["entao"], json!([{"resposta": {"status": 201, "contem": {"mensagem": "ok"}}}, {"api": "GET /c", "quantidade": 1}]));
    }
    #[test]
    fn o_que_e_duvidoso_vira_erro() {
        let ok = || json!({"ver": "ok"});
        for (q, e, parte) in [
            (json!({"GET /c": {"placa": "X"}}), ok(), "GET não leva corpo"),
            (json!({"get /c": null}), ok(), "maiúsculas"),
            (json!({"Clicar": "Salvar"}), ok(), "escreva \"clicar\""),
            (json!({"POST /c": {}, "status": 200}), ok(), "só vale em entao"),
            (json!({"Aceito": false}), ok(), "true para marcar"),
            (json!({"Dados": {"a": 1}}), ok(), "recebe texto"),
            (json!({}), ok(), "quando: está vazio"),
            (json!("Salvar"), ok(), "quando: recebe"),
            (json!({"usar": "bloco"}), json!({"nome": "x"}), "não sei se é da resposta ou da tela"),
            (json!("GET /c"), json!({"POST /c": {"a": 1}}), "para chamar e conferir"),
            (json!("GET /c"), json!({"GET /c": {}}), "diga o que conferir"),
            (json!("GET /c"), json!({"contem": "x", "nome": "y"}), "não os dois"),
        ] {
            let m = erro(q, e);
            assert!(m.contains(parte), "faltou {parte:?} em {m:?}");
            assert!(m.starts_with("RN-01 \"x\" "), "{m}");
        }
    }
    /// O agy manda todo objeto com as chaves em ordem alfabética.
    #[test]
    fn chaves_embaralhadas_no_caminho() {
        let manda = |quando: Value| abrir(&json!({"cenario": "x", "entao": {"ver": "ok"}, "quando": quando, "regra": "RN-01"}));
        for q in [json!({"Cor": "Preto", "Placa": "1", "abrir": "/n", "clicar": "Salvar"}), json!({"abrir": "/n", "clicar": "Salvar"}), json!([{"abrir": "/n"}, {"Placa": "1", "clicar": "Salvar"}])] {
            assert!(manda(q).unwrap_err().msg.contains("ordem alfabética"));
        }
        // Em lista, ou com um passo só, não há o que perder. E o cenário volta à ordem de leitura.
        let c = manda(json!([{"abrir": "/n"}, {"Placa": "1"}, {"Cor": "Preto"}, {"clicar": "Salvar"}])).unwrap();
        assert_eq!(c.as_object().unwrap().keys().collect::<Vec<_>>(), ["regra", "cenario", "quando", "entao"]);
        assert_eq!(fechar(&c)["quando"].to_string(), r#"{"abrir":"/n","Placa":"1","Cor":"Preto","clicar":"Salvar"}"#);
        assert!(manda(json!({"POST /c": {"a": 1}})).is_ok());
        assert!(abrir(&json!({"regra": "RN-01", "cenario": "x", "quando": {"Placa": "1", "abrir": "/n"}, "entao": {"ver": "a"}})).is_err());
    }
    #[test]
    fn chave_repetida_nao_some() {
        let t = r#"[{"quando": {"clicar": "Salvar", "Placa": "1", "clicar": "Sim"}}]"#;
        assert!(serde_json::from_str::<Estrito>(t).err().unwrap().to_string().contains("\"clicar\" aparece duas vezes"));
        assert!(serde_yaml_ng::from_str::<Estrito>("a: 1\na: 2\n").is_err());
        assert_eq!(serde_yaml_ng::from_str::<Estrito>("a: [1, 2.5, x, null, true, -3]\n").unwrap().0, json!({"a": [1, 2.5, "x", null, true, -3]}));
    }
    /// Gravar e ler de novo não pode mudar nada, nem no jeito comprido.
    #[test]
    fn a_volta_da_o_mesmo_cenario() {
        for (q, e) in [
            (json!([{"api": "GET /c"}]), json!([{"resposta": {"status": 200, "em": "data", "contem": {"nome": "x"}}}])),
            (json!([{"api": "GET /c"}]), json!([{"resposta": {"contem": {"status": "x"}}}, {"api": "GET /d", "contem": {"quantidade": 3}}])),
            (json!([{"api": "GET /c"}]), json!([{"api": "GET /d", "status": 200}, {"resposta": {"status": 200}}])),
            (json!([{"api": "POST /c", "corpo": "{quebrado"}]), json!([{"resposta": {"status": [400, 422]}}, {"api": "GET /c", "nao_contem": "x", "ate": 5}])),
            (json!([{"api": "POST /c", "formulario": {"a": "1"}, "cabecalhos": {"X": null}}]), json!([{"api": "POST /c", "corpo": {}, "status": 409}])),
            (json!([{"abrir": "/a"}, {"clicar": "Dismiss"}, {"preencher": {"css=#e": "1"}}, {"clicar": "Ok"}, {"clicar": "Sim"}]), json!([{"ver": "a"}, {"ver": "b"}, {"nao_ver": "c"}])),
            (json!([{"preencher": {"A": "1", "B": "2"}}, {"escolher": {"C": "3"}}, {"marcar": "D"}]), json!([{"valor": {"A": "1", "D": true, "E": false}}, {"barrado": "B"}])),
            (json!([{"preencher": {"status": "1"}}, {"marcar": "clicar"}]), json!([{"abrir": "/b"}, {"ver": "x"}])),
            (json!([{"usar": "cliente", "como": "B"}, {"usar": "cliente"}, {"api": "DELETE /c/1"}, {"guardar": {"id": "data.id"}}]), json!([{"resposta": {"nao_contem": {"a": 1}}}])),
        ] {
            let c = json!({"regra": "RN-01", "cenario": "x", "quando": q, "entao": e});
            assert_eq!(abrir(&c).unwrap().to_string(), c.to_string(), "o jeito comprido mudou");
            let f = fechar(&c);
            assert_eq!(abrir(&f).unwrap().to_string(), c.to_string(), "{f}");
        }
        let f = fechar(&json!({"quando": [{"api": "GET /c"}], "entao": [{"resposta": {"status": 200, "contem": {"nome": "x"}}}]}));
        assert_eq!(f, json!({"quando": "GET /c", "entao": {"status": 200, "nome": "x"}}));
    }
}
