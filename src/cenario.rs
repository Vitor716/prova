//! Formato dos cenários: o guia que a IA lê, a validação e os dados gerados.
use crate::base::*;
use crate::conferencia::texto;
use crate::documento::{Cfg, Regra};
use crate::modulos::Modulos;
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

const GUIA: &str = r##"Cenário é um JSON em que cada chave é um passo, na ordem:
{"regra":"RN-02","cenario":"placa repetida","dados":{"placa":"@@@#@##"},
"dado":{"POST /api/carros":{"placa":"{{placa}}","modelo":"Onix"}},
"quando":{"abrir":"/carros/novo","Placa":"{{placa}}","Cor":"Preto","Aceito":true,"clicar":"Salvar"},
"entao":{"ver":"Placa já cadastrada","GET /api/carros?placa={{placa}}":{"quantidade":1,"modelo":"Onix"}}}
dado/quando: "abrir", "clicar", "guardar":{"id":"caminho.no.json"}, "POST /rota":corpo, "GET /rota":null. Outra chave é o rótulo do campo: texto preenche ou escolhe, true marca. Sem rótulo: "css=#id". Com cabeçalho ou formulário: {"api":"POST /rota","corpo":{} ou "formulario":{},"cabecalhos":{"Nome":"valor ou null para tirar"}}.
entao: "ver", "nao_ver", "barrado":"Rótulo" (o navegador não deixou enviar), "status":409 ou [400,409] da última chamada de quando, "GET /rota":{o que conferir}. Outra chave é campo da resposta, ou da tela se quando terminou nela.
Na resposta e no GET: quantidade, contem, nao_contem, todos:{campo:valor}, ordem:"-campo", em:"caminho.da.lista", cabecalhos_recebidos:{}, ate:segundos (só GET). Campo com um desses nomes: contem:{"quantidade":2}. <texto> <numero> <data> <uuid> conferem só o tipo.
Repetir: "clicar":["Um","Dois"], ou uma lista de passos [{…},{…}].
dados gera valor novo por execução: @ letra, # dígito, <cpf>, <cnpj>, <cpf-mascara>, <cnpj-mascara>, <hoje>, <hoje+3>, <mes>.
Regra que não dá para ver por fora: {regra, manual:"motivo"}. Os cenários se somam: mesmo nome troca, {regra,cenario,apagar:true} tira.
Cubra cada parte do Então. Se a regra grava ou impede gravar, confirme com outra consulta. Se falhar por erro do sistema, não afrouxe o cenário: avise o usuário. Chamada com erro em quando só é aceita se o cenário conferir o status."##;

pub const ACOES: [&str; 8] = ["abrir", "clicar", "preencher", "escolher", "marcar", "api", "guardar", "usar"];
pub const CONFERENCIAS: [&str; 5] = ["ver", "nao_ver", "valor", "barrado", "resposta"];
pub const CHECA: [&str; 7] = ["status", "contem", "nao_contem", "todos", "ordem", "quantidade", "cabecalhos_recebidos"];
const DA_API: [&str; 12] =
    ["corpo", "formulario", "cabecalhos", "em", "ate", "status", "contem", "nao_contem", "todos", "ordem", "quantidade", "cabecalhos_recebidos"];
const CAMPOS: [&str; 7] = ["regra", "cenario", "manual", "dados", "dado", "quando", "entao"];
/// Um bloco pode usar outro, até esta profundidade.
pub const FUNDO: u8 = 8;
static ROTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)^(GET|POST|PUT|PATCH|DELETE) (?:([a-z]\w*):)?(/(?:[^/].*)?)$").unwrap());

