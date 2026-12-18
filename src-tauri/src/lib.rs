use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri_plugin_opener::OpenerExt;

use backup::{Backups, Origem};
use jogo::Jogo;
use monitor::Monitor;
use schedule::Scheduler;
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder},
    window::WindowBuilder,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, Url, WebviewUrl, Window,
    WindowEvent,
};

mod abas;
mod atalhos;
mod atualizacao;
mod backup;
mod celular;
mod disponibilidade;
mod historico;
mod janela;
mod jogo;
mod layout;
mod links;
mod lives;
mod memoria;
mod monitor;
mod pastas;
mod pausa;
mod pontos;
mod registro;
mod renomear;
mod resumo;
mod retomar;
mod schedule;
mod soltas;
mod transferir;
mod tray;
#[cfg(target_os = "linux")]
mod uso;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod uso_nativo;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
use win as platform;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as platform;

/// Espaço entre as contas na grade, e entre elas e a interface em volta (px lógicos).
const GAP: f64 = 10.0;

/// Espaço que a interface (webview `toolbar`, que ocupa a janela toda) usa em
/// volta da área das contas: barra de cima (abas), barra lateral, painel à
/// direita e barra de baixo.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub(crate) struct Chrome {
    top: f64,
    left: f64,
    right: f64,
    bottom: f64,
}

/// Antes de a interface avisar: barra de cima de 44 px, barra lateral de 300 px
/// e barra de baixo de 40 px.
const CHROME_INICIAL: Chrome = Chrome { top: 44.0, left: 300.0, right: 0.0, bottom: 40.0 };

/// Retângulo das contas (x, y, largura, altura) numa janela `w` × `h`.
fn area_das_contas(chrome: Chrome, w: f64, h: f64) -> (f64, f64, f64, f64) {
    (
        chrome.left + GAP,
        chrome.top + GAP,
        (w - chrome.left - chrome.right - 2.0 * GAP).max(1.0),
        (h - chrome.top - chrome.bottom - 2.0 * GAP).max(1.0),
    )
}
const KEEPALIVE_JS: &str = include_str!("keepalive.js");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub muted: bool,
    /// Zoom da página (1.0 = 100%).
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    /// Recarga programada a cada N horas (0 = desligada).
    #[serde(default)]
    pub reload_hours: u32,
    /// Pausada: a página fica fechada (sem gastar memória nem CPU); o login continua salvo.
    #[serde(default)]
    pub paused: bool,
    /// Retomar sozinha quando aberta em outro lugar: "", "4h" ou "23:30" (ver `retomar.rs`).
    #[serde(default)]
    pub retake: String,
    /// Recarregar quando a página passar de tantos MB (0 = sem limite; ver `memoria.rs`).
    #[serde(default)]
    pub reload_mem_mb: u32,
    /// Pausa programada: "" ou "23:00-07:00" (ver `pausa.rs`).
    #[serde(default)]
    pub pause_at: String,
    /// Pausada pela pausa programada (acorda sozinha no fim do horário).
    #[serde(default)]
    pub auto_paused: bool,
    /// Fora de vista, no máximo tantos quadros por segundo (0 = desligada; ver `keepalive.js`).
    #[serde(default)]
    pub economia: u32,
    /// Id da aba da conta ("" ou aba que não existe mais = primeira aba; ver `abas.rs`).
    #[serde(default)]
    pub aba: String,
    /// Live (Twitch/Kick): fechar a página quando o canal fica offline e abrir
    /// quando volta (ver `lives.rs`).
    #[serde(default)]
    pub offline_fechar: bool,
    /// A página está fechada porque o canal ficou offline (só isso a abre sozinha).
    #[serde(default)]
    pub offline_pausada: bool,
    /// Fechada porque o grupo (aba) foi desativado: ativar o grupo abre de novo.
    #[serde(default)]
    pub grupo_pausada: bool,
    /// Numa janela própria (ver `soltas.rs`): ao abrir o app ou acordar, volta para ela.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solta: bool,
    /// Onde ficava a janela própria da última vez.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub janela: Option<soltas::Geometria>,
    /// Live: canais do mesmo site em ordem de prioridade; a página mostra o
    /// primeiro ao vivo, e `url` é o da vez (vazia: só o canal de `url`; ver `lives.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fila: Vec<String>,
}

/// Opções de economia (quadros por segundo fora de vista; 0 = desligada).
pub(crate) const ECONOMIA_FPS: &[u32] = &[0, 10, 1];

/// Script que mantém a página rodando, com a economia da conta.
fn keepalive_js(economia: u32) -> String {
    KEEPALIVE_JS.replace("/*ECONOMIA*/ 0", &economia.to_string())
}

/// O que o formulário de edição da conta muda.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edicao {
    name: String,
    reload_hours: u32,
    retake: String,
    reload_mem_mb: u32,
    pause_at: String,
    economia: u32,
    #[serde(default)]
    offline_fechar: bool,
    /// Live: fila de canais como a pessoa escreveu (um por item).
    #[serde(default)]
    fila: Vec<String>,
}

fn default_zoom() -> f64 {
    1.0
}

/// Limites do zoom por conta.
const ZOOM_MIN: f64 = 0.25;
const ZOOM_MAX: f64 = 2.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Notificações do sistema quando uma conta cai ou volta.
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Já avisamos que fechar a janela deixa o app rodando na bandeja.
    #[serde(default)]
    pub tray_hint_shown: bool,
    /// Layout da área das contas (ver `layout::NAMES`).
    #[serde(default = "default_layout")]
    pub layout: String,
    /// Link para mandar os avisos ao celular (Discord, Slack, Telegram ou ntfy); "" = não manda.
    #[serde(default)]
    pub celular: String,
    /// Horário do resumo diário no celular ("08:00"); "" = não manda.
    #[serde(default)]
    pub resumo_hora: String,
    /// Dia (AAAA-MM-DD) do último resumo mandado, para não repetir.
    #[serde(default)]
    pub resumo_enviado: String,
    /// Abas criadas pelo usuário (vazia: só a "Contas"; ver `abas.rs`).
    #[serde(default)]
    pub abas: Vec<abas::Aba>,
    /// Aba aberta.
    #[serde(default)]
    pub aba: String,
    /// Barra lateral recolhida (só o trilho com as contas).
    #[serde(default)]
    pub lateral_recolhida: bool,
    /// Avisar (computador e celular) quando uma live da Twitch ou da Kick começa.
    #[serde(default = "default_true")]
    pub aviso_live: bool,
}

