//! Passagem do nome antigo (Idle Deck) para Quati.
//!
//! O nome do app no sistema dá nome à entrada de "abrir com o sistema"
//! (`Idle Deck.desktop` no Linux, valor `Idle Deck` no registro do Windows,
//! `Idle Deck.plist` no macOS). Com o nome novo, o plugin procura a entrada
//! `Quati` e não acha a antiga: o "abrir com o sistema" pareceria desligado e a
//! entrada velha continuaria abrindo o executável antigo. Aqui a entrada antiga
//! é trocada pela nova, uma vez.
//!
//! O executável também mudou de nome (`idle-deck` → `quati`), e a entrada de
//! abrir com o sistema guarda o caminho dele: [`reapontar_autostart`] a grava
//! de novo com o executável atual.

use tauri::{AppHandle, Runtime};
use tauri_plugin_autostart::ManagerExt;

const NOME_ANTIGO: &str = "Idle Deck";
/// Só o app instalado migra: os builds de desenvolvimento têm outro
/// identificador e nunca mexem na entrada do app instalado.
const ID_INSTALADO: &str = "app.idledeck.desktop";

pub fn migrar_autostart<R: Runtime>(app: &AppHandle<R>) {
    if app.config().identifier != ID_INSTALADO {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut builder = auto_launch::AutoLaunchBuilder::new();
    builder
        .set_app_name(NOME_ANTIGO)
        .set_app_path(&exe.display().to_string())
        .set_args(&[crate::tray::START_HIDDEN_ARG]);
    #[cfg(target_os = "macos")]
    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
    let Ok(antiga) = builder.build() else { return };
    if !antiga.is_enabled().unwrap_or(false) {
        return;
    }
    if let Err(e) = antiga.disable() {
        eprintln!("[quati] não consegui remover a entrada antiga de abrir com o sistema: {e}");
        return;
    }
    match app.autolaunch().enable() {
        Ok(()) => eprintln!("[quati] abrir com o sistema: entrada \"{NOME_ANTIGO}\" trocada pela nova"),
        Err(e) => eprintln!("[quati] não consegui ligar o abrir com o sistema com o nome novo: {e}"),
    }
}

/// Regrava a entrada de abrir com o sistema com o caminho do executável atual,
/// se ela estiver ligada. Depois da troca do nome do executável, a entrada
/// antiga apontaria para um arquivo que não existe mais.
pub fn reapontar_autostart<R: Runtime>(app: &AppHandle<R>) {
    if app.config().identifier != ID_INSTALADO {
        return;
    }
    let autostart = app.autolaunch();
    if !autostart.is_enabled().unwrap_or(false) {
        return;
    }
    if let Err(e) = autostart.enable() {
        eprintln!("[quati] não consegui regravar a entrada de abrir com o sistema: {e}");
    }
}
