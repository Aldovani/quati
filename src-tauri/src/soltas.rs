//! Conta numa janela própria ("pop out").
//!
//! A página da conta sai da janela principal e vai para uma janela só dela, sem
//! recarregar (o jogo continua de onde estava). Fechar essa janela devolve a
//! página para a janela principal. Pausar ou remover a conta fecha a janela.
//!
//! Fica salvo na conta (`solta` e `janela`): ao abrir o app, ou quando a conta
//! acorda de uma pausa, ela volta para a janela própria, no mesmo lugar e do
//! mesmo tamanho.

use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{window::WindowBuilder, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Window, WindowEvent};

use crate::{relayout, webview_label, AppState};

/// Ids das contas que estão numa janela própria.
#[derive(Default)]
pub struct Soltas(Mutex<HashSet<String>>, AtomicBool);

/// Posição e tamanho (lógicos) da janela própria de uma conta.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometria {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Soltas {
    pub fn contem(&self, id: &str) -> bool {
        self.0.lock().unwrap().contains(id)
    }

    pub fn contas(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.lock().unwrap().iter().cloned().collect();
        v.sort();
        v
    }
}

pub fn janela_label(id: &str) -> String {
    format!("solta-{id}")
}

/// Põe o nome novo da conta no título da janela dela, se estiver solta.
pub fn renomear(app: &AppHandle, id: &str, nome: &str) {
    if let Some(win) = app.get_window(&janela_label(id)) {
        let _ = win.set_title(&format!("{nome} · Quati"));
    }
}

const TAMANHO_PADRAO: (f64, f64) = (1000.0, 700.0);
const TAMANHO_MINIMO: (f64, f64) = (320.0, 240.0);

/// Tamanho da janela nova: o que a conta já tinha na grade, se for razoável.
fn tamanho_inicial(atual: Option<(f64, f64)>) -> (f64, f64) {
    match atual {
        Some((w, h)) if w >= 480.0 && h >= 360.0 => (w, h),
        _ => TAMANHO_PADRAO,
    }
}

/// A janela salva ainda cabe numa tela (o monitor pode ter sido desligado):
/// basta o canto de cima, onde fica a barra de título, estar visível.
fn na_tela(g: &Geometria, telas: &[Geometria]) -> bool {
    let (px, py) = (g.x + 40.0, g.y + 10.0);
    g.w >= TAMANHO_MINIMO.0
        && g.h >= TAMANHO_MINIMO.1
        && telas.iter().any(|t| px >= t.x && px < t.x + t.w && py >= t.y && py < t.y + t.h)
}

fn telas(app: &AppHandle) -> Vec<Geometria> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let s = m.scale_factor();
            let p = m.position().to_logical::<f64>(s);
            let t = m.size().to_logical::<f64>(s);
            Geometria { x: p.x, y: p.y, w: t.width, h: t.height }
        })
        .collect()
}

fn geometria(win: &Window) -> Option<Geometria> {
    let s = win.scale_factor().ok()?;
    let p = win.outer_position().ok()?.to_logical::<f64>(s);
    let t = win.inner_size().ok()?.to_logical::<f64>(s);
    Some(Geometria { x: p.x, y: p.y, w: t.width, h: t.height })
}

/// Marca a conta como solta (ou não) e guarda onde está a janela.
fn lembrar(app: &AppHandle, id: &str, solta: Option<bool>, janela: Option<Geometria>) {
    let state = app.state::<AppState>();
    let mut accounts = state.accounts.lock().unwrap();
    let Some(acc) = accounts.iter_mut().find(|a| a.id == id) else { return };
    let antes = (acc.solta, acc.janela);
    if let Some(v) = solta {
        acc.solta = v;
    }
    if janela.is_some() {
        acc.janela = janela;
    }
    if (acc.solta, acc.janela) != antes {
        if let Err(e) = state.save(&accounts) {
            eprintln!("[idle-deck] não consegui salvar a janela da conta {id}: {e}");
        }
    }
}

/// A janela mexeu: salva onde ficou, mas só depois de parar de arrastar.
fn mexeu(app: &AppHandle) {
    if app.state::<Soltas>().1.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        app.state::<Soltas>().1.store(false, Ordering::SeqCst);
        // Arrastar várias janelas ao mesmo tempo não dá: salva todas as soltas.
        for id in app.state::<Soltas>().contas() {
            if let Some(g) = app.get_window(&janela_label(&id)).as_ref().and_then(geometria) {
                lembrar(&app, &id, None, Some(g));
            }
        }
    });
}

