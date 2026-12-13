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
//!
//! Proteção: a leitura da lista de processos do navegador já derrubou o app
//! (WebView2 158 no Windows). Ela roda dentro de `trecho_arriscado`, que deixa
//! uma marca em arquivo enquanto roda; se o app fechar no meio, a marca fica, e
//! a medição não liga mais nesta versão.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager};

use crate::{memoria::Uso, platform, AppState};

const EVERY: Duration = Duration::from_secs(5);
const MARCA: &str = "medicao-em-andamento.txt";

/// Mede só se não houver marca de uma queda durante a medição nesta versão.
/// A marca de uma versão anterior é ignorada: a nova pode ter corrigido.
fn pode_medir(marca: Option<&str>, versao: &str) -> bool {
    marca.is_none_or(|m| m.trim() != versao)
}

/// Arquivo da marca e versão do app, definidos em `start`.
static PROTECAO: OnceLock<(PathBuf, String)> = OnceLock::new();

/// Roda `f` com a marca gravada: se o app cair dentro de `f`, a marca fica.
/// Chamado na thread em que a queda acontece (a da janela, no Windows): numa
/// thread que só espera a resposta, a marca seria apagada antes de o processo
/// terminar de cair.
pub fn trecho_arriscado<T>(f: impl FnOnce() -> T) -> T {
    let marcou = PROTECAO
        .get()
        .is_some_and(|(marca, versao)| std::fs::write(marca, versao).is_ok());
    let r = f();
    if marcou {
        if let Some((marca, _)) = PROTECAO.get() {
            let _ = std::fs::remove_file(marca);
        }
    }
    r
}

pub fn start(app: AppHandle) {
    let versao = app.package_info().version.to_string();
    let marca = crate::registro::pasta().join(MARCA);
    let anterior = std::fs::read_to_string(&marca).ok();
    if !pode_medir(anterior.as_deref(), &versao) {
        eprintln!("[idle-deck] medição de memória e CPU desligada: o app fechou durante uma medição nesta versão");
        return;
    }
    let _ = PROTECAO.set((marca, versao));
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

#[cfg(test)]
mod tests {
    use super::pode_medir;

    #[test]
    fn marca_da_mesma_versao_desliga() {
        assert!(pode_medir(None, "0.1.3"));
        assert!(!pode_medir(Some("0.1.3\n"), "0.1.3"));
        assert!(pode_medir(Some("0.1.2"), "0.1.3"));
    }
}