fn default_layout() -> String {
    "auto".into()
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
            tray_hint_shown: false,
            layout: default_layout(),
            celular: String::new(),
            resumo_hora: String::new(),
            resumo_enviado: String::new(),
            abas: Vec::new(),
            aba: String::new(),
            lateral_recolhida: false,
            aviso_live: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusEvent {
    pub id: String,
    /// "loading" | "ok" | "retrying" | "crashed" | "frozen" | "waiting" | "taken" | "blocked" | "login"
    pub status: &'static str,
    pub detail: Option<String>,
}

pub(crate) struct AppState {
    pub(crate) accounts: Mutex<Vec<Account>>,
    pub(crate) settings: Mutex<Settings>,
    /// Espaço da interface em volta das contas (ver `set_chrome`).
    chrome: Mutex<Chrome>,
    /// Linux: tamanho visível da área de conteúdo (ver `acompanhar_area_visivel`).
    area: Mutex<Option<(f64, f64)>>,
    settings_file: PathBuf,
    /// Conta expandida ocupando a área toda (as outras continuam rodando).
    focused: Mutex<Option<String>>,
    /// A tela de Regras ocupa a área das contas: as páginas saem da frente.
    regras_aberta: Mutex<bool>,
    /// Contas com aviso em que o jogador pediu para ver a página mesmo assim.
    reveladas: Mutex<std::collections::HashSet<String>>,
    /// Última arrumação mandada para a interface.
    celulas: Mutex<Vec<Celula>>,
    store_file: PathBuf,
    backups: Backups,
    /// Sessões por conta (Linux). No Windows e no macOS as sessões são perfis do navegador.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    sessions_dir: PathBuf,
}

impl AppState {
    fn save(&self, accounts: &[Account]) -> Result<(), String> {
        self.backups.before_write(&self.store_file, false);
        let json = serde_json::to_string_pretty(accounts).map_err(|e| e.to_string())?;
        let tmp = self.store_file.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.store_file).map_err(|e| e.to_string())
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        fs::write(&self.settings_file, json).map_err(|e| e.to_string())
    }
}

pub(crate) fn webview_label(id: &str) -> String {
    format!("acc-{id}")
}

/// Identificador estável do perfil de navegador da conta (Windows e macOS).
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn profile_id(account_id: &str) -> [u8; 16] {
    let fnv = |seed: u64| {
        account_id
            .bytes()
            .fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
    };
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&fnv(0xcbf2_9ce4_8422_2325).to_be_bytes());
    out[8..].copy_from_slice(&fnv(0x8422_2325_cbf2_9ce4).to_be_bytes());
    out
}

/// URL configurada de uma conta.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn account_url(app: &AppHandle, id: &str) -> Option<String> {
    app.state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.id == id)
        .map(|a| a.url.clone())
}

/// Avisa (e salva) quando a lista de contas veio de um backup ao abrir.
fn report_load(app: &AppHandle, origem: &Origem, accounts: &[Account]) {
    let n = accounts.len();
    let contas = if n == 1 { "1 conta".to_string() } else { format!("{n} contas") };
    match origem {
        // Garante pelo menos uma cópia, mesmo de quem nunca muda as contas.
        Origem::Arquivo => {
            let state = app.state::<AppState>();
            state.backups.before_write(&state.store_file, false);
        }
        Origem::Nova => {}
        Origem::Restaurada { de, corrompido } => {
            let state = app.state::<AppState>();
            if let Err(e) = state.save(accounts) {
                eprintln!("[quati] não consegui salvar a lista restaurada: {e}");
            }
            let motivo = if corrompido.is_some() { "estava corrompida" } else { "não foi encontrada" };
            monitor::notify(
                app,
                "Lista de contas restaurada",
                &format!(
                    "A lista de contas {motivo}. Restaurei o backup de {} ({contas}).",
                    backup::ago(*de)
                ),
            );
        }
        Origem::Corrompida(path) => monitor::notify(
            app,
            "Lista de contas corrompida",
            &format!(
                "Não havia backup para restaurar. O arquivo antigo foi guardado em {}.",
                path.display()
            ),
        ),
    }
}

/// Último status de cada conta, para a barra mostrar mesmo quando carrega depois
/// que o status foi emitido (ex.: a conta termina de carregar antes da barra).
#[derive(Default)]
struct LastStatus(Mutex<HashMap<String, StatusEvent>>);

/// Bolinha e texto curto de um status (menu da bandeja, resumo diário).
pub(crate) fn status_label(status: Option<&str>) -> (&'static str, &'static str) {
    match status {
        Some("ok") => ("🟢", "no ar"),
        Some("paused") => ("⏸", "pausada"),
        Some("retrying") => ("🟡", "sem conexão, tentando de novo"),
        Some("crashed") => ("🟡", "caiu, recarregando"),
        Some("frozen") => ("🟡", "travou, recarregando"),
        Some("waiting") => ("🟡", "o jogo está esperando"),
        Some("taken") => ("🔴", "aberta em outro lugar"),
        Some("blocked") => ("🔴", "parada por um aviso do jogo"),
        Some("login") => ("🔴", "precisa entrar na conta"),
        _ => ("⚪", "carregando"),
    }
}

/// Último status emitido de uma conta.
pub(crate) fn status_atual(app: &AppHandle, id: &str) -> Option<&'static str> {
    app.try_state::<LastStatus>()?.0.lock().unwrap().get(id).map(|e| e.status)
}

pub(crate) fn emit_status(app: &AppHandle, id: &str, status: &'static str, detail: Option<String>) {
    #[cfg(debug_assertions)]
    eprintln!("[quati] conta {id}: {status} {}", detail.as_deref().unwrap_or(""));
    if status == "loading" {
        if let Some(jogo) = app.try_state::<Jogo>() {
            jogo.reset(id);
        }
    }
    if let Some(monitor) = app.try_state::<Monitor>() {
        monitor.record(app, id, status, detail.as_deref());
    }
    if let Some(hist) = app.try_state::<historico::Historico>() {
        hist.registrar(id, status, detail.as_deref());
    }
    let event = StatusEvent {
        id: id.to_string(),
        status,
        detail,
    };
    let antes = app
        .try_state::<LastStatus>()
        .and_then(|last| last.0.lock().unwrap().insert(id.to_string(), event.clone()))
        .map(|e| e.status);
    // Entrou ou saiu de um status com aviso no lugar da página: rearruma.
    if pede_aviso(antes) != pede_aviso(Some(status)) {
        if let Some(state) = app.try_state::<AppState>() {
            state.reveladas.lock().unwrap().remove(id);
        }
        let h = app.clone();
        let _ = app.run_on_main_thread(move || relayout(&h));
    }
    let _ = app.emit_to("toolbar", "account-status", event);
}

/// Página exibida na conta enquanto não há conexão.
pub(crate) fn offline_page(error: &str, retry_in: Duration) -> String {
    let error = error
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<!doctype html><meta charset="utf-8"><title>Sem conexão</title>
<body style="margin:0;height:100vh;display:grid;place-items:center;background:#15171c;color:#e6e8ee;font:14px system-ui,sans-serif;text-align:center">
<div><div style="font-size:18px;font-weight:600;margin-bottom:6px">Sem conexão</div>
<div style="color:#8b92a3;max-width:420px;padding:0 16px">{error}</div>
<div style="margin-top:12px;color:#f0b429">Nova tentativa em <span id="s">{secs}</span>s</div></div>
<script>window.__quatiOffline=true;let s={secs};setInterval(()=>{{if(s>0)document.getElementById("s").textContent=--s}},1000)</script>"#,
        secs = retry_in.as_secs()
    )
}

fn normalize_url(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Informe a URL do jogo".into());
    }
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let url = Url::parse(&with_scheme).map_err(|e| format!("URL inválida: {e}"))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        s => Err(format!("Esquema não suportado: {s}")),
    }
}

