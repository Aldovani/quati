//! Memória e CPU de cada conta no Windows e no macOS.
//!
//! Cada plataforma diz quais processos são de cada conta (`pids_das_contas`) e
//! quanto cada um gasta (`medir`: memória em bytes e tempo de CPU em ns); aqui
//! fica o laço comum, igual ao do Linux (`uso.rs`): a cada 5 s soma por conta,
//! calcula a CPU pela diferença e avisa a barra e o limite de memória.
//!
//! - Windows (WebView2): o processo de página (renderer) que roda o frame
//!   principal da conta. O navegador e a GPU são de todas as contas e ficam de fora.
//! - macOS (WKWebView): o processo de conteúdo da página da conta.
//!
//! Se a plataforma não conseguir medir (API ausente, permissão), a conta só não
//! mostra número.

use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager};

use crate::{memoria::Uso, platform, AppState};

const EVERY: Duration = Duration::from_secs(5);

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        // Tempo de CPU (ns) de cada processo na leitura anterior.
        let mut antes: HashMap<u32, u64> = HashMap::new();
        let mut quando: Option<Instant> = None;
        loop {
            thread::sleep(EVERY);
            let ativas: Vec<String> = app
                .state::<AppState>()
                .accounts
                .lock()
                .unwrap()
                .iter()
                .filter(|a| !a.paused)
                .map(|a| a.id.clone())
                .collect();
            crate::diag!("medição: lendo {} contas", ativas.len());
            let contas = platform::pids_das_contas(&app, &ativas);
            crate::diag!("medição: processos lidos");
            let agora = Instant::now();
            let dt_ns = quando.map(|t| agora.duration_since(t).as_nanos() as f64);
            quando = Some(agora);

            let mut lidos = HashMap::new();
            let mut usos = Vec::new();
            for (id, pids) in contas {
                let (mut mem, mut cpu, mut cpu_ok, mut algum) = (0u64, 0f64, dt_ns.is_some(), false);
                for pid in pids {
                    let Some((m, t)) = platform::medir(pid) else { continue };
                    algum = true;
                    mem += m;
                    match (dt_ns, antes.get(&pid)) {
                        (Some(dt), Some(&t0)) if dt > 0.0 => cpu += t.saturating_sub(t0) as f64 / dt * 100.0,
                        _ => cpu_ok = false,
                    }
                    lidos.insert(pid, t);
                }
                if algum {
                    usos.push(Uso { id, mem, cpu: cpu_ok.then_some(cpu as f32) });
                }
            }
            antes = lidos;
            usos.sort_by(|a, b| a.id.cmp(&b.id));
            crate::memoria::verificar(&app, &usos);
            let _ = app.emit("account-usage", usos);
        }
    });
}
