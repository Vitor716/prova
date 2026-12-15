//! Muitas pessoas chamando a mesma API ao mesmo tempo.
use super::Modulo;
use crate::base::*;
use crate::cenario::{gerar_dados, ler_rota, preencher};
use crate::executor::Sessao;
use crate::http;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const MAXIMO: [(&str, u64); 3] = [("pessoas", 200), ("segundos", 60), ("vezes", 5000)];
const CAMPOS: [&str; 10] = ["api", "corpo", "dados", "pessoas", "segundos", "vezes", "p95", "erros", "aceita", "sucessos"];
pub struct Stress;

/// Carga só em máquina local ou rede privada; qualquer outro endereço precisa ser liberado por uma pessoa.
fn da_casa(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(i)) => i.is_loopback() || i.is_private(),
        Ok(IpAddr::V6(i)) => i.is_loopback() || i.is_unique_local(),
        Err(_) => host == "localhost" || host.ends_with(".localhost") || host.ends_with(".test"),
    }
}

fn percentil(ordenados: &[f64], p: f64) -> f64 {
    let i = (p / 100.0 * ordenados.len() as f64).ceil() as usize;
    ordenados.get(i.saturating_sub(1).min(ordenados.len().saturating_sub(1))).copied().unwrap_or(0.0)
}

impl Modulo for Stress {
    fn nome(&self) -> &str {
        "stress"
    }
    fn guia(&self) -> &str {
        r#"stress no lugar de quando: {stress:{api:"GET /rota",corpo?,dados?,pessoas:20,segundos:10 | vezes:50,p95?:ms,erros?:% aceito,aceita?:[status],sucessos?:quantas podem dar certo}}. Para provar que nada duplica: vezes:10, sucessos:1 e entao com quantidade."#
    }
    fn exclusivo(&self) -> bool {
        true
    }

    fn validar(&self, v: &Value) -> Res<()> {
        let Some(o) = v.as_object() else { return uso("recebe {api, pessoas, segundos ou vezes}") };
        if let Some(k) = o.keys().find(|k| !CAMPOS.contains(&k.as_str())) {
            return uso(format!("\"{k}\" não existe"));
        }
        if v["api"].as_str().and_then(ler_rota).is_none() {
            return uso("api é \"METODO /rota\"");
        }
        if o.contains_key("segundos") && o.contains_key("vezes") {
            return uso("use segundos ou vezes, não os dois");
        }
        for (k, max) in MAXIMO {
            if o.get(k).is_some_and(|x| !x.as_u64().is_some_and(|n| (1..=max).contains(&n))) {
                return uso(format!("{k} vai de 1 a {max}"));
            }
        }
        if o.get("p95").is_some_and(|x| !x.as_f64().is_some_and(|n| n > 0.0 && n.is_finite())) {
            return uso("p95 recebe o tempo máximo em ms");
        }
        if o.get("erros").is_some_and(|x| !x.as_f64().is_some_and(|n| (0.0..=100.0).contains(&n))) {
            return uso("erros recebe a porcentagem aceita, de 0 a 100");
        }
        if o.get("sucessos").is_some_and(|x| x.as_u64().is_none()) {
            return uso("sucessos recebe um número inteiro");
        }
        if o.get("aceita").is_some_and(|x| !x.as_array().is_some_and(|l| !l.is_empty() && l.iter().all(|n| n.as_u64().is_some_and(|c| (100..=599).contains(&c))))) {
            return uso("aceita recebe uma lista de códigos HTTP, como [201, 409]");
        }
        if o.get("dados").is_some_and(|x| !x.is_object()) {
            return uso("dados recebe {nome: modelo}");
        }
        Ok(())
    }

