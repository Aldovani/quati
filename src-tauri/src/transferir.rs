//! Exportar e importar a lista de contas (para levar para outro PC).
//!
//! O arquivo leva nome, URL e as opções de cada conta, mas não o login: a sessão
//! fica nos dados do navegador interno e não é portável. Ao importar, cada conta
//! vira uma conta nova (é preciso entrar de novo). Contas que já existem (mesmo
//! nome e URL) são puladas, então importar o mesmo arquivo duas vezes não duplica.
//! A aba vai pelo nome: ao importar, abas que não existem são criadas, e contas
//! sem aba (arquivo de quem só tinha uma) vão para a aba aberta. Grupo desativado
//! também vai: a aba criada chega desativada, e as contas de um grupo desativado
//! chegam fechadas (abrem quando o grupo for ativado).

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::{abas, abas::Aba, memoria, monitor, normalize_url, pausa, retomar, schedule, Account, AppState};

const VERSAO: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Arquivo {
    /// Versão do formato. Os arquivos de antes do nome novo usam `idle_deck`.
    #[serde(alias = "idle_deck")]
    quati: u32,
    contas: Vec<Conta>,
}

/// Uma conta no arquivo: tudo menos o id e o estado do momento.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Conta {
    name: String,
    url: String,
    #[serde(default)]
    muted: bool,
    #[serde(default = "um")]
    zoom: f64,
    #[serde(default)]
    reload_hours: u32,
    #[serde(default)]
    retake: String,
    #[serde(default)]
    reload_mem_mb: u32,
    #[serde(default)]
    pause_at: String,
    #[serde(default)]
    economia: u32,
    /// Nome da aba (vazio quando só existe uma).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    aba: String,
    /// Live: fechar a página com o canal offline (sem o campo: o padrão de live nova).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offline_fechar: Option<bool>,
    /// A aba é um grupo desativado.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    grupo_desativado: bool,
    /// Pausa programada do grupo ("" sem).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    grupo_pausa: String,
    /// Live: fila de canais.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fila: Vec<String>,
}

fn um() -> f64 {
    1.0
}

