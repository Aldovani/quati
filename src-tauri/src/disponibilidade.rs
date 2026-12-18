//! Disponibilidade de cada conta: quanto tempo ficou aberta e quanto desse
//! tempo ficou fora do ar, hora a hora, nos últimos 7 dias.
//!
//! O histórico de quedas (`historico.rs`) guarda intervalos, mas não sabe quando
//! o app estava fechado ou a conta pausada. Aqui a cada [`PASSO`] cada conta
//! aberta soma o passo em "ligada" e, se o status atual for de fora, também em
//! "fora". A porcentagem é `1 - fora / ligada`: só conta o tempo observado.
//! Fica salvo em `disponibilidade.json`.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::Mutex,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::AppState;

const PASSO: Duration = Duration::from_secs(10);
/// Salva a cada tantos passos (1 min): perder o último minuto ao fechar não importa.
const SALVAR_A_CADA: u32 = 6;
/// Horas guardadas por conta (7 dias).
const HORAS: u64 = 7 * 24;

/// Uma hora de uma conta: segundos aberta e segundos fora do ar.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Hora {
    /// Horas desde 1970 (UTC).
    pub h: u64,
    pub ligada: u32,
    pub fora: u32,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Resumo {
    /// As últimas 24 horas, da mais antiga para a atual (horas sem dados vêm zeradas).
    pub horas: Vec<Hora>,
    pub ligada_24h: u64,
    pub fora_24h: u64,
    pub ligada_7d: u64,
    pub fora_7d: u64,
}

pub struct Disponibilidade {
    arquivo: PathBuf,
    contas: Mutex<HashMap<String, Vec<Hora>>>,
}

fn agora_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Soma `segs` à hora `h` da conta e descarta o que passou de 7 dias.
fn somar(horas: &mut Vec<Hora>, h: u64, segs: u32, fora: bool) {
    match horas.last_mut() {
        Some(ultima) if ultima.h == h => {}
        // O relógio voltou (fuso, ajuste): não mistura com o futuro.
        Some(ultima) if ultima.h > h => horas.retain(|x| x.h < h),
        _ => {}
    }
    if horas.last().is_none_or(|u| u.h != h) {
        horas.push(Hora { h, ..Default::default() });
    }
    let ultima = horas.last_mut().unwrap();
    ultima.ligada = (ultima.ligada + segs).min(3600);
    if fora {
        ultima.fora = (ultima.fora + segs).min(ultima.ligada);
    }
    horas.retain(|x| x.h + HORAS > h);
}

fn resumir(horas: &[Hora], agora_h: u64) -> Resumo {
    let mut r = Resumo {
        horas: (0..24).map(|i| Hora { h: agora_h - 23 + i, ..Default::default() }).collect(),
        ..Default::default()
    };
    for x in horas.iter().filter(|x| x.h + HORAS > agora_h && x.h <= agora_h) {
        r.ligada_7d += x.ligada as u64;
        r.fora_7d += x.fora as u64;
        if x.h + 24 > agora_h {
            r.ligada_24h += x.ligada as u64;
            r.fora_24h += x.fora as u64;
            r.horas[(x.h + 23 - agora_h) as usize] = *x;
        }
    }
    r
}

impl Disponibilidade {
    pub fn new(arquivo: PathBuf) -> Self {
        let contas = fs::read_to_string(&arquivo)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { arquivo, contas: Mutex::new(contas) }
    }

    /// Um passo: `contas` são as abertas agora, com `true` se estiverem fora do ar.
    fn amostrar(&self, contas: &[(String, bool)], agora: u64, segs: u32) {
        let mut mapa = self.contas.lock().unwrap();
        for (id, fora) in contas {
            somar(mapa.entry(id.clone()).or_default(), agora / 3600, segs, *fora);
        }
    }

    pub fn resumo(&self, id: &str) -> Resumo {
        let mapa = self.contas.lock().unwrap();
        resumir(mapa.get(id).map(Vec::as_slice).unwrap_or_default(), agora_s() / 3600)
    }

    /// Porcentagem no ar nas últimas 24 h de cada conta com dados (para a dica do nome).
    pub fn todas_24h(&self) -> HashMap<String, f64> {
        let agora_h = agora_s() / 3600;
        let mapa = self.contas.lock().unwrap();
        mapa.iter()
            .filter_map(|(id, horas)| {
                let r = resumir(horas, agora_h);
                (r.ligada_24h > 0).then(|| (id.clone(), 1.0 - r.fora_24h as f64 / r.ligada_24h as f64))
            })
            .collect()
    }

