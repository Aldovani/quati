//! Recarga programada: recarrega cada conta a cada N horas (configurado por conta).
//!
//! Jogos idle costumam acumular memória e ficar lentos depois de muitas horas
//! abertos; recarregar a página de tempos em tempos resolve.

use std::{
    collections::HashMap,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};

use crate::{platform, webview_label, AppState};

/// Intervalos aceitos, em horas (0 = desligado).
pub const ALLOWED_HOURS: &[u32] = &[0, 1, 2, 3, 4, 6, 8, 12, 24];

const CHECK_EVERY: Duration = Duration::from_secs(30);

/// Duração de "1 hora". Em desenvolvimento dá para encurtar com
/// `QUATI_HOUR_SECS` (para testar sem esperar horas).
pub(crate) fn hour() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("QUATI_HOUR_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_secs(secs);
    }
    Duration::from_secs(3600)
}

/// Momento da última (re)carga de cada conta.
#[derive(Default)]
pub struct Scheduler {
    last: Mutex<HashMap<String, Instant>>,
}

impl Scheduler {
    /// A conta acabou de (re)carregar: o próximo agendamento conta a partir de agora.
    pub fn touch(&self, id: &str) {
        self.last.lock().unwrap().insert(id.to_string(), Instant::now());
    }

    pub fn forget(&self, id: &str) {
        self.last.lock().unwrap().remove(id);
    }

    /// Contas cuja recarga programada venceu (e já marcadas como recarregadas).
    fn due(&self, accounts: &[(String, u32)]) -> Vec<String> {
        let mut last = self.last.lock().unwrap();
        let now = Instant::now();
        let mut due = Vec::new();
        for (id, hours) in accounts {
            if *hours == 0 {
                continue;
            }
            let since = *last.entry(id.clone()).or_insert(now);
            if now.duration_since(since) >= hour() * *hours {
                last.insert(id.clone(), now);
                due.push(id.clone());
            }
        }
        due
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(CHECK_EVERY);
        let accounts: Vec<(String, u32)> = app
            .state::<AppState>()
            .accounts
            .lock()
            .unwrap()
            .iter()
            .map(|a| (a.id.clone(), a.reload_hours))
            .collect();
        for id in app.state::<Scheduler>().due(&accounts) {
            #[cfg(debug_assertions)]
            eprintln!("[quati] conta {id}: recarga programada");
            if let Some(wv) = app.get_webview(&webview_label(&id)) {
                platform::hard_reload(&wv);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accs(list: &[(&str, u32)]) -> Vec<(String, u32)> {
        list.iter().map(|(id, h)| (id.to_string(), *h)).collect()
    }

    #[test]
    fn desligada_nunca_recarrega() {
        let s = Scheduler::default();
        s.last
            .lock()
            .unwrap()
            .insert("a".into(), Instant::now() - Duration::from_secs(100 * 3600));
        assert!(s.due(&accs(&[("a", 0)])).is_empty());
    }

    #[test]
    fn conta_nova_espera_o_intervalo_inteiro() {
        let s = Scheduler::default();
        assert!(s.due(&accs(&[("a", 1)])).is_empty());
    }

    #[test]
    fn recarrega_quando_vence_e_reinicia_a_contagem() {
        let s = Scheduler::default();
        s.last
            .lock()
            .unwrap()
            .insert("a".into(), Instant::now() - Duration::from_secs(2 * 3600 + 1));
        s.touch("b");
        let list = accs(&[("a", 2), ("b", 2)]);
        assert_eq!(s.due(&list), vec!["a".to_string()]);
        assert!(s.due(&list).is_empty(), "depois de recarregar, espera de novo");
    }

    #[test]
    fn recarga_manual_reinicia_a_contagem() {
        let s = Scheduler::default();
        s.last
            .lock()
            .unwrap()
            .insert("a".into(), Instant::now() - Duration::from_secs(5 * 3600));
        s.touch("a");
        assert!(s.due(&accs(&[("a", 4)])).is_empty());
    }
}
