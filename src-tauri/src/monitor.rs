//! Acompanha a saúde de cada conta e avisa por notificação do sistema.
//!
//! - Conta fora do ar (sem conexão, crash, travada) por mais de 2 minutos -> aviso
//! - Conta que voltou (e ficou de pé por 1 min) depois de um aviso -> aviso "voltou"
//! - Conta parada esperando o jogador (aberta em outro lugar, login...) -> aviso
//!   dizendo que precisa dele, em vez de "continua tentando"
//! - 3 quedas (crash/travamento) em 10 minutos -> aviso de queda repetida (no máximo 1 a cada 30 min)
//!
//! Clicar num aviso de conta mostra a janela com aquela conta expandida.
//! Os avisos de conta também vão para o celular, se houver link (`celular.rs`).

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

const CHECK_EVERY: Duration = Duration::from_secs(15);
const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
const CRASH_LOOP_COUNT: usize = 3;
const CRASH_LOOP_COOLDOWN: Duration = Duration::from_secs(30 * 60);
/// Quanto tempo a conta precisa ficar de pé para contar como recuperada. Evita
/// "voltou" falso quando a página recarrega mas o jogo continua fora.
const RECOVER_AFTER: Duration = Duration::from_secs(60);
/// Status em que o Quati não resolve sozinho (vêm de `jogo.rs`).
const NEEDS_USER: &[&str] = &["taken", "blocked", "login"];

/// Quanto tempo fora do ar antes de avisar. Em desenvolvimento dá para
/// encurtar com `QUATI_ALERT_AFTER_SECS` (para testar).
fn alert_after() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("QUATI_ALERT_AFTER_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_secs(secs);
    }
    Duration::from_secs(120)
}

#[derive(Default)]
struct Health {
    down_since: Option<Instant>,
    /// De pé de novo desde (ainda dentro de `RECOVER_AFTER`).
    up_since: Option<Instant>,
    detail: Option<String>,
    needs_user: bool,
    notified_down: bool,
    crashes: VecDeque<Instant>,
    last_loop_alert: Option<Instant>,
}

#[derive(Default)]
pub struct Monitor {
    health: Mutex<HashMap<String, Health>>,
}

/// Aviso pendente: (id da conta, título com `{name}`, corpo).
type Alert = (String, String, String);

pub(crate) fn fmt_duration(d: Duration) -> String {
    let mins = d.as_secs() / 60;
    match mins {
        0 => format!("{}s", d.as_secs()),
        1..=59 => format!("{mins} min"),
        _ => format!("{}h{:02}", mins / 60, mins % 60),
    }
}

impl Monitor {
    /// Registra uma mudança de status de uma conta (chamado a cada `emit_status`).
    pub fn record(&self, app: &AppHandle, id: &str, status: &str, detail: Option<&str>) {
        let mut alerts: Vec<Alert> = Vec::new();
        {
            let mut map = self.health.lock().unwrap();
            let h = map.entry(id.to_string()).or_default();
            let now = Instant::now();
            match status {
                "ok" => {
                    // A recuperação é confirmada em `check`, depois de `RECOVER_AFTER`.
                    if h.down_since.is_some() {
                        h.up_since.get_or_insert(now);
                    }
                }
                "loading" => {} // carregando não muda o estado de queda
                // Pausada pelo jogador: não é queda (e acordar começa do zero).
                "paused" => {
                    *h = Health::default();
                }
                _ => {
                    // Caiu de novo pouco depois de voltar: continua a mesma queda.
                    h.up_since = None;
                    h.down_since.get_or_insert(now);
                    h.detail = detail.map(str::to_string);
                    h.needs_user = NEEDS_USER.contains(&status);
                    if matches!(status, "crashed" | "frozen") {
                        h.crashes.push_back(now);
                        while h.crashes.front().is_some_and(|t| now - *t > CRASH_WINDOW) {
                            h.crashes.pop_front();
                        }
                        let cooled = h.last_loop_alert.is_none_or(|t| now - t > CRASH_LOOP_COOLDOWN);
                        if h.crashes.len() >= CRASH_LOOP_COUNT && cooled {
                            h.last_loop_alert = Some(now);
                            alerts.push((
                                id.to_string(),
                                "{name} está caindo repetidamente".into(),
                                format!(
                                    "{} quedas nos últimos 10 minutos. Último motivo: {}.",
                                    h.crashes.len(),
                                    detail.unwrap_or("desconhecido")
                                ),
                            ));
                        }
                    }
                }
            }
        }
        send(app, alerts);
    }