/// Cria o webview isolado de uma conta dentro da janela principal.
fn spawn_account(app: &AppHandle, window: &Window, acc: &Account) -> Result<(), String> {
    let url = normalize_url(&acc.url)?;
    let game_url = url.clone();
    let opener_app = app.clone();
    let account_id = acc.id.clone();

    #[allow(unused_mut)]
    let mut builder = WebviewBuilder::new(webview_label(&acc.id), WebviewUrl::External(url))
        .initialization_script_for_all_frames(keepalive_js(acc.economia))
        .initialization_script_for_all_frames(atalhos::SCRIPT)
        .initialization_script(jogo::script())
        // Novas janelas: login e o próprio jogo abrem dentro do app (com a sessão
        // da conta); links para outros sites abrem no navegador padrão.
        .on_new_window(move |target, _| {
            // Atalho de teclado apertado dentro da conta (ver atalhos.js).
            if let Some(atalho) = atalhos::from_url(&target) {
                if let Some(atalho) = atalho {
                    atalhos::run(&opener_app, atalho, Some(&account_id));
                }
                return NewWindowResponse::Deny;
            }
            let external = links::open_externally(&game_url, &target);
            #[cfg(debug_assertions)]
            eprintln!(
                "[quati] nova janela {target} -> {}",
                if external { "navegador padrão" } else { "dentro do app" }
            );
            if external {
                if let Err(e) = opener_app.opener().open_url(target.as_str(), None::<&str>) {
                    eprintln!("[quati] não consegui abrir {target} no navegador: {e}");
                }
                NewWindowResponse::Deny
            } else {
                NewWindowResponse::Allow
            }
        });

    if let Some(site) = lives::site(&acc.url) {
        builder = builder.initialization_script(site.script());
    }

    // Sessão separada por conta: cookies, localStorage e IndexedDB próprios.
    // Lives da Twitch e da Kick: uma sessão por site (login único).
    let sessao = lives::sessao(acc);
    #[cfg(target_os = "windows")]
    {
        // Um navegador só para todas as contas, na pasta do app (ver `pastas.rs`).
        builder = builder
            .data_directory(pastas::get().navegador.clone())
            .profile_identifier(profile_id(&sessao))
            .additional_browser_args(win::BROWSER_ARGS);
    }
    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        builder = builder
            .profile_identifier(profile_id(&sessao))
            .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
            .on_page_load(move |wv, payload| {
                mac::on_page_load(&handle, wv.label(), payload.event(), payload.url())
            });
    }
    #[cfg(target_os = "linux")]
    {
        let data_dir = app.state::<AppState>().sessions_dir.join(&sessao);
        fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        builder = builder.data_directory(data_dir);
    }

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(CHROME_INICIAL.left + GAP, CHROME_INICIAL.top + GAP),
            LogicalSize::new(200.0, 200.0),
        )
        .map_err(|e| e.to_string())?;

    platform::attach_watchdog(app.clone(), &webview, acc.id.clone(), acc.muted);
    if let Some(scheduler) = app.try_state::<Scheduler>() {
        scheduler.touch(&acc.id);
    }
    if (acc.zoom - 1.0).abs() > f64::EPSILON {
        let _ = webview.set_zoom(acc.zoom);
    }

    Ok(())
}

/// Fecha e recria o webview de uma conta (página travada sem recuperação, ou
/// economia trocada). Bloqueia: chamar fora da thread principal.
pub(crate) fn respawn_account(app: &AppHandle, id: &str) {
    let label = webview_label(id);
    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.close();
    }
    for _ in 0..50 {
        if app.get_webview(&label).is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let acc = app
        .state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.id == id)
        .cloned();
    let (Some(acc), Some(window)) = (acc, app.get_window("main")) else { return };
    if let Err(e) = spawn_account(app, &window, &acc) {
        eprintln!("[quati] falha ao recriar conta {}: {e}", acc.name);
    }
    soltas::depois_de_recriar(app, id);
    relayout(app);
}

/// Contas numa janela própria (ver `soltas.rs`).
fn state_soltas(app: &AppHandle) -> Vec<String> {
    app.try_state::<soltas::Soltas>()
        .map(|s| s.contas())
        .unwrap_or_default()
}

/// Reposiciona a barra e as contas de acordo com o tamanho atual da janela.
pub(crate) fn relayout(app: &AppHandle) {
    let Some(window) = app.get_window("main") else { return };
    let state = app.state::<AppState>();
    let area = *state.area.lock().unwrap();
    let size = match area {
        Some((width, height)) => LogicalSize { width, height },
        None => {
            let (Ok(scale), Ok(size)) = (window.scale_factor(), window.inner_size()) else { return };
            size.to_logical::<f64>(scale)
        }
    };

    let (chosen, visiveis) = {
        let settings = state.settings.lock().unwrap();
        let accounts = state.accounts.lock().unwrap();
        let chosen = layout::Layout::parse(&settings.layout).unwrap_or(layout::Layout::Auto);
        // Na tela: só as contas da aba aberta. Pausadas não têm página; as que
        // estão numa janela própria não entram na grade.
        let soltas = state_soltas(app);
        let visiveis: Vec<bool> = accounts
            .iter()
            .map(|a| !a.paused && abas::na_ativa(a, &settings) && !soltas.contains(&a.id))
            .collect();
        (chosen, visiveis)
    };
    let accounts = state.accounts.lock().unwrap().clone();
    let focused = state.focused.lock().unwrap().clone();
    let chrome = *state.chrome.lock().unwrap();
    if visiveis.len() != accounts.len() {
        return; // a lista mudou no meio; quem mudou chama de novo
    }

    // A interface ocupa sempre a janela inteira; as contas ficam por cima dela.
    if let Some(toolbar) = app.get_webview("toolbar") {
        let _ = toolbar.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = toolbar.set_size(LogicalSize::new(size.width, size.height));
    }
    let (x0, y0, area_w, area_h) = area_das_contas(chrome, size.width, size.height);

    // Encolhida para 1px, mas mapeada: continua rodando normalmente (e o
    // keepalive.js economiza, porque está fora de vista).
    let encolher = |wv: &tauri::Webview| {
        let _ = wv.set_position(LogicalPosition::new(size.width - 1.0, size.height - 1.0));
        let _ = wv.set_size(LogicalSize::new(1.0, 1.0));
    };

    let soltas = state_soltas(app);
    if *state.regras_aberta.lock().unwrap() {
        for acc in accounts.iter().filter(|a| !soltas.contains(&a.id)) {
            if let Some(wv) = app.get_webview(&webview_label(&acc.id)) {
                encolher(&wv);
            }
        }
        emitir_celulas(app, Vec::new());
        return;
    }

    // Onde fica cada conta na tela (célula inteira, com o cabeçalho).
    let focused = focused.filter(|f| accounts.iter().zip(&visiveis).any(|(a, v)| &a.id == f && *v));
    let mut lugar: HashMap<String, layout::Rect> = HashMap::new();
    if let Some(focused) = &focused {
        lugar.insert(focused.clone(), layout::Rect { x: x0, y: y0, w: area_w, h: area_h });
    } else {
        let na_tela = visiveis.iter().filter(|v| **v).count();
        let mut cells = layout::cells(chosen, na_tela, area_w, area_h, GAP).into_iter();
        for (acc, visivel) in accounts.iter().zip(&visiveis) {
            if let Some(c) = if *visivel { cells.next() } else { None } {
                lugar.insert(acc.id.clone(), layout::Rect { x: x0 + c.x, y: y0 + c.y, ..c });
            }
        }
    }

    let avisos: HashMap<String, bool> = {
        let last = app.state::<LastStatus>();
        let last = last.0.lock().unwrap();
        let reveladas = state.reveladas.lock().unwrap();
        lugar
            .keys()
            .map(|id| {
                let st = last.get(id).map(|e| e.status);
                (id.clone(), pede_aviso(st) && !reveladas.contains(id))
            })
            .collect()
    };

    let mut celulas = Vec::new();
    for acc in accounts.iter().filter(|a| !soltas.contains(&a.id)) {
        let Some(wv) = app.get_webview(&webview_label(&acc.id)) else { continue };
        match lugar.get(&acc.id) {
            Some(cel) => {
                let aviso = avisos.get(&acc.id).copied().unwrap_or(false);
                if aviso {
                    // O aviso aparece no lugar da página (a página continua rodando).
                    encolher(&wv);
                } else {
                    let p = pagina_na_celula(*cel);
                    let _ = wv.set_position(LogicalPosition::new(p.x, p.y));
                    let _ = wv.set_size(LogicalSize::new(p.w, p.h));
                }
                celulas.push(Celula { id: acc.id.clone(), x: cel.x, y: cel.y, w: cel.w, h: cel.h, aviso });
            }
            None => encolher(&wv),
        }
    }
    emitir_celulas(app, celulas);
}

