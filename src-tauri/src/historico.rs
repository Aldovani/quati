//! Histórico de quedas de cada conta: quando caiu, por quê e quanto tempo ficou
//! fora. Serve para ver se uma conta tem problema que se repete.
//!
//! Alimentado pelos status (`emit_status`): um status de "fora" abre uma queda,
//! `ok` (ou pausar a conta) fecha. Uma queda com o mesmo motivo que começa até
//! [`JUNTAR`] depois da anterior é a mesma queda (ex.: a página recarregou, mas
//! o jogo continuou sem conexão). Fica salvo em `historico.json`, com as últimas
//! [`GUARDAR`] quedas de cada conta.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const GUARDAR: usize = 100;
const JUNTAR: Duration = Duration::from_secs(120);

/// Status em que a conta está fora (ou parada esperando o jogador).
pub(crate) const FORA: &[&str] = &["retrying", "crashed", "frozen", "taken", "blocked", "login", "waiting"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Queda {
    /// Início e fim, em ms desde 1970. Sem fim: ainda fora.
    pub inicio: u64,
    pub fim: Option<u64>,
    pub status: String,
    pub detalhe: Option<String>,
}

pub struct Historico {
    arquivo: PathBuf,
    contas: Mutex<HashMap<String, Vec<Queda>>>,
}

fn agora_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Aplica um status à lista de quedas da conta. Devolve se mudou.
fn aplicar(quedas: &mut Vec<Queda>, status: &str, detalhe: Option<&str>, agora: u64) -> bool {
    let aberta = quedas.last().is_some_and(|q| q.fim.is_none());
    if FORA.contains(&status) {
        if aberta {
            return false; // continua fora (o motivo é o do começo)
        }
        if let Some(q) = quedas.last_mut() {
            let perto = q.fim.is_some_and(|f| agora.saturating_sub(f) <= JUNTAR.as_millis() as u64);
            if perto && q.status == status {
                q.fim = None;
                return true;
            }
        }
        quedas.push(Queda {
            inicio: agora,
            fim: None,
            status: status.to_string(),
            detalhe: detalhe.map(str::to_string),
        });
        if quedas.len() > GUARDAR {
            quedas.drain(..quedas.len() - GUARDAR);
        }
        return true;
    }
    if aberta && matches!(status, "ok" | "paused") {
        quedas.last_mut().unwrap().fim = Some(agora);
        return true;
    }
    false
}

impl Historico {
    pub fn new(arquivo: PathBuf) -> Self {
        let contas = fs::read_to_string(&arquivo)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, Vec<Queda>>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(id, mut quedas)| {
                // O app fechou com a conta fora: a queda termina na última notícia que temos.
                if let Some(q) = quedas.last_mut().filter(|q| q.fim.is_none()) {
                    q.fim = Some(q.inicio);
                }
                (id, quedas)
            })
            .collect();
        Self { arquivo, contas: Mutex::new(contas) }
    }

    pub fn registrar(&self, id: &str, status: &str, detalhe: Option<&str>) {
        let mut contas = self.contas.lock().unwrap();
        let quedas = contas.entry(id.to_string()).or_default();
        if aplicar(quedas, status, detalhe, agora_ms()) {
            self.salvar(&contas);
        }
    }

    pub fn forget(&self, id: &str) {
        let mut contas = self.contas.lock().unwrap();
        if contas.remove(id).is_some() {
            self.salvar(&contas);
        }
    }

    /// Quedas da conta, da mais nova para a mais antiga.
    pub fn listar(&self, id: &str) -> Vec<Queda> {
        let contas = self.contas.lock().unwrap();
        contas.get(id).map(|q| q.iter().rev().cloned().collect()).unwrap_or_default()
    }

    /// Quantas quedas cada conta teve nas últimas 24 horas.
    pub fn ultimas_24h(&self) -> HashMap<String, usize> {
        let desde = agora_ms().saturating_sub(24 * 3600 * 1000);
        let contas = self.contas.lock().unwrap();
        contas
            .iter()
            .map(|(id, q)| (id.clone(), q.iter().filter(|q| q.fim.is_none_or(|f| f >= desde)).count()))
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// Quedas da conta nas últimas 24 h: quantas, e a maior (duração em ms e motivo).
    pub fn dia(&self, id: &str) -> (usize, Option<(u64, String)>) {
        let agora = agora_ms();
        let desde = agora.saturating_sub(24 * 3600 * 1000);
        let contas = self.contas.lock().unwrap();
        let Some(quedas) = contas.get(id) else { return (0, None) };
        let dia: Vec<&Queda> = quedas.iter().filter(|q| q.fim.is_none_or(|f| f >= desde)).collect();
        let maior = dia
            .iter()
            .map(|q| (q.fim.unwrap_or(agora).saturating_sub(q.inicio.max(desde)), q.status.clone()))
            .max_by_key(|(d, _)| *d);
        (dia.len(), maior)
    }

    fn salvar(&self, contas: &HashMap<String, Vec<Queda>>) {
        let Ok(json) = serde_json::to_string(contas) else { return };
        let tmp = self.arquivo.with_extension("json.tmp");
        if fs::write(&tmp, json).and_then(|_| fs::rename(&tmp, &self.arquivo)).is_err() {
            eprintln!("[quati] não consegui salvar o histórico de quedas");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1000;

    #[test]
    fn abre_e_fecha_uma_queda() {
        let mut q = Vec::new();
        assert!(!aplicar(&mut q, "loading", None, 0));
        assert!(!aplicar(&mut q, "ok", None, 1 * S));
        assert!(aplicar(&mut q, "crashed", Some("processo da página travou"), 10 * S));
        // Continua fora: não abre outra nem troca o motivo.
        assert!(!aplicar(&mut q, "loading", None, 12 * S));
        assert!(!aplicar(&mut q, "retrying", None, 13 * S));
        assert!(aplicar(&mut q, "ok", None, 15 * S));
        assert_eq!(
            q,
            vec![Queda { inicio: 10 * S, fim: Some(15 * S), status: "crashed".into(), detalhe: Some("processo da página travou".into()) }]
        );
    }

    #[test]
    fn junta_a_mesma_queda_que_volta_logo() {
        let mut q = Vec::new();
        aplicar(&mut q, "retrying", None, 0);
        aplicar(&mut q, "ok", None, 300 * S);
        // A página recarregou e o jogo continua sem conexão 1 min depois: mesma queda.
        assert!(aplicar(&mut q, "retrying", None, 360 * S));
        aplicar(&mut q, "ok", None, 900 * S);
        assert_eq!(q.len(), 1);
        assert_eq!((q[0].inicio, q[0].fim), (0, Some(900 * S)));
        // Outro motivo, ou bem depois: queda nova.
        aplicar(&mut q, "crashed", None, 910 * S);
        aplicar(&mut q, "ok", None, 912 * S);
        aplicar(&mut q, "crashed", None, 2000 * S);
        assert_eq!(q.len(), 3);
    }

    #[test]
    fn pausar_fecha_a_queda() {
        let mut q = Vec::new();
        aplicar(&mut q, "taken", None, 0);
        assert!(aplicar(&mut q, "paused", None, 50 * S));
        assert_eq!(q[0].fim, Some(50 * S));
    }

    #[test]
    fn guarda_so_as_ultimas() {
        let mut q = Vec::new();
        for i in 0..(GUARDAR as u64 + 30) {
            aplicar(&mut q, "crashed", None, i * 1000 * S);
            aplicar(&mut q, "ok", None, i * 1000 * S + S);
        }
        assert_eq!(q.len(), GUARDAR);
        assert_eq!(q[0].inicio, 30 * 1000 * S);
    }

    #[test]
    fn salva_e_le_de_volta() {
        let dir = std::env::temp_dir().join(format!("quati-hist-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let arquivo = dir.join("historico.json");
        let h = Historico::new(arquivo.clone());
        h.registrar("a", "crashed", Some("x"));
        h.registrar("a", "ok", None);
        h.registrar("b", "taken", None); // ainda fora quando o app fecha
        let h = Historico::new(arquivo);
        assert_eq!(h.listar("a").len(), 1);
        let b = h.listar("b");
        assert_eq!(b[0].fim, Some(b[0].inicio));
        assert_eq!(h.ultimas_24h().len(), 2);
        h.forget("a");
        assert!(h.listar("a").is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
