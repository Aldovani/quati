//! Recuperação automática no Linux (WebKitGTK).
//!
//! Cada conta ganha um "watchdog" ligado direto aos sinais nativos do WebKitGTK:
//! - falha de rede ao carregar  -> tenta de novo com espera crescente (5s .. 120s)
//! - processo web morreu (crash / falta de memória) -> recarrega
//! - processo web travado por ~60s -> encerra o processo e recarrega

use std::{
    cell::Cell,
    cell::RefCell,
    collections::HashSet,
    rc::Rc,
    sync::Mutex,
    time::Duration,
};

use tauri::{AppHandle, Webview};
use webkit2gtk::{
    gio,
    glib::{self, prelude::*, SourceId},
    LoadEvent, NetworkError, PolicyError, WebProcessTerminationReason, WebViewExt,
};

use crate::{emit_status, offline_page};

const ERR_IDLE: u8 = 0;
const ERR_REQUESTED: u8 = 1;
const ERR_LOADING: u8 = 2;

/// Intervalo entre as checagens de responsividade.
const HEALTH_INTERVAL: Duration = Duration::from_secs(10);
/// Checagens seguidas sem resposta antes de encerrar o processo (6 x 10s = 60s).
const FROZEN_STRIKES: u32 = 6;
/// Espera antes de recarregar depois que o processo web morreu.
const CRASH_RELOAD_DELAY: Duration = Duration::from_secs(2);

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((5u64 << attempt.min(5)).min(120))
}

pub fn set_muted(webview: &Webview, muted: bool) {
    let _ = webview.with_webview(move |pw| pw.inner().set_is_muted(muted));
}

pub fn hard_reload(webview: &Webview) {
    let _ = webview.with_webview(|pw| pw.inner().reload_bypass_cache());
}

/// Contas cujo processo foi encerrado de propósito para liberar memória.
static REINICIANDO: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Reinicia o processo da página (e recarrega). Diferente de recarregar, devolve
/// toda a memória: numa recarga simples o processo continua com a da página antiga.
pub fn restart_page(webview: &Webview, id: &str) {
    REINICIANDO.lock().unwrap().get_or_insert_with(HashSet::new).insert(id.to_string());
    let _ = webview.with_webview(|pw| pw.inner().terminate_web_process());
}

fn reiniciado_de_proposito(id: &str) -> bool {
    REINICIANDO.lock().unwrap().as_mut().is_some_and(|s| s.remove(id))
}

/// Para a barra de controle: se o processo dela morrer, só recarrega.
pub fn reload_on_crash(webview: &Webview) {
    let _ = webview.with_webview(|pw| {
        pw.inner().connect_web_process_terminated(|wv, _| {
            let weak = wv.downgrade();
            glib::timeout_add_local_once(CRASH_RELOAD_DELAY, move || {
                if let Some(wv) = weak.upgrade() {
                    wv.reload();
                }
            });
        });
    });
}