/// Altura do cabeçalho em cima de cada conta (desenhado pela interface).
const CABECALHO: f64 = 32.0;
/// Borda da moldura em volta da conta.
const MOLDURA: f64 = 1.0;

/// Onde a página fica dentro da célula: abaixo do cabeçalho, dentro da moldura.
fn pagina_na_celula(c: layout::Rect) -> layout::Rect {
    layout::Rect {
        x: c.x + MOLDURA,
        y: c.y + CABECALHO,
        w: (c.w - 2.0 * MOLDURA).max(1.0),
        h: (c.h - CABECALHO - MOLDURA).max(1.0),
    }
}

/// Status em que a página sai da frente e a interface mostra um aviso no lugar.
fn pede_aviso(status: Option<&str>) -> bool {
    matches!(status, Some("taken" | "retrying"))
}

/// Uma conta na tela, para a interface desenhar o cabeçalho e a moldura.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Celula {
    id: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// A página saiu da frente: mostrar o aviso.
    aviso: bool,
}

fn emitir_celulas(app: &AppHandle, celulas: Vec<Celula>) {
    let state = app.state::<AppState>();
    let mut ultimas = state.celulas.lock().unwrap();
    if *ultimas == celulas {
        return;
    }
    *ultimas = celulas.clone();
    drop(ultimas);
    let _ = app.emit_to("toolbar", "celulas", celulas);
}

/// Células da última arrumação (a interface pede ao carregar).
#[tauri::command]
fn list_celulas(state: State<'_, AppState>) -> Vec<Celula> {
    state.celulas.lock().unwrap().clone()
}

/// "Mostrar a página" no aviso: a página volta para a frente até o status mudar.
#[tauri::command]
fn mostrar_pagina(app: AppHandle, id: String) {
    app.state::<AppState>().reveladas.lock().unwrap().insert(id);
    relayout(&app);
}

/// No Linux o `inner_size` da janela inclui a barra de título quando o GTK a desenha
/// (GNOME no Wayland), e a interface ficaria mais alta que a área visível, com a
/// barra de baixo cortada. O tamanho certo é o da caixa onde ficam as webviews.
#[cfg(target_os = "linux")]
fn acompanhar_area_visivel(app: &AppHandle, window: &tauri::Window) {
    use gtk::prelude::WidgetExt;
    let Ok(vbox) = window.default_vbox() else { return };
    let app = app.clone();
    vbox.connect_size_allocate(move |_, alloc| {
        if alloc.width() < 2 || alloc.height() < 2 {
            return; // ainda não está na tela
        }
        let novo = Some((alloc.width() as f64, alloc.height() as f64));
        let state = app.state::<AppState>();
        if std::mem::replace(&mut *state.area.lock().unwrap(), novo) == novo {
            return;
        }
        #[cfg(debug_assertions)]
        if let Some(Ok(t)) = app.get_window("main").map(|w| w.inner_size()) {
            eprintln!("[quati] área visível {}x{} (inner_size {}x{})", alloc.width(), alloc.height(), t.width, t.height);
        }
        // Fora da alocação do GTK: mexer nas webviews aqui dentro pede outra alocação.
        let app = app.clone();
        gtk::glib::idle_add_local_once(move || relayout(&app));
    });
}

// ---------------------------------------------------------------- comandos

#[tauri::command]
fn list_accounts(state: State<'_, AppState>) -> Vec<Account> {
    state.accounts.lock().unwrap().clone()
}

#[tauri::command]
fn list_statuses(last: State<'_, LastStatus>) -> Vec<StatusEvent> {
    last.0.lock().unwrap().values().cloned().collect()
}

// async: roda fora da thread principal, que precisa ficar livre para criar o webview.
#[tauri::command]
async fn add_account(
    app: AppHandle,
    name: String,
    url: String,
    fila: Option<Vec<String>>,
) -> Result<Account, String> {
    let url = normalize_url(&url)?;
    let state = app.state::<AppState>();
    // Live: o nome é o do canal, e vários canais viram a fila (o primeiro é o da página).
    let (name, fila) = match lives::canal(url.as_str()) {
        Some((site, c)) => {
            let fila = lives::normalizar_fila(site, &fila.unwrap_or_default())?;
            if fila.first().is_some_and(|primeiro| *primeiro != c) {
                return Err("O primeiro canal da fila tem que ser o da página".into());
            }
            (c, if fila.len() >= 2 { fila } else { Vec::new() })
        }
        None => (name, Vec::new()),
    };
    let name = name.trim();
    // Conta nova entra na aba aberta; num grupo desativado, já nasce fechada.
    let (aba, fechada) = {
        let settings = state.settings.lock().unwrap();
        let aba = abas::ativa(&settings);
        let fechada = abas::lista(&settings).iter().any(|a| a.id == aba && a.desativada);
        (aba, fechada)
    };
    let acc = Account {
        id: transferir::novo_id(),
        name: if name.is_empty() {
            url.host_str().unwrap_or("conta").to_string()
        } else {
            name.to_string()
        },
        url: url.to_string(),
        muted: false,
        zoom: 1.0,
        reload_hours: 0,
        paused: fechada,
        retake: String::new(),
        reload_mem_mb: 0,
        pause_at: String::new(),
        auto_paused: false,
        economia: 0,
        aba,
        // Live: por padrão a página fecha com o canal offline.
        offline_fechar: lives::canal(url.as_str()).is_some(),
        offline_pausada: false,
        grupo_pausada: fechada,
        solta: false,
        janela: None,
        fila,
    };

    if !fechada {
        let window = app.get_window("main").ok_or("janela principal não encontrada")?;
        spawn_account(&app, &window, &acc)?;
    }
    {
        let mut accounts = state.accounts.lock().unwrap();
        accounts.push(acc.clone());
        state.save(&accounts)?;
    }
    *state.focused.lock().unwrap() = None;
    relayout(&app);
    Ok(acc)
}

