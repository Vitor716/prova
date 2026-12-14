//! Compara o que a prova disse das aplicações públicas com o gabarito. Precisa delas no ar e de ter rodado antes:
//! cargo test --test gabarito -- --ignored --nocapture
use serde_json::Value;
use std::path::Path;

#[test]
#[ignore = "precisa das aplicações da pasta validacao no ar"]
fn igual_ao_gabarito() {
    let aqui = Path::new(env!("CARGO_MANIFEST_DIR")).join("validacao");
    let gabarito: Value = serde_yaml_ng::from_str(&std::fs::read_to_string(aqui.join("gabarito.yaml")).unwrap()).unwrap();
    let mut erros = vec![];
    for (projeto, esperado) in gabarito.as_object().unwrap() {
        let arquivo = aqui.join(projeto).join(format!("{projeto}-provas")).join("resultados.json");
        let Ok(texto) = std::fs::read_to_string(arquivo) else {
            println!("- {projeto}: ainda não rodou");
            continue;
        };
        let deu: Value = serde_json::from_str(&texto).unwrap();
        let mut certos = 0;
        let esperado = esperado.as_object().unwrap();
        for (nome, quer) in esperado {
            let Some(e) = deu.as_array().unwrap().iter().find(|e| format!("{} {}", e["regra"].as_str().unwrap(), e["cenario"].as_str().unwrap()) == *nome) else {
                erros.push(format!("{projeto} {nome}: não rodou"));
                continue;
            };
            // Parar no meio não é acusar a falha: é não ter chegado a conferir.
            let veio = if e["intermitente"] == true {
                "intermitente"
            } else if e["erro"].is_string() {
                "parou"
            } else if e["ok"] == true {
                "passa"
            } else {
                "falha"
            };
            if quer == veio || (quer == "intermitente" && veio != "parou") {
                certos += 1;
            } else {
                erros.push(format!("{projeto} {nome}: gabarito {quer}, prova {veio} {}", e["erro"]));
            }
        }
        println!("{projeto}: {certos} de {} iguais ao gabarito", esperado.len());
    }
    assert!(erros.is_empty(), "\n{}", erros.join("\n"));
}
