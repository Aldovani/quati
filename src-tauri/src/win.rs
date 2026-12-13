//! Recuperação automática no Windows (WebView2).
//!
//! - Cada conta usa um *perfil* WebView2 próprio (login separado), todos no mesmo
//!   processo de navegador, o que economiza memória.
//! - Opções do Chromium desligam a desaceleração em segundo plano e a detecção
//!   de janela coberta/minimizada.
//! - Watchdog por conta:
//!   - falha de rede ao navegar -> página "sem conexão" e novas tentativas com espera crescente
//!   - processo da página morreu -> recarrega
//!   - página travada por ~60s -> recria o webview da conta
//!   - processo do navegador morreu -> reinicia o app (todas as views morreram junto)

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::SeqCst},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

use tauri::{webview::PlatformWebview, AppHandle, Manager, Webview};
use webview2_com::{
    take_pwstr, ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, ProcessFailedEventHandler,
};
use windows_core::{Interface, BOOL, HSTRING, PWSTR};

use crate::{emit_status, offline_page, webview_label};

/// Argumentos do Chromium para todas as views (têm que ser iguais para views que
/// compartilham o mesmo navegador). Os três primeiros `disable-features` são os
/// padrões do Tauri; o resto impede que páginas em segundo plano sejam desaceleradas.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
--disable-background-timer-throttling \
--disable-renderer-backgrounding \
--disable-backgrounding-occluded-windows";

const HEALTH_INTERVAL: Duration = Duration::from_secs(10);
const FROZEN_STRIKES: u32 = 6;
const CRASH_RELOAD_DELAY: Duration = Duration::from_secs(2);

const ERR_IDLE: u8 = 0;
const ERR_REQUESTED: u8 = 1;
const ERR_LOADING: u8 = 2;

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((5u64 << attempt.min(5)).min(120))
}

/// Estado do watchdog de uma conta (compartilhado entre a UI e a thread de checagem).
#[derive(Default)]
struct Watch {
    alive: AtomicBool,
    attempts: AtomicU32,
    error_page: AtomicU8,
    /// Incrementado a cada recarga agendada; uma recarga só executa se ainda for a mais recente.
    retry_gen: AtomicU64,
    waiting_ping: AtomicBool,
    strikes: AtomicU32,
    last_uri: Mutex<String>,
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Watch>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Watch>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Para o watchdog de uma conta (ao remover a conta).
pub fn detach(id: &str) {
    if let Some(w) = registry().lock().unwrap().remove(id) {
        w.alive.store(false, SeqCst);
    }
}

fn core(pw: &PlatformWebview) -> Option<ICoreWebView2> {
    unsafe { pw.controller().CoreWebView2().ok() }
}

/// Executa `f` no webview da conta depois de `delay`, na thread da interface.
fn later(
    app: &AppHandle,
    id: &str,
    delay: Duration,
    f: impl FnOnce(&ICoreWebView2) + Send + 'static,
) {
    let app = app.clone();
    let label = webview_label(id);
    thread::spawn(move || {
        thread::sleep(delay);
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.with_webview(move |pw| {
                if let Some(core) = core(&pw) {
                    f(&core)
                }
            });
        }
    });
}

fn schedule_reload(app: &AppHandle, id: &str, watch: &Arc<Watch>, delay: Duration, uri: Option<String>) {
    let gen = watch.retry_gen.fetch_add(1, SeqCst) + 1;
    let watch = watch.clone();
    later(app, id, delay, move |core| unsafe {
        if !watch.alive.load(SeqCst) || watch.retry_gen.load(SeqCst) != gen {
            return; // conta removida/recriada ou o usuário já navegou
        }
        match uri.as_deref() {
            Some(uri) if !uri.is_empty() => {
                let _ = core.Navigate(&HSTRING::from(uri));
            }
            _ => {
                let _ = core.Reload();
            }
        }
    });
}

/// O processo do navegador morreu: todas as views morreram junto. Reinicia o app uma vez.
fn restart_app(app: &AppHandle) {
    static RESTARTING: AtomicBool = AtomicBool::new(false);
    if RESTARTING.swap(true, SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));
        app.restart();
    });
}