#[tauri::command]
fn remove_account(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    // Sessão que só esta conta usa (a do site é das outras lives também).
    let sessao_sozinha = {
        let mut accounts = state.accounts.lock().unwrap();
        // Remover é a mudança mais destrutiva: sempre guarda a lista de antes.
        state.backups.before_write(&state.store_file, true);
        let sessao = accounts.iter().find(|a| a.id == id).map(lives::sessao);
        accounts.retain(|a| a.id != id);
        state.save(&accounts)?;
        sessao.filter(|s| !accounts.iter().any(|a| &lives::sessao(a) == s))
    };
    app.state::<lives::Lives>().forget(&id);
    app.state::<Monitor>().forget(&id);
    app.state::<Jogo>().forget(&id);
    app.state::<Scheduler>().forget(&id);
    app.state::<historico::Historico>().forget(&id);
    app.state::<pontos::Pontos>().forget(&id);
    app.state::<disponibilidade::Disponibilidade>().forget(&id);
    app.state::<LastStatus>().0.lock().unwrap().remove(&id);
    if let Some(wv) = app.get_webview(&webview_label(&id)) {
        let _ = wv.close();
    }
    soltas::esquecer(&app, &id);
    {
        let mut focused = state.focused.lock().unwrap();
        if focused.as_deref() == Some(id.as_str()) {
            *focused = None;
        }
    }
    relayout(&app);

    // Apaga a sessão (login, cookies) depois que o processo web encerrar.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        platform::detach(&id);
        if let Some(sessao) = sessao_sozinha {
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                let _ = tauri::async_runtime::block_on(app.remove_profile(profile_id(&sessao)));
            });
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(sessao) = sessao_sozinha {
        let dir = state.sessions_dir.join(&sessao);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let _ = fs::remove_dir_all(dir);
        });
    }
    Ok(())
}

#[tauri::command]
fn reload_account(app: AppHandle, id: String) -> Result<(), String> {
    atalhos::reload_one(&app, &id)
        .then_some(())
        .ok_or_else(|| "conta não encontrada".to_string())
}

/// Volta a conta para o endereço salvo (o jogo pode ter ido para outra página).
#[tauri::command]
fn inicio_conta(app: AppHandle, id: String) -> Result<(), String> {
    let url = normalize_url(&account_url(&app, &id).ok_or("conta não encontrada")?)?;
    let wv = app.get_webview(&webview_label(&id)).ok_or("A conta está pausada")?;
    wv.navigate(url).map_err(|e| e.to_string())?;
    app.state::<Scheduler>().touch(&id);
    Ok(())
}

#[tauri::command]
fn reload_all_accounts(app: AppHandle) {
    reload_all(&app);
}

#[tauri::command]
fn set_all_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let ids: Vec<String> = {
        let mut accounts = state.accounts.lock().unwrap();
        for acc in accounts.iter_mut() {
            acc.muted = muted;
        }
        state.save(&accounts)?;
        accounts.iter().map(|a| a.id.clone()).collect()
    };
    for id in ids {
        if let Some(wv) = app.get_webview(&webview_label(&id)) {
            platform::set_muted(&wv, muted);
        }
    }
    Ok(())
}

/// Atalho de teclado apertado na barra.
#[tauri::command]
fn shortcut(app: AppHandle, action: String) {
    if let Some(atalho) = atalhos::Atalho::parse(&action) {
        atalhos::run(&app, atalho, None);
    }
}

#[tauri::command]
fn set_muted(app: AppHandle, id: String, muted: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut accounts = state.accounts.lock().unwrap();
        let acc = accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("conta não encontrada")?;
        acc.muted = muted;
        state.save(&accounts)?;
    }
    if let Some(wv) = app.get_webview(&webview_label(&id)) {
        platform::set_muted(&wv, muted);
    }
    Ok(())
}

#[tauri::command]
fn set_zoom(app: AppHandle, id: String, zoom: f64) -> Result<f64, String> {
    if !zoom.is_finite() {
        return Err("zoom inválido".into());
    }
    let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
    let state = app.state::<AppState>();
    {
        let mut accounts = state.accounts.lock().unwrap();
        let acc = accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("conta não encontrada")?;
        acc.zoom = zoom;
        state.save(&accounts)?;
    }
    if let Some(wv) = app.get_webview(&webview_label(&id)) {
        wv.set_zoom(zoom).map_err(|e| e.to_string())?;
    }
    Ok(zoom)
}

/// Recarrega todas as contas (menu da bandeja).
pub(crate) fn reload_all(app: &AppHandle) {
    let ids: Vec<String> = app
        .state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    for id in ids {
        if let Some(wv) = app.get_webview(&webview_label(&id)) {
            platform::hard_reload(&wv);
            app.state::<Scheduler>().touch(&id);
        }
    }
}

/// Fechar a janela: esconde na bandeja em vez de sair (as contas continuam rodando).
fn hide_to_tray(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        let _ = window.hide();
    }
    let state = app.state::<AppState>();
    let mut settings = state.settings.lock().unwrap();
    if !settings.tray_hint_shown {
        settings.tray_hint_shown = true;
        let _ = state.save_settings(&settings);
        drop(settings);
        // Avisa uma vez, mesmo com as notificações de queda desligadas.
        monitor::notify(
            app,
            "O Quati continua rodando",
            "As contas seguem ativas na bandeja do sistema. Para sair, use \"Sair do Quati\" no ícone da bandeja.",
        );
    }
}

/// Edita nome, recargas e retomada de uma conta.
#[tauri::command]
fn update_account(app: AppHandle, id: String, edit: Edicao) -> Result<Account, String> {
    let Edicao { name, reload_hours, retake, reload_mem_mb, pause_at, economia, offline_fechar, fila } = edit;
    let name = name.trim();
    if !schedule::ALLOWED_HOURS.contains(&reload_hours) {
        return Err("Intervalo de recarga inválido".into());
    }
    if !memoria::LIMITES_MB.contains(&reload_mem_mb) {
        return Err("Limite de memória inválido".into());
    }
    if !ECONOMIA_FPS.contains(&economia) {
        return Err("Economia inválida".into());
    }
    let pause_at = pausa::texto(pausa::parse(&pause_at).ok_or("Horário de pausa inválido")?);
    let retake = retomar::texto(retomar::parse(&retake).ok_or("Horário para retomar inválido")?);
    let state = app.state::<AppState>();
    let updated = {
        let mut accounts = state.accounts.lock().unwrap();
        let acc = accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("conta não encontrada")?;
        // Live: o nome vem do canal (abaixo); só os jogos têm nome escrito.
        if name.is_empty() && lives::canal(&acc.url).is_none() {
            return Err("Informe um nome para a conta".into());
        }
        // Live: a fila de canais. Um canal só não é fila: vira o canal da conta.
        let mut ir_para = None;
        let mut fila_mudou = false;
        if let Some((site, atual)) = lives::canal(&acc.url) {
            let mut nova = lives::normalizar_fila(site, &fila)?;
            let canal = match nova.len() {
                0 => None,
                1 => nova.pop(),
                _ => (!nova.contains(&atual)).then(|| nova[0].clone()),
            };
            fila_mudou = acc.fila != nova;
            acc.fila = nova;
            if let Some(c) = canal.filter(|c| *c != atual) {
                acc.url = lives::url_do_canal(site, &c);
                ir_para = (!acc.paused).then_some((site, c));
            }
        }
        let schedule_changed = acc.reload_hours != reload_hours;
        // O script com a economia entra quando a página é criada: recria a conta.
        let recriar = acc.economia != economia && !acc.paused;
        acc.name = match lives::canal(&acc.url) {
            Some((_, c)) => c,
            None => name.chars().take(40).collect(),
        };
        acc.reload_hours = reload_hours;
        acc.retake = retake;
        acc.reload_mem_mb = reload_mem_mb;
        acc.pause_at = pause_at;
        acc.economia = economia;
        acc.offline_fechar = offline_fechar;
        let updated = acc.clone();
        state.save(&accounts)?;
        drop(accounts);
        soltas::renomear(&app, &id, &updated.name);
        if schedule_changed {
            // O novo intervalo conta a partir de agora.
            app.state::<Scheduler>().touch(&id);
        }
        if recriar {
            // Fora da thread principal: recriar espera a página antiga fechar.
            let app = app.clone();
            let id = id.clone();
            std::thread::spawn(move || respawn_account(&app, &id));
        } else if let Some((site, canal)) = &ir_para {
            lives::navegar(&app, &id, *site, canal);
        }
        if fila_mudou || ir_para.is_some() {
            // Confere já qual canal da fila está ao vivo.
            lives::conferir_agora(&app);
        }
        updated
    };
    Ok(updated)
}

