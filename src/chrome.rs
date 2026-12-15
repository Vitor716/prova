//! Conversa direto com o Chrome ou o Edge já instalado, pelo protocolo de depuração dele.
//! Sem Node e sem driver no meio: um processo, uma conexão local e uma linha de leitura.
use crate::base::*;
use base64::Engine;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("pagina.js");
pub const NAVEGACAO: Duration = Duration::from_secs(30);

/// Com PROVA_TRACO=1, mostra quanto o navegador levou em cada pedido.
static TRACO: LazyLock<bool> = LazyLock::new(|| std::env::var_os("PROVA_TRACO").is_some());

// ---------- conexão ----------

type Retorno = Result<Value, String>;

#[derive(Default)]
struct Situacao {
    quadro: String,
    documento: String,
    carregado: String,
    carregando: bool,
    /// Só crescem; servem para saber se algo começou depois de uma ação.
    pedidas: u64,
    iniciadas: u64,
    pedidos: HashMap<String, (u64, bool)>,
    contagem: u64,
    ultimo_fim: Option<Instant>,
    janelas: Vec<String>,
    /// O que o servidor devolveu para a página aberta.
    status: u64,
    caiu: bool,
}
#[derive(Default)]
struct Estado(Mutex<Situacao>, Condvar);

struct Conexao {
    saida: Mutex<TcpStream>,
    esperando: Mutex<HashMap<u64, (String, SyncSender<Retorno>)>>,
    abas: Mutex<HashMap<String, Arc<Estado>>>,
    numero: AtomicU64,
    viva: AtomicBool,
}

impl Conexao {
    fn abrir(porta: u16, rota: &str) -> std::io::Result<Arc<Conexao>> {
        let mut s = TcpStream::connect(("127.0.0.1", porta))?;
        s.set_nodelay(true)?;
        write!(s, "GET {rota} HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: cHJvdmEtcHJvdmEtcHJvdg==\r\nSec-WebSocket-Version: 13\r\n\r\n")?;
        let mut leitor = BufReader::with_capacity(1 << 16, s.try_clone()?);
        let mut linha = String::new();
        leitor.read_line(&mut linha)?;
        if !linha.contains(" 101 ") {
            return Err(std::io::Error::other(linha.trim().to_string()));
        }
        while linha.trim() != "" {
            linha.clear();
            leitor.read_line(&mut linha)?;
        }
        let c = Arc::new(Conexao { saida: Mutex::new(s), esperando: Default::default(), abas: Default::default(), numero: AtomicU64::new(1), viva: AtomicBool::new(true) });
        let deste = c.clone();
        std::thread::spawn(move || {
            while let Ok(m) = ler_mensagem(&mut leitor) {
                if let Ok(v) = serde_json::from_slice::<Value>(&m) {
                    deste.receber(v);
                }
            }
            deste.viva.store(false, Ordering::SeqCst);
            deste.esperando.lock().unwrap().clear();
            for a in deste.abas.lock().unwrap().values() {
                a.0.lock().unwrap().caiu = true;
                a.1.notify_all();
            }
        });
        Ok(c)
    }

    /// Um quadro de texto do cliente. A máscara é obrigatória no protocolo, mas pode ser zero.
    fn enviar(&self, texto: &[u8]) -> std::io::Result<()> {
        let mut q = Vec::with_capacity(texto.len() + 14);
        q.push(0x81);
        match texto.len() {
            n if n < 126 => q.push(0x80 | n as u8),
            n if n < 65536 => {
                q.push(0x80 | 126);
                q.extend((n as u16).to_be_bytes());
            }
            n => {
                q.push(0x80 | 127);
                q.extend((n as u64).to_be_bytes());
            }
        }
        q.extend([0; 4]);
        q.extend(texto);
        self.saida.lock().unwrap().write_all(&q)
    }