pub fn attach_watchdog(app: AppHandle, webview: &Webview, id: String, muted: bool) {
    let _ = webview.with_webview(move |pw| {
        let wv = pw.inner();
        wv.set_is_muted(muted);
        let _disabled = disable_hidden_page_throttling(&wv);
        #[cfg(debug_assertions)]
        eprintln!("[quati] conta {id}: {_disabled} ajustes de segundo plano desligados");

        let attempts = Rc::new(Cell::new(0u32));
        let failed = Rc::new(Cell::new(false));
        // Estado da nossa página de "sem conexão":
        // ERR_IDLE = nenhuma, ERR_REQUESTED = pedida (ainda vem o Finished da carga
        // que falhou), ERR_LOADING = a própria página de erro está carregando.
        let error_page = Rc::new(Cell::new(ERR_IDLE));
        // Recarga agendada. Guardada para poder cancelar se o usuário navegar antes.
        let pending: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));

        let schedule = {
            let pending = pending.clone();
            move |wv: &webkit2gtk::WebView, delay: Duration, uri: Option<String>| {
                if let Some(old) = pending.borrow_mut().take() {
                    old.remove();
                }
                let weak = wv.downgrade();
                let slot = pending.clone();
                let source = glib::timeout_add_local_once(delay, move || {
                    slot.borrow_mut().take(); // já disparou: não remover de novo
                    let Some(wv) = weak.upgrade() else { return };
                    match &uri {
                        Some(uri) => wv.load_uri(uri),
                        None => wv.reload(),
                    }
                });
                *pending.borrow_mut() = Some(source);
            }
        };

        // Início/fim de carregamento.
        {
            let (app, id) = (app.clone(), id.clone());
            let (attempts, failed, pending) = (attempts.clone(), failed.clone(), pending.clone());
            let error_page = error_page.clone();
            wv.connect_load_changed(move |_, event| match event {
                // Carregamento da nossa página de erro: não mexe no estado da nova tentativa.
                LoadEvent::Started if error_page.get() == ERR_REQUESTED => {
                    error_page.set(ERR_LOADING)
                }
                LoadEvent::Finished if error_page.get() == ERR_LOADING => error_page.set(ERR_IDLE),
                LoadEvent::Started => {
                    failed.set(false);
                    // Uma navegação nova substitui qualquer recarga agendada.
                    if let Some(src) = pending.borrow_mut().take() {
                        src.remove();
                    }
                    emit_status(&app, &id, "loading", None);
                }
                LoadEvent::Finished if !failed.get() => {
                    attempts.set(0);
                    emit_status(&app, &id, "ok", None);
                }
                _ => {}
            });
        }

        // Falha de rede: tenta de novo com espera crescente.
        {
            let (app, id) = (app.clone(), id.clone());
            let schedule = schedule.clone();
            let error_page = error_page.clone();
            wv.connect_load_failed(move |wv, _event, uri, err| {
                #[cfg(debug_assertions)]
                eprintln!("[quati] load-failed domain={:?} msg={}", err.domain(), err.message());
                // Cancelamento (navegou para outra página) e bloqueios de política
                // (ex.: download) não são queda. Todo o resto (DNS, rede, TLS) é.
                if matches!(err.kind::<NetworkError>(), Some(NetworkError::Cancelled))
                    || err.kind::<PolicyError>().is_some()
                {
                    return false;
                }
                failed.set(true);
                let n = attempts.get();
                attempts.set(n + 1);
                let delay = retry_delay(n);
                emit_status(
                    &app,
                    &id,
                    "retrying",
                    Some(format!("{} (nova tentativa em {}s)", err.message(), delay.as_secs())),
                );
                schedule(wv, delay, Some(uri.to_string()));
                error_page.set(ERR_REQUESTED);
                wv.load_alternate_html(&offline_page(err.message(), delay), uri, None);
                true // página de erro já tratada
            });
        }

        // Processo web morreu: recarrega.
        {
            let (app, id) = (app.clone(), id.clone());
            let schedule = schedule.clone();
            wv.connect_web_process_terminated(move |wv, reason| {
                if reason == WebProcessTerminationReason::TerminatedByApi && reiniciado_de_proposito(&id) {
                    emit_status(&app, &id, "loading", Some("memória liberada, recarregando".into()));
                    schedule(wv, Duration::ZERO, None);
                    return;
                }
                let (status, why) = match reason {
                    WebProcessTerminationReason::ExceededMemoryLimit => {
                        ("crashed", "processo excedeu o limite de memória")
                    }
                    WebProcessTerminationReason::TerminatedByApi => {
                        ("frozen", "página travada, processo reiniciado")
                    }
                    _ => ("crashed", "processo da página travou"),
                };
                emit_status(&app, &id, status, Some(why.to_string()));
                schedule(wv, CRASH_RELOAD_DELAY, None);
            });
        }

        // Travamento: a cada 10s manda um "ping" de JavaScript num mundo isolado
        // (o jogo não interfere). Se o processo passa ~60s sem responder, é encerrado,
        // o que dispara o sinal de processo terminado acima e recarrega a página.
        {
            let weak = wv.downgrade();
            let strikes = Rc::new(Cell::new(0u32));
            let waiting = Rc::new(Cell::new(false));
            glib::timeout_add_local(HEALTH_INTERVAL, move || {
                let Some(wv) = weak.upgrade() else {
                    return glib::ControlFlow::Break; // conta removida
                };
                if waiting.get() {
                    strikes.set(strikes.get() + 1);
                    if strikes.get() >= FROZEN_STRIKES {
                        strikes.set(0);
                        waiting.set(false);
                        wv.terminate_web_process();
                    }
                    return glib::ControlFlow::Continue;
                }
                waiting.set(true);
                let (waiting, strikes) = (waiting.clone(), strikes.clone());
                wv.evaluate_javascript(
                    "1",
                    Some("quati-watchdog"),
                    None,
                    None::<&gio::Cancellable>,
                    // Qualquer resposta (até erro) prova que o processo está vivo.
                    move |_| {
                        waiting.set(false);
                        strikes.set(0);
                    },
                );
                glib::ControlFlow::Continue
            });
        }
    });
}