/// Sai da conta: apaga cookies, armazenamento (localStorage, IndexedDB) e cache
/// só desta conta e abre o jogo de novo, para entrar com outro usuário.
#[tauri::command]
fn sair_da_conta(app: AppHandle, id: String) -> Result<(), String> {
    let url = normalize_url(&account_url(&app, &id).ok_or("conta não encontrada")?)?;
    let wv = app
        .get_webview(&webview_label(&id))
        .ok_or("A conta está pausada: acorde-a antes de sair dela")?;
    emit_status(&app, &id, "loading", Some("apagando o login e os dados da conta".into()));
    // Fora da thread principal: tem esperas.
    std::thread::spawn(move || {
        // Primeiro sai do jogo, para ele não salvar tudo de novo no meio da limpeza.
        let _ = wv.navigate("about:blank".parse().expect("url fixa"));
        std::thread::sleep(Duration::from_millis(800));
        if let Err(e) = wv.clear_all_browsing_data() {
            eprintln!("[quati] não consegui apagar os dados da conta {id}: {e}");
        }
        // A limpeza termina sozinha, sem avisar: dá um tempo antes de abrir o jogo.
        std::thread::sleep(Duration::from_secs(2));
        let _ = wv.navigate(url);
        app.state::<Scheduler>().touch(&id);
        // Lives da Twitch/Kick: o login é do site, então as outras saíram junto.
        let outras: Vec<String> = {
            let state = app.state::<AppState>();
            let accounts = state.accounts.lock().unwrap();
            let sessao = accounts.iter().find(|a| a.id == id).map(lives::sessao);
            accounts
                .iter()
                .filter(|a| a.id != id && !a.paused && Some(lives::sessao(a)) == sessao)
                .map(|a| a.id.clone())
                .collect()
        };
        for outra in outras {
            atalhos::reload_one(&app, &outra);
        }
    });
    Ok(())
}

/// Abre o seletor de arquivo para exportar as contas.
#[tauri::command]
fn exportar_contas(app: AppHandle) {
    transferir::exportar_dialogo(&app);
}

/// Abre o seletor de arquivo para importar contas (tela vazia, num PC novo).
#[tauri::command]
fn importar_contas(app: AppHandle) {
    transferir::importar_dialogo(&app);
}

/// Quedas da conta, da mais nova para a mais antiga.
#[tauri::command]
fn historico(app: AppHandle, id: String) -> Vec<historico::Queda> {
    app.state::<historico::Historico>().listar(&id)
}

/// Quantas quedas cada conta teve nas últimas 24 horas.
#[tauri::command]
fn quedas_24h(app: AppHandle) -> HashMap<String, usize> {
    app.state::<historico::Historico>().ultimas_24h()
}

/// Horas abertas e fora do ar da conta: as últimas 24 h e os totais de 24 h e 7 dias.
#[tauri::command]
fn disponibilidade(app: AppHandle, id: String) -> disponibilidade::Resumo {
    app.state::<disponibilidade::Disponibilidade>().resumo(&id)
}

/// Fração do tempo no ar nas últimas 24 h de cada conta (para a dica do nome).
#[tauri::command]
fn disponibilidade_24h(app: AppHandle) -> HashMap<String, f64> {
    app.state::<disponibilidade::Disponibilidade>().todas_24h()
}

