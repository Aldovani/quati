//! Ícone na bandeja do sistema e "abrir com o sistema".
//!
//! - Fechar a janela esconde o app na bandeja: as contas continuam rodando.
//! - Menu da bandeja: mostrar, cada conta com o status (clicar abre a conta),
//!   os grupos (marcado = ativo; clicar desativa ou ativa), recarregar todas, abrir com o sistema, exportar/importar, sair. A dica do
//!   ícone resume quantas contas estão no ar.
//! - Quando aberto pelo sistema (login), o app vai para a bandeja logo após abrir.

use std::{sync::Mutex, thread, time::Duration};

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};
use tauri_plugin_autostart::ManagerExt;

/// Argumento passado pelo "abrir com o sistema" para começar escondido.
pub const START_HIDDEN_ARG: &str = "--minimized";

pub fn started_hidden() -> bool {
    std::env::args().any(|a| a == START_HIDDEN_ARG)
}

/// Aberto pelo sistema no login: esconde a janela na bandeja logo depois de abrir.
///
/// A janela precisa aparecer uma vez antes: no Linux, páginas de uma janela que
/// nunca foi exibida ficam com os timers parados. Escondida depois, tudo continua
/// rodando normalmente.
pub fn hide_after_startup(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if let Some(window) = app.get_window("main") {
            let _ = window.hide();
        }
        crate::soltas::mostrar_todas(&app, false);
    });
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    crate::soltas::mostrar_todas(app, true);
}

/// Item do menu de uma conta: `conta:<id>`.
const ID_CONTA: &str = "conta:";
/// Item do menu de um grupo (aba): `grupo:<id>`.
const ID_GRUPO: &str = "grupo:";

/// Um grupo no menu: id, texto e se está ativo.
type Grupo = (String, String, bool);

/// O que o menu mostra (só refaz quando muda).
#[derive(Clone, Default, PartialEq)]
struct Conteudo {
    contas: Vec<(String, String)>,
    grupos: Vec<Grupo>,
}

/// Texto de um grupo no menu: "Lives (3 contas, desativado)".
fn texto_grupo(nome: &str, contas: usize, ativo: bool) -> String {
    let qtd = match contas {
        0 => "nenhuma conta".to_string(),
        1 => "1 conta".to_string(),
        n => format!("{n} contas"),
    };
    format!("{nome} ({qtd}{})", if ativo { "" } else { ", desativado" })
}

/// Os grupos com quantas contas cada um tem.
fn grupos(app: &AppHandle) -> Vec<Grupo> {
    let state = app.state::<crate::AppState>();
    let settings = state.settings.lock().unwrap();
    let accounts = state.accounts.lock().unwrap();
    let abas = crate::abas::lista(&settings);
    abas.iter()
        .map(|a| {
            let n = accounts.iter().filter(|c| crate::abas::da_conta(&c.aba, &abas) == a.id).count();
            (a.id.clone(), texto_grupo(&a.nome, n, !a.desativada), !a.desativada)
        })
        .collect()
}

fn conteudo(app: &AppHandle) -> Conteudo {
    Conteudo { contas: linhas(app), grupos: grupos(app) }
}
/// De quanto em quanto tempo o menu confere se algo mudou.
const CONFERIR: Duration = Duration::from_secs(2);

/// Linha de uma conta no menu, com a bolinha de status.
fn linha(nome: &str, paused: bool, status: Option<&str>) -> String {
    let (bolinha, texto) = crate::status_label(if paused { Some("paused") } else { status });
    format!("{bolinha} {nome} — {texto}")
}

/// Resumo para a dica do ícone: "3 no ar · 1 precisa de você".
fn resumo(linhas: &[(String, String)]) -> String {
    let conta = |b: &str| linhas.iter().filter(|(_, l)| l.starts_with(b)).count();
    let partes: Vec<String> = [
        (conta("🟢"), "no ar"),
        (conta("🟡"), "tentando voltar"),
        (conta("🔴"), "precisa de você"),
        (conta("⏸"), "pausada"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, t)| if t == "pausada" && n > 1 { format!("{n} pausadas") } else { format!("{n} {t}") })
    .collect();
    if partes.is_empty() {
        "Quati".into()
    } else {
        format!("Quati · {}", partes.join(" · "))
    }
}

/// (id, linha) de cada conta, na ordem da barra.
fn linhas(app: &AppHandle) -> Vec<(String, String)> {
    let contas: Vec<(String, String, bool)> = app
        .state::<crate::AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .map(|a| (a.id.clone(), a.name.clone(), a.paused))
        .collect();
    contas
        .into_iter()
        .map(|(id, nome, paused)| {
            let l = linha(&nome, paused, crate::status_atual(app, &id));
            (id, l)
        })
        .collect()
}