fn describe(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> String {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "Não foi possível encontrar o servidor (DNS)".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "Não foi possível conectar ao servidor".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "Sem conexão com a internet".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "O servidor demorou demais para responder".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "A conexão foi interrompida".into(),
        other => format!("Falha ao carregar (código {})", other.0),
    }
}

pub fn set_muted(webview: &Webview, muted: bool) {
    let _ = webview.with_webview(move |pw| unsafe {
        if let Some(c8) = core(&pw).and_then(|c| c.cast::<ICoreWebView2_8>().ok()) {
            let _ = c8.SetIsMuted(muted);
        }
    });
}

pub fn hard_reload(webview: &Webview) {
    let _ = webview.with_webview(|pw| unsafe {
        if let Some(core) = core(&pw) {
            let _ = core.Reload();
        }
    });
}

/// Para a barra de controle: recarrega se o processo dela morrer.
pub fn reload_on_crash(webview: &Webview) {
    let app = webview.app_handle().clone();
    let _ = webview.with_webview(move |pw| unsafe {
        let Some(core) = core(&pw) else { return };
        let mut token = 0i64;
        let _ = core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                crate::diag!("barra: processo falhou (tipo {})", kind.0);
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    restart_app(&app);
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    let _ = sender.Reload();
                }
                Ok(())
            })),
            &mut token,
        );
    });
}

pub fn attach_watchdog(app: AppHandle, webview: &Webview, id: String, muted: bool) {
    let watch = Arc::new(Watch::default());
    watch.alive.store(true, SeqCst);
    if let Some(old) = registry().lock().unwrap().insert(id.clone(), watch.clone()) {
        old.alive.store(false, SeqCst); // view anterior desta conta (recriada)
    }

    {
        let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
        let _ = webview.with_webview(move |pw| unsafe {
            let Some(core) = core(&pw) else {
                crate::diag!("conta {id}: vigia sem ICoreWebView2");
                return;
            };
            if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
                let _ = c8.SetIsMuted(muted);
            }
            crate::diag!("conta {id}: vigia ligado");
            let mut token = 0i64;

            // Início de navegação.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                        // Nossa página de erro: não mexe no estado das novas tentativas.
                        if watch.error_page.load(SeqCst) == ERR_REQUESTED {
                            watch.error_page.store(ERR_LOADING, SeqCst);
                            return Ok(());
                        }
                        // Uma navegação nova substitui qualquer recarga agendada.
                        watch.retry_gen.fetch_add(1, SeqCst);
                        if let Some(args) = args {
                            let mut uri = PWSTR::null();
                            if args.Uri(&mut uri).is_ok() {
                                let uri = take_pwstr(uri);
                                crate::diag!("conta {id}: navegando para {}", crate::diagnostico::host(&uri));
                                *watch.last_uri.lock().unwrap() = uri;
                            }
                        }
                        emit_status(&app, &id, "loading", None);
                        Ok(())
                    })),
                    &mut token,
                );
            }

            // Fim de navegação: sucesso ou falha de rede.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                        if watch.error_page.load(SeqCst) == ERR_LOADING {
                            watch.error_page.store(ERR_IDLE, SeqCst);
                            return Ok(());
                        }
                        let mut ok = BOOL(0);
                        args.IsSuccess(&mut ok)?;
                        crate::diag!("conta {id}: navegação terminou ({})", if ok.as_bool() { "ok" } else { "erro" });
                        if ok.as_bool() {
                            watch.attempts.store(0, SeqCst);
                            emit_status(&app, &id, "ok", None);
                            return Ok(());
                        }
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        args.WebErrorStatus(&mut status)?;
                        if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            return Ok(()); // navegou para outra página
                        }
                        let delay = retry_delay(watch.attempts.fetch_add(1, SeqCst));
                        let reason = describe(status);
                        emit_status(
                            &app,
                            &id,
                            "retrying",
                            Some(format!("{reason} (nova tentativa em {}s)", delay.as_secs())),
                        );
                        let uri = watch.last_uri.lock().unwrap().clone();
                        watch.error_page.store(ERR_REQUESTED, SeqCst);
                        let _ = sender.NavigateToString(&HSTRING::from(offline_page(&reason, delay)));
                        schedule_reload(&app, &id, &watch, delay, Some(uri));
                        Ok(())
                    })),
                    &mut token,
                );
            }

            // Processo morreu ou travou.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_ProcessFailed(
                    &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        args.ProcessFailedKind(&mut kind)?;
                        crate::diag!("conta {id}: processo falhou (tipo {})", kind.0);
                        match kind {
                            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                                emit_status(&app, &id, "crashed", Some("navegador interno fechou, reiniciando o app".into()));
                                restart_app(&app);
                            }
                            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => {
                                emit_status(&app, &id, "crashed", Some("processo da página travou".into()));
                                schedule_reload(&app, &id, &watch, CRASH_RELOAD_DELAY, None);
                            }
                            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
                                emit_status(&app, &id, "frozen", Some("página travada, recriando".into()));
                                watch.alive.store(false, SeqCst);
                                let (app, id) = (app.clone(), id.clone());
                                thread::spawn(move || crate::respawn_account(&app, &id));
                            }
                            _ => {} // GPU e utilitários: o WebView2 se recupera sozinho
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
        });
    }

    // Travamento: ping de JavaScript a cada 10s; sem resposta por ~60s, recria a view.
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
            let w = watch.clone();
            let _ = wv.with_webview(move |pw| unsafe {
                let Some(core) = core(&pw) else { return };
                // Qualquer resposta (até erro) prova que o processo está vivo.
                let _ = core.ExecuteScript(
                    &HSTRING::from("1"),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |_, _| {
                        w.waiting_ping.store(false, SeqCst);
                        w.strikes.store(0, SeqCst);
                        Ok(())
                    })),
                );
            });
        }
    });
}