    pub fn forget(&self, id: &str) {
        self.health.lock().unwrap().remove(id);
    }

    /// Avisa sobre contas que estão fora do ar há mais tempo que o limite.
    fn check(&self, app: &AppHandle) {
        let limit = alert_after();
        let mut alerts: Vec<Alert> = Vec::new();
        {
            let mut map = self.health.lock().unwrap();
            for (id, h) in map.iter_mut() {
                let Some(since) = h.down_since else { continue };
                if let Some(up) = h.up_since {
                    if up.elapsed() >= RECOVER_AFTER.min(limit) {
                        if std::mem::take(&mut h.notified_down) {
                            alerts.push((
                                id.clone(),
                                "{name} voltou".into(),
                                format!(
                                    "A conta está rodando de novo depois de {} fora do ar.",
                                    fmt_duration(up - since)
                                ),
                            ));
                        }
                        h.down_since = None;
                        h.up_since = None;
                        h.detail = None;
                        h.needs_user = false;
                    }
                    continue;
                }
                if h.notified_down || since.elapsed() < limit {
                    continue;
                }
                h.notified_down = true;
                let why = h.detail.as_deref().unwrap_or("motivo desconhecido");
                let away = fmt_duration(since.elapsed());
                alerts.push(if h.needs_user {
                    (
                        id.clone(),
                        "{name} precisa de você".into(),
                        format!("Há {away}: {why}."),
                    )
                } else {
                    (
                        id.clone(),
                        "{name} está fora do ar".into(),
                        format!("Há {away}: {why}. O Quati continua tentando sozinho."),
                    )
                });
            }
        }
        send(app, alerts);
    }
}

/// Envia os avisos (fora do lock do monitor): no computador, se as notificações
/// estiverem ligadas, e no celular, se houver link.
fn send(app: &AppHandle, alerts: Vec<Alert>) {
    if alerts.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    let (no_pc, no_celular) = {
        let s = state.settings.lock().unwrap();
        (s.notifications, !s.celular.is_empty())
    };
    if !no_pc && !no_celular {
        return;
    }
    for (id, title, body) in alerts {
        let name = state
            .accounts
            .lock()
            .unwrap()
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone());
        let Some(name) = name else { continue }; // conta removida
        let title = title.replace("{name}", &name);
        if no_pc {
            notify_conta(app, Some(&id), &title, &body);
        }
        if no_celular {
            crate::celular::enviar(app, &title, &body);
        }
    }
}

/// Aviso sobre uma conta, onde o jogador pediu (computador e/ou celular).
/// `{name}` no título vira o nome da conta.
pub(crate) fn avisar(app: &AppHandle, id: &str, title: &str, body: &str) {
    send(app, vec![(id.to_string(), title.to_string(), body.to_string())]);
}

/// Campo da notificação com o id da conta (volta no clique).
const CONTA: &str = "conta";

/// Aviso do app (clicar mostra a janela).
pub fn notify(app: &AppHandle, title: &str, body: &str) {
    notify_conta(app, None, title, body);
}

/// Aviso sobre uma conta: clicar mostra a janela com a conta expandida.
pub fn notify_conta(app: &AppHandle, conta: Option<&str>, title: &str, body: &str) {
    let mut builder = app.notification().builder().title(title).body(body);
    if let Some(id) = conta {
        builder = builder.extra(CONTA, id);
    }
    if let Err(e) = builder.show() {
        eprintln!("[quati] falha ao mostrar notificação: {e}");
    }
}

/// Liga o clique nas notificações. Precisa vir antes do primeiro aviso: os
/// mostrados antes disso não informam o clique.
pub fn on_click(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |acao| {
        if acao.action_id() != "tap" {
            return;
        }
        let conta = acao
            .notification()
            .and_then(|n| n.extra().get(CONTA))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let app = handle.clone();
        // O aviso chega numa thread própria; janela e views se mexem na principal.
        let _ = handle.run_on_main_thread(move || abrir(&app, conta));
    });
}

/// Mostra a janela e, se a conta estiver acordada, expande ela.
pub(crate) fn abrir(app: &AppHandle, conta: Option<String>) {
    crate::tray::show_main(app);
    let Some(id) = conta else { return };
    let ativa = app
        .state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .any(|a| a.id == id && !a.paused);
    if ativa {
        crate::abas::mostrar_conta(app, &id);
        crate::atalhos::set_focus(app, Some(id));
    }
}

/// Inicia a checagem periódica.
pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(CHECK_EVERY);
        app.state::<Monitor>().check(&app);
    });
}