/// Espaço da interface em volta das contas: barra de cima (`top`), barra
/// lateral (`left`), painel aberto à direita (`right`) e barra de baixo
/// (`bottom`). A interface avisa quando abre ou fecha um painel, recolhe a barra
/// lateral ou a janela muda de tamanho.
#[tauri::command]
fn set_chrome(app: AppHandle, top: f64, left: f64, right: f64, bottom: f64) -> Result<(), String> {
    if ![top, left, right, bottom].iter().all(|v| v.is_finite() && *v >= 0.0) {
        return Err("margens inválidas".into());
    }
    let novo = Chrome { top, left, right, bottom };
    {
        let state = app.state::<AppState>();
        let mut chrome = state.chrome.lock().unwrap();
        if *chrome == novo {
            return Ok(());
        }
        *chrome = novo;
    }
    relayout(&app);
    Ok(())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

/// Lembra se a barra lateral está recolhida (só o trilho).
#[tauri::command]
fn set_lateral(state: State<'_, AppState>, recolhida: bool) -> Result<(), String> {
    let mut settings = state.settings.lock().unwrap();
    if settings.lateral_recolhida != recolhida {
        settings.lateral_recolhida = recolhida;
        state.save_settings(&settings)?;
    }
    Ok(())
}

/// Pausa (fecha a página e libera a memória) ou acorda (abre de novo) uma conta.
/// async: acordar cria o webview, o que não pode rodar na thread principal.
#[tauri::command]
async fn set_paused(app: AppHandle, id: String, paused: bool) -> Result<(), String> {
    pausar(&app, &id, paused, false)
}

/// Marca (ou desmarca) a conta como fechada pelo grupo desativado.
pub(crate) fn marcar_grupo(app: &AppHandle, id: &str, fechada: bool) {
    let state = app.state::<AppState>();
    let mut accounts = state.accounts.lock().unwrap();
    if let Some(acc) = accounts.iter_mut().find(|a| a.id == id) {
        if acc.grupo_pausada != fechada {
            acc.grupo_pausada = fechada;
            let _ = state.save(&accounts);
            drop(accounts);
            let _ = app.emit_to("toolbar", "accounts-changed", ());
        }
    }
}

/// Pausa ou acorda uma conta. `auto`: pela pausa programada (só ela acorda o que
/// pausou sozinha). Não pode rodar na thread principal (acordar cria o webview).
pub(crate) fn pausar(app: &AppHandle, id: &str, paused: bool, auto: bool) -> Result<(), String> {
    let app = app.clone();
    let id = id.to_string();
    let state = app.state::<AppState>();
    let acc = {
        // A pausa programada não acorda contas de um grupo desativado.
        let settings = state.settings.lock().unwrap();
        let mut accounts = state.accounts.lock().unwrap();
        let acc = accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("conta não encontrada")?;
        if !paused && auto && abas::desativada(acc, &settings) {
            return Ok(());
        }
        drop(settings);
        if acc.paused == paused {
            // Pausada na mão o que o horário (ou o offline, ou o grupo) pausou: agora não acorda mais sozinha.
            if !auto && (acc.auto_paused || acc.offline_pausada || acc.grupo_pausada) {
                acc.auto_paused = false;
                acc.offline_pausada = false;
                acc.grupo_pausada = false;
                state.save(&accounts)?;
            }
            return Ok(());
        }
        acc.paused = paused;
        acc.auto_paused = paused && auto;
        // Pausar ou acordar na mão: não abre mais sozinha (`lives.rs` e
        // `abas.rs` marcam depois de fechar).
        acc.offline_pausada = false;
        acc.grupo_pausada = false;
        let acc = acc.clone();
        state.save(&accounts)?;
        acc
    };
    let _ = app.emit_to("toolbar", "accounts-changed", ());
    let label = webview_label(&id);
    if paused {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        platform::detach(&id);
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.close();
        }
        soltas::esquecer(&app, &id);
        app.state::<Monitor>().forget(&id);
        app.state::<Jogo>().forget(&id);
        app.state::<Scheduler>().forget(&id);
        {
            let mut focused = state.focused.lock().unwrap();
            if focused.as_deref() == Some(id.as_str()) {
                *focused = None;
            }
        }
        emit_status(&app, &id, "paused", None);
        let _ = app.emit_to("toolbar", "focus-changed", state.focused.lock().unwrap().clone());
    } else {
        // Pausou e acordou rápido: espera a página antiga terminar de fechar.
        for _ in 0..50 {
            if app.get_webview(&label).is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let window = app.get_window("main").ok_or("janela principal não encontrada")?;
        spawn_account(&app, &window, &acc)?;
        if acc.solta {
            soltas::restaurar(&app, vec![id.clone()]);
        }
    }
    relayout(&app);
    Ok(())
}

/// Tela de Regras aberta ou fechada (as contas continuam rodando fora de vista).
#[tauri::command]
fn set_regras(app: AppHandle, aberta: bool) {
    *app.state::<AppState>().regras_aberta.lock().unwrap() = aberta;
    relayout(&app);
}

#[tauri::command]
fn set_layout(app: AppHandle, layout: String) -> Result<(), String> {
    layout::Layout::parse(&layout).ok_or("layout desconhecido")?;
    let state = app.state::<AppState>();
    {
        let mut settings = state.settings.lock().unwrap();
        settings.layout = layout;
        state.save_settings(&settings)?;
    }
    relayout(&app);
    Ok(())
}

/// Nova ordem das contas (arrastando na barra). `ids` precisa ter exatamente as
/// mesmas contas; a ordem define a posição na grade e os atalhos Ctrl+1..9.
#[tauri::command]
fn reorder_accounts(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut accounts = state.accounts.lock().unwrap();
        let mut sorted_new = ids.clone();
        let mut sorted_old: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
        sorted_new.sort();
        sorted_old.sort();
        if sorted_new != sorted_old {
            return Err("a lista de contas mudou; tente de novo".into());
        }
        accounts.sort_by_key(|a| ids.iter().position(|id| *id == a.id));
        state.save(&accounts)?;
    }
    relayout(&app);
    Ok(())
}

/// Salva onde avisar: notificações no computador e o link do celular.
#[tauri::command]
fn set_avisos(
    app: AppHandle,
    notifications: bool,
    celular: String,
    resumo: String,
    aviso_live: Option<bool>,
) -> Result<(), String> {
    celular::parse(&celular)?;
    if !resumo.is_empty() && resumo::parse(&resumo).is_none() {
        return Err("Horário do resumo inválido".into());
    }
    let state = app.state::<AppState>();
    let ligou = {
        let mut settings = state.settings.lock().unwrap();
        let ligou = notifications && !settings.notifications;
        settings.notifications = notifications;
        settings.celular = celular.trim().to_string();
        if settings.resumo_hora != resumo {
            // Horário novo: o de hoje ainda vale (se já passou, manda agora).
            settings.resumo_enviado.clear();
        }
        settings.resumo_hora = resumo;
        if let Some(v) = aviso_live {
            settings.aviso_live = v;
        }
        state.save_settings(&settings)?;
        ligou
    };
    if ligou {
        // Confirma na hora que as notificações chegam (e pede permissão no macOS).
        monitor::notify(
            &app,
            "Notificações ativadas",
            "O Quati vai avisar quando uma conta ficar fora do ar.",
        );
    }
    Ok(())
}

/// Manda uma mensagem de teste para o link do celular (antes de salvar).
#[tauri::command]
async fn testar_celular(celular: String) -> Result<(), String> {
    celular::testar(&celular).await
}

/// Manda o resumo das contas agora para o link (antes de salvar), para ver como fica.
#[tauri::command]
async fn testar_resumo(app: AppHandle, celular: String) -> Result<(), String> {
    let (titulo, corpo) = resumo::montar(&app);
    celular::mandar_para(&celular, &titulo, &corpo).await
}

#[tauri::command]
fn set_focus_account(app: AppHandle, id: Option<String>) {
    atalhos::set_focus(&app, id);
}