    fn rodar(&self, v: &Value, s: &mut Sessao) -> Res<()> {
        let api_bruta = v["api"].as_str().unwrap_or("");
        let tem_var_local = v["dados"].as_object().is_some_and(|d| d.keys().any(|k| api_bruta.contains(&format!("{{{{{k}}}}}"))));
        let api_base = if tem_var_local { v["api"].clone() } else { preencher(&v["api"], &s.vars)? };
        let base = s.pedido(&json!({"api": api_base}))?;
        let host = base.url.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(String::from)).unwrap_or_default();
        if !da_casa(&host.to_lowercase()) && !s.cfg.permitir_carga.iter().any(|h| h.eq_ignore_ascii_case(&host)) {
            return Err(falha(format!("carga bloqueada em {host}. Se for ambiente de teste, inclua em permitir_carga no prova.yaml")));
        }
        let pessoas = v["pessoas"].as_u64().unwrap_or(10);
        let vezes = v["vezes"].as_u64();
        let agente = http::agente(Duration::from_secs(30), pessoas as usize);
        let iniciadas = AtomicU64::new(0);
        let inicio = Instant::now();
        let fim = inicio + Duration::from_secs(v["segundos"].as_u64().unwrap_or(5));
        let modelo = json!({"api": v["api"], "corpo": v.get("corpo")});
        let tem_corpo = v.get("corpo").is_some();
        let pessoa = |s: &Sessao| -> Res<Vec<(f64, String)>> {
            let mut feitas = vec![];
            loop {
                if vezes.map_or_else(|| Instant::now() >= fim, |n| iniciadas.fetch_add(1, Ordering::Relaxed) >= n) {
                    return Ok(feitas);
                }
                let p = if tem_corpo || v.get("dados").is_some() {
                    let mut vars = s.vars.clone();
                    vars.extend(gerar_dados(v.get("dados")));
                    let mut m = preencher(&modelo, &vars)?;
                    if !tem_corpo {
                        m.as_object_mut().unwrap().remove("corpo");
                    }
                    s.pedido(&m)?
                } else {
                    base.clone()
                };
                let t = Instant::now();
                let status = match http::enviar(&agente, &p) {
                    Ok(mut r) => match std::io::copy(&mut r.body_mut().as_reader(), &mut std::io::sink()) {
                        Ok(_) => r.status().as_u16().to_string(),
                        Err(_) => "sem resposta".into(),
                    },
                    Err(_) => "sem resposta".into(),
                };
                feitas.push((t.elapsed().as_secs_f64() * 1000.0, status));
            }
        };
        let todas: Vec<(f64, String)> = std::thread::scope(|e| {
            let linhas: Vec<_> = (0..pessoas).map(|_| e.spawn(|| pessoa(s))).collect();
            linhas.into_iter().map(|l| l.join().unwrap_or_else(|_| Err(falha("a carga parou no meio")))).collect::<Res<Vec<_>>>()
        })?
        .into_iter()
        .flatten()
        .collect();
        let duracao = inicio.elapsed().as_secs_f64();
        let mut tempos: Vec<f64> = todas.iter().map(|x| x.0).collect();
        tempos.sort_by(f64::total_cmp);
        let mut respostas: BTreeMap<String, usize> = BTreeMap::new();
        for (_, st) in &todas {
            *respostas.entry(st.clone()).or_default() += 1;
        }
        let numero = |st: &str| st.parse::<u64>().unwrap_or(999);
        let boa = |st: &str| v["aceita"].as_array().map_or_else(|| numero(st) < 400, |l| l.iter().any(|x| x.as_u64() == Some(numero(st))));
        let ruins: Vec<_> = respostas.iter().filter(|(st, _)| !boa(st)).collect();
        let falhas: usize = ruins.iter().map(|(_, q)| **q).sum();
        let total = todas.len();
        let (p50, p95, pior) = (percentil(&tempos, 50.0).round(), percentil(&tempos, 95.0).round(), tempos.last().copied().unwrap_or(0.0).round());
        let ritmo = (total as f64 / duracao).round();
        let contar = |l: &mut dyn Iterator<Item = (&String, &usize)>| l.map(|(st, q)| format!("{st} × {q}")).collect::<Vec<_>>().join(", ");
        s.medidas = Some(json!({"pessoas": pessoas, "chamadas": total, "porSegundo": ritmo, "p50": p50, "p95": p95, "maximo": pior, "falhas": falhas, "respostas": respostas}));
        s.registrar(
            &format!("{pessoas} pessoas ao mesmo tempo em {}", base.api),
            Some(format!(
                "{total} chamadas em {duracao:.1} s ({ritmo} por segundo)\nmetade respondeu em até {p50} ms; 95% em até {p95} ms; a mais lenta em {pior} ms\nrespostas: {}",
                contar(&mut respostas.iter())
            )),
        );
        let limite = v["erros"].as_f64().unwrap_or(0.0);
        let aceito = if limite > 0.0 { format!("até {limite}% de falhas") } else { "sem falhas".into() };
        let problema = (falhas as f64 * 100.0 / total.max(1) as f64 > limite).then(|| format!("{falhas} de {total} chamadas falharam ({})", contar(&mut ruins.iter().map(|x| (x.0, x.1)))));
        s.anotar(&format!("{pessoas} pessoas ao mesmo tempo, {aceito}"), problema, "não aguentou a carga");
        if let Some(n) = v["sucessos"].as_u64() {
            let certas = respostas.iter().filter(|(st, _)| (200..300).contains(&numero(st))).map(|(_, q)| *q as u64).sum::<u64>();
            let tipo = if certas > n { "aceitou o que devia barrar" } else { "barrou o que devia aceitar" };
            s.anotar(&format!("Só {n} de {} pode dar certo", vezes.unwrap_or(total as u64)), (certas != n).then(|| format!("{certas} deram certo")), tipo);
        }
        if let Some(max) = v["p95"].as_f64() {
            s.anotar(&format!("95% das respostas em até {max} ms"), (p95 > max).then(|| format!("levou {p95} ms")), "ficou lento");
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn carga_so_dentro_de_casa() {
        for h in ["localhost", "127.0.0.1", "10.0.0.8", "192.168.1.2", "172.20.0.1", "[::1]", "app.test"] {
            assert!(super::da_casa(h), "{h}");
        }
        for h in ["example.com", "10.example.com", "127.0.0.1.example.com", "192.168.example.com", "localhost.example.com", "172.32.0.1", "8.8.8.8"] {
            assert!(!super::da_casa(h), "{h}");
        }
    }
}
