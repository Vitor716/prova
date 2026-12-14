//! A ferramenta sob carga. Demora e usa a máquina toda, então roda só quando pedido:
//! cargo test --release --test estresse -- --ignored --nocapture --test-threads 1
mod comum;
use comum::*;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn cronometro<T>(nome: &str, f: impl FnOnce() -> T) -> T {
    let i = Instant::now();
    let r = f();
    println!("{nome}: {:.0} ms", i.elapsed().as_secs_f64() * 1000.0);
    r
}

/// Histórias com cenários prontos, cada uma com cinco regras.
fn projeto(raiz: &Path, nome: &str, url: &str, historias: usize, cenarios: usize, caso: impl Fn(usize) -> Value) {
    let pasta = raiz.join(nome).join("historias");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(raiz.join(nome).join("prova.yaml"), format!("tela: {url}\n")).unwrap();
    for h in 0..historias {
        let regras: String = (1..=5).map(|r| format!("### RN-0{r} — regra {r}\n- Então vale\n\n")).collect();
        std::fs::write(pasta.join(format!("H-{h}-entendimento.md")), regras).unwrap();
        let l: Vec<Value> = (0..cenarios)
            .map(|c| {
                let mut v = json!({"regra": format!("RN-0{}", c % 5 + 1), "cenario": format!("caso {c}")});
                v.as_object_mut().unwrap().extend(caso(c).as_object().unwrap().clone());
                v
            })
            .collect();
        std::fs::write(pasta.join(format!("H-{h}-cenarios.yaml")), json!(l).to_string()).unwrap();
    }
}

fn aplicacao() -> String {
    servidor(|p| match p.rota.as_str() {
        "/tela" => html("<label>Nome<input></label><button onclick=\"r.textContent='salvo'\">Salvar</button><p id=r></p>"),
        "/grande" => dados(200, json!((0..200_000).map(|i| json!({"id": i, "nome": "x"})).collect::<Vec<_>>())),
        "/preso" => {
            std::thread::sleep(Duration::from_secs(3600));
            dados(200, json!({}))
        }
        _ => dados(200, json!({"ok": true})),
    })
}

fn memoria(pid: u32) -> u64 {
    let t = if cfg!(windows) {
        Command::new("powershell").args(["-NoProfile", "-Command", &format!("[int]((Get-Process -Id {pid}).WorkingSet64/1KB)")]).output()
    } else {
        Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]).output()
    };
    String::from_utf8_lossy(&t.unwrap().stdout).trim().parse::<u64>().unwrap_or(0) / 1024
}

const API: fn(usize) -> Value = |_| json!({"quando": [{"api": "GET /x"}], "entao": [{"resposta": {"status": 200}}]});
const TELA: fn(usize) -> Value = |_| json!({"quando": [{"abrir": "/tela"}, {"preencher": {"Nome": "Ana"}}, {"clicar": "Salvar"}], "entao": [{"ver": "salvo"}]});

#[test]
#[ignore = "carga"]
fn muitos_cenarios() {
    let (url, raiz) = (aplicacao(), pasta().join("projetos"));
    projeto(&raiz, "api", &url, 100, 100, API);
    projeto(&raiz, "tela", &url, 10, 10, TELA);
    for _ in 0..2 {
        let (t, c) = cronometro("10.000 cenários de API em 100 histórias", || cli(&raiz, &["rodar", "api"]));
        println!("  {}", t.lines().last().unwrap());
        assert_eq!(c, 0);
    }
    let (t, c) = cronometro("100 cenários de tela em 10 histórias", || cli(&raiz, &["rodar", "tela"]));
    println!("  {}", t.lines().last().unwrap());
    assert_eq!(c, 0, "{t}");
    cronometro("uma história entre 110", || cli(&raiz, &["rodar", "api/H-7"]));
    cronometro("só as falhas, sem nenhuma", || cli(&raiz, &["rodar", "--falhas"]));
}

#[test]
#[ignore = "carga"]
fn mcp_com_varios_clientes() {
    let (url, raiz) = (aplicacao(), pasta().join("projetos"));
    projeto(&raiz, "api", &url, 8, 10, API);
    projeto(&raiz, "tela", &url, 8, 2, TELA);
    let clientes: Vec<Mcp> = (0..8).map(|_| Mcp::em(raiz.clone())).collect();
    cronometro("8 clientes, 400 chamadas `regras`", || {
        std::thread::scope(|e| {
            for m in &clientes {
                e.spawn(|| (0..50).for_each(|i| assert!(!m.chamar("regras", json!({"entendimento": format!("api/H-{}", i % 8)})).1)));
            }
        })
    });
    cronometro("8 clientes provando a tela ao mesmo tempo, cada um sua história", || {
        std::thread::scope(|e| {
            for (i, m) in clientes.iter().enumerate() {
                e.spawn(move || {
                    let (t, erro) = m.chamar("provar", json!({"entendimento": format!("tela/H-{i}")}));
                    assert!(!erro && t.contains("✗ 2 de 5"), "{t}"); // só 2 das 5 regras têm cenário
                });
            }
        })
    });
    cronometro("8 clientes provando a mesma história", || {
        std::thread::scope(|e| {
            for m in &clientes {
                e.spawn(|| {
                    let (t, erro) = m.chamar("provar", json!({"entendimento": "api/H-0"}));
                    assert!(!erro && t.contains("✓"), "{t}");
                });
            }
        })
    });
    // A baseline é uma só por projeto: nada pode se perder quando todos gravam.
    for (p, n) in [("api", 10), ("tela", 16)] {
        let b: Value = serde_json::from_str(&std::fs::read_to_string(raiz.join(p).join("prova-baseline.json")).unwrap()).unwrap();
        assert_eq!(b["cenarios"].as_object().unwrap().len(), n, "{p}");
    }
}

