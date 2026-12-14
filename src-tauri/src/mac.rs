//! macOS (WKWebView).
//!
//! - Cada conta usa um `WKWebsiteDataStore` próprio (perfil), requer macOS 14+.
//! - O App Nap é desligado para o processo do app e a política de agendamento das
//!   páginas inativas vira "none" (`background_throttling(Disabled)`).
//! - Crash do processo da página: o Tauri já recarrega sozinho; aqui só avisamos a barra.
//! - Watchdog por conta, baseado em "ping" de JavaScript a cada 10s:
//!   - página em branco (a carga falhou) -> página "sem conexão" e novas tentativas
//!   - sem resposta por ~60s -> recria o webview da conta

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

use block2::RcBlock;
use objc2::{msg_send, rc::Retained, runtime::AnyObject, sel};
use objc2_foundation::{NSActivityOptions, NSError, NSObjectProtocol, NSProcessInfo, NSString};
use objc2_web_kit::WKWebView;
use tauri::{webview::PageLoadEvent, AppHandle, Manager, Url, Webview};

use crate::{account_url, emit_status, offline_page, webview_label};

const HEALTH_INTERVAL: Duration = Duration::from_secs(10);
const FROZEN_STRIKES: u32 = 6;
/// `WKErrorWebContentProcessTerminated`
const WK_ERROR_PROCESS_TERMINATED: isize = 2;
/// Devolve [endereço da página, é a nossa página de "sem conexão"?].
const PING_JS: &str = "JSON.stringify([String(location.href), !!window.__quatiOffline])";

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((5u64 << attempt.min(5)).min(120))
}

/// Desliga o App Nap: sem isso o macOS desacelera o app inteiro quando ele
/// está minimizado ou escondido atrás de outras janelas.
pub fn prevent_app_nap() {
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Quati mantém os jogos rodando em segundo plano"),
    );
    // A atividade vale enquanto o objeto existir: mantém até o app fechar.
    std::mem::forget(activity);
}