// ------------------------------------------------- desaceleração de páginas ocultas
//
// Com a janela escondida (na bandeja), o WebKitGTK reduz os timers da página para
// ~1 por segundo e suspende animações: um jogo idle roda ~10x mais devagar.
// Não há API pública para isso, mas desde o WebKitGTK 2.42 os "features" internos
// podem ser desligados por configuração. O crate webkit2gtk não tem bindings para
// essa API, então as funções são buscadas em tempo de execução (dlsym): num WebKit
// mais antigo isto simplesmente não faz nada.

/// Features que desaceleram ou pausam páginas ocultas.
const HIDDEN_PAGE_FEATURES: &[&str] = &[
    "HiddenPageDOMTimerThrottling",
    "HiddenPageDOMTimerThrottlingAutoIncreases",
    "HiddenPageCSSAnimationSuspension",
    "PageVisibilityBasedProcessSuppression",
    "InterruptAudioOnPageVisibilityChange",
    "RequiresPageVisibilityToPlayAudio",
];

type GetAllFeatures = unsafe extern "C" fn() -> *mut std::ffi::c_void;
type ListLen = unsafe extern "C" fn(*mut std::ffi::c_void) -> usize;
type ListGet = unsafe extern "C" fn(*mut std::ffi::c_void, usize) -> *mut std::ffi::c_void;
type ListUnref = unsafe extern "C" fn(*mut std::ffi::c_void);
type GetIdentifier = unsafe extern "C" fn(*mut std::ffi::c_void) -> *const std::ffi::c_char;
type SetEnabled = unsafe extern "C" fn(*mut webkit2gtk::ffi::WebKitSettings, *mut std::ffi::c_void, i32);

unsafe fn sym<T>(name: &std::ffi::CStr) -> Option<T> {
    let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut libc::c_void, T>(&ptr) })
}

/// Desliga a desaceleração de páginas ocultas nas configurações deste webview.
/// Devolve quantos features foram desligados.
fn disable_hidden_page_throttling(wv: &webkit2gtk::WebView) -> usize {
    use webkit2gtk::glib::translate::ToGlibPtr;

    let Some(settings) = WebViewExt::settings(wv) else { return 0 };
    unsafe {
        let (Some(get_all), Some(len), Some(get), Some(unref), Some(ident), Some(set)) = (
            sym::<GetAllFeatures>(c"webkit_settings_get_all_features"),
            sym::<ListLen>(c"webkit_feature_list_get_length"),
            sym::<ListGet>(c"webkit_feature_list_get"),
            sym::<ListUnref>(c"webkit_feature_list_unref"),
            sym::<GetIdentifier>(c"webkit_feature_get_identifier"),
            sym::<SetEnabled>(c"webkit_settings_set_feature_enabled"),
        ) else {
            return 0; // WebKitGTK < 2.42
        };
        let raw: *mut webkit2gtk::ffi::WebKitSettings = settings.to_glib_none().0;
        let list = get_all();
        let mut disabled = 0;
        for i in 0..len(list) {
            let feature = get(list, i);
            let id = std::ffi::CStr::from_ptr(ident(feature)).to_string_lossy();
            if HIDDEN_PAGE_FEATURES.contains(&id.as_ref()) {
                set(raw, feature, 0);
                disabled += 1;
            }
        }
        unref(list);
        disabled
    }
}