fn montar(app: &AppHandle, c: &Conteudo) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(app, "show", "Mostrar Quati", true, None::<&str>)?)?;
    if !c.contas.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        for (id, l) in &c.contas {
            menu.append(&MenuItem::with_id(app, format!("{ID_CONTA}{id}"), l, true, None::<&str>)?)?;
        }
        // Marcado = ativo. Desativar fecha as contas abertas do grupo; ativar reabre.
        let sub = Submenu::with_id(app, "grupos", "Grupos (marcado = ativo)", true)?;
        for (id, texto, ativo) in &c.grupos {
            sub.append(&CheckMenuItem::with_id(app, format!("{ID_GRUPO}{id}"), texto, true, *ativo, None::<&str>)?)?;
        }
        menu.append(&sub)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "reload_all", "Recarregar todas as contas", true, None::<&str>)?)?;
    menu.append(&CheckMenuItem::with_id(
        app,
        "autostart",
        "Abrir com o sistema",
        true,
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, "updates", "Procurar atualizações", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "exportar", "Exportar contas…", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "importar", "Importar contas…", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Sair do Quati", true, None::<&str>)?)?;
    Ok(menu)
}

/// Último conteúdo mostrado no menu (só refaz quando muda).
#[derive(Default)]
struct Bandeja(Mutex<Option<Conteudo>>);

/// Refaz o menu e a dica do ícone se as contas ou os status mudaram.
fn atualizar(app: &AppHandle) {
    let atual = conteudo(app);
    {
        let bandeja = app.state::<Bandeja>();
        let mut ultimo = bandeja.0.lock().unwrap();
        if ultimo.as_ref() == Some(&atual) {
            return;
        }
        *ultimo = Some(atual.clone());
    }
    let handle = app.clone();
    // Menus só se mexem na thread principal.
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id("main") else { return };
        match montar(&handle, &atual) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(e) => eprintln!("[quati] não consegui montar o menu da bandeja: {e}"),
        }
        let _ = tray.set_tooltip(Some(resumo(&atual.contas)));
    });
}

/// Força refazer o menu (ex.: "abrir com o sistema" mudou).
fn refazer(app: &AppHandle) {
    *app.state::<Bandeja>().0.lock().unwrap() = None;
    atualizar(app);
}

/// Clique num grupo: desativa o que está ativo e ativa o desativado. Abrir as
/// contas não pode rodar na thread principal (a dos menus).
fn alternar_grupo(app: &AppHandle, id: String) {
    let desativado = {
        let state = app.state::<crate::AppState>();
        let settings = state.settings.lock().unwrap();
        crate::abas::lista(&settings).iter().find(|a| a.id == id).map(|a| a.desativada)
    };
    let Some(desativado) = desativado else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::abas::ativar_aba(app.clone(), id, desativado).await {
            eprintln!("[quati] não consegui mudar o grupo: {e}");
        }
        // O GTK já trocou a marca do item: refaz com o estado de verdade.
        refazer(&app);
    });
}

/// "Abrir com o sistema" nas configurações: liga/desliga (`ligar`) ou só
/// consulta (`None`). Devolve o estado de verdade.
#[tauri::command]
pub fn abrir_com_sistema(app: AppHandle, ligar: Option<bool>) -> Result<bool, String> {
    if let Some(ligar) = ligar {
        let r = if ligar { app.autolaunch().enable() } else { app.autolaunch().disable() };
        refazer(&app);
        r.map_err(|e| format!("Não consegui mudar: {e}"))?;
    }
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Bandeja::default());
    let atual = conteudo(app);
    let menu = montar(app, &atual)?;
    *app.state::<Bandeja>().0.lock().unwrap() = Some(atual.clone());

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(resumo(&atual.contas))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "reload_all" => crate::reload_all(app),
            "autostart" => {
                // O menu é refeito com o estado de verdade (inclusive se falhar).
                let want = !app.autolaunch().is_enabled().unwrap_or(false);
                let result = if want {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
                if let Err(e) = result {
                    eprintln!("[quati] falha ao configurar abrir com o sistema: {e}");
                }
                refazer(app);
            }
            "updates" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = crate::atualizacao::check(&app, true).await;
                });
            }
            "exportar" => crate::transferir::exportar_dialogo(app),
            "importar" => crate::transferir::importar_dialogo(app),
            "quit" => app.exit(0),
            id => {
                if let Some(conta) = id.strip_prefix(ID_CONTA) {
                    crate::monitor::abrir(app, Some(conta.to_string()));
                } else if let Some(grupo) = id.strip_prefix(ID_GRUPO) {
                    alternar_grupo(app, grupo.to_string());
                }
            }
        })
        // Clique esquerdo no ícone abre a janela (no Linux o ícone só abre o menu).
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    let app = app.clone();
    thread::spawn(move || loop {
        thread::sleep(CONFERIR);
        atualizar(&app);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_e_resumo() {
        let l = vec![
            ("a".into(), linha("Principal", false, Some("ok"))),
            ("b".into(), linha("Conta 2", false, Some("taken"))),
            ("c".into(), linha("Conta 3", true, Some("ok"))),
            ("d".into(), linha("Conta 4", true, None)),
            ("e".into(), linha("Conta 5", false, Some("retrying"))),
        ];
        assert_eq!(l[0].1, "🟢 Principal — no ar");
        assert_eq!(l[1].1, "🔴 Conta 2 — aberta em outro lugar");
        assert_eq!(l[2].1, "⏸ Conta 3 — pausada");
        assert_eq!(
            resumo(&l),
            "Quati · 1 no ar · 1 tentando voltar · 1 precisa de você · 2 pausadas"
        );
        assert_eq!(resumo(&[]), "Quati");
    }

    #[test]
    fn texto_do_grupo() {
        assert_eq!(texto_grupo("Jogos", 3, true), "Jogos (3 contas)");
        assert_eq!(texto_grupo("Lives", 1, false), "Lives (1 conta, desativado)");
        assert_eq!(texto_grupo("Nova", 0, true), "Nova (nenhuma conta)");
    }
}
