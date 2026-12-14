//! Abas: grupos de contas criados pelo usuário (ex.: um jogo por aba).
//!
//! Cada conta guarda o id da sua aba (`Account::aba`); a lista de abas e a aba
//! aberta ficam nas configurações. Sem nenhuma aba criada existe uma só, a
//! "Contas", e conta com aba desconhecida (ou vazia) fica na primeira aba. As
//! contas das outras abas continuam rodando, encolhidas (como no modo expandido).

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{relayout, transferir::novo_id, Account, AppState, Settings};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aba {
    pub id: String,
    pub nome: String,
    /// Grupo desativado: as contas dele ficam fechadas (ver `ativar_aba`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desativada: bool,
    /// Pausa programada do grupo: "" ou "23:00-07:00" (vale para todas as contas dele).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pause_at: String,
}

/// A aba que existe antes de o usuário criar outras.
const PADRAO_ID: &str = "contas";
const PADRAO_NOME: &str = "Contas";
const NOME_MAX: usize = 30;

/// As abas de verdade (nunca vazia).
pub fn lista(settings: &Settings) -> Vec<Aba> {
    if settings.abas.is_empty() {
        vec![Aba { id: PADRAO_ID.into(), nome: PADRAO_NOME.into(), ..Default::default() }]
    } else {
        settings.abas.clone()
    }
}

/// Em que aba a conta está (a primeira, se a dela não existe mais).
pub fn da_conta<'a>(aba_da_conta: &str, abas: &'a [Aba]) -> &'a str {
    abas.iter()
        .find(|a| a.id == aba_da_conta)
        .unwrap_or(&abas[0])
        .id
        .as_str()
}

/// A aba aberta.
pub fn ativa(settings: &Settings) -> String {
    let abas = lista(settings);
    da_conta(&settings.aba, &abas).to_string()
}

/// A conta está num grupo desativado?
pub fn desativada(acc: &Account, settings: &Settings) -> bool {
    let abas = lista(settings);
    let id = da_conta(&acc.aba, &abas);
    abas.iter().any(|a| a.id == id && a.desativada)
}

/// A conta aparece na aba aberta?
pub fn na_ativa(acc: &Account, settings: &Settings) -> bool {
    da_conta(&acc.aba, &lista(settings)) == ativa(settings)
}

/// Id da aba com esse nome (sem diferenciar maiúsculas); cria a aba se não existe.
pub(crate) fn por_nome(abas: &mut Vec<Aba>, nome: &str) -> String {
    let nome = limpar_nome(nome).unwrap_or_else(|_| PADRAO_NOME.into());
    if let Some(a) = abas.iter().find(|a| a.nome.to_lowercase() == nome.to_lowercase()) {
        return a.id.clone();
    }
    let aba = Aba { id: novo_id(), nome, ..Default::default() };
    abas.push(aba.clone());
    aba.id
}

fn limpar_nome(nome: &str) -> Result<String, String> {
    let nome: String = nome.trim().chars().take(NOME_MAX).collect();
    if nome.is_empty() {
        return Err("Dê um nome para a aba".into());
    }
    Ok(nome)
}

/// Remove a aba `id`; as contas dela vão para a primeira das que sobram.
/// Devolve a aba que recebeu as contas.
fn remover(abas: &mut Vec<Aba>, contas: &mut [Account], id: &str) -> Result<String, String> {
    if abas.len() < 2 {
        return Err("Precisa sobrar pelo menos uma aba".into());
    }
    let antes = abas.clone();
    let pos = abas.iter().position(|a| a.id == id).ok_or("aba não encontrada")?;
    abas.remove(pos);
    let destino = abas[0].id.clone();
    for c in contas.iter_mut() {
        if da_conta(&c.aba, &antes) == id {
            c.aba = destino.clone();
        }
    }
    Ok(destino)
}