// ---------------------------------------------------------------- app

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    registro::instalar();
    tauri::Builder::default()
        // Abrir o app de novo só mostra a janela da instância que já está rodando
        // (duas instâncias brigariam pelas mesmas sessões).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![tray::START_HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            list_accounts,
            list_statuses,
            add_account,
            remove_account,
            reload_account,
            inicio_conta,
            set_regras,
            list_celulas,
            mostrar_pagina,
            soltas::soltar_conta,
            soltas::juntar_conta,
            soltas::contas_soltas,
            reload_all_accounts,
            set_all_muted,
            shortcut,
            atualizacao::get_update,
            atualizacao::install_update,
            set_muted,
            set_focus_account,
            set_zoom,
            update_account,
            get_settings,
            set_chrome,
            historico,
            quedas_24h,
            disponibilidade,
            disponibilidade_24h,
            importar_contas,
            exportar_contas,
            sair_da_conta,
            set_avisos,
            testar_celular,
            testar_resumo,
            set_layout,
            set_paused,
            reorder_accounts,
            set_lateral,
            janela::janela_botoes,
            tray::abrir_com_sistema,
            atualizacao::procurar_atualizacao,
            registro::abrir_registros,
            atualizacao::versao,
            abas::criar_aba,
            abas::renomear_aba,
            abas::remover_aba,
            abas::set_aba_pausa,
            abas::ordenar_abas,
            abas::set_aba,
            abas::mover_para_aba,
            lives::lives_estado,
            abas::ativar_aba
        ])
        .setup(|app| {
            // Antes de tudo: as pastas com o nome do app (move as antigas).
            let mudanca = pastas::preparar(app.handle())?;
            let pastas = pastas::get();
            registro::iniciar(&pastas.logs);
            for linha in mudanca {
                eprintln!("[quati] {linha}");
            }
            renomear::migrar_autostart(app.handle());
            renomear::reapontar_autostart(app.handle());
            let config_dir = pastas.config.clone();
            let data_dir = pastas.dados.clone();
            fs::create_dir_all(&config_dir)?;
            let sessions_dir = data_dir.join("sessions");
            fs::create_dir_all(&sessions_dir)?;
            let store_file = config_dir.join("accounts.json");
            let settings_file = config_dir.join("settings.json");
            let settings: Settings = fs::read_to_string(&settings_file)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let backups = Backups::new(data_dir.join("backups"));
            let (mut accounts, origem): (Vec<Account>, Origem) = backups.load(&store_file);
            // Lives com nome escrito (versões antigas): passa a ser o do canal.
            let renomeou = lives::nomes_pelo_canal(&mut accounts);

            #[cfg(target_os = "macos")]
            mac::prevent_app_nap();

            app.manage(LastStatus::default());
            app.manage(historico::Historico::new(data_dir.join("historico.json")));
            app.manage(pontos::Pontos::new(data_dir.join("pontos.json")));
            app.manage(disponibilidade::Disponibilidade::new(data_dir.join("disponibilidade.json")));
            app.manage(memoria::Memoria::default());
            app.manage(pausa::Pausa::default());
            monitor::on_click(app.handle());
            app.manage(Monitor::default());
            app.manage(Scheduler::default());
            schedule::start(app.handle().clone());
            monitor::start(app.handle().clone());
            app.manage(atualizacao::Atualizacao::default());
            atualizacao::start(app.handle().clone());
            app.manage(Jogo::default());
            jogo::start(app.handle().clone());
            app.manage(lives::Lives::default());
            app.manage(soltas::Soltas::default());
            lives::start(app.handle().clone());
            #[cfg(target_os = "linux")]
            uso::start(app.handle().clone(), sessions_dir.clone());
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            uso_nativo::start(app.handle().clone());
            app.manage(AppState {
                accounts: Mutex::new(accounts.clone()),
                settings: Mutex::new(settings),
                settings_file,
                focused: Mutex::new(None),
                regras_aberta: Mutex::new(false),
                reveladas: Mutex::default(),
                celulas: Mutex::default(),
                chrome: Mutex::new(CHROME_INICIAL),
                area: Mutex::new(None),
                store_file,
                backups,
                sessions_dir,
            });
            if renomeou {
                let state = app.state::<AppState>();
                let _ = state.save(&state.accounts.lock().unwrap());
            }
            report_load(app.handle(), &origem, &accounts);
            pausa::start(app.handle().clone());
            disponibilidade::start(app.handle().clone());
            resumo::start(app.handle().clone());

            let window = WindowBuilder::new(app, "main")
                .title("Quati")
                .inner_size(1400.0, 900.0)
                // Barra lateral (300) + painel (344) + um pouco de espaço para as contas.
                .min_inner_size(960.0, 600.0);
            // A barra de título é a da interface (abas + botões da janela).
            #[cfg(not(target_os = "macos"))]
            let window = window.decorations(false);
            #[cfg(target_os = "macos")]
            let window = window.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
            let window = window.build()?;

            let tamanho = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
            #[allow(unused_mut)]
            let mut toolbar_builder =
                WebviewBuilder::new("toolbar", WebviewUrl::App("index.html".into()));
            // Dados do navegador na pasta do app (sem isso iriam para a do identifier).
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                toolbar_builder = toolbar_builder.data_directory(pastas.navegador.clone());
            }
            // No Windows todas as views dividem o navegador e precisam dos mesmos argumentos.
            #[cfg(target_os = "windows")]
            {
                toolbar_builder = toolbar_builder.additional_browser_args(win::BROWSER_ARGS);
            }
            let toolbar = window.add_child(
                toolbar_builder,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(tamanho.width, tamanho.height),
            )?;
            platform::reload_on_crash(&toolbar);
            #[cfg(target_os = "linux")]
            acompanhar_area_visivel(app.handle(), &window);

            let handle = app.handle().clone();
            for acc in accounts.iter().filter(|a| !a.paused) {
                if let Err(e) = spawn_account(&handle, &window, acc) {
                    eprintln!("[quati] falha ao abrir conta {}: {e}", acc.name);
                }
            }
            relayout(&handle);
            soltas::restaurar(&handle, soltas::pendentes(&handle));

            tray::setup(&handle)?;
            if tray::started_hidden() {
                tray::hide_after_startup(&handle);
            }

            let h = handle.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => relayout(&h),
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    hide_to_tray(&h);
                }
                _ => {}
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Quati")
        .run(|_app, _event| {
            // macOS: clicar no ícone do Dock com a janela escondida mostra a janela.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                tray::show_main(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_fica_abaixo_do_cabecalho() {
        let c = layout::Rect { x: 310.0, y: 54.0, w: 500.0, h: 400.0 };
        assert_eq!(pagina_na_celula(c), layout::Rect { x: 311.0, y: 86.0, w: 498.0, h: 367.0 });
        // Célula minúscula: nunca tamanho zero ou negativo.
        let c = layout::Rect { x: 0.0, y: 0.0, w: 1.0, h: 10.0 };
        let p = pagina_na_celula(c);
        assert!(p.w >= 1.0 && p.h >= 1.0);
    }

    #[test]
    fn aviso_so_para_tomada_e_sem_conexao() {
        assert!(pede_aviso(Some("taken")));
        assert!(pede_aviso(Some("retrying")));
        // Login, aviso do jogo e bloqueio precisam da página à vista.
        for s in ["ok", "loading", "login", "blocked", "waiting", "crashed", "frozen", "paused"] {
            assert!(!pede_aviso(Some(s)), "{s}");
        }
        assert!(!pede_aviso(None));
    }

    #[test]
    fn area_das_contas_desconta_a_interface() {
        // Barra de cima de 44, lateral de 300, barra de baixo de 40, 10 de espaço em volta.
        assert_eq!(area_das_contas(CHROME_INICIAL, 1400.0, 900.0), (310.0, 54.0, 1080.0, 796.0));
        // Painel de 344 aberto à direita.
        let c = Chrome { right: 344.0, ..CHROME_INICIAL };
        assert_eq!(area_das_contas(c, 1400.0, 900.0), (310.0, 54.0, 736.0, 796.0));
        // Barra lateral recolhida no trilho de 56.
        let c = Chrome { left: 56.0, ..CHROME_INICIAL };
        assert_eq!(area_das_contas(c, 1400.0, 900.0), (66.0, 54.0, 1324.0, 796.0));
        // Janela pequena demais: nunca fica com tamanho zero ou negativo.
        let (_, _, w, h) = area_das_contas(CHROME_INICIAL, 300.0, 60.0);
        assert_eq!((w, h), (1.0, 1.0));
    }

    #[test]
    fn economia_entra_no_script() {
        assert!(super::keepalive_js(10).contains("const ECONOMIA = 10;"));
        assert!(super::keepalive_js(0).contains("const ECONOMIA = 0;"));
    }
}