    /// Manda sem esperar a resposta.
    fn mandar(&self, sessao: &str, metodo: &str, params: Value) -> Result<u64, String> {
        let id = self.numero.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = self.mandar_com(id, sessao, metodo, params) {
            self.esperando.lock().unwrap().remove(&id);
            return Err(e);
        }
        Ok(id)
    }
    fn mandar_com(&self, id: u64, sessao: &str, metodo: &str, params: Value) -> Result<(), String> {
        let mut m = json!({"id": id, "method": metodo, "params": params});
        if !sessao.is_empty() {
            m["sessionId"] = sessao.into();
        }
        self.enviar(m.to_string().as_bytes()).map_err(|_| FECHOU.to_string())
    }

    fn pedir(&self, sessao: &str, metodo: &str, params: Value, limite: Duration) -> Retorno {
        if !*TRACO {
            return self.esperar(sessao, metodo, params, limite);
        }
        let (inicio, oque) = (Instant::now(), curto(params["expression"].as_str().or(params["url"].as_str()).unwrap_or(""), 60));
        let r = self.esperar(sessao, metodo, params, limite);
        eprintln!("{:>7.1} ms  {metodo} {}", inicio.elapsed().as_secs_f64() * 1000.0, espacos(&oque));
        r
    }
    fn esperar(&self, sessao: &str, metodo: &str, params: Value, limite: Duration) -> Retorno {
        let id = self.numero.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = sync_channel(1);
        self.esperando.lock().unwrap().insert(id, (sessao.to_string(), tx));
        if !self.viva.load(Ordering::SeqCst) {
            self.esperando.lock().unwrap().remove(&id);
            return Err(FECHOU.into());
        }
        if let Err(e) = self.mandar_com(id, sessao, metodo, params) {
            self.esperando.lock().unwrap().remove(&id);
            return Err(e);
        }
        match rx.recv_timeout(limite) {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(FECHOU.into()),
            Err(_) => {
                self.esperando.lock().unwrap().remove(&id);
                Err(format!("{TRAVOU} ({metodo})"))
            }
        }
    }

    fn receber(&self, mut m: Value) {
        if let Some(id) = m["id"].as_u64() {
            if let Some((_, tx)) = self.esperando.lock().unwrap().remove(&id) {
                let r = match m["error"]["message"].as_str() {
                    Some(e) => Err(e.to_string()),
                    None => Ok(m["result"].take()),
                };
                let _ = tx.send(r);
            }
            return;
        }
        let sessao = m["sessionId"].as_str().unwrap_or("");
        let Some(aba) = self.abas.lock().unwrap().get(sessao).cloned() else { return };
        let p = &m["params"];
        let t = |k: &str| p[k].as_str().unwrap_or("");
        let mut s = aba.0.lock().unwrap();
        let meu = |s: &Situacao| p["frameId"].as_str() == Some(&s.quadro);
        match m["method"].as_str().unwrap_or("") {
            "Page.lifecycleEvent" if t("name") == "load" && meu(&s) => s.carregado = t("loaderId").into(),
            "Page.frameNavigated" if p["frame"]["id"].as_str() == Some(&s.quadro) => s.documento = p["frame"]["loaderId"].as_str().unwrap_or("").into(),
            "Page.frameRequestedNavigation" if meu(&s) && matches!(t("disposition"), "" | "currentTab") => s.pedidas += 1,
            "Page.frameStartedLoading" if meu(&s) => {
                s.carregando = true;
                s.iniciadas += 1;
            }
            "Page.frameStoppedLoading" if meu(&s) => s.carregando = false,
            "Network.requestWillBeSent" => {
                s.contagem += 1;
                let (n, dados) = (s.contagem, matches!(t("type"), "XHR" | "Fetch"));
                // Canal que fica aberto de propósito nunca termina.
                if t("type") != "EventSource" {
                    s.pedidos.insert(t("requestId").into(), (n, dados));
                }
            }
            "Network.responseReceived" if t("type") == "Document" && meu(&s) => s.status = p["response"]["status"].as_u64().unwrap_or(0),
            "Network.loadingFinished" | "Network.loadingFailed" => {
                s.pedidos.remove(t("requestId"));
                s.ultimo_fim = Some(Instant::now());
            }
            "Page.javascriptDialogOpening" => {
                s.janelas.push(t("message").into());
                // Como a pessoa que fecha o aviso sem confirmar.
                let aceitar = t("type") == "alert" || t("type") == "beforeunload";
                let _ = self.mandar(sessao, "Page.handleJavaScriptDialog", json!({ "accept": aceitar }));
            }
            "Inspector.targetCrashed" => {
                s.caiu = true;
                self.esperando.lock().unwrap().retain(|_, (x, _)| x != sessao);
            }
            _ => return,
        }
        aba.1.notify_all();
    }
}