pub fn guia(cfg: &Cfg, modulos: &Modulos) -> String {
    let mut l = vec![GUIA.to_string()];
    l.extend(modulos.iter().map(|m| m.guia().to_string()));
    if let Some(primeira) = cfg.apis.keys().next() {
        l.push(format!("Outras APIs: \"POST {primeira}:/rota\" ({})", cfg.apis.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    for (nome, b) in &cfg.blocos {
        let vars: Vec<String> = variaveis_do_bloco(b, &cfg.blocos, 0).into_iter().map(|v| format!("{{{{{v}}}}}")).collect();
        l.push(format!("\"usar\":\"{nome}\" dá {}; com \"{nome} como B\" os nomes ganham B no fim", vars.join(" ")));
    }
    l.join("\n")
}

pub fn lista<'a>(v: &'a Value, campo: &str) -> &'a [Value] {
    v.get(campo).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
pub fn passos_do_bloco(b: &Value) -> &[Value] {
    b.as_array().map_or_else(|| lista(b, "passos"), Vec::as_slice)
}
fn variaveis_do_bloco(b: &Value, blocos: &Map<String, Value>, nivel: u8) -> Vec<String> {
    let mut nomes: Vec<String> = b.get("dados").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    for p in passos_do_bloco(b) {
        if let Some(outro) = p["usar"].as_str().and_then(|n| blocos.get(n)).filter(|_| nivel < 8) {
            let como = p["como"].as_str().unwrap_or("");
            nomes.extend(variaveis_do_bloco(outro, blocos, nivel + 1).into_iter().map(|v| v + como));
        } else if let Some(g) = p["guardar"].as_object() {
            nomes.extend(g.keys().cloned());
        }
    }
    let mut unicos: Vec<String> = vec![];
    for n in nomes {
        if !unicos.contains(&n) {
            unicos.push(n);
        }
    }
    unicos
}

pub fn acao_de(passo: &Value) -> Option<&str> {
    passo.as_object()?.keys().map(String::as_str).find(|k| ACOES.contains(k) || CONFERENCIAS.contains(k))
}
pub fn usa_tela(passo: &Value) -> bool {
    !matches!(acao_de(passo), Some("api" | "guardar" | "resposta" | "usar") | None)
}
/// "POST usuario:/auth" vira (POST, Some(usuario), /auth).
pub fn ler_rota(api: &str) -> Option<(&str, Option<&str>, &str)> {
    let m = ROTA.captures(api)?;
    Some((m.get(1)?.as_str(), m.get(2).map(|x| x.as_str()), m.get(3)?.as_str()))
}
pub fn rota_ok(v: &Value) -> bool {
    v.as_str().is_some_and(|r| r.starts_with('/') && !r.starts_with("//"))
}

fn status_valido(v: &Value) -> bool {
    let um = |x: &Value| x.as_u64().is_some_and(|n| (100..=599).contains(&n));
    um(v) || v.as_array().is_some_and(|l| !l.is_empty() && l.iter().all(um))
}

fn validar_checas(o: &Map<String, Value>, local: &str) -> Res<()> {
    if let Some(s) = o.get("status")
        && !status_valido(s)
    {
        return uso(format!("{local}: status recebe um código HTTP (como 200) ou lista deles"));
    }
    if let Some(e) = o.get("em")
        && e.as_str().is_none_or(|s| s.trim().is_empty())
    {
        return uso(format!("{local}: em recebe o caminho no JSON, como \"dados.itens\""));
    }
    if let Some(q) = o.get("quantidade")
        && q.as_u64().is_none()
    {
        return uso(format!("{local}: quantidade recebe um número inteiro"));
    }
    if let Some(ord) = o.get("ordem")
        && ord.as_str().is_none_or(|s| s.trim_start_matches('-').trim().is_empty())
    {
        return uso(format!("{local}: ordem recebe o nome do campo, como \"nome\" ou \"-valor\""));
    }
    if let Some(c) = o.get("cabecalhos_recebidos")
        && c.as_object().is_none_or(Map::is_empty)
    {
        return uso(format!("{local}: cabecalhos_recebidos recebe {{Nome: valor}}"));
    }
    Ok(())
}

pub fn validar_passos(passos: Option<&Value>, onde: &str, conferindo: bool) -> Res<()> {
    let Some(passos) = passos.and_then(Value::as_array) else { return uso(format!("{onde}: precisa ser uma lista de passos")) };
    for (i, p) in passos.iter().enumerate() {
        let local = format!("{onde} passo {}", i + 1);
        let Some(acao) = acao_de(p) else {
            let mut todas = ACOES.to_vec();
            if conferindo {
                todas.extend(CONFERENCIAS);
            }
            return uso(format!("{local}: ação desconhecida. Use {}", todas.join(", ")));
        };
        if !conferindo && CONFERENCIAS.contains(&acao) {
            return uso(format!("{local}: \"{acao}\" só vale em entao"));
        }
        let o = p.as_object().unwrap();
        if let Some(k) = o.keys().find(|k| *k != acao && !(acao == "api" && DA_API.contains(&k.as_str())) && !(acao == "usar" && *k == "como")) {
            return uso(format!("{local}: \"{k}\" não combina com \"{acao}\""));
        }
        let v = &o[acao];
        match acao {
            "abrir" if !rota_ok(v) => return uso(format!("{local}: abrir recebe uma rota, como /carros")),
            "clicar" | "marcar" | "ver" | "nao_ver" | "barrado" | "usar" if v.as_str().is_none_or(|s| s.trim().is_empty()) => {
                return uso(format!("{local}: {acao} recebe um texto"));
            }
            "preencher" | "escolher" | "guardar" | "valor" if v.as_object().is_none_or(Map::is_empty) => return uso(format!("{local}: {acao} recebe {{nome: valor}}")),
            "api" => {
                if v.as_str().and_then(ler_rota).is_none() {
                    return uso(format!("{local}: api é \"METODO /rota\""));
                }
                if conferindo && !CHECA.iter().any(|k| o.contains_key(*k)) {
                    return uso(format!("{local}: diga o que conferir ({})", CHECA.join(", ")));
                }
                if o.contains_key("corpo") && o.contains_key("formulario") {
                    return uso(format!("{local}: use corpo ou formulario, não os dois"));
                }
                if let Some(f) = o.get("formulario")
                    && f.as_object().is_none_or(Map::is_empty)
                {
                    return uso(format!("{local}: formulario recebe {{campo: valor}}"));
                }
                if let Some(c) = o.get("cabecalhos")
                    && c.as_object().is_none_or(Map::is_empty)
                {
                    return uso(format!("{local}: cabecalhos recebe {{Nome: valor}}"));
                }
                if let Some(a) = o.get("ate") {
                    if !v.as_str().unwrap().starts_with("GET ") {
                        return uso(format!("{local}: ate só vale com GET"));
                    }
                    if !a.as_f64().is_some_and(|n| n > 0.0 && n.is_finite()) {
                        return uso(format!("{local}: ate recebe os segundos para esperar"));
                    }
                }
                validar_checas(o, &local)?;
            }
            "resposta" => {
                let Some(r) = v.as_object().filter(|r| CHECA.iter().any(|k| r.contains_key(*k))) else {
                    return uso(format!("{local}: resposta precisa de {}", CHECA.join(" ou ")));
                };
                if let Some(k) = r.keys().find(|k| *k != "em" && !CHECA.contains(&k.as_str())) {
                    return uso(format!("{local}: \"{k}\" não existe em resposta"));
                }
                validar_checas(r, &local)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// O que a pessoa escreveu no prova.yaml também tem passos, e o erro precisa dizer que é lá.
fn validar_config(cfg: &Cfg) -> Res<()> {
    if !cfg.login.is_empty() {
        // No login, `ver` serve para esperar a tela de dentro aparecer; o resto são ações.
        for (i, p) in cfg.login.iter().enumerate() {
            validar_passos(Some(&Value::Array(vec![p.clone()])), "prova.yaml login", p.get("ver").is_some()).map_err(|e| Erro { msg: e.msg.replacen("passo 1", &format!("passo {}", i + 1), 1), ..e })?;
        }
    }
    fn fundo(nome: &str, cfg: &Cfg, nivel: u8) -> Res<()> {
        let Some(b) = cfg.blocos.get(nome) else { return uso(format!("prova.yaml: o bloco {nome} não existe")) };
        if nivel >= FUNDO {
            return uso(format!("prova.yaml: o bloco {nome} chama a si mesmo"));
        }
        passos_do_bloco(b).iter().filter_map(|p| p["usar"].as_str()).try_for_each(|n| fundo(n, cfg, nivel + 1))
    }
    for (nome, b) in &cfg.blocos {
        validar_passos(Some(&Value::Array(passos_do_bloco(b).to_vec())), &format!("prova.yaml bloco {nome}"), false)?;
        fundo(nome, cfg, 0)?;
    }
    Ok(())
}

/// Só o que chegou agora: `apagar` não é cenário.
pub fn validar_envio(novos: &[Value]) -> Res<()> {
    for n in novos.iter().filter(|n| n.get("apagar").is_some()) {
        if n["apagar"] != true || !n["regra"].is_string() || n.as_object().is_none_or(|o| o.keys().any(|k| !["regra", "cenario", "apagar"].contains(&k.as_str()))) {
            return uso("para apagar um cenário: {regra, cenario, apagar:true}");
        }
    }
    Ok(())
}

pub fn validar(cenarios: &[Value], regras: &[Regra], modulos: &Modulos, cfg: &Cfg) -> Res<()> {
    validar_config(cfg)?;
    let mut vistos: std::collections::HashSet<(&str, &str)> = Default::default();
    for c in cenarios {
        let regra = c["regra"].as_str().unwrap_or("(sem regra)");
        if !regras.iter().any(|r| r.id == regra) {
            return uso(format!("regra {regra} não existe no documento"));
        }
        if let Some(m) = c.get("manual") {
            if m.as_str().is_none_or(|t| t.trim().is_empty()) || ["quando", "entao", "dado"].iter().any(|k| c.get(*k).is_some()) {
                return uso(format!("{regra}: manual recebe o motivo e não tem passos"));
            }
            continue;
        }
        let Some(nome) = c["cenario"].as_str().filter(|n| !n.trim().is_empty()) else { return uso(format!("{regra}: falta o nome do cenario")) };
        let onde = format!("{regra} \"{nome}\"");
        if !vistos.insert((regra, nome)) {
            return uso(format!("{onde}: já existe um cenário com esse nome nesta regra"));
        }
        let o = c.as_object().unwrap();
        let do_cenario: Vec<_> = modulos.iter().filter(|m| o.contains_key(m.nome())).collect();
        if let Some(k) = o.keys().find(|k| !CAMPOS.contains(&k.as_str()) && !modulos.iter().any(|m| m.nome() == **k)) {
            return uso(format!("{onde}: \"{k}\" não existe. Módulos: {}", modulos.iter().map(|m| m.nome()).collect::<Vec<_>>().join(", ")));
        }
        if do_cenario.len() + o.contains_key("quando") as usize != 1 {
            return uso(format!("{onde}: use quando ou um módulo, só um dos dois"));
        }
        if o.contains_key("dado") {
            validar_passos(o.get("dado"), &format!("{onde} dado"), false)?;
        }
        match do_cenario.first() {
            Some(m) => m.validar(&c[m.nome()]).or_else(|e| uso(format!("{onde}: {}: {}", m.nome(), e.msg)))?,
            None => validar_passos(o.get("quando"), &format!("{onde} quando"), false)?,
        }
        if do_cenario.is_empty() || o.contains_key("entao") {
            validar_passos(o.get("entao"), &format!("{onde} entao"), true)?;
            // nao_ver sozinho passaria até com a página em branco.
            if !lista(c, "entao").iter().any(|p| matches!(acao_de(p), Some("ver" | "valor" | "barrado" | "resposta" | "api"))) {
                return uso(format!("{onde}: entao precisa conferir algo que aparece, não só nao_ver"));
            }
        }
        let todos = || ["dado", "quando", "entao"].into_iter().flat_map(|k| lista(c, k));
        for p in todos() {
            if let Some(b) = p["usar"].as_str().filter(|b| !cfg.blocos.contains_key(*b)) {
                return uso(format!("{onde}: o bloco {b} não existe no prova.yaml"));
            }
            if let Some(a) = p["api"].as_str().and_then(ler_rota).and_then(|r| r.1).filter(|a| !cfg.apis.contains_key(*a)) {
                return uso(format!("{onde}: a api {a} não existe no prova.yaml"));
            }
        }
        if cfg.tela.is_none() && (do_cenario.iter().any(|m| m.usa_tela()) || todos().any(usa_tela)) {
            return uso(format!("{onde}: usa tela, mas o prova.yaml não tem `tela`"));
        }
    }
    Ok(())
}

fn digitos(n: usize) -> Vec<u32> {
    (0..n).map(|_| fastrand::u32(0..10)).collect()
}
/// CPF e CNPJ fictícios, com dígito verificador certo.
fn documento(mut n: Vec<u32>, pesos: &[&[u32]]) -> String {
    for p in pesos {
        let resto = n.iter().zip(*p).map(|(d, p)| d * p).sum::<u32>() % 11;
        n.push(if resto < 2 { 0 } else { 11 - resto });
    }
    n.iter().filter_map(|d| char::from_digit(*d, 10)).collect()
}
fn cpf() -> String {
    documento(digitos(9), &[&[10, 9, 8, 7, 6, 5, 4, 3, 2], &[11, 10, 9, 8, 7, 6, 5, 4, 3, 2]])
}
fn cnpj() -> String {
    let mut n = digitos(8);
    n.extend([0, 0, 0, 1]);
    documento(n, &[&[5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2], &[6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2]])
}
fn data(dias: i64) -> String {
    (chrono::Local::now() + chrono::TimeDelta::days(dias)).format("%Y-%m-%d").to_string()
}

fn gerar(modelo: &str) -> String {
    static MARCA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(cpf|cnpj|cpf-mascara|cnpj-mascara|mes|hoje([+-]\d{1,5})?)>").unwrap());
    // O @ de um e-mail (ana@lab.test) fica como está; os outros viram letra.
    static EMAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^@[\w#-]+(\.[\w#-]+)*\.[a-z]{2}").unwrap());
    let t = MARCA.replace_all(modelo, |m: &regex::Captures| match &m[1] {
        "cpf" => cpf(),
        "cnpj" => cnpj(),
        "cpf-mascara" => {
            let c = cpf();
            format!("{}.{}.{}-{}", &c[..3], &c[3..6], &c[6..9], &c[9..])
        }
        "cnpj-mascara" => {
            let c = cnpj();
            format!("{}.{}.{}/{}-{}", &c[..2], &c[2..5], &c[5..8], &c[8..12], &c[12..])
        }
        "mes" => data(0)[..7].to_string(),
        _ => data(m.get(2).and_then(|d| d.as_str().trim_start_matches('+').parse().ok()).unwrap_or(0)),
    });
    let mut s = String::with_capacity(t.len());
    for (i, c) in t.char_indices() {
        s.push(match c {
            '@' if !EMAIL.is_match(&t[i..]) => *fastrand::choice(b"ABCDEFGHJKLMNPRSTUVWXYZ").unwrap() as char,
            '#' => fastrand::digit(10),
            c => c,
        });
    }
    s
}
pub type Vars = Map<String, Value>;
pub fn gerar_dados(dados: Option<&Value>) -> Vars {
    dados.and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), Value::String(gerar(&texto(v))))).collect()).unwrap_or_default()
}

pub fn preencher(v: &Value, vars: &Vars) -> Res<Value> {
    static VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{(\w+)\}\}").unwrap());
    let valor = |nome: &str| vars.get(nome).cloned().ok_or_else(|| Erro { uso: true, msg: format!("variável {{{{{nome}}}}} não existe") });
    let trocar = |s: &str| -> Res<String> {
        let (mut saida, mut fim) = (String::new(), 0);
        for m in VAR.captures_iter(s) {
            let tudo = m.get(0).unwrap();
            saida += &s[fim..tudo.start()];
            saida += &texto(&valor(&m[1])?);
            fim = tudo.end();
        }
        Ok(saida + &s[fim..])
    };
    Ok(match v {
        Value::String(s) => match VAR.captures(s) {
            // Sozinha, a variável mantém o tipo: {{id}} continua número.
            Some(m) if m[0].len() == s.len() => valor(&m[1])?,
            Some(_) => Value::String(trocar(s)?),
            None => v.clone(),
        },
        Value::Array(l) => Value::Array(l.iter().map(|x| preencher(x, vars)).collect::<Res<_>>()?),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| Ok((trocar(k)?, preencher(x, vars)?))).collect::<Res<_>>()?),
        outro => outro.clone(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    #[test]
    fn dados_gerados() {
        for _ in 0..50 {
            let n: Vec<u32> = cpf().chars().map(|c| c.to_digit(10).unwrap()).collect();
            for t in [9, 10] {
                let s: u32 = n[..t].iter().enumerate().map(|(i, d)| d * (t as u32 + 1 - i as u32)).sum();
                assert_eq!(n[t], s * 10 % 11 % 10);
            }
        }
        let casa = |m: &str, p: &str| {
            let g = gerar(m);
            assert!(Regex::new(p).unwrap().is_match(&g), "{m} deu {g}")
        };
        casa("ana-##@lab.test", r"^ana-\d\d@lab\.test$");
        casa("@@@#@##", r"^[A-Z]{3}\d[A-Z]\d\d$");
        casa("<cnpj-mascara>", r"^\d\d\.\d{3}\.\d{3}/0001-\d\d$");
        casa("<hoje-1>", r"^\d{4}-\d\d-\d\d$");
        assert_eq!(gerar("<hoje>"), data(0));
    }
    #[test]
    fn variavel_sozinha_mantem_o_tipo() {
        let vars = json!({"id": 7, "n": "x"});
        let v = preencher(&json!({"a": "{{id}}", "b": "/c/{{id}}/{{n}}"}), vars.as_object().unwrap()).unwrap();
        assert_eq!(v, json!({"a": 7, "b": "/c/7/x"}));
        assert!(preencher(&json!("{{nada}}"), &Vars::new()).is_err());
    }
    #[test]
    fn rotas() {
        assert_eq!(ler_rota("POST usuario:/auth"), Some(("POST", Some("usuario"), "/auth")));
        assert_eq!(ler_rota("GET /"), Some(("GET", None, "/")));
        assert!(ler_rota("GET //fora.com").is_none() && ler_rota("GET http://fora").is_none());
    }
}