#[derive(Default)]
struct Watch {
    alive: AtomicBool,
    attempts: AtomicU32,
    retry_gen: AtomicU64,
    /// A página "sem conexão" está na tela e há uma nova tentativa agendada.
    offline: AtomicBool,
    waiting_ping: AtomicBool,
    strikes: AtomicU32,
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Watch>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Watch>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

fn watch_for(id: &str) -> Option<Arc<Watch>> {
    registry().lock().unwrap().get(id).cloned()
}

pub fn detach(id: &str) {
    if let Some(w) = registry().lock().unwrap().remove(id) {
        w.alive.store(false, SeqCst);
    }
}

/// # Safety
/// `pw.inner()` é o `WKWebView` da view, e isto roda na thread principal.
unsafe fn wk(pw: &tauri::webview::PlatformWebview) -> &WKWebView {
    unsafe { &*(pw.inner() as *const WKWebView) }
}

fn apply_mute(view: &WKWebView, muted: bool) {
    // API privada do WebKit (`_setPageMuted:`, bit 0 = áudio). Não existe API pública
    // para silenciar o WKWebView; se um dia sumir, o botão só deixa de ter efeito.
    let sel = sel!(_setPageMuted:);
    if view.respondsToSelector(sel) {
        let state: usize = if muted { 1 } else { 0 };
        unsafe {
            let _: () = msg_send![view, _setPageMuted: state];
        }
    }
}

pub fn set_muted(webview: &Webview, muted: bool) {
    let _ = webview.with_webview(move |pw| apply_mute(unsafe { wk(&pw) }, muted));
}

pub fn hard_reload(webview: &Webview) {
    let _ = webview.reload();
}

/// No macOS o Tauri já recarrega a view quando o processo dela morre.
pub fn reload_on_crash(_webview: &Webview) {}

/// Eventos de carregamento da página (registrado no builder do webview).
pub fn on_page_load(app: &AppHandle, label: &str, event: PageLoadEvent, url: &Url) {
    let Some(id) = label.strip_prefix("acc-") else { return };
    // A página "sem conexão" é carregada como about:blank: não conta.
    if url.scheme() == "about" {
        return;
    }
    let Some(watch) = watch_for(id) else { return };
    match event {
        PageLoadEvent::Started => emit_status(app, id, "loading", None),
        PageLoadEvent::Finished => {
            watch.attempts.store(0, SeqCst);
            watch.offline.store(false, SeqCst);
            emit_status(app, id, "ok", None);
        }
    }
}

/// A carga falhou: mostra a página "sem conexão" e agenda uma nova tentativa.
fn handle_offline(app: &AppHandle, id: &str, watch: &Arc<Watch>, view: &WKWebView) {
    let delay = retry_delay(watch.attempts.fetch_add(1, SeqCst));
    let reason = "Não foi possível carregar a página";
    emit_status(
        app,
        id,
        "retrying",
        Some(format!("{reason} (nova tentativa em {}s)", delay.as_secs())),
    );
    watch.offline.store(true, SeqCst);
    unsafe {
        view.loadHTMLString_baseURL(&NSString::from_str(&offline_page(reason, delay)), None);
    }

    let gen = watch.retry_gen.fetch_add(1, SeqCst) + 1;
    let (app, id, watch) = (app.clone(), id.to_string(), watch.clone());
    thread::spawn(move || {
        thread::sleep(delay);
        if !watch.alive.load(SeqCst) || watch.retry_gen.load(SeqCst) != gen {
            return;
        }
        let (Some(wv), Some(url)) = (app.get_webview(&webview_label(&id)), account_url(&app, &id))
        else {
            return;
        };
        // Se esta tentativa também falhar, a página "sem conexão" continua na tela
        // com `offline = false`, e o próximo ping agenda outra tentativa.
        watch.offline.store(false, SeqCst);
        if let Ok(url) = url.parse::<Url>() {
            let _ = wv.navigate(url);
        }
    });
}

pub fn attach_watchdog(app: AppHandle, webview: &Webview, id: String, muted: bool) {
    let watch = Arc::new(Watch::default());
    watch.alive.store(true, SeqCst);
    if let Some(old) = registry().lock().unwrap().insert(id.clone(), watch.clone()) {
        old.alive.store(false, SeqCst);
    }
    let _ = webview.with_webview(move |pw| apply_mute(unsafe { wk(&pw) }, muted));

    thread::spawn(move || {
        let label = webview_label(&id);
        loop {
            thread::sleep(HEALTH_INTERVAL);
            if !watch.alive.load(SeqCst) {
                break;
            }
            if watch.waiting_ping.load(SeqCst) {
                if watch.strikes.fetch_add(1, SeqCst) + 1 >= FROZEN_STRIKES {
                    emit_status(&app, &id, "frozen", Some("página travada, recriando".into()));
                    watch.alive.store(false, SeqCst);
                    crate::respawn_account(&app, &id);
                    break;
                }
                continue;
            }
            let Some(wv) = app.get_webview(&label) else { continue };
            watch.waiting_ping.store(true, SeqCst);
            let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
            let _ = wv.with_webview(move |pw| {
                // Referência forte: a view continua válida até o callback rodar.
                let Some(view) = (unsafe { Retained::retain(pw.inner() as *mut WKWebView) }) else {
                    return;
                };
                let view_cb = view.clone();
                let block = RcBlock::new(move |res: *mut AnyObject, err: *mut NSError| {
                    // Qualquer resposta prova que o processo da página está vivo.
                    watch.waiting_ping.store(false, SeqCst);
                    watch.strikes.store(0, SeqCst);
                    if let Some(err) = unsafe { err.as_ref() } {
                        if err.code() == WK_ERROR_PROCESS_TERMINATED {
                            emit_status(&app, &id, "crashed", Some("processo da página travou".into()));
                        }
                        return;
                    }
                    let Some(text) = unsafe { res.as_ref() }
                        .and_then(|r| r.downcast_ref::<NSString>())
                        .map(|s| s.to_string())
                    else {
                        return;
                    };
                    let Ok((href, is_offline_page)) = serde_json::from_str::<(String, bool)>(&text)
                    else {
                        return;
                    };
                    if unsafe { view_cb.isLoading() } {
                        return; // ainda carregando: não é falha
                    }
                    let blank = href.is_empty() || href == "about:blank";
                    // Página em branco (a primeira carga falhou) ou a página "sem conexão"
                    // ainda na tela depois de uma nova tentativa: a carga falhou de novo.
                    if (blank && !is_offline_page) || (is_offline_page && !watch.offline.load(SeqCst)) {
                        handle_offline(&app, &id, &watch, &view_cb);
                    }
                });
                unsafe {
                    view.evaluateJavaScript_completionHandler(&NSString::from_str(PING_JS), Some(&block));
                }
            });
        }
    });
}

// ------------------------------------------------------------ memória e CPU

/// Processo de conteúdo da página de cada conta. `_webProcessIdentifier` é API
/// privada do WebKit (como o mudo); se um dia sumir, a conta só não mostra número.
pub fn pids_das_contas(app: &AppHandle, ids: &[String]) -> HashMap<String, Vec<u32>> {
    let (tx, rx) = std::sync::mpsc::channel::<(String, Option<u32>)>();
    let mut pedidos = 0;
    for id in ids {
        let Some(wv) = app.get_webview(&webview_label(id)) else { continue };
        let (tx, id) = (tx.clone(), id.clone());
        let pedido = wv.with_webview(move |pw| {
            let view = unsafe { wk(&pw) };
            let sel = sel!(_webProcessIdentifier);
            let pid = if view.respondsToSelector(sel) {
                let pid: i32 = unsafe { msg_send![view, _webProcessIdentifier] };
                (pid > 0).then_some(pid as u32)
            } else {
                None
            };
            let _ = tx.send((id, pid));
        });
        if pedido.is_ok() {
            pedidos += 1;
        }
    }
    drop(tx);
    let mut contas = HashMap::new();
    for _ in 0..pedidos {
        // A thread principal responde rápido; se estiver ocupada, fica para a próxima.
        let Ok((id, pid)) = rx.recv_timeout(Duration::from_secs(2)) else { break };
        if let Some(pid) = pid {
            contas.insert(id, vec![pid]);
        }
    }
    contas
}

/// Converte o tempo de CPU do `proc_pid_rusage` (em ticks do relógio mach: no
/// Apple Silicon 1 tick ≈ 41,7 ns, no Intel 1 ns) para nanossegundos.
/// (O `libc` marca as funções mach como obsoletas em favor do crate `mach2`;
/// continuam funcionando e evitam uma dependência só para isto.)
#[allow(deprecated)]
fn ticks_para_ns(ticks: u64) -> u64 {
    static BASE: OnceLock<(u64, u64)> = OnceLock::new();
    let (numer, denom) = *BASE.get_or_init(|| {
        let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: só preenche a estrutura.
        let ok = unsafe { libc::mach_timebase_info(&mut info) } == 0;
        if ok && info.numer > 0 && info.denom > 0 {
            (info.numer as u64, info.denom as u64)
        } else {
            (1, 1)
        }
    });
    (ticks as u128 * numer as u128 / denom as u128) as u64
}

/// Memória (a "pegada" física, a mesma do Monitor de Atividade) e tempo de CPU.
pub fn medir(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: estrutura de dados simples, preenchida pelo kernel.
    let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    let r = unsafe {
        libc::proc_pid_rusage(
            pid as i32,
            libc::RUSAGE_INFO_V2,
            &mut info as *mut libc::rusage_info_v2 as *mut libc::rusage_info_t,
        )
    };
    (r == 0).then(|| (info.ri_phys_footprint, ticks_para_ns(info.ri_user_time + info.ri_system_time)))
}