fn avisar(app: &AppHandle) {
    let _ = app.emit_to("toolbar", "soltas-changed", app.state::<Soltas>().contas());
}

/// A página ocupa a janela toda.
fn encaixar(app: &AppHandle, id: &str) {
    let (Some(win), Some(wv)) = (app.get_window(&janela_label(id)), app.get_webview(&webview_label(id))) else {
        return;
    };
    let (Ok(scale), Ok(size)) = (win.scale_factor(), win.inner_size()) else { return };
    let size = size.to_logical::<f64>(scale);
    let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
    let _ = wv.set_size(LogicalSize::new(size.width, size.height));
}

/// Põe a conta numa janela própria (ou traz para a frente, se já está).
#[tauri::command]
pub async fn soltar_conta(app: AppHandle, id: String) -> Result<(), String> {
    if let Some(win) = app.get_window(&janela_label(&id)) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    let (nome, salva) = {
        let state = app.state::<AppState>();
        let accounts = state.accounts.lock().unwrap();
        let acc = accounts.iter().find(|a| a.id == id).ok_or("conta não encontrada")?;
        if acc.paused {
            return Err("A conta está pausada: ligue-a antes de abrir numa janela".into());
        }
        (acc.name.clone(), acc.janela)
    };
    let wv = app.get_webview(&webview_label(&id)).ok_or("A página da conta ainda não abriu")?;
    let atual = match (wv.size(), wv.window().scale_factor()) {
        (Ok(s), Ok(scale)) => Some(s.to_logical::<f64>(scale)).map(|s: LogicalSize<f64>| (s.width, s.height)),
        _ => None,
    };
    let mut builder = WindowBuilder::new(&app, janela_label(&id))
        .title(format!("{nome} · Quati"))
        .min_inner_size(TAMANHO_MINIMO.0, TAMANHO_MINIMO.1);
    builder = match salva.filter(|g| na_tela(g, &telas(&app))) {
        Some(g) => builder.position(g.x, g.y).inner_size(g.w, g.h),
        None => {
            let (w, h) = tamanho_inicial(salva.map(|g| (g.w, g.h)).or(atual));
            builder.inner_size(w, h)
        }
    };
    let win = builder.build().map_err(|e| e.to_string())?;

    // Se for o foco da janela principal, a principal volta para a grade.
    {
        let state = app.state::<AppState>();
        let mut focused = state.focused.lock().unwrap();
        if focused.as_deref() == Some(id.as_str()) {
            *focused = None;
            let _ = app.emit_to("toolbar", "focus-changed", None::<String>);
        }
    }
    app.state::<Soltas>().0.lock().unwrap().insert(id.clone());
    if let Err(e) = wv.reparent(&win) {
        app.state::<Soltas>().0.lock().unwrap().remove(&id);
        let _ = win.destroy();
        return Err(format!("não consegui mover a página: {e}"));
    }
    encaixar(&app, &id);
    relayout(&app);
    avisar(&app);
    // A posição vem depois, nos eventos (agora a janela pode nem ter sido posta no lugar).
    lembrar(&app, &id, Some(true), None);

    let h = app.clone();
    let conta = id.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            encaixar(&h, &conta);
            mexeu(&h);
        }
        WindowEvent::Moved(_) => mexeu(&h),
        WindowEvent::CloseRequested { api, .. } => {
            // Primeiro a página volta para a principal; depois a janela fecha.
            api.prevent_close();
            let h = h.clone();
            let conta = conta.clone();
            tauri::async_runtime::spawn(async move { devolver(&h, &conta) });
        }
        _ => {}
    });
    Ok(())
}

/// Traz a página de volta para a janela principal e fecha a janela própria.
#[tauri::command]
pub async fn juntar_conta(app: AppHandle, id: String) {
    devolver(&app, &id);
}

fn devolver(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().0.lock().unwrap().remove(id) {
        return;
    }
    // Fechada na mão: não volta sozinha (mas lembra onde ficava, para a próxima vez).
    let g = app.get_window(&janela_label(id)).as_ref().and_then(geometria);
    lembrar(app, id, Some(false), g);
    if let (Some(wv), Some(main)) = (app.get_webview(&webview_label(id)), app.get_window("main")) {
        if let Err(e) = wv.reparent(&main) {
            eprintln!("[idle-deck] não consegui devolver a conta {id}: {e}");
        }
    }
    if let Some(win) = app.get_window(&janela_label(id)) {
        let _ = win.destroy();
    }
    relayout(app);
    avisar(app);
}

