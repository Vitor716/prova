//! A mesma tela em várias larguras.
use super::Modulo;
use crate::base::*;
use crate::cenario::rota_ok;
use crate::executor::{Sessao, tela};
use serde_json::{Value, json};
use std::time::Duration;

const MEDIR: &str = include_str!("responsivo.js");
pub struct Responsivo;

fn lista(v: &Value) -> String {
    let l: Vec<&str> = v.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    format!("{}{}", l[..l.len().min(3)].join(", "), if l.len() > 3 { format!(" e mais {}", l.len() - 3) } else { String::new() })
}

impl Modulo for Responsivo {
    fn nome(&self) -> &str {
        "responsivo"
    }
    fn guia(&self) -> &str {
        r#"responsivo no lugar de quando: {responsivo:"/rota"} ou {responsivo:{abrir:"/rota",larguras:[360,768,1280]}}. Confere sozinho se algo sai da tela, corta texto ou é pequeno para o dedo."#
    }
    fn usa_tela(&self) -> bool {
        true
    }

    fn validar(&self, v: &Value) -> Res<()> {
        if v.is_string() {
            return if rota_ok(v) { Ok(()) } else { uso("recebe uma rota, como /carros") };
        }
        let Some(o) = v.as_object() else { return uso("recebe uma rota ou {abrir, larguras}") };
        if let Some(k) = o.keys().find(|k| !["abrir", "larguras"].contains(&k.as_str())) {
            return uso(format!("\"{k}\" não existe"));
        }
        if o.get("abrir").is_some_and(|r| !rota_ok(r)) {
            return uso("abrir recebe uma rota, como /carros");
        }
        let vale = |l: &Value| l.as_array().is_some_and(|l| !l.is_empty() && l.iter().all(|x| x.as_u64().is_some_and(|n| (240..=3840).contains(&n))));
        if o.get("larguras").is_some_and(|l| !vale(l)) {
            return uso("larguras é uma lista de 240 a 3840");
        }
        Ok(())
    }

    fn rodar(&self, v: &Value, s: &mut Sessao) -> Res<()> {
        let rota = v.as_str().or(v["abrir"].as_str()).map(String::from);
        let larguras: Vec<u32> = v["larguras"].as_array().map_or(vec![360, 768, 1280], |l| l.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect());
        let tipo = "quebrou a tela";
        for (i, largura) in larguras.into_iter().enumerate() {
            let celular = largura < 600;
            s.aba()?.tamanho(largura, if celular { 780 } else { 800 }).map_err(falha)?;
            // Sem rota, mede a tela em que o `dado` parou: depois de entrar, fechar um aviso ou abrir um menu.
            match &rota {
                Some(r) => {
                    s.agir(&json!({ "abrir": r }), true)?;
                    let status = s.aba()?.status();
                    if status >= 400 {
                        return Err(falha(format!("{r} devolveu {status}; medir uma página de erro não prova nada")));
                    }
                }
                None if s.aba()?.em_branco() => return Err(falha("diga a rota em abrir ou chegue na tela pelos passos de dado")),
                None => std::thread::sleep(Duration::from_millis(200)),
            }
            let aba = s.aba()?;
            aba.quieta(Duration::from_secs(3)).map_err(falha)?;
            let _ = aba.avaliar("document.fonts.ready.then(() => 1)", Duration::from_secs(3));
            let m = aba.avaliar(&format!("({MEDIR})({celular})"), tela::LIMITE).map_err(falha)?;
            if i == 0 {
                s.anotar("A página se ajusta à largura do celular", (m["viewport"] != true).then(|| "falta a meta tag viewport com width=device-width".into()), tipo);
            }
            let sobra = m["sobra"].as_f64().unwrap_or(0.0);
            s.anotar(&format!("{largura}px: nada sai da tela"), (sobra > 1.0).then(|| format!("passa {sobra}px: {}", lista(&m["culpados"]))), tipo);
            for (campo, texto) in [("sumidos", "nada fica escondido depois da borda"), ("cortados", "nenhum texto cortado"), ("pequenos", "botões pequenos com espaço em volta")] {
                if m[campo].as_array().is_some_and(|l| !l.is_empty()) {
                    s.anotar(&format!("{largura}px: {texto}"), Some(lista(&m[campo])), tipo);
                }
            }
            s.foto(&format!("{largura}px"), &format!("Em {largura}px"), false, true)?;
        }
        Ok(())
    }
}
