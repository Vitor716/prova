//! Chamadas HTTP e os cookies, que são os mesmos da tela.
use crate::base::*;
use crate::conferencia::Resposta;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{ErrorKind, Read};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};
use ureq::http::{Request, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

pub const MUDO: &str = "não respondeu a tempo";
const MAXIMO: u64 = 64 * 1024 * 1024;

/// Um pedido já com endereço completo, login e cabeçalhos.
#[derive(Clone)]
pub struct Pedido {
    pub api: String,
    pub metodo: String,
    pub url: String,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Option<Vec<u8>>,
}

pub fn agente(limite: Duration, conexoes: usize) -> ureq::Agent {
    #[allow(deprecated)] // serve bem aqui e compila sem ferramenta extra
    let _ = rustls::crypto::ring::default_provider().install_default();
    let c = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(limite))
        .max_idle_connections(conexoes)
        .max_idle_connections_per_host(conexoes)
        .proxy(None)
        .user_agent(concat!("prova/", env!("CARGO_PKG_VERSION")))
        .accept_encoding("gzip, deflate, br")
        .allow_non_standard_methods(true)
        // Vale também o certificado que a empresa instalou na máquina.
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build();
    ureq::Agent::with_parts(c, DefaultConnector::default(), Endereco)
}

/// O endereço que respondeu para cada nome. `localhost` são dois, e no Windows tentar o errado custa 2 segundos.
static RESPONDEU: LazyLock<Mutex<HashMap<(String, u16), SocketAddr>>> = LazyLock::new(Default::default);

#[derive(Debug)]
struct Endereco;
impl Resolver for Endereco {
    fn resolve(&self, uri: &Uri, config: &ureq::config::Config, limite: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        if let Some(a) = onde(uri).and_then(|k| RESPONDEU.lock().unwrap().get(&k).copied()) {
            let mut l = self.empty();
            l.push(a);
            return Ok(l);
        }
        DefaultResolver::default().resolve(uri, config, limite)
    }
}
fn onde(u: &Uri) -> Option<(String, u16)> {
    let porta = u.port_u16().unwrap_or(if u.scheme_str() == Some("https") { 443 } else { 80 });
    Some((u.host()?.trim_matches(['[', ']']).to_lowercase(), porta))
}

pub fn enviar(agente: &ureq::Agent, p: &Pedido) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let mut b = Request::builder().method(p.metodo.as_str()).uri(p.url.as_str());
    for (k, v) in &p.cabecalhos {
        b = b.header(k, v);
    }
    match &p.corpo {
        Some(c) => agente.run(b.body(c.as_slice())?),
        None => agente.run(b.body(())?),
    }
}

pub fn chamar(agente: &ureq::Agent, p: &Pedido) -> Res<Resposta> {
    let erro = |e: ureq::Error| falha(explicar(&e, &p.url));
    let mut r = enviar(agente, p).map_err(erro)?;
    let cabecalhos: Vec<(String, String)> = r.headers().iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    let mut bytes = r.body_mut().with_config().limit(MAXIMO).read_to_vec().map_err(erro)?;
    if cabecalhos.iter().any(|(k, v)| k == "content-encoding" && v.eq_ignore_ascii_case("deflate")) {
        let mut saida = vec![];
        // Na prática "deflate" vem com ou sem o envelope zlib.
        if flate2::read::ZlibDecoder::new(&bytes[..]).take(MAXIMO).read_to_end(&mut saida).is_err() {
            saida.clear();
            let _ = flate2::read::DeflateDecoder::new(&bytes[..]).take(MAXIMO).read_to_end(&mut saida);
        }
        bytes = saida;
    }
    let texto = String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let json = serde_json::from_str(texto.trim_start_matches('\u{feff}')).ok();
    Ok(Resposta { api: p.api.clone(), status: r.status().as_u16(), texto, json, cabecalhos })
}

pub fn raiz_do_erro(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => MUDO.into(),
        ureq::Error::HostNotFound => "endereço não existe".into(),
        ureq::Error::ConnectionFailed => "conexão recusada".into(),
        ureq::Error::BodyExceedsLimit(_) => "resposta maior que 64 MB".into(),
        ureq::Error::Io(x) => match x.kind() {
            ErrorKind::ConnectionRefused => "conexão recusada".into(),
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::UnexpectedEof => "a aplicação fechou a conexão no meio".into(),
            ErrorKind::TimedOut | ErrorKind::WouldBlock => MUDO.into(),
            _ => x.to_string(),
        },
        x => x.to_string(),
    }
}
fn explicar(e: &ureq::Error, url: &str) -> String {
    format!("{}: {}", curto(url, 120), raiz_do_erro(e))
}