    pub fn forget(&self, id: &str) {
        if self.contas.lock().unwrap().remove(id).is_some() {
            self.salvar();
        }
    }

    fn salvar(&self) {
        let Ok(json) = serde_json::to_string(&*self.contas.lock().unwrap()) else { return };
        let tmp = self.arquivo.with_extension("json.tmp");
        if fs::write(&tmp, json).and_then(|_| fs::rename(&tmp, &self.arquivo)).is_err() {
            eprintln!("[quati] não consegui salvar a disponibilidade");
        }
    }
}

/// Mede as contas abertas a cada passo.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut passos = 0u32;
        loop {
            thread::sleep(PASSO);
            let abertas: Vec<String> = app
                .state::<AppState>()
                .accounts
                .lock()
                .unwrap()
                .iter()
                .filter(|a| !a.paused)
                .map(|a| a.id.clone())
                .collect();
            let contas: Vec<(String, bool)> = abertas
                .into_iter()
                .map(|id| {
                    let fora = crate::status_atual(&app, &id).is_some_and(|s| crate::historico::FORA.contains(&s));
                    (id, fora)
                })
                .collect();
            let disp = app.state::<Disponibilidade>();
            disp.amostrar(&contas, agora_s(), PASSO.as_secs() as u32);
            passos += 1;
            if passos % SALVAR_A_CADA == 0 {
                disp.salvar();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soma_por_hora_e_esquece_depois_de_7_dias() {
        let mut v = Vec::new();
        somar(&mut v, 100, 10, false);
        somar(&mut v, 100, 10, true);
        somar(&mut v, 101, 10, true);
        assert_eq!(v, vec![Hora { h: 100, ligada: 20, fora: 10 }, Hora { h: 101, ligada: 10, fora: 10 }]);
        somar(&mut v, 100 + HORAS, 10, false);
        assert_eq!(v.iter().map(|x| x.h).collect::<Vec<_>>(), vec![101, 100 + HORAS]);
    }

    #[test]
    fn hora_nao_passa_de_3600_segundos() {
        let mut v = Vec::new();
        for _ in 0..400 {
            somar(&mut v, 5, 10, true);
        }
        assert_eq!((v[0].ligada, v[0].fora), (3600, 3600));
    }

    #[test]
    fn relogio_voltando_descarta_o_futuro() {
        let mut v = Vec::new();
        somar(&mut v, 200, 10, false);
        somar(&mut v, 198, 10, true);
        assert_eq!(v, vec![Hora { h: 198, ligada: 10, fora: 10 }]);
    }

    #[test]
    fn resumo_de_24h_e_7_dias() {
        let agora = 1000;
        let v = vec![
            Hora { h: agora - 100, ligada: 3600, fora: 600 }, // dentro dos 7 dias, fora das 24 h
            Hora { h: agora - 23, ligada: 3600, fora: 0 },
            Hora { h: agora, ligada: 1800, fora: 300 },
        ];
        let r = resumir(&v, agora);
        assert_eq!((r.ligada_24h, r.fora_24h), (5400, 300));
        assert_eq!((r.ligada_7d, r.fora_7d), (9000, 900));
        assert_eq!(r.horas.len(), 24);
        assert_eq!(r.horas[0].ligada, 3600);
        assert_eq!(r.horas[23], Hora { h: agora, ligada: 1800, fora: 300 });
        assert_eq!(r.horas[10], Hora { h: agora - 13, ligada: 0, fora: 0 });
    }

    #[test]
    fn salva_e_le_de_volta() {
        let dir = std::env::temp_dir().join(format!("quati-disp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let arquivo = dir.join("disponibilidade.json");
        let d = Disponibilidade::new(arquivo.clone());
        let agora = agora_s();
        d.amostrar(&[("a".into(), false), ("b".into(), true)], agora, 10);
        d.salvar();
        let d = Disponibilidade::new(arquivo);
        assert_eq!(d.resumo("a").ligada_24h, 10);
        let todas = d.todas_24h();
        assert_eq!((todas["a"], todas["b"]), (1.0, 0.0));
        d.forget("a");
        assert!(!d.todas_24h().contains_key("a"));
        fs::remove_dir_all(dir).unwrap();
    }
}