pub const FECHOU: &str = "o navegador fechou no meio";
const TRAVOU: &str = "o navegador não respondeu";

fn ler_mensagem(r: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut tudo = vec![];
    loop {
        let mut c = [0u8; 2];
        r.read_exact(&mut c)?;
        let mut n = (c[1] & 0x7f) as u64;
        if n == 126 {
            let mut b = [0; 2];
            r.read_exact(&mut b)?;
            n = u16::from_be_bytes(b) as u64;
        } else if n == 127 {
            let mut b = [0; 8];
            r.read_exact(&mut b)?;
            n = u64::from_be_bytes(b);
        }
        match c[0] & 0x0f {
            8 => return Err(std::io::ErrorKind::ConnectionAborted.into()),
            0..=2 => {
                let lidos = r.take(n).read_to_end(&mut tudo)?;
                if (lidos as u64) < n {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
                if c[0] & 0x80 != 0 {
                    return Ok(tudo);
                }
            }
            _ => {
                std::io::copy(&mut r.take(n), &mut std::io::sink())?;
            }
        }
    }
}

// ---------- processo ----------

pub struct Chrome {
    conexao: Arc<Conexao>,
    filho: Mutex<Child>,
    agente: String,
    _trava: std::fs::File,
    _guardiao: Guardiao,
    #[cfg(windows)]
    _grupo: Grupo,
}

fn executaveis(pedido: Option<&str>) -> Res<Vec<PathBuf>> {
    if let Some(p) = pedido.filter(|p| p.contains(['/', '\\'])) {
        return Ok(vec![p.into()]);
    }
    let canais: &[&str] = match pedido {
        None => &["chrome", "msedge", "chromium"],
        Some("chrome") => &["chrome"],
        Some("msedge" | "edge") => &["msedge"],
        Some("chromium") => &["chromium"],
        Some(x) => return uso(format!("navegador \"{x}\" não existe. Use chrome, msedge, chromium ou o caminho do programa")),
    };
    let mut l: Vec<PathBuf> = vec![];
    for c in canais {
        if cfg!(windows) {
            let resto = match *c {
                "chrome" => r"Google\Chrome\Application\chrome.exe",
                "msedge" => r"Microsoft\Edge\Application\msedge.exe",
                _ => r"Chromium\Application\chrome.exe",
            };
            l.extend(["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(|p| Path::new(&p).join(resto)));
        } else if cfg!(target_os = "macos") {
            let nome = match *c {
                "chrome" => "Google Chrome",
                "msedge" => "Microsoft Edge",
                _ => "Chromium",
            };
            l.push(format!("/Applications/{nome}.app/Contents/MacOS/{nome}").into());
        } else {
            let nomes: &[&str] = match *c {
                "chrome" => &["google-chrome", "google-chrome-stable", "chrome"],
                "msedge" => &["microsoft-edge", "microsoft-edge-stable"],
                _ => &["chromium", "chromium-browser"],
            };
            let pastas: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
            l.extend(nomes.iter().flat_map(|n| pastas.iter().map(move |p| p.join(n))));
        }
    }
    Ok(l.into_iter().filter(|p| p.is_file()).collect())
}

impl Chrome {
    pub fn abrir(pedido: Option<&str>, visivel: bool) -> Res<Chrome> {
        let mut ultimo = String::new();
        for exe in executaveis(pedido)? {
            // A segunda tentativa usa outra pasta, para o caso de a primeira ainda estar presa.
            for _ in 0..2 {
                match Self::iniciar(&exe, visivel) {
                    Ok(c) => return Ok(c),
                    Err(e) => ultimo = e,
                }
            }
        }
        uso(format!("não consegui abrir o navegador{}. Instale o Chrome ou o Edge, ou diga o caminho em `navegador` no prova.yaml", if ultimo.is_empty() { String::new() } else { format!(" ({ultimo})") }))
    }

    fn iniciar(exe: &Path, visivel: bool) -> Result<Chrome, String> {
        let (pasta, trava) = perfil().map_err(|e| e.to_string())?;
        let mut c = Command::new(exe);
        c.args([
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--no-service-autorun",
            "--disable-background-networking",
            "--disable-back-forward-cache",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-breakpad",
            "--disable-client-side-phishing-detection",
            "--disable-component-extensions-with-background-pages",
            "--disable-component-update",
            "--disable-default-apps",
            "--disable-dev-shm-usage",
            "--disable-extensions",
            "--disable-field-trial-config",
            // Desenhar pela placa de vídeo faz cada print esperar até 1 s em páginas com animação.
            "--disable-gpu",
            "--disable-hang-monitor",
            "--disable-ipc-flooding-protection",
            "--disable-popup-blocking",
            "--disable-prompt-on-repost",
            "--disable-search-engine-choice-screen",
            "--disable-sync",
            "--disable-features=Translate,MediaRouter,OptimizationHints,AcceptCHFrame,HttpsUpgrades,PaintHolding,GlobalMediaControls,DestroyProfileOnBrowserClose",
            "--force-color-profile=srgb",
            "--metrics-recording-only",
            "--mute-audio",
            "--password-store=basic",
            "--use-mock-keychain",
        ]);
        c.arg(format!("--user-data-dir={}", pasta.display()));
        if !visivel {
            c.args(["--headless=new", "--hide-scrollbars"]);
        }
        if std::env::var_os("PROVA_SEM_SANDBOX").is_some_and(|v| !v.is_empty()) {
            c.arg("--no-sandbox");
        }
        c.arg("about:blank").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(target_os = "linux")]
        unsafe {
            use std::os::unix::process::CommandExt;
            c.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
        let (mut filho, guardiao) = nascer(c).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let grupo = Grupo::com(&filho);
        let (tx, rx) = sync_channel(1);
        let saida = filho.stderr.take().unwrap();
        std::thread::spawn(move || {
            for linha in BufReader::new(saida).lines().map_while(Result::ok) {
                if let Some(u) = linha.strip_prefix("DevTools listening on ws://") {
                    let _ = tx.try_send(u.to_string());
                }
            }
        });
        let desistir = |mut f: Child, m: String| {
            let _ = f.kill();
            let _ = f.wait();
            Err(m)
        };
        let Ok(endereco) = rx.recv_timeout(Duration::from_secs(20)) else { return desistir(filho, "ele abriu, mas não respondeu".into()) };
        let Some((porta, rota)) = endereco.split_once('/').and_then(|(h, r)| Some((h.rsplit(':').next()?.parse().ok()?, format!("/{r}")))) else { return desistir(filho, endereco) };
        let conexao = match Conexao::abrir(porta, &rota) {
            Ok(c) => c,
            Err(e) => return desistir(filho, e.to_string()),
        };
        let versao = match conexao.pedir("", "Browser.getVersion", json!({}), NAVEGACAO) {
            Ok(v) => v,
            Err(e) => return desistir(filho, e),
        };
        let agente = versao["userAgent"].as_str().unwrap_or("").replace("HeadlessChrome", "Chrome");
        Ok(Chrome {
            conexao,
            filho: Mutex::new(filho),
            agente,
            _trava: trava,
            _guardiao: guardiao,
            #[cfg(windows)]
            _grupo: grupo,
        })
    }

    pub fn vivo(&self) -> bool {
        self.conexao.viva.load(Ordering::SeqCst)
    }

    /// Uma aba nova, sem nada das outras: cookies, cache e armazenamento separados.
    pub fn aba(self: &Arc<Chrome>, largura: u32, altura: u32, idioma: &str) -> Result<Aba, String> {
        let c = &self.conexao;
        let p = |m: &str, v: Value| c.pedir("", m, v, NAVEGACAO);
        let contexto = p("Target.createBrowserContext", json!({"disposeOnDetach": true}))?["browserContextId"].as_str().unwrap_or("").to_string();
        let limpar = |e: String| {
            let _ = c.mandar("", "Target.disposeBrowserContext", json!({"browserContextId": contexto}));
            Err(e)
        };
        let alvo = match p("Target.createTarget", json!({"url": "about:blank", "browserContextId": contexto, "width": largura, "height": altura, "background": true})) {
            Ok(v) => v["targetId"].as_str().unwrap_or("").to_string(),
            Err(e) => return limpar(e),
        };
        let sessao = match p("Target.attachToTarget", json!({"targetId": alvo, "flatten": true})) {
            Ok(v) => v["sessionId"].as_str().unwrap_or("").to_string(),
            Err(e) => return limpar(e),
        };
        let estado = Arc::new(Estado::default());
        // O quadro principal tem o mesmo código do alvo.
        estado.0.lock().unwrap().quadro = alvo.clone();
        c.abas.lock().unwrap().insert(sessao.clone(), estado.clone());
        let a = Aba { chrome: self.clone(), contexto, alvo, sessao, estado, mundo: Mutex::new(None) };
        // Só a última espera resposta: o Chrome atende na ordem em que recebe.
        a.mandar("Page.enable", json!({}))?;
        a.mandar("Page.setLifecycleEventsEnabled", json!({"enabled": true}))?;
        a.mandar("Network.enable", json!({"maxTotalBufferSize": 0, "maxResourceBufferSize": 0}))?;
        a.mandar("Inspector.enable", json!({}))?;
        a.mandar("Emulation.setUserAgentOverride", json!({"userAgent": self.agente, "acceptLanguage": idioma}))?;
        a.mandar("Emulation.setLocaleOverride", json!({"locale": idioma.replace('-', "_")}))?;
        a.mandar("Emulation.setFocusEmulationEnabled", json!({"enabled": true}))?;
        a.tamanho(largura, altura)?;
        Ok(a)
    }
}

#[cfg(not(target_os = "linux"))]
type Guardiao = ();
#[cfg(not(target_os = "linux"))]
fn nascer(mut c: Command) -> std::io::Result<(Child, Guardiao)> {
    c.spawn().map(|f| (f, ()))
}
/// No Linux o navegador morre junto com a linha de execução que o criou; ao soltar o guardião, ela encerra junto.
#[cfg(target_os = "linux")]
type Guardiao = SyncSender<()>;
#[cfg(target_os = "linux")]
fn nascer(mut c: Command) -> std::io::Result<(Child, Guardiao)> {
    let (tx, rx) = sync_channel(1);
    let (fim_tx, fim_rx) = sync_channel::<()>(0);
    std::thread::spawn(move || {
        let ok = c.spawn();
        let vivo = ok.is_ok();
        let _ = tx.send(ok);
        if vivo {
            let _ = fim_rx.recv();
        }
    });
    rx.recv().unwrap_or_else(|_| Err(std::io::Error::other("não criou o processo"))).map(|f| (f, fim_tx))
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let mut f = self.filho.lock().unwrap();
        let _ = f.kill();
        let _ = f.wait();
    }
}

/// Pasta de perfil reaproveitada entre execuções. Cada processo trava a sua.
fn perfil() -> std::io::Result<(PathBuf, std::fs::File)> {
    let raiz = std::env::temp_dir().join("prova-navegador");
    for n in 0..64 {
        let pasta = raiz.join(n.to_string());
        std::fs::create_dir_all(&pasta)?;
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(raiz.join(format!("{n}.trava")))?;
        if f.try_lock().is_ok() {
            return Ok((pasta, f));
        }
    }
    Err(std::io::Error::other("há navegadores demais abertos pela prova"))
}

/// Se a prova morrer, o Windows encerra junto tudo o que o navegador abriu.
#[cfg(windows)]
struct Grupo(isize);
#[cfg(windows)]
impl Grupo {
    fn com(filho: &Child) -> Grupo {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let g = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(g, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32);
            AssignProcessToJobObject(g, filho.as_raw_handle());
            Grupo(g as isize)
        }
    }
}
#[cfg(windows)]
impl Drop for Grupo {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0 as _) };
    }
}