/// A página da conta vai fechar (pausa ou remoção): a janela própria fecha junto.
/// A conta continua marcada como solta: ao acordar, volta para a janela.
pub fn esquecer(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().0.lock().unwrap().remove(id) {
        return;
    }
    if let Some(win) = app.get_window(&janela_label(id)) {
        if let Some(g) = geometria(&win) {
            lembrar(app, id, None, Some(g));
        }
        let _ = win.destroy();
    }
    avisar(app);
}

/// Abre de novo as janelas das contas que estavam soltas (ao abrir o app ou
/// ao acordar uma conta). Contas pausadas esperam acordar.
pub fn restaurar(app: &AppHandle, ids: Vec<String>) {
    for id in ids {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = soltar_conta(app, id.clone()).await {
                eprintln!("[idle-deck] não consegui reabrir a janela da conta {id}: {e}");
            }
        });
    }
}

/// Contas que deveriam estar numa janela própria e ainda não estão.
pub fn pendentes(app: &AppHandle) -> Vec<String> {
    let soltas = app.state::<Soltas>();
    app.state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .filter(|a| a.solta && !a.paused && !soltas.contem(&a.id))
        .map(|a| a.id.clone())
        .collect()
}

/// Esconde (ou mostra) as janelas próprias junto com a principal (bandeja).
pub fn mostrar_todas(app: &AppHandle, mostrar: bool) {
    for id in app.state::<Soltas>().contas() {
        if let Some(win) = app.get_window(&janela_label(&id)) {
            let _ = if mostrar { win.show() } else { win.hide() };
        }
    }
}

/// A página foi recriada na janela principal (travou, economia trocada): se a
/// conta estava numa janela própria, volta para ela.
pub fn depois_de_recriar(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().contem(id) {
        return;
    }
    let (Some(wv), Some(win)) = (app.get_webview(&webview_label(id)), app.get_window(&janela_label(id))) else {
        return;
    };
    if wv.reparent(&win).is_ok() {
        encaixar(app, id);
    }
}

#[tauri::command]
pub fn contas_soltas(app: AppHandle) -> Vec<String> {
    app.state::<Soltas>().contas()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janela_comeca_do_tamanho_da_conta() {
        assert_eq!(tamanho_inicial(Some((800.0, 600.0))), (800.0, 600.0));
        // Pequena demais (ou encolhida, fora de vista): tamanho padrão.
        assert_eq!(tamanho_inicial(Some((1.0, 1.0))), TAMANHO_PADRAO);
        assert_eq!(tamanho_inicial(Some((400.0, 900.0))), TAMANHO_PADRAO);
        assert_eq!(tamanho_inicial(None), TAMANHO_PADRAO);
    }

    #[test]
    fn janela_salva_so_volta_se_couber_na_tela() {
        let telas = [
            Geometria { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 },
            Geometria { x: 1920.0, y: 0.0, w: 1280.0, h: 1024.0 },
        ];
        let g = |x, y, w, h| Geometria { x, y, w, h };
        assert!(na_tela(&g(100.0, 100.0, 800.0, 600.0), &telas));
        // Na segunda tela.
        assert!(na_tela(&g(2500.0, 300.0, 800.0, 600.0), &telas));
        // A segunda tela foi desligada.
        assert!(!na_tela(&g(2500.0, 300.0, 800.0, 600.0), &telas[..1]));
        // Fora de todas (embaixo da primeira tela, ou sem tela nenhuma).
        assert!(!na_tela(&g(100.0, 1500.0, 800.0, 600.0), &telas));
        assert!(!na_tela(&g(100.0, 100.0, 800.0, 600.0), &[]));
        // Pequena demais.
        assert!(!na_tela(&g(100.0, 100.0, 100.0, 50.0), &telas));
    }

    #[test]
    fn conta_sem_janela_nao_grava_nada() {
        let json = r#"{"id":"a","name":"A","url":"https://x"}"#;
        let mut acc: crate::Account = serde_json::from_str(json).unwrap();
        assert!(!acc.solta && acc.janela.is_none());
        let txt = serde_json::to_string(&acc).unwrap();
        assert!(!txt.contains("solta") && !txt.contains("janela"));
        acc.solta = true;
        acc.janela = Some(Geometria { x: 10.0, y: 20.0, w: 800.0, h: 600.0 });
        let volta: crate::Account = serde_json::from_str(&serde_json::to_string(&acc).unwrap()).unwrap();
        assert!(volta.solta);
        assert_eq!(volta.janela, acc.janela);
    }
}