/// As abas na ordem de `ids` (precisa ser a mesma lista, só em outra ordem).
fn ordenar(abas: &[Aba], ids: &[String]) -> Result<Vec<Aba>, String> {
    if ids.len() != abas.len() {
        return Err("a lista de abas mudou".into());
    }
    ids.iter()
        .map(|id| abas.iter().find(|a| &a.id == id).cloned().ok_or_else(|| "a lista de abas mudou".to_string()))
        .collect()
}

/// Contas sem aba (ou de aba que não existe mais) contam como da primeira: antes
/// de outra aba virar a primeira, elas ficam presas à de agora. Devolve se mudou.
fn fixar_na_primeira(contas: &mut [Account], abas: &[Aba]) -> bool {
    let primeira = abas[0].id.clone();
    let mut mudou = false;
    for c in contas.iter_mut() {
        if da_conta(&c.aba, abas) == primeira && c.aba != primeira {
            c.aba = primeira.clone();
            mudou = true;
        }
    }
    mudou
}

// ---------------------------------------------------------------- comandos

/// Avisa a interface e a janela de que a aba aberta (ou a lista) mudou.
fn mudou(app: &AppHandle) {
    let state = app.state::<AppState>();
    // A conta expandida tem que estar na aba aberta.
    let fora = {
        let settings = state.settings.lock().unwrap();
        let accounts = state.accounts.lock().unwrap();
        let focused = state.focused.lock().unwrap().clone();
        focused.is_some_and(|f| !accounts.iter().any(|a| a.id == f && na_ativa(a, &settings)))
    };
    if fora {
        *state.focused.lock().unwrap() = None;
        let _ = app.emit_to("toolbar", "focus-changed", None::<String>);
    }
    relayout(app);
    let _ = app.emit_to("toolbar", "abas-changed", ());
}

/// Abre a aba da conta (antes de expandir uma conta de outra aba).
pub fn mostrar_conta(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let trocou = {
        let mut settings = state.settings.lock().unwrap();
        let accounts = state.accounts.lock().unwrap();
        let Some(acc) = accounts.iter().find(|a| a.id == id) else { return };
        if na_ativa(acc, &settings) {
            false
        } else {
            settings.aba = da_conta(&acc.aba, &lista(&settings)).to_string();
            let _ = state.save_settings(&settings);
            true
        }
    };
    if trocou {
        mudou(app);
    }
}

#[tauri::command]
pub fn criar_aba(app: AppHandle, nome: String) -> Result<Aba, String> {
    let nome = limpar_nome(&nome)?;
    let state = app.state::<AppState>();
    let aba = Aba { id: novo_id(), nome, ..Default::default() };
    {
        let mut settings = state.settings.lock().unwrap();
        settings.abas = lista(&settings);
        settings.abas.push(aba.clone());
        settings.aba = aba.id.clone();
        state.save_settings(&settings)?;
    }
    mudou(&app);
    Ok(aba)
}

#[tauri::command]
pub fn renomear_aba(app: AppHandle, id: String, nome: String) -> Result<(), String> {
    let nome = limpar_nome(&nome)?;
    let state = app.state::<AppState>();
    let mut settings = state.settings.lock().unwrap();
    let mut abas = lista(&settings);
    abas.iter_mut().find(|a| a.id == id).ok_or("aba não encontrada")?.nome = nome;
    settings.abas = abas;
    state.save_settings(&settings)?;
    drop(settings);
    let _ = app.emit_to("toolbar", "abas-changed", ());
    Ok(())
}

/// Muda a ordem das abas (arrastando na barra de cima).
#[tauri::command]
pub fn ordenar_abas(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut settings = state.settings.lock().unwrap();
        let abas = lista(&settings);
        let nova = ordenar(&abas, &ids)?;
        if nova == abas {
            return Ok(());
        }
        let mut accounts = state.accounts.lock().unwrap();
        if fixar_na_primeira(&mut accounts, &abas) {
            state.save(&accounts)?;
        }
        // A aba aberta também fica a mesma (sem aba gravada = a primeira de antes).
        settings.aba = da_conta(&settings.aba, &abas).to_string();
        settings.abas = nova;
        state.save_settings(&settings)?;
    }
    let _ = app.emit_to("toolbar", "abas-changed", ());
    Ok(())
}