// ------------------------------------------------------------ memória e CPU

/// Processo de página (renderer) de cada conta: o que roda o frame principal
/// dela. O navegador pergunta a lista de processos com os frames de cada um
/// (`GetProcessExtendedInfos`) e cada view diz o id do frame principal
/// (`ICoreWebView2_20::FrameId`). Precisa de um WebView2 Runtime recente; num
/// antigo as interfaces não existem e a conta só não mostra número.
pub fn pids_das_contas(app: &AppHandle, ids: &[String]) -> HashMap<String, Vec<u32>> {
    use std::sync::mpsc;
    use webview2_com::GetProcessExtendedInfosCompletedHandler;

    let (tx_frame, rx_frame) = mpsc::channel::<(String, u32)>();
    let (tx_procs, rx_procs) = mpsc::channel::<Vec<(u32, Vec<u32>)>>();
    let mut pedidos = 0;
    let mut pediu_processos = false;
    for id in ids {
        let Some(wv) = app.get_webview(&webview_label(id)) else { continue };
        let (tx_frame, id) = (tx_frame.clone(), id.clone());
        let tx_procs = (!pediu_processos).then(|| tx_procs.clone());
        pediu_processos = true;
        let pedido = wv.with_webview(move |pw| unsafe {
            crate::diag!("medição: conta {id}: pedindo FrameId");
            if let Some(c20) = core(&pw).and_then(|c| c.cast::<ICoreWebView2_20>().ok()) {
                let mut frame = 0u32;
                if c20.FrameId(&mut frame).is_ok() {
                    crate::diag!("medição: conta {id}: FrameId {frame}");
                    let _ = tx_frame.send((id, frame));
                }
            }
            // A lista de processos é do navegador inteiro: basta pedir a uma view.
            let Some(tx_procs) = tx_procs else { return };
            let Ok(env) = pw.environment().cast::<ICoreWebView2Environment13>() else { return };
            crate::diag!("medição: pedindo GetProcessExtendedInfos");
            let r = env.GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(
                move |_, colecao| {
                    crate::diag!("medição: GetProcessExtendedInfos respondeu");
                    let lista = colecao
                        .map(|c| crate::uso_nativo::trecho_arriscado(|| renderers(&c)))
                        .unwrap_or_default();
                    crate::diag!("medição: {} processos de página", lista.len());
                    let _ = tx_procs.send(lista);
                    Ok(())
                },
            )));
            crate::diag!("medição: GetProcessExtendedInfos pedido ({})", if r.is_ok() { "ok" } else { "erro" });
        });
        if pedido.is_ok() {
            pedidos += 1;
        }
    }
    drop((tx_frame, tx_procs));

    let mut frames: Vec<(String, u32)> = Vec::new();
    for _ in 0..pedidos {
        let Ok(f) = rx_frame.recv_timeout(Duration::from_secs(2)) else { break };
        frames.push(f);
    }
    let Ok(procs) = rx_procs.recv_timeout(Duration::from_secs(3)) else { return HashMap::new() };
    let mut contas: HashMap<String, Vec<u32>> = HashMap::new();
    for (id, frame) in frames {
        for (pid, frames_do_processo) in &procs {
            if frames_do_processo.contains(&frame) {
                contas.entry(id.clone()).or_default().push(*pid);
            }
        }
    }
    contas
}