/// Sem a aplicação no ar, todo cenário falharia pelo mesmo motivo. Melhor dizer isso uma vez só.
pub fn esta_no_ar(url: &str) -> bool {
    let Some(k) = url.parse::<Uri>().ok().as_ref().and_then(onde) else { return false };
    let Ok(alvos) = (k.0.as_str(), k.1).to_socket_addrs() else { return false };
    let (tx, rx) = std::sync::mpsc::channel();
    for a in alvos {
        let tx = tx.clone();
        std::thread::spawn(move || TcpStream::connect_timeout(&a, Duration::from_secs(5)).is_ok().then(|| tx.send(a)));
    }
    drop(tx);
    let achado = rx.recv().ok();
    let mut l = RESPONDEU.lock().unwrap();
    match achado {
        Some(a) => drop(l.insert(k, a)),
        None => drop(l.remove(&k)),
    }
    achado.is_some()
}

/// Cookies no mesmo formato do Chrome, para ir e voltar da tela sem conversão.
#[derive(Clone, Default)]
pub struct Cookies(pub Vec<Value>);

impl Cookies {
    pub fn guardar(&mut self, url: &str, cabecalhos: &[(String, String)]) -> bool {
        let Ok(u) = url.parse::<Uri>() else { return false };
        let host = u.host().unwrap_or("").to_lowercase();
        let mut mudou = false;
        for (_, linha) in cabecalhos.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")) {
            let mut partes = linha.split(';').map(str::trim);
            let Some((nome, valor)) = partes.next().and_then(|p| p.split_once('=')) else { continue };
            let padrao = u.path().rsplit_once('/').map_or("/", |(p, _)| if p.is_empty() { "/" } else { p }).to_string();
            let mut c = json!({"name": nome.trim(), "value": valor.trim(), "domain": host, "path": padrao});
            let mut vencido = false;
            for p in partes {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                match k.trim().to_lowercase().as_str() {
                    "path" if v.starts_with('/') => c["path"] = v.into(),
                    "domain" if !v.is_empty() => {
                        let d = v.trim_start_matches('.').to_lowercase();
                        if host == d || host.ends_with(&format!(".{d}")) {
                            c["domain"] = format!(".{d}").into();
                        }
                    }
                    "secure" => c["secure"] = true.into(),
                    "httponly" => c["httpOnly"] = true.into(),
                    "samesite" => {
                        if let Some(s) = ["Strict", "Lax", "None"].iter().find(|s| s.eq_ignore_ascii_case(v)) {
                            c["sameSite"] = (*s).into();
                        }
                    }
                    "max-age" => vencido = v.trim().parse::<i64>().is_ok_and(|n| n <= 0),
                    "expires" => vencido |= httpdate::parse_http_date(v).is_ok_and(|t| t <= SystemTime::now()),
                    _ => {}
                }
            }
            self.0.retain(|x| ["name", "domain", "path"].iter().any(|k| x[*k] != c[*k]));
            if !vencido {
                self.0.push(c);
            }
            mudou = true;
        }
        mudou
    }

    pub fn para(&self, url: &str) -> Option<String> {
        let u = url.parse::<Uri>().ok()?;
        let (host, rota) = (u.host()?.to_lowercase(), u.path());
        let seguro = u.scheme_str() == Some("https") || host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1";
        let vale = |c: &&Value| {
            let (d, p) = (c["domain"].as_str().unwrap_or(""), c["path"].as_str().unwrap_or("/"));
            let dominio = d.strip_prefix('.').map_or(host == d, |d| host == d || host.ends_with(&format!(".{d}")));
            let caminho = rota == p || rota.starts_with(p) && (p.ends_with('/') || rota[p.len()..].starts_with('/'));
            dominio && caminho && (c["secure"] != true || seguro)
        };
        let l: Vec<String> = self.0.iter().filter(vale).map(|c| format!("{}={}", c["name"].as_str().unwrap_or(""), c["value"].as_str().unwrap_or(""))).collect();
        (!l.is_empty()).then(|| l.join("; "))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cookies_respeitam_dominio_caminho_e_validade() {
        let mut c = Cookies::default();
        let s = |v: &str| vec![("set-cookie".to_string(), v.to_string())];
        c.guardar("http://app.lab.test/login", &s("a=1; Path=/; HttpOnly"));
        c.guardar("http://app.lab.test/login", &s("b=2; Path=/admin; Domain=lab.test"));
        assert_eq!(c.para("http://app.lab.test/x").unwrap(), "a=1");
        assert_eq!(c.para("http://app.lab.test/admin/y").unwrap(), "a=1; b=2");
        assert_eq!(c.para("http://outro.lab.test/admin").unwrap(), "b=2");
        assert_eq!(c.para("http://app.lab.test/administrador"), Some("a=1".into()));
        assert_eq!(c.para("http://lab.teste/"), None);
        c.guardar("http://app.lab.test/sair", &s("a=; Path=/; Max-Age=0"));
        assert_eq!(c.para("http://app.lab.test/x"), None);
    }
}