/// Pausa programada do grupo ("" desliga). Quem a aplica é o `pausa.rs`.
#[tauri::command]
pub fn set_aba_pausa(app: AppHandle, id: String, pause_at: String) -> Result<(), String> {
    let pause_at = crate::pausa::texto(crate::pausa::parse(&pause_at).ok_or("Horário de pausa inválido")?);
    let state = app.state::<AppState>();
    let mut settings = state.settings.lock().unwrap();
    let mut abas = lista(&settings);
    abas.iter_mut().find(|a| a.id == id).ok_or("aba não encontrada")?.pause_at = pause_at;
    settings.abas = abas;
    state.save_settings(&settings)?;
    drop(settings);
    let _ = app.emit_to("toolbar", "abas-changed", ());
    Ok(())
}

/// Pausa programada do grupo da conta ("" sem).
pub fn pausa_do_grupo<'a>(acc: &Account, abas: &'a [Aba]) -> &'a str {
    let id = da_conta(&acc.aba, abas);
    abas.iter().find(|a| a.id == id).map(|a| a.pause_at.as_str()).unwrap_or("")
}

#[tauri::command]
pub async fn remover_aba(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let movidas: Vec<String> = {
        let mut settings = state.settings.lock().unwrap();
        let mut accounts = state.accounts.lock().unwrap();
        let mut abas = lista(&settings);
        let movidas = accounts.iter().filter(|a| da_conta(&a.aba, &abas) == id).map(|a| a.id.clone()).collect();
        let mut contas = accounts.clone();
        let destino = remover(&mut abas, &mut contas, &id)?;
        state.save(&contas)?;
        *accounts = contas;
        if settings.aba == id || !abas.iter().any(|a| a.id == settings.aba) {
            settings.aba = destino;
        }
        settings.abas = abas;
        state.save_settings(&settings)?;
        movidas
    };
    mudou(&app);
    let _ = app.emit_to("toolbar", "accounts-changed", ());
    acertar(&app, &movidas)
}

#[tauri::command]
pub fn set_aba(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut settings = state.settings.lock().unwrap();
        if !lista(&settings).iter().any(|a| a.id == id) {
            return Err("aba não encontrada".into());
        }
        if settings.aba == id {
            return Ok(());
        }
        settings.aba = id;
        state.save_settings(&settings)?;
    }
    mudou(&app);
    Ok(())
}

#[tauri::command]
pub async fn mover_para_aba(app: AppHandle, conta: String, aba: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut settings = state.settings.lock().unwrap();
        let abas = lista(&settings);
        if !abas.iter().any(|a| a.id == aba) {
            return Err("aba não encontrada".into());
        }
        // Grava a lista: a aba "Contas" de antes de criar abas passa a existir de verdade.
        if settings.abas.is_empty() {
            settings.abas = abas;
            state.save_settings(&settings)?;
        }
        let mut accounts = state.accounts.lock().unwrap();
        accounts.iter_mut().find(|a| a.id == conta).ok_or("conta não encontrada")?.aba = aba;
        state.save(&accounts)?;
    }
    mudou(&app);
    acertar(&app, &[conta])
}

/// O que fazer com uma conta que mudou de aba: `Some(true)` fecha (entrou num
/// grupo desativado aberta), `Some(false)` abre (saiu do grupo que a fechou).
fn ao_mudar_de_aba(acc: &Account, settings: &Settings) -> Option<bool> {
    match (desativada(acc, settings), acc.paused, acc.grupo_pausada) {
        (true, false, _) => Some(true),
        (false, true, true) => Some(false),
        _ => None,
    }
}