// ---------- aba ----------

pub struct Aba {
    chrome: Arc<Chrome>,
    contexto: String,
    alvo: String,
    sessao: String,
    estado: Arc<Estado>,
    mundo: Mutex<Option<u64>>,
}

/// Como estava a aba antes de uma ação, para saber o que ela provocou.
pub struct Marca {
    pedidas: u64,
    iniciadas: u64,
    contagem: u64,
    janelas: usize,
}

impl Aba {
    fn mandar(&self, metodo: &str, params: Value) -> Result<u64, String> {
        self.chrome.conexao.mandar(&self.sessao, metodo, params)
    }
    fn pedir(&self, metodo: &str, params: Value, limite: Duration) -> Retorno {
        self.chrome.conexao.pedir(&self.sessao, metodo, params, limite)
    }

    /// Espera a condição ou o tempo acabar. Devolve se a condição chegou.
    fn ate(&self, limite: Duration, pronto: impl Fn(&Situacao) -> bool) -> Result<bool, String> {
        let fim = Instant::now() + limite;
        let mut s = self.estado.0.lock().unwrap();
        loop {
            if s.caiu {
                return Err("a página derrubou o navegador".into());
            }
            if pronto(&s) {
                return Ok(true);
            }
            let falta = fim.saturating_duration_since(Instant::now());
            if falta.is_zero() {
                return Ok(false);
            }
            // Acorda também sozinha: "parado há 100 ms" não gera evento.
            s = self.estado.1.wait_timeout(s, falta.min(Duration::from_millis(20))).unwrap().0;
        }
    }