fn exportar(contas: &[Account], abas: &[Aba]) -> String {
    let aba_da_conta = |a: &Account| {
        if abas.is_empty() {
            return None;
        }
        let id = abas::da_conta(&a.aba, abas);
        abas.iter().find(|x| x.id == id)
    };
    let nome_da_aba = |a: &Account| {
        if abas.len() < 2 {
            return String::new();
        }
        aba_da_conta(a).map(|x| x.nome.clone()).unwrap_or_default()
    };
    let arquivo = Arquivo {
        quati: VERSAO,
        contas: contas
            .iter()
            .map(|a| Conta {
                name: a.name.clone(),
                url: a.url.clone(),
                muted: a.muted,
                zoom: a.zoom,
                reload_hours: a.reload_hours,
                retake: a.retake.clone(),
                reload_mem_mb: a.reload_mem_mb,
                pause_at: a.pause_at.clone(),
                economia: a.economia,
                aba: nome_da_aba(a),
                offline_fechar: crate::lives::canal(&a.url).map(|_| a.offline_fechar),
                grupo_desativado: aba_da_conta(a).is_some_and(|x| x.desativada),
                grupo_pausa: aba_da_conta(a).map(|x| x.pause_at.clone()).unwrap_or_default(),
                fila: a.fila.clone(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&arquivo).unwrap_or_default()
}

/// Id novo e único mesmo para várias contas criadas no mesmo instante.
pub(crate) fn novo_id() -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{:x}", nanos + SEQ.fetch_add(1, Ordering::Relaxed) as u128)
}

/// Contas do arquivo que ainda não existem, e quantas foram puladas por já existir.
/// Opções inválidas (arquivo editado à mão, versão nova) voltam ao padrão.
/// Abas do arquivo que não existem entram em `abas`; contas sem aba vão para `destino`.
fn importar(
    texto: &str,
    existentes: &[Account],
    abas: &mut Vec<Aba>,
    destino: &str,
) -> Result<(Vec<Account>, usize), String> {
    let arquivo: Arquivo =
        serde_json::from_str(texto).map_err(|_| "o arquivo não é uma lista de contas do Quati".to_string())?;
    let mut novas: Vec<Account> = Vec::new();
    let mut puladas = 0;
    for c in arquivo.contas {
        let url = normalize_url(&c.url).map_err(|e| format!("conta \"{}\": {e}", c.name))?.to_string();
        let name: String = c.name.trim().chars().take(40).collect();
        let name = if name.is_empty() { "conta".to_string() } else { name };
        // Live: o nome é o do canal.
        let name = crate::lives::canal(&url).map(|(_, c)| c).unwrap_or(name);
        if existentes.iter().chain(&novas).any(|a| a.name == name && a.url == url) {
            puladas += 1;
            continue;
        }
        let live = crate::lives::canal(&url).is_some();
        // Fila inválida (editada à mão) fica de fora; menos de dois canais não é fila.
        let fila = crate::lives::canal(&url)
            .and_then(|(site, _)| crate::lives::normalizar_fila(site, &c.fila).ok())
            .filter(|f| f.len() >= 2)
            .unwrap_or_default();
        // Aba criada agora herda o desativado do arquivo; aba que já existe fica como está.
        let aba = if c.aba.trim().is_empty() {
            destino.to_string()
        } else {
            let antes = abas.len();
            let id = abas::por_nome(abas, &c.aba);
            if abas.len() > antes {
                let nova = abas.last_mut().unwrap();
                nova.desativada = c.grupo_desativado;
                nova.pause_at = pausa::parse(&c.grupo_pausa).map(pausa::texto).unwrap_or_default();
            }
            id
        };
        // Quem só tinha uma aba manda o desativado sem nome: vale a aba de destino como está.
        let fechada = abas.iter().any(|a| a.id == aba && a.desativada);
        novas.push(Account {
            id: novo_id(),
            name,
            url,
            muted: c.muted,
            zoom: if c.zoom.is_finite() { c.zoom.clamp(crate::ZOOM_MIN, crate::ZOOM_MAX) } else { 1.0 },
            reload_hours: if schedule::ALLOWED_HOURS.contains(&c.reload_hours) { c.reload_hours } else { 0 },
            paused: fechada,
            retake: retomar::parse(&c.retake).map(retomar::texto).unwrap_or_default(),
            reload_mem_mb: if memoria::LIMITES_MB.contains(&c.reload_mem_mb) { c.reload_mem_mb } else { 0 },
            pause_at: pausa::parse(&c.pause_at).map(pausa::texto).unwrap_or_default(),
            auto_paused: false,
            economia: if crate::ECONOMIA_FPS.contains(&c.economia) { c.economia } else { 0 },
            aba,
            offline_fechar: live && c.offline_fechar.unwrap_or(true),
            offline_pausada: false,
            grupo_pausada: fechada,
            solta: false,
            janela: None,
            fila,
        });
    }
    Ok((novas, puladas))
}

/// Pasta onde o seletor de arquivo começa (senão é a pasta de onde o app foi aberto).
fn pasta_inicial(app: &AppHandle) -> PathBuf {
    let p = app.path();
    p.document_dir().or_else(|_| p.home_dir()).unwrap_or_default()
}

/// Pergunta onde salvar e exporta a lista de contas.
pub fn exportar_dialogo(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_directory(pasta_inicial(app))
        .set_title("Exportar contas do Quati")
        .set_file_name("quati-contas.json")
        .add_filter("Lista de contas", &["json"])
        .save_file(move |caminho| {
            let Some(caminho) = caminho.and_then(|c| c.into_path().ok()) else { return };
            let state = handle.state::<AppState>();
            let lista = abas::lista(&state.settings.lock().unwrap());
            let contas = state.accounts.lock().unwrap().clone();
            match fs::write(&caminho, exportar(&contas, &lista)) {
                Ok(()) => monitor::notify(
                    &handle,
                    "Contas exportadas",
                    &format!(
                        "{} {} em {}. O login não vai junto: no outro PC, entre em cada conta de novo.",
                        contas.len(),
                        if contas.len() == 1 { "conta salva" } else { "contas salvas" },
                        caminho.display()
                    ),
                ),
                Err(e) => monitor::notify(&handle, "Não consegui exportar as contas", &e.to_string()),
            }
        });
}

/// Pergunta qual arquivo importar e adiciona as contas novas.
pub fn importar_dialogo(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Importar contas para o Quati")
        .set_directory(pasta_inicial(app))
        .add_filter("Lista de contas", &["json"])
        .pick_file(move |caminho| {
            let Some(caminho) = caminho.and_then(|c| c.into_path().ok()) else { return };
            // Criar as contas não pode rodar na thread principal.
            std::thread::spawn(move || {
                if let Err(e) = importar_arquivo(&handle, caminho) {
                    monitor::notify(&handle, "Não consegui importar as contas", &e);
                }
            });
        });
}

fn importar_arquivo(app: &AppHandle, caminho: PathBuf) -> Result<(), String> {
    let texto = fs::read_to_string(&caminho).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let (mut lista, destino) = {
        let settings = state.settings.lock().unwrap();
        (abas::lista(&settings), abas::ativa(&settings))
    };
    let antes = lista.len();
    let existentes = state.accounts.lock().unwrap().clone();
    let (novas, puladas) = importar(&texto, &existentes, &mut lista, &destino)?;
    if lista.len() != antes {
        let mut settings = state.settings.lock().unwrap();
        // Outra aba pode ter sido criada enquanto o arquivo era lido: junta, não substitui.
        let mut atuais = abas::lista(&settings);
        for a in lista {
            if !atuais.iter().any(|x| x.id == a.id) {
                atuais.push(a);
            }
        }
        settings.abas = atuais;
        state.save_settings(&settings)?;
        drop(settings);
        let _ = app.emit_to("toolbar", "abas-changed", ());
    }
    if !novas.is_empty() {
        // Grava a lista antes de criar as páginas: se o app fechar no meio, as contas ficam.
        {
            let mut accounts = state.accounts.lock().unwrap();
            accounts.extend(novas.iter().cloned());
            state.save(&accounts)?;
        }
        let window = app.get_window("main").ok_or("janela principal não encontrada")?;
        for acc in novas.iter().filter(|a| !a.paused) {
            crate::spawn_account(app, &window, acc)?;
        }
        crate::relayout(app);
        let _ = app.emit_to("toolbar", "accounts-changed", ());
    }
    let mut msg = match novas.len() {
        0 => "Nenhuma conta nova".to_string(),
        1 => "1 conta importada. Entre nela para começar a jogar".to_string(),
        n => format!("{n} contas importadas. Entre em cada uma para começar a jogar"),
    };
    if puladas > 0 {
        msg += &format!(" ({puladas} já {})", if puladas == 1 { "existia" } else { "existiam" });
    }
    monitor::notify(app, "Importação concluída", &(msg + "."));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conta(name: &str, url: &str) -> Account {
        Account {
            id: novo_id(),
            name: name.into(),
            url: url.into(),
            muted: true,
            zoom: 0.8,
            reload_hours: 4,
            paused: true,
            retake: "23:30".into(),
            reload_mem_mb: 1024,
            pause_at: "01:00-07:00".into(),
            auto_paused: true,
            economia: 10,
            aba: String::new(),

            offline_fechar: false,
            offline_pausada: false,
            grupo_pausada: false,
            solta: false,
            janela: None,
            fila: Vec::new(),
        }
    }

    #[test]
    fn exporta_e_importa_as_opcoes() {
        let origem = vec![conta("Conta 1", "https://pokeidle.io/"), conta("Conta 2", "https://pokeidle.io/")];
        let (novas, puladas) = importar(&exportar(&origem, &[]), &[], &mut vec![], "").unwrap();
        assert_eq!(puladas, 0);
        assert_eq!(novas.len(), 2);
        let n = &novas[0];
        assert_eq!((n.name.as_str(), n.url.as_str()), ("Conta 1", "https://pokeidle.io/"));
        assert_eq!((n.muted, n.zoom, n.reload_hours, n.reload_mem_mb), (true, 0.8, 4, 1024));
        assert_eq!((n.retake.as_str(), n.pause_at.as_str()), ("23:30", "01:00-07:00"));
        assert_eq!(n.economia, 10);
        // Estado do momento não viaja: a conta chega acordada e com id novo.
        assert!(!n.paused && !n.auto_paused);
        assert_ne!(n.id, origem[0].id);
        assert_ne!(novas[0].id, novas[1].id);
    }

    #[test]
    fn nao_duplica_o_que_ja_existe() {
        let origem = vec![conta("Conta 1", "https://pokeidle.io/"), conta("Conta 2", "https://pokeidle.io/")];
        let ja = vec![conta("Conta 1", "https://pokeidle.io/")];
        let (novas, puladas) = importar(&exportar(&origem, &[]), &ja, &mut vec![], "").unwrap();
        assert_eq!((novas.len(), puladas), (1, 1));
        assert_eq!(novas[0].name, "Conta 2");
    }

    #[test]
    fn opcoes_invalidas_voltam_ao_padrao() {
        let texto = r#"{"idle_deck":1,"contas":[{"name":"  X  ","url":"pokeidle.io","zoom":9,
            "reload_hours":5,"retake":"tarde","reload_mem_mb":7,"pause_at":"1-2","economia":7,"futuro":true}]}"#;
        let (novas, _) = importar(texto, &[], &mut vec![], "").unwrap();
        let n = &novas[0];
        assert_eq!((n.name.as_str(), n.url.as_str()), ("X", "https://pokeidle.io/"));
        assert_eq!((n.zoom, n.reload_hours, n.reload_mem_mb), (crate::ZOOM_MAX, 0, 0));
        assert_eq!((n.retake.as_str(), n.pause_at.as_str()), ("", ""));
        assert_eq!(n.economia, 0);
    }

    #[test]
    fn a_aba_vai_pelo_nome() {
        let aba = |id: &str, nome: &str| Aba { id: id.into(), nome: nome.into(), ..Default::default() };
        let mut c1 = conta("Conta 1", "https://pokeidle.io/");
        c1.aba = "p".into();
        let mut c2 = conta("Conta 2", "https://outro.io/");
        c2.aba = "o".into();
        let origem_abas = vec![aba("p", "Poke"), aba("o", "Outro")];
        let texto = exportar(&[c1, c2], &origem_abas);

        // No outro PC já existe "Poke" (com outro id); "Outro" é criada.
        let mut abas = vec![aba("contas", "Contas"), aba("x", "Poke")];
        let (novas, _) = importar(&texto, &[], &mut abas, "contas").unwrap();
        assert_eq!(novas[0].aba, "x");
        assert_eq!(abas.len(), 3);
        assert_eq!(abas[2].nome, "Outro");
        assert_eq!(novas[1].aba, abas[2].id);

        // Quem só tinha uma aba não manda o nome: a conta vai para a aba aberta.
        let texto = exportar(&[conta("Conta 3", "https://pokeidle.io/")], &[aba("contas", "Contas")]);
        assert!(!texto.contains("\"aba\""));
        let (novas, _) = importar(&texto, &[], &mut abas, "x").unwrap();
        assert_eq!(novas[0].aba, "x");
        assert_eq!(abas.len(), 3);
    }

    #[test]
    fn grupo_desativado_vai_junto() {
        let aba = |id: &str, nome: &str, desativada: bool| Aba { id: id.into(), nome: nome.into(), desativada, ..Default::default() };
        let mut c1 = conta("Conta 1", "https://pokeidle.io/");
        c1.aba = "p".into();
        c1.paused = false;
        let mut c2 = conta("Conta 2", "https://outro.io/");
        c2.aba = "o".into();
        let texto = exportar(&[c1, c2], &[aba("p", "Poke", true), aba("o", "Outro", false)]);
        assert_eq!(texto.matches("grupo_desativado").count(), 1);

        assert!(!texto.contains("grupo_pausa"));

        // "Poke" é criada desativada e a conta chega fechada pelo grupo.
        let mut abas = vec![aba("contas", "Contas", false)];
        let (novas, _) = importar(&texto, &[], &mut abas, "contas").unwrap();
        assert!(abas[1].desativada && !abas[2].desativada);
        assert!(novas[0].paused && novas[0].grupo_pausada);
        assert!(!novas[1].paused && !novas[1].grupo_pausada);

        // Aba que já existe fica como está (aqui ativa): a conta chega aberta.
        let mut abas = vec![aba("x", "Poke", false), aba("y", "Outro", true)];
        let (novas, _) = importar(&texto, &[], &mut abas, "x").unwrap();
        assert!(!abas[0].desativada);
        assert!(!novas[0].paused);
        // E a que já existe desativada fecha quem entra nela.
        assert!(novas[1].paused && novas[1].grupo_pausada);
    }

    #[test]
    fn pausa_do_grupo_vai_junto() {
        let mut c1 = conta("Conta 1", "https://pokeidle.io/");
        c1.aba = "p".into();
        let abas = [
            Aba { id: "p".into(), nome: "Poke".into(), pause_at: "23:00-07:00".into(), ..Default::default() },
            Aba { id: "o".into(), nome: "Outro".into(), ..Default::default() },
        ];
        let texto = exportar(&[c1], &abas);
        let mut destino = vec![Aba { id: "contas".into(), nome: "Contas".into(), ..Default::default() }];
        importar(&texto, &[], &mut destino, "contas").unwrap();
        assert_eq!(destino[1].pause_at, "23:00-07:00");
        // Aba que já existe fica com o horário dela.
        let mut destino = vec![Aba { id: "x".into(), nome: "Poke".into(), ..Default::default() }];
        importar(&texto, &[], &mut destino, "x").unwrap();
        assert_eq!(destino[0].pause_at, "");
    }

    #[test]
    fn live_leva_a_opcao_de_offline() {
        let mut manter = conta("Gaules", "https://www.twitch.tv/gaules");
        manter.offline_fechar = false;
        manter.offline_pausada = true;
        let jogo = conta("Jogo", "https://pokeidle.io/");
        let texto = exportar(&[manter, jogo], &[]);
        let (novas, _) = importar(&texto, &[], &mut vec![], "").unwrap();
        assert!(!novas[0].offline_fechar);
        assert!(!novas[0].offline_pausada); // estado do momento não viaja
        assert!(!novas[1].offline_fechar);
        // Arquivo sem o campo (versão anterior): live nova fecha quando offline.
        let texto = r#"{"quati":1,"contas":[{"name":"x","url":"https://kick.com/xqc"}]}"#;
        let (novas, _) = importar(texto, &[], &mut vec![], "").unwrap();
        assert!(novas[0].offline_fechar);
    }

    #[test]
    fn recusa_arquivo_que_nao_e_lista() {
        assert!(importar("[1,2,3]", &[], &mut vec![], "").is_err());
        assert!(importar("isso não é json", &[], &mut vec![], "").is_err());
        assert!(importar(r#"{"idle_deck":1,"contas":[{"name":"x","url":""}]}"#, &[], &mut vec![], "").is_err());
    }
}
