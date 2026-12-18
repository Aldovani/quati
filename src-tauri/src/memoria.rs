//! Recarregar a conta que passou do limite de memória.
//!
//! Jogos idle vazam memória com as horas; recarregar a página devolve tudo.
//! Cada conta escolhe um limite (ou nenhum). A medição vem de `uso.rs`.
//!
//! - só recarrega depois de [`SEGUIDAS`] leituras acima do limite (um pico
//!   passageiro não conta);
//! - no máximo uma recarga por memória a cada [`INTERVALO`]: se o jogo já abre
//!   acima do limite, o app não fica recarregando sem parar.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{emit_status, AppState};

/// Uso de uma conta (medido em `uso.rs` no Linux e em `uso_nativo.rs` no Windows e no macOS).
#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct Uso {
    pub id: String,
    /// Memória em bytes.
    pub mem: u64,
    /// Porcentagem de um núcleo; `None` na primeira leitura.
    pub cpu: Option<f32>,
}

/// Limites oferecidos, em MB de 1024 KB como na barra (0 = sem limite).
pub const LIMITES_MB: &[u32] = &[0, 500, 1024, 1536, 2048, 3072, 4096];
const MB: u64 = 1024 * 1024;
/// Leituras seguidas acima do limite antes de recarregar (5 s cada).
const SEGUIDAS: u32 = 3;
const INTERVALO: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
struct Conta {
    acima: u32,
    ultima: Option<Instant>,
}

#[derive(Default)]
pub struct Memoria {
    contas: Mutex<HashMap<String, Conta>>,
}

pub fn fmt_mb(mb: u32) -> String {
    if mb < 1024 {
        format!("{mb} MB")
    } else if mb % 1024 == 0 {
        format!("{} GB", mb / 1024)
    } else {
        format!("{},{} GB", mb / 1024, mb % 1024 * 10 / 1024)
    }
}

impl Memoria {
    /// Contas a recarregar agora, com o limite que passaram. `limites` tem o
    /// limite (MB) de cada conta ativa; quem não está nele é esquecido.
    fn verificar(&self, usos: &[Uso], limites: &HashMap<String, u32>, now: Instant) -> Vec<(String, u32)> {
        let mut contas = self.contas.lock().unwrap();
        contas.retain(|id, _| limites.contains_key(id));
        let mut recarregar = Vec::new();
        for uso in usos {
            let Some(&limite) = limites.get(&uso.id) else { continue };
            let c = contas.entry(uso.id.clone()).or_default();
            if limite == 0 || uso.mem <= limite as u64 * MB {
                c.acima = 0;
                continue;
            }
            c.acima += 1;
            let descansou = c.ultima.is_none_or(|t| now.saturating_duration_since(t) >= INTERVALO);
            if c.acima >= SEGUIDAS && descansou {
                c.acima = 0;
                c.ultima = Some(now);
                recarregar.push((uso.id.clone(), limite));
            }
        }
        recarregar
    }
}

/// Chamado a cada medição.
pub fn verificar(app: &AppHandle, usos: &[Uso]) {
    let limites: HashMap<String, u32> = app
        .state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .filter(|a| !a.paused)
        .map(|a| (a.id.clone(), a.reload_mem_mb))
        .collect();
    for (id, limite) in app.state::<Memoria>().verificar(usos, &limites, Instant::now()) {
        let Some(wv) = app.get_webview(&crate::webview_label(&id)) else { continue };
        #[cfg(debug_assertions)]
        eprintln!("[quati] conta {id}: passou de {}, reiniciando a página", fmt_mb(limite));
        emit_status(app, &id, "loading", Some(format!("passou de {}, liberando a memória", fmt_mb(limite))));
        app.state::<crate::Scheduler>().touch(&id);
        // Recarregar não basta no Linux: o processo da página guarda a memória da
        // antiga. No Windows e no macOS, por enquanto, só recarrega (não testado
        // se a memória volta toda).
        #[cfg(target_os = "linux")]
        crate::platform::restart_page(&wv, &id);
        #[cfg(not(target_os = "linux"))]
        crate::platform::hard_reload(&wv);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uso(id: &str, mb: u64) -> Uso {
        Uso { id: id.into(), mem: mb * MB, cpu: None }
    }

    fn limites(l: &[(&str, u32)]) -> HashMap<String, u32> {
        l.iter().map(|(id, mb)| (id.to_string(), *mb)).collect()
    }

    #[test]
    fn recarrega_depois_de_tres_leituras_acima() {
        let m = Memoria::default();
        let lim = limites(&[("a", 1024), ("b", 0)]);
        let t = Instant::now();
        let passo = |mb: u64, s: u64| m.verificar(&[uso("a", mb), uso("b", 9000)], &lim, t + Duration::from_secs(s));
        assert!(passo(1200, 0).is_empty());
        assert!(passo(1200, 5).is_empty());
        // Um pico que voltou zera a contagem.
        assert!(passo(800, 10).is_empty());
        assert!(passo(1200, 15).is_empty());
        assert!(passo(1200, 20).is_empty());
        assert_eq!(passo(1200, 25), vec![("a".to_string(), 1024)]);
    }

    #[test]
    fn no_maximo_uma_recarga_a_cada_dez_minutos() {
        let m = Memoria::default();
        let lim = limites(&[("a", 500)]);
        let t = Instant::now();
        let mut recargas = 0;
        // Uma hora sempre acima do limite.
        for i in 0..720 {
            recargas += m.verificar(&[uso("a", 900)], &lim, t + Duration::from_secs(i * 5)).len();
        }
        assert_eq!(recargas, 6);
    }

    #[test]
    fn formata_o_limite() {
        assert_eq!(fmt_mb(500), "500 MB");
        assert_eq!(fmt_mb(1024), "1 GB");
        assert_eq!(fmt_mb(1536), "1,5 GB");
    }
}
