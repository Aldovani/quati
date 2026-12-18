//! Atalhos de teclado.
//!
//! Na barra, `main.ts` chama o comando `shortcut`. Dentro das contas, `atalhos.js`
//! abre `https://quati.invalid/atalho/<ação>`, que o `on_new_window` da conta
//! intercepta (`from_url`) e cancela. O domínio `.invalid` nunca existe de verdade.

use tauri::{AppHandle, Emitter, Manager, Url};

use crate::{platform, relayout, reload_all, webview_label, AppState};

pub const SCRIPT: &str = include_str!("atalhos.js");
const HOST: &str = "quati.invalid";

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Atalho {
    /// Expande a conta N (1..=9); se já estiver expandida, volta para a grade.
    Conta(usize),
    Grade,
    /// Recarrega a conta de onde veio o atalho (ou a expandida, se veio da barra).
    Recarregar,
    RecarregarTodas,
    TelaCheia,
}

impl Atalho {
    pub fn parse(action: &str) -> Option<Self> {
        Some(match action {
            "grade" => Self::Grade,
            "recarregar" => Self::Recarregar,
            "recarregar-todas" => Self::RecarregarTodas,
            "tela-cheia" => Self::TelaCheia,
            _ => {
                let n: usize = action.strip_prefix("conta-")?.parse().ok()?;
                if !(1..=9).contains(&n) {
                    return None;
                }
                Self::Conta(n)
            }
        })
    }
}

/// O endereço é um atalho vindo de dentro de uma conta? (`Some(None)`: é do
/// domínio dos atalhos, mas a ação é desconhecida; cancela sem fazer nada.)
pub fn from_url(url: &Url) -> Option<Option<Atalho>> {
    if url.host_str() != Some(HOST) {
        return None;
    }
    Some(url.path().strip_prefix("/atalho/").and_then(Atalho::parse))
}

/// Expande uma conta (ou volta para a grade) e avisa a barra.
pub fn set_focus(app: &AppHandle, id: Option<String>) {
    // Conta numa janela própria: traz a janela dela para a frente.
    if let Some(id) = id.as_deref().filter(|id| app.state::<crate::soltas::Soltas>().contem(id)) {
        let (app, id) = (app.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            let _ = crate::soltas::soltar_conta(app, id).await;
        });
        return;
    }
    *app.state::<AppState>().focused.lock().unwrap() = id.clone();
    relayout(app);
    // O teclado vai junto para a conta expandida (senão fica na conta que sumiu
    // da tela e os próximos atalhos se perdem).
    if let Some(wv) = id.as_deref().and_then(|id| app.get_webview(&webview_label(id))) {
        let _ = wv.set_focus();
    }
    let _ = app.emit_to("toolbar", "focus-changed", id);
}

pub fn reload_one(app: &AppHandle, id: &str) -> bool {
    let Some(wv) = app.get_webview(&webview_label(id)) else { return false };
    platform::hard_reload(&wv);
    app.state::<crate::Scheduler>().touch(id);
    true
}

/// Executa um atalho. `from` é a conta onde a tecla foi apertada (`None`: na barra).
pub fn run(app: &AppHandle, atalho: Atalho, from: Option<&str>) {
    let state = app.state::<AppState>();
    let focused = state.focused.lock().unwrap().clone();
    match atalho {
        Atalho::Conta(n) => {
            // A conta N da aba aberta.
            let id = {
                let settings = state.settings.lock().unwrap();
                let accounts = state.accounts.lock().unwrap();
                let id = accounts
                    .iter()
                    .filter(|a| crate::abas::na_ativa(a, &settings))
                    .nth(n - 1)
                    .filter(|a| !a.paused)
                    .map(|a| a.id.clone());
                id
            };
            let Some(id) = id else { return }; // não existe conta N (ou está pausada)
            let toggle = focused.as_deref() == Some(id.as_str());
            set_focus(app, if toggle { None } else { Some(id) });
        }
        Atalho::Grade => set_focus(app, None),
        Atalho::Recarregar => {
            if let Some(id) = from.map(str::to_string).or(focused) {
                reload_one(app, &id);
            }
        }
        Atalho::RecarregarTodas => reload_all(app),
        Atalho::TelaCheia => {
            if let Some(w) = app.get_window("main") {
                let full = w.is_fullscreen().unwrap_or(false);
                let _ = w.set_fullscreen(!full);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_as_acoes() {
        assert_eq!(Atalho::parse("conta-1"), Some(Atalho::Conta(1)));
        assert_eq!(Atalho::parse("conta-9"), Some(Atalho::Conta(9)));
        assert_eq!(Atalho::parse("conta-0"), None);
        assert_eq!(Atalho::parse("conta-10"), None);
        assert_eq!(Atalho::parse("grade"), Some(Atalho::Grade));
        assert_eq!(Atalho::parse("tela-cheia"), Some(Atalho::TelaCheia));
        assert_eq!(Atalho::parse("apagar-tudo"), None);
    }

    #[test]
    fn so_o_dominio_dos_atalhos_e_interceptado() {
        let u = |s: &str| Url::parse(s).unwrap();
        assert_eq!(
            from_url(&u("https://quati.invalid/atalho/recarregar")),
            Some(Some(Atalho::Recarregar))
        );
        assert_eq!(from_url(&u("https://quati.invalid/outra-coisa")), Some(None));
        assert_eq!(from_url(&u("https://pokeidle.io/atalho/recarregar")), None);
        assert_eq!(from_url(&u("https://quati.invalid.evil.com/atalho/grade")), None);
    }
}
