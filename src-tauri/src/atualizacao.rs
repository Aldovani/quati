//! Atualização automática pelos releases do GitHub.
//!
//! - Procura versão nova 1 min depois de abrir e depois a cada 6 h (e pelo menu da
//!   bandeja, "Procurar atualizações").
//! - Achou: avisa por notificação (uma vez por versão) e mostra o botão ⬆ na barra.
//!   Só instala quando o jogador clica, porque instalar reinicia o app e para o farm.
//! - O instalador é assinado (chave em `~/.tauri/idle-deck.key`, secret
//!   `TAURI_SIGNING_PRIVATE_KEY` no GitHub) e o app só aceita o que bate com a
//!   chave pública do `tauri.conf.json`.
//!
//! No Linux, o `.deb` é instalado com `pkexec dpkg -i` (pede a senha de administrador).

use std::{sync::Mutex, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::monitor;

const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

#[derive(Default)]
pub struct Atualizacao {
    pending: Mutex<Option<Update>>,
    /// Última versão avisada por notificação (para não repetir a cada 6 h).
    notified: Mutex<Option<String>>,
    installing: Mutex<bool>,
}

impl Atualizacao {
    pub fn info(&self) -> Option<UpdateInfo> {
        self.pending.lock().unwrap().as_ref().map(|u| UpdateInfo {
            version: u.version.clone(),
            notes: u.body.clone(),
        })
    }
}

/// Em desenvolvimento só procura se `QUATI_UPDATE_ENDPOINT` apontar para um
/// servidor de teste (o build de dev nunca deve falar com os releases de verdade).
fn updater(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Updater>, String> {
    // Só muda no desenvolvimento (endereço de teste): sem isto o release avisa.
    #[allow(unused_mut)]
    let mut builder = app.updater_builder();
    #[cfg(debug_assertions)]
    {
        let Ok(url) = std::env::var("QUATI_UPDATE_ENDPOINT") else { return Ok(None) };
        let url = url.parse().map_err(|e| format!("{e}"))?;
        builder = builder.endpoints(vec![url]).map_err(|e| e.to_string())?;
    }
    builder.build().map(Some).map_err(|e| e.to_string())
}

/// Procura uma versão nova. `manual`: veio do menu (avisa também quando não há).
/// Devolve a versão nova, se houver.
pub async fn check(app: &AppHandle, manual: bool) -> Result<Option<String>, String> {
    let result = match updater(app) {
        Ok(Some(u)) => u.check().await.map_err(|e| e.to_string()),
        Ok(None) => return Ok(None),
        Err(e) => Err(e),
    };
    let state = app.state::<Atualizacao>();
    match result {
        Ok(Some(update)) => {
            let version = update.version.clone();
            *state.pending.lock().unwrap() = Some(update);
            let _ = app.emit_to("toolbar", "update-available", state.info());
            let first_time = state.notified.lock().unwrap().replace(version.clone()) != Some(version.clone());
            if first_time || manual {
                monitor::notify(
                    app,
                    &format!("Quati {version} disponível"),
                    "Clique em ⬆ na barra do Quati para atualizar (o app reinicia).",
                );
            }
            Ok(Some(version))
        }
        Ok(None) => {
            if manual {
                let current = app.package_info().version.to_string();
                monitor::notify(app, "Quati está atualizado", &format!("Você já está na versão {current}."));
            }
            Ok(None)
        }
        Err(e) => {
            eprintln!("[quati] falha ao procurar atualização: {e}");
            if manual {
                monitor::notify(app, "Não consegui procurar atualizações", &e);
            }
            Err(e)
        }
    }
}

/// "Procurar atualização" nas configurações: a resposta aparece no painel.
#[tauri::command]
pub async fn procurar_atualizacao(app: AppHandle) -> Result<Option<String>, String> {
    check(&app, false).await
}

/// Versão instalada (rodapé das configurações).
#[tauri::command]
pub fn versao(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

fn first_check() -> Duration {
    #[cfg(debug_assertions)]
    if std::env::var("QUATI_UPDATE_ENDPOINT").is_ok() {
        return Duration::from_secs(5);
    }
    FIRST_CHECK
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(first_check());
        loop {
            let _ = tauri::async_runtime::block_on(check(&app, false));
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

/// Mensagem em português para os erros mais comuns da atualização.
fn describe(e: &tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_) | E::SignatureUtf8(_) => {
            "a assinatura da atualização não confere (arquivo corrompido ou adulterado); nada foi instalado".into()
        }
        E::Reqwest(_) | E::Network(_) => format!("falha de rede ao baixar a atualização ({e})"),
        _ => e.to_string(),
    }
}

#[derive(Clone, Serialize)]
struct Progress {
    /// 0..=100, ou `None` se o servidor não informou o tamanho.
    percent: Option<u8>,
}

/// Baixa, confere a assinatura, instala e reinicia o app.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let state = app.state::<Atualizacao>();
    let update = {
        let mut installing = state.installing.lock().unwrap();
        if *installing {
            return Err("a atualização já está em andamento".into());
        }
        let Some(update) = state.pending.lock().unwrap().clone() else {
            return Err("nenhuma atualização pendente".into());
        };
        *installing = true;
        update
    };

    let mut done: usize = 0;
    let progress_app = app.clone();
    let on_chunk = move |len: usize, total: Option<u64>| {
        done += len;
        let percent = total
            .filter(|t| *t > 0)
            .map(|t| ((done as u64 * 100) / t).min(100) as u8);
        let _ = progress_app.emit_to("toolbar", "update-progress", Progress { percent });
    };

    #[cfg(debug_assertions)]
    if std::env::var("QUATI_UPDATE_NO_INSTALL").is_ok() {
        // Teste: baixa e confere a assinatura, mas não instala nada.
        let result = update.download(on_chunk, || {}).await;
        *state.installing.lock().unwrap() = false;
        return match result {
            Ok(bytes) => {
                eprintln!("[quati] atualização baixada e assinatura conferida ({} bytes)", bytes.len());
                Ok(())
            }
            Err(e) => Err(describe(&e)),
        };
    }

    if let Err(e) = update.download_and_install(on_chunk, || {}).await {
        *state.installing.lock().unwrap() = false;
        return Err(format!("não consegui instalar a atualização: {}", describe(&e)));
    }
    // Libera a trava de instância única antes de abrir a versão nova; senão a nova
    // pode achar que a antiga ainda está aberta e fechar sozinha.
    tauri_plugin_single_instance::destroy(&app);
    app.restart();
}

#[tauri::command]
pub fn get_update(state: tauri::State<'_, Atualizacao>) -> Option<UpdateInfo> {
    state.info()
}