    pub fn tamanho(&self, largura: u32, altura: u32) -> Result<(), String> {
        self.pedir("Emulation.setDeviceMetricsOverride", json!({"width": largura, "height": altura, "deviceScaleFactor": 1, "mobile": false}), NAVEGACAO).map(|_| ())
    }

    /// Traz para a frente: o Chrome quase não desenha uma aba que está atrás de outra.
    pub fn na_frente(&self) -> Result<(), String> {
        self.mandar("Page.bringToFront", json!({})).map(|_| ())
    }
    pub fn viva(&self) -> bool {
        self.chrome.vivo() && !self.estado.0.lock().unwrap().caiu
    }
    pub fn status(&self) -> u64 {
        self.estado.0.lock().unwrap().status
    }
    pub fn em_branco(&self) -> bool {
        self.estado.0.lock().unwrap().documento.is_empty()
    }

    pub fn abrir(&self, url: &str) -> Result<(), String> {
        let antigo = {
            let mut s = self.estado.0.lock().unwrap();
            s.carregado.clear();
            s.status = 0;
            s.documento.clone()
        };
        let r = self.pedir("Page.navigate", json!({"url": url}), NAVEGACAO)?;
        if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty()) {
            return Err(match e {
                "net::ERR_CONNECTION_REFUSED" => "a aplicação recusou a conexão".into(),
                "net::ERR_ABORTED" => "a aplicação devolveu um arquivo ou cancelou a abertura".into(),
                e => e.into(),
            });
        }
        // Sem documento novo, mudou só o pedaço depois do #.
        if r["loaderId"].is_null() {
            return Ok(());
        }
        if self.ate(NAVEGACAO, |s| !s.carregado.is_empty() && s.carregado != antigo)? { Ok(()) } else { Err(format!("não terminou de abrir em {} s", NAVEGACAO.as_secs())) }
    }

    /// Chama uma função do script da página. Se a página trocar no meio, tenta de novo na nova.
    pub fn js(&self, funcao: &str, args: Value, limite: Duration) -> Retorno {
        let args = args.as_array().map(|l| l.iter().map(Value::to_string).collect::<Vec<_>>().join(",")).unwrap_or_default();
        self.avaliar(&format!("__prova.{funcao}({args})"), limite)
    }

    pub fn avaliar(&self, codigo: &str, limite: Duration) -> Retorno {
        let fim = Instant::now() + limite + Duration::from_secs(5);
        loop {
            let resultado = self.mundo().and_then(|m| {
                self.pedir("Runtime.evaluate", json!({"expression": codigo, "contextId": m, "awaitPromise": true, "returnByValue": true, "userGesture": true}), fim.saturating_duration_since(Instant::now()))
            });
            match resultado {
                Ok(r) => {
                    return match r["exceptionDetails"]["exception"]["description"].as_str() {
                        Some(e) => Err(e.lines().next().unwrap_or("").to_string()),
                        None => Ok(r["result"]["value"].clone()),
                    };
                }
                Err(e) if Instant::now() < fim && ["Cannot find context", "context was destroyed", "navigated or closed", "No frame", "Cannot find default"].iter().any(|t| e.contains(t)) => {
                    *self.mundo.lock().unwrap() = None;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn mundo(&self) -> Result<u64, String> {
        let mut m = self.mundo.lock().unwrap();
        if let Some(id) = *m {
            return Ok(id);
        }
        let id = self.pedir("Page.createIsolatedWorld", json!({"frameId": self.alvo, "worldName": "prova"}), NAVEGACAO)?["executionContextId"].as_u64().unwrap_or(0);
        self.pedir("Runtime.evaluate", json!({"expression": SCRIPT, "contextId": id}), NAVEGACAO)?;
        *m = Some(id);
        Ok(id)
    }

    pub fn marca(&self) -> Marca {
        let s = self.estado.0.lock().unwrap();
        Marca { pedidas: s.pedidas, iniciadas: s.iniciadas, contagem: s.contagem, janelas: s.janelas.len() }
    }

    /// Depois de um clique: se ele abriu outra página, espera abrir; se pediu dados, espera chegarem.
    pub fn assentar(&self, m: &Marca) -> Result<Option<String>, String> {
        // Esta ida e volta até a página garante que os avisos do clique já chegaram.
        let _ = self.pedir("Runtime.evaluate", json!({"expression": "1"}), Duration::from_secs(5));
        let pediu = self.estado.0.lock().unwrap().pedidas > m.pedidas;
        // O pedido de navegação chega um pouco antes de ela começar.
        if self.ate(Duration::from_millis(if pediu { 300 } else { 0 }), |s| s.iniciadas > m.iniciadas)? {
            self.ate(NAVEGACAO, |s| !s.carregando)?;
        }
        let depois = |s: &Situacao| !s.pedidos.values().any(|(n, dados)| *dados && *n > m.contagem);
        self.ate(Duration::from_secs(3), depois)?;
        Ok(self.estado.0.lock().unwrap().janelas.get(m.janelas).cloned())
    }

    /// Espera a rede parar por um instante.
    pub fn quieta(&self, limite: Duration) -> Result<(), String> {
        let inicio = Instant::now();
        let calma = Duration::from_millis(80);
        self.ate(limite, |s| !s.carregando && s.pedidos.is_empty() && s.ultimo_fim.unwrap_or(inicio).max(inicio).elapsed() >= calma)?;
        Ok(())
    }

    pub fn clicar(&self, x: f64, y: f64) -> Result<(), String> {
        let m = |tipo: &str, botao: &str, n: u8| json!({"type": tipo, "x": x, "y": y, "button": botao, "buttons": if tipo == "mousePressed" { 1 } else { 0 }, "clickCount": n});
        self.mandar("Input.dispatchMouseEvent", m("mouseMoved", "none", 0))?;
        self.mandar("Input.dispatchMouseEvent", m("mousePressed", "left", 1))?;
        self.pedir("Input.dispatchMouseEvent", m("mouseReleased", "left", 1), NAVEGACAO).map(|_| ())
    }

    pub fn digitar(&self, texto: &str) -> Result<(), String> {
        self.pedir("Input.insertText", json!({"text": texto}), NAVEGACAO).map(|_| ())
    }
    pub fn apagar(&self) -> Result<(), String> {
        let t = |tipo: &str| json!({"type": tipo, "key": "Delete", "code": "Delete", "windowsVirtualKeyCode": 46});
        self.mandar("Input.dispatchKeyEvent", t("rawKeyDown"))?;
        self.pedir("Input.dispatchKeyEvent", t("keyUp"), NAVEGACAO).map(|_| ())
    }
    pub fn arquivo(&self, caminho: &Path) -> Result<(), String> {
        let m = self.mundo()?;
        let r = self.pedir("Runtime.evaluate", json!({"expression": "__prova.atual()", "contextId": m, "returnByValue": false}), NAVEGACAO)?;
        let Some(id) = r["result"]["objectId"].as_str() else { return Err("não encontrei o campo de arquivo".into()) };
        let res = self.pedir("DOM.setFileInputFiles", json!({"objectId": id, "files": [caminho.to_string_lossy()]}), NAVEGACAO).map(|_| ());
        let _ = self.mandar("Runtime.releaseObject", json!({"objectId": id}));
        res
    }

    pub fn foto(&self, inteira: bool) -> Result<Vec<u8>, String> {
        let mut p = json!({"format": "png", "optimizeForSpeed": true});
        if inteira {
            let m = self.pedir("Page.getLayoutMetrics", json!({}), NAVEGACAO)?;
            let (t, v) = (&m["cssContentSize"], &m["cssLayoutViewport"]);
            let n = |x: &Value| x.as_f64().unwrap_or(0.0);
            // Só quando sobra página: desenhar além da janela obriga o Chrome a refazer a tela toda.
            if n(&t["height"]) > n(&v["clientHeight"]) || n(&t["width"]) > n(&v["clientWidth"]) {
                p["captureBeyondViewport"] = true.into();
                p["clip"] = json!({"x": 0, "y": 0, "width": t["width"], "height": n(&t["height"]).min(12000.0), "scale": 1});
            }
        }
        let r = self.pedir("Page.captureScreenshot", p, NAVEGACAO)?;
        base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().unwrap_or("")).map_err(|e| e.to_string())
    }

    pub fn cookies(&self) -> Result<Vec<Value>, String> {
        let mut r = self.chrome.conexao.pedir("", "Storage.getCookies", json!({"browserContextId": self.contexto}), NAVEGACAO)?;
        Ok(r["cookies"].as_array_mut().map(std::mem::take).unwrap_or_default())
    }
    pub fn por_cookies(&self, cookies: &[Value]) -> Result<(), String> {
        if cookies.is_empty() {
            return Ok(());
        }
        // O Chrome devolve campos que ele mesmo não aceita de volta.
        let limpos: Vec<Value> = cookies
            .iter()
            .map(|c| {
                let mut n = json!({});
                for k in ["name", "value", "domain", "path", "secure", "httpOnly", "sameSite"] {
                    if let Some(v) = c.get(k) {
                        n[k] = v.clone();
                    }
                }
                if let Some(e) = c["expires"].as_f64().filter(|e| *e > 0.0) {
                    n["expires"] = e.into();
                }
                n
            })
            .collect();
        self.chrome.conexao.pedir("", "Storage.setCookies", json!({"browserContextId": self.contexto, "cookies": limpos}), NAVEGACAO).map(|_| ())
    }

    /// Repõe o armazenamento do login antes do primeiro código da página.
    pub fn por_guardados(&self, g: &Value) -> Result<String, String> {
        let codigo = format!("{{const g={g};if(location.origin===g.origem)try{{for(const[k,v]of Object.entries(g.local))localStorage.setItem(k,v);for(const[k,v]of Object.entries(g.sessao))sessionStorage.setItem(k,v)}}catch{{}}}}");
        Ok(self.pedir("Page.addScriptToEvaluateOnNewDocument", json!({"source": codigo, "worldName": "prova-login"}), NAVEGACAO)?["identifier"].as_str().unwrap_or("").into())
    }
    pub fn tirar_guardados(&self, id: &str) -> Result<(), String> {
        self.mandar("Page.removeScriptToEvaluateOnNewDocument", json!({"identifier": id})).map(|_| ())
    }
}

impl Drop for Aba {
    fn drop(&mut self) {
        let c = &self.chrome.conexao;
        c.abas.lock().unwrap().remove(&self.sessao);
        let _ = c.mandar("", "Target.disposeBrowserContext", json!({"browserContextId": self.contexto}));
    }
}
