//! O programa inteiro, pela mesma porta que a IA usa. Muitos destes testes nasceram de erros da própria ferramenta,
//! vistos ao rodá-la em projetos públicos.
mod comum;
use comum::*;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// Um servidor MCP só para todos os testes, como numa sessão de trabalho.
static MCP: LazyLock<Mcp> = LazyLock::new(Mcp::abrir);
static APP: LazyLock<String> = LazyLock::new(|| {
    let (vezes, fila) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let cadastrados: Mutex<HashSet<String>> = Default::default();
    servidor(move |p| {
        let logado = p.cabecalhos.get("cookie").is_some_and(|c| c.contains("ok=segredo123"));
        match p.rota.as_str() {
            "/entrar" => html("<label>Usuário<input></label><label>Senha *<input type=password id=s></label><button onclick=\"document.cookie='ok='+document.getElementById('s').value;localStorage.perfil='ana';location='/painel'\">Entrar</button>"),
            "/painel" if logado => html("<h1>Painel</h1><p>senha usada: segredo123</p><p id=p></p><button>Sim</button><button>Sim</button><script>p.textContent='perfil '+localStorage.perfil</script>"),
            "/painel" => html("<h1>Negado</h1>"),
            "/fila" => dados(200, json!({"itens": if fila.fetch_add(1, Ordering::SeqCst) >= 1 { json!([{"estado": "pronto", "senha": "xpto"}]) } else { json!([]) }})),
            "/tela" => html(
                r#"<button aria-label="fechar cookies" onclick="r.textContent='cookies'">x</button>
                <button aria-label="Fechar janela de boas-vindas" onclick="r.textContent='janela'"><i>*</i><span>Fechar</span></button>
                <form onsubmit="r.textContent='enviou';return false"><label>Data<input type=date min=2030-01-01 name=d></label><button>Salvar</button></form>
                <div style="position:relative"><button id=b>Coberto</button><div class=aviso style="position:absolute;inset:0">aviso</div></div>
                <label>Aceito<input type=checkbox style="display:none" onchange="r.textContent='aceitou '+this.checked"></label>
                <label>Nome<input name=n value=antigo></label><label>Cor<select name=c><option>Azul</option><option>Verde</option></select></label>
                <a href=#><i></i> Início</a><a href=#></a><input id=solto><button disabled>Parado</button>
                <button onclick="confirm('Apagar tudo?')?r.textContent='apagou':r.textContent='ficou'">Apagar</button><p id=r></p>"#,
            ),
            "/tarde" => html("<button onclick=\"setTimeout(()=>{const b=document.createElement('button');b.textContent='Novo';b.onclick=()=>r.textContent='clicou no novo';document.body.append(b)},300)\">Criar</button><p id=r></p>"),
            "/busca" => html("<button onclick=\"fetch('/lento').then(r=>r.json()).then(j=>r.textContent=j.valor)\">Buscar</button><p id=r></p>"),
            "/lento" => {
                std::thread::sleep(Duration::from_millis(400));
                dados(200, json!({"valor": "chegou"}))
            }
            "/sombra" => html("<x-a></x-a><script>document.querySelector('x-a').attachShadow({mode:'open'}).innerHTML='<label>Dentro<input></label><button onclick=\"this.nextElementSibling.textContent=`foi`\">Enviar</button><p></p>'</script>"),
            "/eco" if serde_json::from_str::<Value>(&p.corpo).is_err() => dados(500, json!({"message": "JSON inválido"})),
            "/form" => dados(200, json!({"tipo": p.cabecalhos["content-type"], "corpo": p.corpo})),
            "/instavel" => dados(if vezes.fetch_add(1, Ordering::SeqCst) % 2 == 1 { 200 } else { 503 }, json!({})),
            "/nome" => Volta { corpo: r#"{"nome":"José"}"#.into(), ..dados(200, json!(0)) },
            "/cadastro" if !cadastrados.lock().unwrap().insert(p.corpo.clone()) => dados(400, json!({"message": "Validation error", "errors": [{"field": "email", "message": "email must be unique"}]})),
            "/cadastro" => dados(201, json!({})),
            "/auth" => dados(200, json!({"accessToken": format!("chave-secreta-{}", serde_json::from_str::<Value>(&p.corpo).unwrap()["quem"].as_str().unwrap())})),
            "/eu" => match p.cabecalhos.get("authorization") {
                Some(a) => dados(200, json!({"quem": a.rsplit('-').next()})),
                None => dados(401, json!({"mensagem": "sem token"})),
            },
            "/boa" => html("<h1>Boa</h1><button style='width:80px;height:40px'>Salvar</button>"),
            "/escondida" => html("<p><button style='width:10px;height:10px;padding:0'>só</button></p><input style='height:18px'><br><br><br><div style='overflow:hidden'><p id=sumiu style='width:600px'>Texto</p></div><div style='overflow:auto'><p style='width:600px'>Rola</p></div>"),
            "/larga" => Volta { corpo: "<!doctype html><body style='margin:0'><div id=faixa style='width:900px'>Faixa larga</div><button style='width:10px;height:10px;padding:0'>x</button><button style='width:10px;height:10px;padding:0'>y</button>".into(), ..html("") },
            _ => dados(404, json!({"message": "não existe"})),
        }
    })
});

struct Projeto {
    pasta: PathBuf,
}
impl Projeto {
    fn com(regras: &str, config: &str) -> Projeto {
        let pasta = pasta();
        std::fs::write(pasta.join("prova.yaml"), config).unwrap();
        std::fs::write(pasta.join("X-entendimento.md"), regras).unwrap();
        Projeto { pasta }
    }
    fn novo() -> Projeto {
        Projeto::com("### RN-01 — a\n- Então b\n", &format!("tela: {}\nespera: 1\n", *APP))
    }
    fn doc(&self) -> String {
        self.pasta.join("X-entendimento.md").to_string_lossy().into_owned()
    }
    fn ler(&self, arquivo: &str) -> String {
        std::fs::read_to_string(self.pasta.join(arquivo)).unwrap_or_default()
    }
    fn provar(&self, extras: Value) -> String {
        let mut a = json!({"entendimento": self.doc()});
        a.as_object_mut().unwrap().extend(extras.as_object().unwrap().clone());
        MCP.chamar("provar", a).0
    }
    /// Um cenário da RN-01 chamado x.
    fn um(&self, c: Value) -> String {
        let mut x = json!({"regra": "RN-01", "cenario": "x"});
        x.as_object_mut().unwrap().extend(c.as_object().unwrap().clone());
        self.provar(json!({"cenarios": [x]}))
    }
}
#[track_caller]
fn tem(t: &str, parte: &str) {
    assert!(t.contains(parte), "faltou: {parte}\nveio: {t}");
}
#[track_caller]
fn passou(t: &str) {
    assert!(t.lines().last().unwrap_or("").starts_with('✓'), "{t}");
}

#[test]
fn faz_login_uma_vez_espera_o_job_e_nao_grava_segredo() {
    let p = Projeto::com(
        "### RN-01 — entrar\n- Então vejo o painel\n### RN-02 — fila\n- Então fica pronto\n",
        &format!("tela: {}\nlogin:\n  - abrir: /entrar\n  - preencher: {{ Senha: \"${{PROVA_SENHA}}\" }}\n  - clicar: Entrar\n  - ver: Painel\n", *APP),
    );
    let t = p.provar(json!({"cenarios": [
        {"regra": "RN-01", "cenario": "painel", "quando": [{"abrir": "/painel"}], "entao": [{"ver": "Painel"}, {"ver": "perfil ana"}]},
        {"regra": "RN-01", "cenario": "api usa o mesmo login", "quando": [{"api": "GET /painel"}], "entao": [{"resposta": {"contem": "Painel"}}]},
        {"regra": "RN-02", "cenario": "fila", "quando": [{"api": "GET /fila"}], "entao": [{"api": "GET /fila", "em": "itens", "contem": {"estado": "pronto"}, "ate": 5}]},
    ]}));
    tem(&t, "✓ 2 de 2 provadas · +3 na baseline");
    for a in ["X-provas.md", "prova-painel.html", "X-provas/resultados.json", "X-provas/historico.jsonl"] {
        let x = p.ler(a);
        assert!(!x.is_empty() && !x.contains("segredo123") && !x.contains("xpto"), "{a}");
    }
}

#[test]
fn mantem_a_marcacao_ate_a_regra_mudar() {
    let doc = "### RN-01 — a\n- Então b\n### RN-02 — c\n- Então d\n";
    let p = Projeto::com(doc, &format!("api: {}\n", *APP));
    let c = |r: &str| json!({"regra": r, "cenario": "x", "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"contem": "José"}}]});
    passou(&p.provar(json!({"cenarios": [c("RN-01"), c("RN-02")]})));
    std::fs::write(p.pasta.join("X-provas.md"), p.ler("X-provas.md").replace("- [ ]", "- [x]")).unwrap();
    passou(&p.provar(json!({})));
    assert_eq!(p.ler("X-provas.md").matches("- [x]").count(), 2);
    std::fs::write(p.doc(), doc.replace("Então b", "Então outro")).unwrap();
    p.provar(json!({"regra": "RN-02"}));
    assert_eq!(p.ler("X-provas.md").matches("- [x]").count(), 1);
    tem(&MCP.chamar("regras", json!({"entendimento": p.doc()})).0, "RN-01 a regra ou o cenário mudou");
}

#[test]
fn falhas_dizem_o_motivo() {
    let p = Projeto::com("### RN-01 — a\n- b\n### RN-02 — c\n- d\n", &format!("tela: {}\nespera: 1\n", *APP));
    let t = p.um(json!({"quando": [{"abrir": "/painel"}], "entao": [{"ver": "Sumiu"}]}));
    tem(&t, "RN-01 \"x\" [resultado diferente] Aparece \"Sumiu\": não apareceu (na tela: Negado)");
    tem(&t, "RN-02 sem cenário");
    let (t, erro) = MCP.chamar("tela", json!({"entendimento": p.doc(), "passos": [{"abrir": "/painel"}, {"clicar": "Nada"}]}));
    assert!(erro);
    tem(&t, "não achei \"Nada\" na tela (na tela: Negado)");
    let fora = Projeto::com("### RN-01 — a\n- b\n", "api: http://127.0.0.1:1\n");
    tem(&fora.um(json!({"quando": [{"api": "GET /"}], "entao": [{"resposta": {"status": 200}}]})), "a aplicação não respondeu em http://127.0.0.1:1");
}

#[test]
fn envia_o_corpo_como_foi_escrito() {
    let t = Projeto::novo().um(json!({"quando": [{"api": "POST /eco", "corpo": "{quebrado"}], "entao": [{"resposta": {"status": 400}}]}));
    tem(&t, "[erro interno] POST /eco: status 400: status 500 (\"JSON inválido\")");
    passou(&Projeto::novo().um(json!({"quando": [{"api": "POST /form", "formulario": {"a": "é 1"}}], "entao": [{"resposta": {"contem": {"tipo": "application/x-www-form-urlencoded", "corpo": "a=%C3%A9+1"}}}]})));
}

#[test]
fn clica_como_uma_pessoa() {
    let p = Projeto::novo();
    // Pelo texto escrito, não por um pedaço do nome de outro botão.
    passou(&p.um(json!({"quando": [{"abrir": "/tela"}, {"clicar": "Fechar"}], "entao": [{"ver": "janela"}]})));
    tem(&p.um(json!({"quando": [{"abrir": "/tela"}, {"clicar": "Coberto"}], "entao": [{"ver": "janela"}]})), "clicar \"Coberto\": outro elemento está na frente (<div class=\"aviso\">)");
    tem(&p.um(json!({"quando": [{"abrir": "/tela"}, {"clicar": "Parado"}], "entao": [{"ver": "janela"}]})), "clicar \"Parado\": está desabilitado na tela");
    passou(&p.um(json!({"quando": [{"abrir": "/tela"}, {"marcar": "Aceito"}], "entao": [{"ver": "aceitou true"}]})));
    passou(&p.um(json!({"quando": [{"abrir": "/tarde"}, {"clicar": "Criar"}, {"clicar": "Novo"}], "entao": [{"ver": "clicou no novo"}]})));
    passou(&p.um(json!({"quando": [{"abrir": "/sombra"}, {"preencher": {"Dentro": "oi"}}, {"clicar": "Enviar"}], "entao": [{"ver": "foi"}, {"valor": {"Dentro": "oi"}}]})));
    // A janela de confirmação não trava a execução e aparece no documento.
    passou(&p.um(json!({"quando": [{"abrir": "/tela"}, {"clicar": "Apagar"}], "entao": [{"ver": "ficou"}]})));
    tem(&p.ler("X-provas.md"), "A página abriu o aviso \"Apagar tudo?\"");
}

#[test]
fn preenche_escolhe_e_espera_a_resposta_do_clique() {
    let p = Projeto::novo();
    let quando = json!([{"abrir": "/tela"}, {"preencher": {"Nome": "", "Data": "2031-02-03", "css=#solto": "aqui"}}, {"escolher": {"Cor": "Verde"}}]);
    passou(&p.um(json!({"quando": quando, "entao": [{"valor": {"Nome": "", "Data": "2031-02-03", "Cor": "Verde", "css=#solto": "aqui"}}]})));
    tem(&p.um(json!({"quando": [{"abrir": "/tela"}, {"escolher": {"Cor": "Roxo"}}], "entao": [{"ver": "x"}]})), "essa opção não existe na lista. Tem: Azul, Verde");
    tem(&p.um(json!({"quando": [{"abrir": "/tela"}, {"preencher": {"Data": "03/02/2031"}}], "entao": [{"ver": "x"}]})), "um campo date recebe o formato do HTML");
    // `nao_ver` olha na hora, então só passa se o clique já esperou a resposta.
    tem(&p.um(json!({"quando": [{"abrir": "/busca"}, {"clicar": "Buscar"}], "entao": [{"nao_ver": "chegou"}, {"ver": "Buscar"}]})), "Não aparece \"chegou\": apareceu");
}

#[test]
fn reconhece_o_campo_que_o_navegador_barrou() {
    let p = Projeto::novo();
    let quando = |d: &str| json!([{"abrir": "/tela"}, {"preencher": {"Data": d}}, {"clicar": "Salvar"}]);
    passou(&p.um(json!({"quando": quando("2020-01-01"), "entao": [{"barrado": "Data"}]})));
    tem(&p.um(json!({"quando": quando("2020-01-01"), "entao": [{"ver": "Data inválida"}]})), "o navegador não deixou enviar: Data, ");
    tem(&p.um(json!({"quando": quando("2031-01-01"), "entao": [{"barrado": "Data"}]})), "[aceitou o que devia barrar] O navegador não deixa enviar: Data: deixou enviar");
}

#[test]
fn recusa_e_erro_ficam_claros() {
    let p = Projeto::novo();
    tem(&p.um(json!({"quando": [{"api": "DELETE /nada"}], "entao": [{"api": "GET /nada", "status": 404}]})), "[barrou o que devia aceitar] DELETE /nada: aceito: status 404 (\"não existe\")");
    let c = json!({"quando": [{"api": "POST /cadastro", "corpo": {"email": ""}}], "entao": [{"resposta": {"status": 400}}]});
    // Aceitar uma vez já é defeito: não vira intermitente, mesmo passando na segunda.
    tem(&p.um(c.clone()), "[aceitou o que devia barrar] POST /cadastro: status 400: status 201");
    let t = p.um(c);
    assert!(t.starts_with("Confira se a recusa foi pelo motivo da regra: RN-01 400 (\"Validation error: email must be unique\")"), "{t}");
    tem(&p.ler("X-provas.md"), "recusou com 400");
    tem(&p.um(json!({"quando": [{"api": "GET /instavel"}], "entao": [{"resposta": {"status": 200}}]})), "[falha intermitente] GET /instavel: status 200: status 503; na segunda vez passou");
}

#[test]
fn login_por_token_blocos_outra_api_e_cabecalho_retirado() {
    let a = &*APP;
    let p = Projeto::com(
        "### RN-01 — a\n- b\n",
        &format!("tela: {a}\napis: {{ outra: \"{a}\" }}\ncabecalhos: {{ Authorization: \"Bearer {{{{token}}}}\" }}\nlogin:\n  - api: POST /auth\n    corpo: {{ quem: ana }}\n  - guardar: {{ token: accessToken }}\nblocos:\n  pessoa:\n    - api: POST outra:/auth\n      corpo: {{ quem: bia }}\n    - guardar: {{ chave: accessToken }}\n"),
    );
    tem(&MCP.chamar("regras", json!({"entendimento": p.doc()})).0, "\"usar\":\"pessoa\" dá {{chave}}");
    passou(&p.um(json!({"dado": [{"usar": "pessoa", "como": "B"}], "quando": [{"api": "GET /eu"}], "entao": [
        {"resposta": {"contem": {"quem": "ana"}}},
        {"api": "GET outra:/eu", "cabecalhos": {"Authorization": "Bearer {{chaveB}}"}, "contem": {"quem": "bia"}},
        {"api": "GET /eu", "cabecalhos": {"Authorization": null}, "status": 401},
    ]})));
    assert!(!(p.ler("X-provas.md") + &p.ler("prova-painel.html")).contains("chave-secreta"));
}

#[test]
fn lista_da_tela_vem_enxuta() {
    let (t, _) = MCP.chamar("tela", json!({"entendimento": Projeto::novo().doc(), "passos": [{"abrir": "/tela"}]}));
    let l: Vec<&str> = t.lines().collect();
    for x in ["link \"Início\"", "button \"Fechar janela de boas-vindas\"", "textbox \"Data\"", "combobox \"Cor\" [Azul, Verde]", "checkbox \"Aceito\"", "sem rótulo: css=#solto"] {
        assert!(l.contains(&x), "faltou {x}\n{t}");
    }
    assert!(!l.contains(&"link \"\""));
}

#[test]
fn responsivo_acha_o_que_sai_da_tela() {
    let p = Projeto::novo();
    passou(&p.um(json!({"responsivo": "/boa"})));
    let t = p.um(json!({"responsivo": {"abrir": "/larga", "larguras": [360, 1280]}}));
    tem(&t, "falta a meta tag viewport");
    tem(&t, "360px: nada sai da tela: passa 540px: #faixa \"Faixa larga\"");
    tem(&t, "botões pequenos com espaço em volta: button \"x\", button \"y\"");
    assert!(!t.contains("1280px: nada"));
    let t = p.um(json!({"responsivo": "/escondida"}));
    tem(&t, "360px: nada fica escondido depois da borda: #sumiu \"Texto\"");
    assert!(!t.contains("botões pequenos")); // sozinho na tela, a WCAG 2.5.8 aceita
    tem(&p.um(json!({"dado": [{"abrir": "/larga"}], "responsivo": {"larguras": [360]}})), "360px: nada sai da tela: passa 540px");
}

#[test]
fn stress_mede_pega_corrida_e_recusa_endereco_de_fora() {
    let reservas = std::sync::Arc::new(AtomicUsize::new(0));
    let certo = std::sync::Arc::new(AtomicBool::new(false));
    let (r, c, trava) = (reservas.clone(), certo.clone(), Mutex::new(()));
    let url = servidor(move |p| match (p.metodo.as_str(), p.rota.as_str()) {
        ("POST", "/reservas") => {
            let _vez = c.load(Ordering::SeqCst).then(|| trava.lock().unwrap());
            let livre = r.load(Ordering::SeqCst) == 0;
            std::thread::sleep(Duration::from_millis(20));
            if livre { dados(if r.fetch_add(1, Ordering::SeqCst) < 99 { 201 } else { 500 }, json!({})) } else { dados(409, json!({})) }
        }
        ("GET", "/reservas") => dados(200, json!(vec![1; r.load(Ordering::SeqCst)])),
        _ => dados(404, json!({})),
    });
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {url}\n"));
    let corrida = json!({"stress": {"api": "POST /reservas", "corpo": {}, "pessoas": 8, "vezes": 8, "aceita": [201, 409], "sucessos": 1}, "entao": [{"api": "GET /reservas", "quantidade": 1}]});
    tem(&p.um(corrida), "Só 1 de 8 pode dar certo: ");
    certo.store(true, Ordering::SeqCst);
    reservas.store(0, Ordering::SeqCst);
    passou(&p.provar(json!({})));
    tem(&p.ler("prova-painel.html"), "Chamadas por segundo");
    tem(&p.um(json!({"stress": {"api": "GET /nada", "vezes": 5}})), "[não aguentou a carga] 10 pessoas ao mesmo tempo, sem falhas: 5 de 5 chamadas falharam (404 × 5)");
    let fora = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {url}\napis: {{ fora: \"http://{}\" }}\n", url.trim_start_matches("http://").replace("127.0.0.1", "localtest.me")));
    let t = fora.um(json!({"stress": {"api": "GET fora:/", "vezes": 1}}));
    assert!(t.contains("carga bloqueada em localtest.me") || t.contains("não respondeu"), "{t}");
}

#[test]
fn modulo_de_fora_entra_pelo_prova_yaml() {
    let comando = if cfg!(windows) { "cmd /c type saida.jsonl" } else { "cat saida.jsonl" };
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {}\nmodulos:\n  ping: {{ comando: {comando}, guia: \"ping: rota\" }}\n", *APP));
    std::fs::write(p.pasta.join("saida.jsonl"), "{\"passo\":\"Medir\"}\n{\"conferir\":\"responde\",\"problema\":null}\n").unwrap();
    passou(&p.um(json!({"ping": "/boa"})));
    std::fs::write(p.pasta.join("saida.jsonl"), "{\"conferir\":\"responde\",\"problema\":\"demorou\",\"tipo\":\"ficou lento\"}\n").unwrap();
    tem(&p.provar(json!({})), "REGREDIU");
    tem(&p.um(json!({"pong": "/boa"})), "\"pong\" não existe. Módulos: stress, responsivo, ping");
}

#[test]
fn baseline_cresce_mostra_regressao_e_aceita_falha_conhecida() {
    let quebrado = std::sync::Arc::new(AtomicBool::new(false));
    let q = quebrado.clone();
    let url = servidor(move |p| dados(if p.rota == "/a" && q.load(Ordering::SeqCst) { 500 } else { 200 }, json!({})));
    let repo = pasta();
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::create_dir_all(repo.join(".git/refs/heads")).unwrap();
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
    std::fs::create_dir_all(repo.join(".git/refs/heads/feature")).unwrap();
    std::fs::write(repo.join(".git/refs/heads/feature/x"), "0123456789abcdef0123456789abcdef01234567\n").unwrap();
    let doc = repo.join("docs/LOJA-1-entendimento.md");
    std::fs::write(&doc, "### RN-01 — a\n- b\n### RN-02 — c\n- d\n").unwrap();
    let doc = doc.to_string_lossy().into_owned();
    let raiz = pasta().join("projetos");
    let roda = |a: &[&str]| cli(&raiz, a);

    let (t, codigo) = roda(&["regras", &doc]);
    assert_eq!(codigo, 2);
    tem(&t, "prova projeto <nome>");
    tem(&roda(&["projeto", "loja", &repo.to_string_lossy(), "--api", &url]).0, "criado");
    let m = Mcp::em(raiz.clone());
    let c = |r: &str, rota: &str| json!({"regra": r, "cenario": "x", "quando": [{"api": format!("GET {rota}")}], "entao": [{"resposta": {"status": 200}}]});
    tem(&m.chamar("provar", json!({"entendimento": doc, "cenarios": [c("RN-01", "/a")]})).0, "✗ 1 de 2 provadas · +1 na baseline");
    tem(&m.chamar("provar", json!({"entendimento": "LOJA-1", "cenarios": [c("RN-02", "/b")]})).0, "✓ 2 de 2 provadas · +1 na baseline");
    // O repositório da pessoa continua como estava.
    assert_eq!(std::fs::read_dir(repo.join("docs")).unwrap().count(), 1);
    let relatorio = std::fs::read_to_string(raiz.join("loja/historias/LOJA-1-provas.md")).unwrap();
    tem(&relatorio, "no ramo `feature/x`, commit `0123456`");

    quebrado.store(true, Ordering::SeqCst);
    let (t, codigo) = roda(&["rodar"]);
    assert_eq!(codigo, 1);
    tem(&t, "loja/LOJA-1\nREGREDIU (passava desde ");
    tem(&t, "✗ 1 de 2 provadas em 1 história, 1 projeto · 2 cenários");
    tem(&roda(&["rodar", "loja", "--falhas"]).0, "· 1 cenário em");
    tem(&roda(&["rodar", "loja", "--novos"]).0, "· 2 cenários em");
    // Uma regressão não apaga a baseline: continua sendo regressão na próxima vez.
    tem(&m.chamar("provar", json!({"entendimento": "loja"})).0, "REGREDIU");
    tem(&roda(&["baseline", "loja", "--aceitar"]).0, "aceita por enquanto: LOJA-1 RN-01 \"x\"");
    let (t, codigo) = roda(&["rodar", "loja"]);
    assert_eq!(codigo, 0, "{t}");
    tem(&t, "✓ 1 de 2 provadas, 1 com falha conhecida");
    quebrado.store(false, Ordering::SeqCst);
    tem(&roda(&["rodar", "LOJA-1"]).0, "✓ 2 de 2 provadas, 1 cenário voltou a passar");
    // Cenário de outro dia sai do --novos.
    let arquivo = raiz.join("loja/prova-baseline.json");
    let b = std::fs::read_to_string(&arquivo).unwrap();
    let mut v: Value = serde_json::from_str(&b).unwrap();
    v["cenarios"]["LOJA-1 · RN-01 · x"]["criado"] = "2020-01-01T10:00:00-03:00".into();
    std::fs::write(&arquivo, v.to_string()).unwrap();
    tem(&roda(&["rodar", "loja", "--novos"]).0, "· 1 cenário em");
    tem(&roda(&["rodar", "loja", "--desde", "01/01/2020"]).0, "· 2 cenários em");
    // O documento mudou no repositório: a cópia acompanha.
    std::fs::write(&doc, "### RN-01 — a\n- b\n### RN-02 — c\n- mudou\n").unwrap();
    tem(&m.chamar("regras", json!({"entendimento": "loja/LOJA-1"})).0, "RN-02 a regra ou o cenário mudou");
    tem(&roda(&["relatos"]).0, "este documento não é de um projeto cadastrado");
}

#[test]
fn ponto_so_vira_corrigido_quando_o_mesmo_cenario_passa() {
    let certo = std::sync::Arc::new(AtomicBool::new(false));
    let c = certo.clone();
    let url = servidor(move |_| dados(if c.load(Ordering::SeqCst) { 409 } else { 500 }, json!({"mensagem": "Já existe"})));
    let novo = || Projeto::com("### RN-01 — a\n- Então vale\n", &format!("api: {url}\n"));
    let caso = |s: u16| json!({"quando": [{"api": "POST /r", "corpo": {}}], "entao": [{"resposta": {"status": s}}]});
    let contagem = |p: &Projeto| cli(&MCP.projetos, &["painel", &p.pasta.to_string_lossy()]).0.lines().last().unwrap().to_string();
    let (p, outro) = (novo(), novo());
    tem(&p.um(caso(409)), "[erro interno] POST /r: status 409: status 500 (\"Já existe\")");
    assert_eq!(contagem(&p), "1 abertos, 0 corrigidos");
    outro.um(caso(409));
    outro.um(caso(500)); // mudar o cenário para passar não é correção
    assert_eq!(contagem(&outro), "0 abertos, 0 corrigidos");
    certo.store(true, Ordering::SeqCst);
    p.provar(json!({}));
    assert_eq!(contagem(&p), "0 abertos, 1 corrigidos");
    tem(&p.ler("prova-painel.html"), "na primeira execução eram 0");
}

#[test]
fn uma_historia_com_problema_nao_impede_as_outras() {
    let raiz = pasta();
    for (nome, cenarios) in [("a", "- {quebrado"), ("b", "- {regra: RN-01, cenario: x, quando: [{api: GET /nome}], entao: [{resposta: {status: 200}}]}")] {
        std::fs::create_dir_all(raiz.join(nome)).unwrap();
        std::fs::write(raiz.join(nome).join("prova.yaml"), format!("api: {}\n", *APP)).unwrap();
        std::fs::write(raiz.join(nome).join("X-entendimento.md"), "### RN-01 — a\n- b\n").unwrap();
        std::fs::write(raiz.join(nome).join("X-cenarios.yaml"), cenarios).unwrap();
    }
    let (t, codigo) = cli(&MCP.projetos, &["rodar", &raiz.to_string_lossy()]);
    assert_eq!(codigo, 1);
    tem(&t, "a/X\n✗ não rodou: X-cenarios.yaml");
    tem(&t, "✗ 1 de 1 provadas em 2 histórias, 2 projetos");
}

/// Um agente sem MCP faz o mesmo pelo terminal.
#[test]
fn da_para_usar_so_pelo_terminal() {
    let p = Projeto::novo();
    let (t, _) = cli(&MCP.projetos, &["tela", &p.doc(), r#"[{"abrir":"/tela"}]"#]);
    tem(&t, "combobox \"Cor\" [Azul, Verde]");
    let novos = p.pasta.join("novos.json");
    std::fs::write(&novos, json!([{"regra": "RN-01", "cenario": "x", "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 200}}]}]).to_string()).unwrap();
    let (t, codigo) = cli(&MCP.projetos, &["rodar", &p.doc(), "--cenarios", &novos.to_string_lossy()]);
    assert_eq!(codigo, 0, "{t}");
    let repo = pasta();
    std::fs::write(repo.join("CLAUDE.md"), "minhas regras\n").unwrap();
    let alvo = repo.to_string_lossy().into_owned();
    tem(&cli(&MCP.projetos, &["contexto", "--gravar", &alvo]).0, "atualizado: AGENTS.md, CLAUDE.md");
    tem(&cli(&MCP.projetos, &["contexto", "--gravar", &alvo]).0, "já estava em dia");
    assert_eq!(std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap(), "minhas regras\n\n@AGENTS.md\n");
}

#[test]
fn mcp_responde_o_combinado_e_nao_cai() {
    let m = Mcp::abrir();
    let l = m.pedir("tools/list", json!({}));
    let nomes: Vec<&str> = l["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(nomes, ["regras", "tela", "provar"]);
    // A lista de ferramentas entra no contexto da IA em toda conversa.
    assert!(l["result"]["tools"].to_string().len() < 1300);
    m.crua(b"isto nao e json");
    m.crua(b"");
    m.crua(b"[]");
    m.crua(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(m.pedir("nada", json!({}))["error"]["code"], -32601);
    assert!(m.chamar("outra", json!({})).1);
    assert!(m.chamar("provar", json!({})).1);
    assert!(m.chamar("provar", json!({"entendimento": 5, "cenarios": {"a": 1}})).1);
    assert_eq!(m.pedir("ping", json!({}))["result"], json!({}));
}

// ---------- falhas que a revisão do código achou: a prova não pode ficar verde sem ter provado ----------

#[test]
fn erro_da_aplicacao_nao_passa_por_conferencia_negativa() {
    let url = servidor(|p| match p.rota.as_str() {
        "/quebrada" => dados(500, json!({"message": "estourou"})),
        "/itens" => dados(200, json!({"itens": [{"cpf": "1"}]})),
        _ => dados(404, json!({"message": "não existe"})),
    });
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {url}\nrepetir: false\n"));
    let t = p.um(json!({"quando": [{"api": "GET /quebrada"}], "entao": [{"resposta": {"nao_contem": {"cpf": "1"}}}]}));
    tem(&t, "[erro interno] GET /quebrada: não contém {\"cpf\":\"1\"}: status 500");
    let t = p.um(json!({"quando": [{"api": "GET /itens"}], "entao": [{"api": "GET /sumiu", "cabecalhos_recebidos": {"x-segredo": null}}]}));
    tem(&t, "status 404");
    // Caminho errado em `em` não pode virar "não contém".
    let t = p.um(json!({"quando": [{"api": "GET /itens"}], "entao": [{"resposta": {"em": "lista", "nao_contem": {"cpf": "1"}}}]}));
    tem(&t, "a resposta não tem \"lista\"");
}

#[test]
fn tela_de_erro_nao_passa_no_responsivo() {
    let url = servidor(|_| Volta { status: 500, ..html("<h1>Erro</h1>") });
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("tela: {url}\n"));
    tem(&p.um(json!({"responsivo": "/x"})), "/x devolveu 500");
}

#[test]
fn parte_a_mao_nao_esconde_falha() {
    let p = Projeto::novo();
    let t = p.provar(json!({"cenarios": [
        {"regra": "RN-01", "manual": "ver o contrato em papel"},
        {"regra": "RN-01", "cenario": "x", "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 201}}]},
    ]}));
    tem(&t, "✗ 0 de 1 provadas");
}

#[test]
fn regra_que_nao_existe_no_projeto_e_erro() {
    let p = Projeto::novo();
    p.um(json!({"quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 200}}]}));
    let (t, codigo) = cli(&MCP.projetos, &["rodar", &p.pasta.to_string_lossy(), "RN-99"]);
    assert_eq!(codigo, 2, "{t}");
    tem(&t, "RN-99");
}

#[test]
fn baseline_estragada_nao_e_apagada() {
    let p = Projeto::novo();
    p.um(json!({"quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 200}}]}));
    std::fs::write(p.pasta.join("prova-baseline.json"), "{\"cenarios\": <<<<<<< HEAD").unwrap();
    tem(&p.provar(json!({})), "prova-baseline.json");
    tem(&p.ler("prova-baseline.json"), "<<<<<<< HEAD");
}

#[test]
fn historias_com_o_mesmo_nome_em_pastas_diferentes() {
    let p = Projeto::novo();
    for d in ["um", "dois"] {
        std::fs::create_dir_all(p.pasta.join(d)).unwrap();
        std::fs::write(p.pasta.join(d).join("X-entendimento.md"), "### RN-01 — a\n- b\n").unwrap();
        std::fs::write(p.pasta.join(d).join("X-cenarios.yaml"), "- {regra: RN-01, cenario: x, quando: [{api: GET /nome}], entao: [{resposta: {status: 200}}]}").unwrap();
    }
    cli(&MCP.projetos, &["rodar", &p.pasta.to_string_lossy()]);
    let b: Value = serde_json::from_str(&p.ler("prova-baseline.json")).unwrap();
    assert_eq!(b["cenarios"].as_object().unwrap().len(), 2, "{b}");
}

#[test]
fn cenarios_se_somam_e_mudanca_aparece() {
    let p = Projeto::novo();
    let c = |nome: &str, s: u16| json!({"regra": "RN-01", "cenario": nome, "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": s}}]});
    p.provar(json!({"cenarios": [c("um", 200)]}));
    passou(&p.provar(json!({"cenarios": [c("dois", 200)]})));
    let y = p.ler("X-cenarios.json");
    assert!(y.contains("um") && y.contains("dois"), "{y}");
    // Afrouxar um cenário não passa em silêncio.
    tem(&p.provar(json!({"cenarios": [json!({"regra": "RN-01", "cenario": "um", "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": [200, 404]}}]})]})), "1 cenário alterado");
    passou(&p.provar(json!({"cenarios": [{"regra": "RN-01", "cenario": "dois", "apagar": true}]})));
    assert!(!p.ler("X-cenarios.json").contains("dois"));
}

#[test]
fn o_jeito_simples_do_comeco_ao_fim() {
    let p = Projeto::com(
        "### RN-01 — a\n- b\n",
        &format!("tela: {}\nespera: 1\nlogin: {{ abrir: /entrar, Senha: \"${{PROVA_SENHA}}\", clicar: Entrar, ver: Painel }}\nblocos:\n  conta: {{ \"POST /auth\": {{ quem: bia }}, guardar: {{ chave: accessToken }} }}\n", *APP),
    );
    // Texto, lista e caixa de marcar se escrevem do mesmo jeito.
    let t = p.provar(json!({"cenarios": [
        {"regra": "RN-01", "cenario": "tela", "quando": {"abrir": "/tela", "Nome": "Ana", "Cor": "Verde", "Aceito": true}, "entao": {"ver": "aceitou true", "Nome": "Ana", "Cor": "Verde"}},
        {"regra": "RN-01", "cenario": "api", "dado": {"usar": "conta como B"}, "quando": {"POST /auth": {"quem": "{{chaveB}}"}}, "entao": {"status": 200, "accessToken": "chave-secreta-chave-secreta-bia", "GET /nome": {"nome": "José"}, "GET /nada": 404}},
        {"regra": "RN-01", "cenario": "curto", "quando": "GET /nome", "entao": {"nome": "José"}},
    ]}));
    tem(&t, "✓ 1 de 1 provadas · +3 na baseline");
    let j = p.ler("X-cenarios.json");
    tem(&j, r#"      "Cor": "Verde","#);
    tem(&j, r#"    "quando": "GET /nome","#);
    // Rodar do arquivo dá o mesmo, e trocar para o jeito comprido não conta como mudança.
    passou(&p.provar(json!({})));
    let t = p.provar(json!({"cenarios": [{"regra": "RN-01", "cenario": "curto", "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"contem": {"nome": "José"}}}]}]}));
    passou(&t);
    assert!(!t.contains("alterado"), "{t}");
    assert_eq!(p.ler("X-cenarios.json"), j);
    // Um campo errado na resposta falha, não passa em branco.
    tem(&p.um(json!({"quando": "GET /nome", "entao": {"nome": "Ana"}})), "nome = \"José\"");
}

/// O leitor de JSON comum guardaria só o último `clicar`, e um passo sumiria sem aviso.
#[test]
fn chave_repetida_e_recusada() {
    let p = Projeto::novo();
    let c = r#"[{"regra":"RN-01","cenario":"x","quando":{"abrir":"/tela","clicar":"Salvar","Nome":"x","clicar":"Apagar"},"entao":{"ver":"ficou"}}]"#;
    let aviso = "\"clicar\" aparece duas vezes";
    tem(&MCP.chamar("provar", json!({"entendimento": p.doc(), "cenarios": c})).0, aviso);
    let mut filho = programa(&MCP.projetos).arg("mcp").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let pedido = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"provar","arguments":{{"entendimento":{},"cenarios":{c}}}}}}}"#, json!(p.doc()));
    std::io::Write::write_all(&mut filho.stdin.take().unwrap(), (pedido + "\n").as_bytes()).unwrap();
    tem(&String::from_utf8_lossy(&filho.wait_with_output().unwrap().stdout), "aparece duas vezes");
    std::fs::write(p.pasta.join("X-cenarios.json"), c).unwrap();
    tem(&p.provar(json!({})), aviso);
    // Vírgula sobrando é o erro mais comum de quem escreve à mão, e não muda o sentido.
    std::fs::write(p.pasta.join("X-cenarios.json"), r#"[{"regra":"RN-01","cenario":"x","quando":"GET /nome","entao":{"nome":"José",},},]"#).unwrap();
    passou(&p.provar(json!({})));
}

#[test]
fn quem_tem_yaml_continua_no_yaml() {
    let p = Projeto::novo();
    std::fs::write(p.pasta.join("X-cenarios.yaml"), "- {regra: RN-01, cenario: um, quando: [{api: GET /nome}], entao: [{resposta: {status: 200}}]}").unwrap();
    passou(&p.provar(json!({"cenarios": [{"regra": "RN-01", "cenario": "dois", "quando": "GET /nome", "entao": {"status": 200}}]})));
    let y = p.ler("X-cenarios.yaml");
    assert!(y.contains("cenario: um\n  quando: GET /nome\n  entao:\n    status: 200") && y.contains("dois"), "{y}");
    assert!(!p.pasta.join("X-cenarios.json").exists());
    std::fs::write(p.pasta.join("X-cenarios.json"), "[]").unwrap();
    tem(&p.provar(json!({})), "em .json e em .yaml");
}

#[test]
fn bloco_que_chama_a_si_mesmo_nao_derruba() {
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {}\nblocos:\n  x:\n    - usar: x\n", *APP));
    tem(&p.um(json!({"dado": [{"usar": "x"}], "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 200}}]})), "chama a si mesmo");
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {}\nlogin:\n  - ver: 3\n", *APP));
    tem(&p.um(json!({"quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"status": 200}}]})), "prova.yaml login passo 1: ver recebe um texto");
}

#[test]
fn carga_so_em_rede_privada_de_verdade() {
    // Um nome que só começa parecido com um IP interno é de fora.
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {}\napis: {{ fora: \"http://10.exemplo.invalid\" }}\n", *APP));
    let t = p.um(json!({"stress": {"api": "GET fora:/", "vezes": 1}}));
    assert!(t.contains("carga bloqueada em 10.exemplo.invalid") || t.contains("não respondeu em"), "{t}");
}

#[test]
fn resposta_para_a_ia_tem_tamanho_limitado() {
    let regras: String = (10..99).map(|i| format!("### RN-{i} — regra\n- b\n")).collect();
    let p = Projeto::com(&regras, &format!("api: {}\nrepetir: false\n", *APP));
    let l: Vec<Value> = (10..99).map(|i| json!({"regra": format!("RN-{i}"), "cenario": "x".repeat(60), "quando": [{"api": "GET /nome"}], "entao": [{"resposta": {"contem": "y".repeat(300)}}]})).collect();
    let t = p.provar(json!({"cenarios": l}));
    assert!(t.len() < 9000, "{} letras", t.len());
    tem(&t, "✗ 0 de 89 provadas");
    tem(&t, "falhas a mais");
}

#[test]
fn modulo_que_escreve_muito_erro_nao_e_interrompido() {
    if !cfg!(windows) {
        return;
    }
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {}\nmodulos:\n  ping: {{ comando: cmd /c .\\barulho.cmd, guia: \"ping\" }}\n", *APP));
    std::fs::write(p.pasta.join("barulho.cmd"), "@echo off\r\nfor /L %%i in (1,1,3000) do @echo barulho barulho barulho 1>&2\r\necho {\"conferir\":\"fim\",\"problema\":null}\r\n").unwrap();
    passou(&p.um(json!({"ping": 1})));
}

#[test]
fn nao_contem_em_resposta_nao_json_nao_passa() {
    let p = Projeto::novo();
    let t = p.um(json!({"quando": "GET /boa", "entao": {"nao_contem": {"cpf": "1"}}}));
    tem(&t, "a resposta não é JSON");
    passou(&p.um(json!({"quando": "GET /boa", "entao": {"nao_contem": "Inexistente"}})));
}

#[test]
fn tipos_invalidos_em_conferencia_e_stress_sao_recusados() {
    let p = Projeto::novo();
    for (caso, esperado) in [
        (json!({"quando": "GET /nome", "entao": [{"resposta": {"cabecalhos_recebidos": {}}}]}), "cabecalhos_recebidos"),
        (json!({"quando": "GET /nome", "entao": [{"resposta": {"ordem": 123}}]}), "ordem"),
        (json!({"quando": "GET /nome", "entao": [{"api": "GET /nome", "status": 200, "ate": "5"}]}), "ate"),
        (json!({"stress": {"api": "GET /nome", "vezes": 2, "p95": "500"}}), "p95"),
        (json!({"stress": {"api": "GET /nome", "vezes": 2, "sucessos": "1"}}), "sucessos"),
        (json!({"stress": {"api": "GET /nome", "vezes": 2, "aceita": 200}}), "aceita"),
    ] {
        tem(&p.um(caso), esperado);
    }
}

#[test]
fn stress_expande_variaveis_na_rota_sem_corpo() {
    let url = servidor(|p| dados(if p.rota == "/carros?placa=ABC123" { 200 } else { 400 }, json!({})));
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("api: {url}\n"));
    passou(&p.um(json!({"dados": {"placa": "ABC123"}, "stress": {"api": "GET /carros?placa={{placa}}", "pessoas": 2, "vezes": 4}})));
}

#[test]
fn responsivo_sem_abrir_barra_pagina_de_erro() {
    let url = servidor(|_| Volta { status: 500, ..html("<h1>Erro</h1>") });
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("tela: {url}\n"));
    tem(&p.um(json!({"dado": [{"abrir": "/x"}], "responsivo": {"larguras": [360]}})), "devolveu 500");
}

#[test]
fn apagar_ultimo_cenario_limpa_baseline_resultados_e_painel() {
    let p = Projeto::novo();
    tem(&p.um(json!({"quando": "GET /nome", "entao": {"status": 201}})), "status 200");
    let t = p.provar(json!({"cenarios": [{"regra": "RN-01", "cenario": "x", "apagar": true}]}));
    tem(&t, "RN-01 sem cenário");
    let b: Value = serde_json::from_str(&p.ler("prova-baseline.json")).unwrap();
    assert!(b["cenarios"].as_object().unwrap().is_empty(), "{b}");
    assert_eq!(p.ler("X-provas/resultados.json"), "[]");
    let (resumo, codigo) = cli(&MCP.projetos, &["painel", &p.pasta.to_string_lossy()]);
    assert_eq!(codigo, 0, "{resumo}");
    tem(&resumo, "0 abertos, 0 corrigidos");
}

#[test]
fn texto_oculto_nao_passa_em_ver() {
    let url = servidor(|_| html(r#"<div><span>Carro</span><span style="display:none"> cadastrado</span></div><p style="visibility:hidden">Secreto</p>"#));
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("tela: {url}\nespera: 1\nrepetir: false\n"));
    tem(&p.um(json!({"quando": {"abrir": "/"}, "entao": {"ver": "Carro cadastrado"}})), "não apareceu");
    tem(&p.um(json!({"quando": {"abrir": "/"}, "entao": {"ver": "Secreto"}})), "não apareceu");
    passou(&p.um(json!({"quando": {"abrir": "/"}, "entao": {"ver": "Carro"}})));
}

#[test]
fn resposta_sem_chamada_previa_nao_e_erro_interno() {
    let p = Projeto::novo();
    let t = p.um(json!({"quando": [{"abrir": "/boa"}], "entao": [{"resposta": {"status": 200}}]}));
    tem(&t, "[resultado diferente]");
    assert!(!t.contains("[erro interno]"), "{t}");
}

#[test]
fn login_em_duas_etapas_usa_cabecalho_com_variavel_no_passo() {
    let a = &*APP;
    let p = Projeto::com(
        "### RN-01 — a\n- b\n",
        &format!("api: {a}\nlogin:\n  - api: POST /auth\n    corpo: {{ quem: ana }}\n  - guardar: {{ chave: accessToken }}\n  - api: GET /eu\n    cabecalhos: {{ Authorization: \"Bearer {{{{chave}}}}\" }}\n    contem: {{ quem: ana }}\n"),
    );
    passou(&p.um(json!({"quando": "GET /nome", "entao": {"status": 200}})));
}

#[test]
fn valor_confere_checkbox_marcado_e_desmarcado() {
    let p = Projeto::novo();
    passou(&p.um(json!({"quando": {"abrir": "/tela"}, "entao": {"Aceito": false}})));
    passou(&p.um(json!({"quando": {"abrir": "/tela", "Aceito": true}, "entao": {"Aceito": true}})));
    tem(&p.um(json!({"quando": {"abrir": "/tela", "Aceito": true}, "entao": {"Aceito": false}})), "Aceito tem \"true\"");
}

#[test]
fn upload_envia_arquivo_do_projeto_e_bloqueia_de_fora() {
    let url = servidor(|_| html(r#"<label>Anexo<input type=file onchange="r.textContent=this.files[0]?.name??''"></label><p id=r></p>"#));
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("tela: {url}\nespera: 1\nrepetir: false\n"));
    std::fs::write(p.pasta.join("anexo.txt"), "oi").unwrap();
    passou(&p.um(json!({"quando": {"abrir": "/", "Anexo": "anexo.txt"}, "entao": {"ver": "anexo.txt"}})));
    let fora = pasta().join("segredo.txt");
    std::fs::write(&fora, "nao pode").unwrap();
    tem(&p.um(json!({"quando": {"abrir": "/", "Anexo": fora.to_string_lossy()}, "entao": {"ver": "segredo.txt"}})), "só é permitido enviar arquivos da pasta do projeto ou do repositório");
}

#[test]
fn interage_com_iframe_do_mesmo_dominio() {
    let url = servidor(|p| match p.rota.as_str() {
        "/quadro" => html(r#"<label>Campo<input></label><button onclick="r.textContent='dentro '+document.querySelector('input').value">Enviar</button><p id=r></p>"#),
        _ => html(r#"<h1>Fora</h1><iframe src="/quadro" style="width:400px;height:200px;border:0"></iframe>"#),
    });
    let p = Projeto::com("### RN-01 — a\n- b\n", &format!("tela: {url}\nespera: 2\n"));
    let (lista, erro) = MCP.chamar("tela", json!({"entendimento": p.doc(), "passos": [{"abrir": "/"}]}));
    assert!(!erro, "{lista}");
    tem(&lista, "textbox \"Campo\"");
    tem(&lista, "button \"Enviar\"");
    passou(&p.um(json!({"quando": {"abrir": "/", "Campo": "oi", "clicar": "Enviar"}, "entao": {"ver": "dentro oi", "Campo": "oi"}})));
}

#[test]
fn painel_diferencia_falha_aceita_por_enquanto() {
    let p = Projeto::novo();
    tem(&p.um(json!({"quando": "GET /nome", "entao": {"status": 201}})), "status 200");
    tem(&cli(&MCP.projetos, &["baseline", &p.pasta.to_string_lossy(), "--aceitar"]).0, "aceita por enquanto");
    let (resumo, codigo) = cli(&MCP.projetos, &["painel", &p.pasta.to_string_lossy()]);
    assert_eq!(codigo, 0, "{resumo}");
    let html = p.ler("prova-painel.html");
    tem(&html, "aceita por enquanto");
    tem(&html, "abertos agora (1 aceito)");
}