/// Processos de página e os ids dos frames que rodam em cada um.
unsafe fn renderers(colecao: &ICoreWebView2ProcessExtendedInfoCollection) -> Vec<(u32, Vec<u32>)> {
    // Diagnóstico: cada passo nas primeiras leituras.
    static LEITURAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let detalhe = LEITURAS.fetch_add(1, SeqCst) < 3;
    macro_rules! passo {
        ($($a:tt)*) => { if detalhe { crate::diag!($($a)*); } };
    }
    let mut lista = Vec::new();
    let mut n = 0u32;
    if unsafe { colecao.Count(&mut n) }.is_err() {
        return lista;
    }
    passo!("lista: {n} processos");
    for i in 0..n {
        passo!("lista[{i}]: GetValueAtIndex");
        let Ok(ext) = (unsafe { colecao.GetValueAtIndex(i) }) else { continue };
        passo!("lista[{i}]: ProcessInfo");
        let Ok(info) = (unsafe { ext.ProcessInfo() }) else { continue };
        passo!("lista[{i}]: Kind e ProcessId");
        let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
        let mut pid = 0i32;
        if unsafe { info.Kind(&mut kind) }.is_err()
            || kind != COREWEBVIEW2_PROCESS_KIND_RENDERER
            || unsafe { info.ProcessId(&mut pid) }.is_err()
            || pid <= 0
        {
            continue;
        }
        let mut frames = Vec::new();
        passo!("lista[{i}]: página, pid {pid}: AssociatedFrameInfos");
        // A coleção fica viva até o fim da leitura: no WebView2 158 o iterador
        // não a segura sozinho, e o GetCurrent lia memória já liberada.
        let Ok(colecao_frames) = (unsafe { ext.AssociatedFrameInfos() }) else {
            lista.push((pid as u32, frames));
            continue;
        };
        passo!("lista[{i}]: GetIterator");
        if let Ok(it) = unsafe { colecao_frames.GetIterator() } {
            loop {
                let mut tem = BOOL(0);
                passo!("lista[{i}]: HasCurrent");
                if unsafe { it.HasCurrent(&mut tem) }.is_err() || !tem.as_bool() {
                    break;
                }
                passo!("lista[{i}]: GetCurrent");
                if let Ok(f2) = unsafe { it.GetCurrent() }.and_then(|f| f.cast::<ICoreWebView2FrameInfo2>()) {
                    let mut id = 0u32;
                    passo!("lista[{i}]: FrameId do quadro");
                    if unsafe { f2.FrameId(&mut id) }.is_ok() {
                        frames.push(id);
                    }
                }
                passo!("lista[{i}]: MoveNext");
                let mut proximo = BOOL(0);
                if unsafe { it.MoveNext(&mut proximo) }.is_err() || !proximo.as_bool() {
                    break;
                }
            }
        }
        lista.push((pid as u32, frames));
    }
    lista
}

/// Memória (privada, perto da coluna "Memória" do Gerenciador de Tarefas) e tempo de CPU.
pub fn medir(pid: u32) -> Option<(u64, u64)> {
    use windows::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
            Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut mem = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let mem_ok = GetProcessMemoryInfo(
            h,
            &mut mem as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            mem.cb,
        )
        .is_ok();
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let cpu_ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(h);
        if !(mem_ok && cpu_ok) {
            return None;
        }
        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) * 100;
        Some((mem.PrivateUsage as u64, ft(k) + ft(u)))
    }
}
