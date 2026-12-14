//! Módulos: entram no lugar do `quando` de um cenário.
mod externo;
mod responsivo;
mod stress;
use crate::base::*;
use crate::documento::Cfg;
use crate::executor::Sessao;
use serde_json::Value;

pub trait Modulo: Send + Sync {
    fn nome(&self) -> &str;
    /// Uma linha para a IA saber usar.
    fn guia(&self) -> &str;
    fn usa_tela(&self) -> bool {
        false
    }
    /// Roda sozinho, sem outro cenário ao mesmo tempo, porque mede tempo.
    fn exclusivo(&self) -> bool {
        false
    }
    fn validar(&self, _valor: &Value) -> Res<()> {
        Ok(())
    }
    fn rodar(&self, valor: &Value, sessao: &mut Sessao) -> Res<()>;
}
pub type Modulos = Vec<Box<dyn Modulo>>;

pub fn carregar(cfg: &Cfg) -> Res<Modulos> {
    let mut l: Modulos = vec![Box::new(stress::Stress), Box::new(responsivo::Responsivo)];
    for (nome, m) in &cfg.modulos {
        if l.iter().any(|x| x.nome() == nome) {
            return uso(format!("módulo {nome} já existe"));
        }
        l.push(Box::new(externo::Externo::ler(nome, m)?));
    }
    Ok(l)
}

pub fn do_cenario<'a>(c: &Value, modulos: &'a Modulos) -> Option<&'a dyn Modulo> {
    modulos.iter().find(|m| c.get(m.nome()).is_some()).map(|m| m.as_ref())
}