#[test]
#[ignore = "carga"]
fn mcp_aguenta_uma_sessao_longa() {
    let (url, raiz) = (aplicacao(), pasta().join("projetos"));
    projeto(&raiz, "api", &url, 1, 10, API);
    projeto(&raiz, "tela", &url, 1, 2, TELA);
    let m = Mcp::em(raiz);
    let antes = memoria(m.pid());
    let mut tempos: Vec<f64> = (0..1000)
        .map(|_| {
            let i = Instant::now();
            assert!(m.chamar("provar", json!({"entendimento": "api"})).0.contains("✓"));
            i.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    tempos.sort_by(f64::total_cmp);
    println!("1.000 provas de API seguidas: metade em até {:.0} ms, 99% em até {:.0} ms", tempos[500], tempos[990]);
    let mut tempos: Vec<f64> = (0..50)
        .map(|_| {
            let i = Instant::now();
            assert!(m.chamar("provar", json!({"entendimento": "tela", "regra": "RN-01"})).0.contains("✗")); // só 2 das 5 regras têm cenário
            i.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    tempos.sort_by(f64::total_cmp);
    println!("50 provas de tela seguidas: metade em até {:.0} ms, pior {:.0} ms", tempos[25], tempos[49]);
    let depois = memoria(m.pid());
    println!("memória: {antes} MB no início, {depois} MB no fim");
    assert!(depois < antes + 60);
    let enorme = json!({"entendimento": "x".repeat(20_000_000)});
    assert!(cronometro("pedido de 20 MB", || m.chamar("regras", enorme)).1);
    m.crua("[".repeat(1_000_000).as_bytes());
    m.crua(&[0xff, 0xfe, 0x00, 0x80]);
    assert_eq!(m.pedir("ping", json!({}))["result"], json!({}));
}

#[test]
#[ignore = "carga"]
fn aplicacao_que_trava_ou_responde_demais() {
    let (url, raiz) = (aplicacao(), pasta().join("projetos"));
    projeto(&raiz, "preso", &url, 1, 1, |_| json!({"quando": [{"api": "GET /preso"}], "entao": [{"resposta": {"status": 200}}]}));
    projeto(&raiz, "grande", &url, 1, 1, |_| json!({"quando": [{"api": "GET /grande"}], "entao": [{"resposta": {"quantidade": 200_000, "todos": {"id": "<numero>"}}}]}));
    let (t, c) = cronometro("resposta que nunca chega", || cli(&raiz, &["rodar", "preso"]));
    println!("  {}", t.lines().nth(1).unwrap());
    assert_eq!(c, 1);
    let (t, _) = cronometro("resposta com 200.000 itens", || cli(&raiz, &["rodar", "grande"]));
    assert!(!t.contains("RN-01 \""), "{t}");
}

#[test]
#[ignore = "carga"]
fn navegador_morto_no_meio() {
    let (url, raiz) = (aplicacao(), pasta().join("projetos"));
    projeto(&raiz, "tela", &url, 1, 40, TELA);
    let m = Mcp::em(raiz);
    let pid = m.pid();
    let (t, _) = std::thread::scope(|e| {
        let r = e.spawn(|| m.chamar("provar", json!({"entendimento": "tela"})));
        std::thread::sleep(Duration::from_millis(1500));
        // Só o navegador que este servidor abriu.
        let mata = if cfg!(windows) {
            Command::new("powershell").args(["-NoProfile", "-Command", &format!("Get-CimInstance Win32_Process -Filter 'ParentProcessId={pid}' | Where-Object Name -match 'chrome|msedge' | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force; 'morto' }}")]).output()
        } else {
            Command::new("sh").args(["-c", &format!("pkill -9 -P {pid} && echo morto")]).output()
        };
        assert!(String::from_utf8_lossy(&mata.unwrap().stdout).contains("morto"), "o navegador já tinha fechado");
        r.join().unwrap()
    });
    println!("navegador morto no meio de 40 cenários: {}", t.lines().last().unwrap());
    assert!(t.contains("✓ 5 de 5"), "{t}");
}