/// Fecha ou abre as contas que mudaram de aba conforme o grupo novo.
/// Abre páginas: não pode rodar na thread principal.
fn acertar(app: &AppHandle, ids: &[String]) -> Result<(), String> {
    let state = app.state::<AppState>();
    let acoes: Vec<(String, bool)> = {
        let settings = state.settings.lock().unwrap();
        let accounts = state.accounts.lock().unwrap();
        accounts
            .iter()
            .filter(|a| ids.contains(&a.id))
            .filter_map(|a| ao_mudar_de_aba(a, &settings).map(|f| (a.id.clone(), f)))
            .collect()
    };
    for (conta, fechar) in acoes {
        if fechar {
            crate::pausar(app, &conta, true, false)?;
            crate::marcar_grupo(app, &conta, true);
        } else {
            crate::marcar_grupo(app, &conta, false);
            crate::pausar(app, &conta, false, false)?;
        }
    }
    Ok(())
}

/// Desativa um grupo (fecha as contas abertas dele, que não gastam mais nada) ou
/// ativa de novo (abre só as que ele fechou). async: abrir cria as páginas, o
/// que não pode rodar na thread principal.
#[tauri::command]
pub async fn ativar_aba(app: AppHandle, id: String, ativa: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let contas: Vec<String> = {
        let mut settings = state.settings.lock().unwrap();
        let mut abas = lista(&settings);
        let aba = abas.iter_mut().find(|a| a.id == id).ok_or("aba não encontrada")?;
        if aba.desativada == !ativa {
            return Ok(());
        }
        aba.desativada = !ativa;
        settings.abas = abas.clone();
        state.save_settings(&settings)?;
        let accounts = state.accounts.lock().unwrap();
        accounts
            .iter()
            .filter(|a| da_conta(&a.aba, &abas) == id && if ativa { a.grupo_pausada } else { !a.paused })
            .map(|a| a.id.clone())
            .collect()
    };
    let _ = app.emit_to("toolbar", "abas-changed", ());
    for conta in contas {
        if ativa {
            crate::marcar_grupo(&app, &conta, false);
            crate::pausar(&app, &conta, false, false)?;
        } else {
            crate::pausar(&app, &conta, true, false)?;
            crate::marcar_grupo(&app, &conta, true);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aba(id: &str, nome: &str) -> Aba {
        Aba { id: id.into(), nome: nome.into(), ..Default::default() }
    }

    fn conta(id: &str, aba: &str) -> Account {
        Account {
            id: id.into(),
            name: id.into(),
            url: "https://pokeidle.io/".into(),
            muted: false,
            zoom: 1.0,
            reload_hours: 0,
            paused: false,
            retake: String::new(),
            reload_mem_mb: 0,
            pause_at: String::new(),
            auto_paused: false,
            economia: 0,
            aba: aba.into(),
            offline_fechar: false,
            offline_pausada: false,
            grupo_pausada: false,
            solta: false,
            janela: None,
            fila: Vec::new(),
        }
    }

    #[test]
    fn sem_abas_existe_a_contas() {
        let s = Settings::default();
        assert_eq!(lista(&s), vec![aba("contas", "Contas")]);
        assert_eq!(ativa(&s), "contas");
        assert!(na_ativa(&conta("a", ""), &s));
        assert!(na_ativa(&conta("a", "qualquer"), &s));
    }

    #[test]
    fn conta_de_aba_que_sumiu_vai_para_a_primeira() {
        let abas = vec![aba("x", "Poke"), aba("y", "Outro")];
        assert_eq!(da_conta("y", &abas), "y");
        assert_eq!(da_conta("", &abas), "x");
        assert_eq!(da_conta("z", &abas), "x");
        let s = Settings { abas: abas.clone(), aba: "sumiu".into(), ..Settings::default() };
        assert_eq!(ativa(&s), "x");
        let s = Settings { abas, aba: "y".into(), ..Settings::default() };
        assert!(na_ativa(&conta("a", "y"), &s));
        assert!(!na_ativa(&conta("b", ""), &s));
    }

    #[test]
    fn remover_leva_as_contas_para_a_primeira_que_sobra() {
        let mut abas = vec![aba("x", "Poke"), aba("y", "Outro"), aba("w", "Mais")];
        let mut contas = vec![conta("a", "x"), conta("b", ""), conta("c", "y")];
        assert_eq!(remover(&mut abas, &mut contas, "x"), Ok("y".into()));
        assert_eq!(abas, vec![aba("y", "Outro"), aba("w", "Mais")]);
        // "b" estava na primeira aba (aba vazia = primeira) e foi junto.
        assert_eq!(contas.iter().map(|c| c.aba.as_str()).collect::<Vec<_>>(), ["y", "y", "y"]);

        assert_eq!(remover(&mut abas, &mut contas, "w"), Ok("y".into()));
        assert!(remover(&mut abas, &mut contas, "y").is_err()); // a última fica
        assert!(remover(&mut vec![aba("x", "a"), aba("y", "b")], &mut [], "nao").is_err());
    }

    #[test]
    fn grupo_desativado() {
        let mut abas = vec![aba("x", "Poke"), aba("y", "Lives")];
        abas[1].desativada = true;
        let s = Settings { abas, ..Settings::default() };
        assert!(desativada(&conta("a", "y"), &s));
        assert!(!desativada(&conta("b", "x"), &s));
        assert!(!desativada(&conta("c", ""), &s)); // sem aba = primeira, que está ativa
    }

    #[test]
    fn mudar_de_aba_segue_o_grupo() {
        let mut abas = vec![aba("x", "Poke"), aba("y", "Lives")];
        abas[1].desativada = true;
        let s = Settings { abas, ..Settings::default() };
        // Aberta entrando num grupo desativado: fecha.
        assert_eq!(ao_mudar_de_aba(&conta("a", "y"), &s), Some(true));
        // Fechada pelo grupo saindo dele: abre.
        let mut c = conta("b", "x");
        c.paused = true;
        c.grupo_pausada = true;
        assert_eq!(ao_mudar_de_aba(&c, &s), Some(false));
        // Pausada na mão: fica como está, em qualquer aba.
        c.grupo_pausada = false;
        assert_eq!(ao_mudar_de_aba(&c, &s), None);
        c.aba = "y".into();
        assert_eq!(ao_mudar_de_aba(&c, &s), None);
        // Fechada pelo grupo indo para outro grupo desativado: continua fechada.
        c.grupo_pausada = true;
        assert_eq!(ao_mudar_de_aba(&c, &s), None);
        // Aberta numa aba ativa: nada.
        assert_eq!(ao_mudar_de_aba(&conta("d", "x"), &s), None);
    }

    #[test]
    fn reordenar_abas() {
        let abas = vec![aba("a", "A"), aba("b", "B"), aba("c", "C")];
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let nova = ordenar(&abas, &ids(&["c", "a", "b"])).unwrap();
        assert_eq!(nova.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
        // Lista diferente (aba criada ou removida no meio): recusa.
        assert!(ordenar(&abas, &ids(&["c", "a"])).is_err());
        assert!(ordenar(&abas, &ids(&["c", "a", "x"])).is_err());

        // Conta sem aba era da primeira e continua nela depois de reordenar.
        let mut contas = vec![conta("1", ""), conta("2", "sumiu"), conta("3", "b")];
        assert!(fixar_na_primeira(&mut contas, &abas));
        assert_eq!(contas.iter().map(|c| c.aba.as_str()).collect::<Vec<_>>(), ["a", "a", "b"]);
        assert!(!fixar_na_primeira(&mut contas, &abas));
    }

    #[test]
    fn nome_da_aba() {
        assert_eq!(limpar_nome("  Pokeidle  "), Ok("Pokeidle".into()));
        assert!(limpar_nome("   ").is_err());
        assert_eq!(limpar_nome(&"a".repeat(50)).unwrap().len(), NOME_MAX);
    }
}
