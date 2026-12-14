//! Pastas de dados com o nome do app, e a mudança das pastas antigas.
//!
//! O `identifier` (`app.idledeck.desktop`) continua o mesmo: o instalador, a
//! atualização e o app no macOS dependem dele. Só as pastas de dados deixam de
//! usá-lo e passam a ter o nome do app:
//!
//! - **Windows**: tudo em `%APPDATA%\Quati` (o programa fica em
//!   `%LOCALAPPDATA%\Quati`). Antes: `%APPDATA%\app.idledeck.desktop` (contas e
//!   configurações) e `%LOCALAPPDATA%\app.idledeck.desktop` (o navegador,
//!   `EBWebView`, com os logins, e os logs).
//! - **Linux**: `~/.config/quati` e `~/.local/share/quati`.
//! - **macOS**: `~/Library/Application Support/Quati` e `~/Library/Logs/Quati`.
//!
//! Na primeira abertura, [`preparar`] move as pastas antigas para as novas
//! (renomeia: rápido, sem copiar). O que não der para mover agora (um arquivo
//! preso por um navegador que ainda está fechando) continua sendo usado da pasta
//! antiga nesta abertura e é movido na próxima: nada fica dividido entre as duas.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use tauri::{AppHandle, Manager};

pub struct Pastas {
    /// Contas e configurações.
    pub config: PathBuf,
    /// Sessões, cópias de segurança, histórico, pontos.
    pub dados: PathBuf,
    /// Dados do navegador das páginas (Windows e Linux; no macOS ficam com o sistema).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub navegador: PathBuf,
    pub logs: PathBuf,
}

static PASTAS: OnceLock<Pastas> = OnceLock::new();

/// As pastas do app (depois de [`preparar`]).
pub fn get() -> &'static Pastas {
    PASTAS.get().expect("pastas::preparar roda no começo do setup")
}

/// Nome da pasta: o do app (minúsculo no Linux, como é o costume lá). A versão de
/// desenvolvimento tem pastas próprias.
fn nome(identifier: &str) -> String {
    let base = if cfg!(target_os = "linux") { "quati" } else { "Quati" };
    if identifier.ends_with(".dev") {
        format!("{base}-dev")
    } else {
        base.to_string()
    }
}

/// Usa a nova, a não ser que a antiga ainda não tenha sido movida.
fn efetiva(antiga: &Path, nova: &Path) -> PathBuf {
    if antiga.exists() && !nova.exists() {
        antiga.to_path_buf()
    } else {
        nova.to_path_buf()
    }
}

/// Move `antiga` para `nova`. Se `nova` já existe, move item a item o que ela
/// ainda não tem (sem sobrescrever nada) e apaga `antiga` se ficar vazia.
/// Devolve o que aconteceu, para o log.
fn mover(antiga: &Path, nova: &Path) -> Vec<String> {
    let mut log = Vec::new();
    if !antiga.is_dir() {
        return log;
    }
    if !nova.exists() {
        if let Some(pai) = nova.parent() {
            let _ = fs::create_dir_all(pai);
        }
        match fs::rename(antiga, nova) {
            Ok(()) => {
                log.push(format!("pasta movida: {} -> {}", antiga.display(), nova.display()));
                return log;
            }
            Err(e) => {
                log.push(format!("não deu para mover {} inteira ({e}); movendo item a item", antiga.display()));
                if let Err(e) = fs::create_dir_all(nova) {
                    log.push(format!("não deu para criar {}: {e}", nova.display()));
                    return log;
                }
            }
        }
    }
    let itens = match fs::read_dir(antiga) {
        Ok(itens) => itens,
        Err(e) => {
            log.push(format!("não deu para ler {}: {e}", antiga.display()));
            return log;
        }
    };
    for item in itens.flatten() {
        let destino = nova.join(item.file_name());
        if destino.exists() {
            log.push(format!("ficou na pasta antiga (já existe na nova): {}", item.path().display()));
            continue;
        }
        if let Err(e) = fs::rename(item.path(), &destino) {
            log.push(format!("ficou na pasta antiga: {} ({e})", item.path().display()));
        }
    }
    if fs::remove_dir(antiga).is_ok() {
        log.push(format!("pasta antiga juntada e apagada: {}", antiga.display()));
    }
    log
}

/// Calcula as pastas, move as antigas e cria as que faltam. Roda no começo do
/// `setup`, antes de qualquer arquivo ou página ser aberto. Devolve o log da
/// mudança (só vai para o arquivo depois que o log for ligado).
pub fn preparar(app: &AppHandle) -> io::Result<Vec<String>> {
    let p = app.path();
    let erro = |e: tauri::Error| io::Error::other(e.to_string());
    let id = app.config().identifier.clone();
    let nome = nome(&id);
    let mut log = Vec::new();

    #[cfg(target_os = "windows")]
    let pastas = {
        let roaming = p.config_dir().map_err(erro)?;
        let local = p.local_data_dir().map_err(erro)?;
        let (antiga, antiga_local, raiz) = (roaming.join(&id), local.join(&id), roaming.join(&nome));
        log.extend(mover(&antiga, &raiz));
        log.extend(mover(&antiga_local, &raiz));
        let base = efetiva(&antiga, &raiz);
        // O navegador preso na pasta antiga continua lá até dar para mover.
        let navegador = if antiga_local.join("EBWebView").exists() { antiga_local } else { raiz.clone() };
        Pastas { config: base.clone(), dados: base, navegador, logs: raiz.join("logs") }
    };

    #[cfg(target_os = "linux")]
    let pastas = {
        let (config, dados) = (p.config_dir().map_err(erro)?, p.data_dir().map_err(erro)?);
        let (antiga_config, nova_config) = (config.join(&id), config.join(&nome));
        let (antiga_dados, novos_dados) = (dados.join(&id), dados.join(&nome));
        log.extend(mover(&antiga_config, &nova_config));
        log.extend(mover(&antiga_dados, &novos_dados));
        let dados = efetiva(&antiga_dados, &novos_dados);
        Pastas {
            config: efetiva(&antiga_config, &nova_config),
            navegador: dados.clone(),
            logs: dados.join("logs"),
            dados,
        }
    };

    #[cfg(target_os = "macos")]
    let pastas = {
        let suporte = p.data_dir().map_err(erro)?;
        let logs = p.home_dir().map_err(erro)?.join("Library/Logs");
        let (antiga, nova) = (suporte.join(&id), suporte.join(&nome));
        let (antigos_logs, novos_logs) = (logs.join(&id), logs.join(&nome));
        log.extend(mover(&antiga, &nova));
        log.extend(mover(&antigos_logs, &novos_logs));
        let base = efetiva(&antiga, &nova);
        Pastas {
            config: base.clone(),
            navegador: base.clone(),
            dados: base,
            logs: efetiva(&antigos_logs, &novos_logs),
        }
    };

    for dir in [&pastas.config, &pastas.dados, &pastas.navegador, &pastas.logs] {
        fs::create_dir_all(dir)?;
    }
    let _ = PASTAS.set(pastas);
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quati-pastas-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn move_a_pasta_inteira() {
        let t = pasta_de_teste("inteira");
        let (antiga, nova) = (t.join("app.idledeck.desktop"), t.join("Quati"));
        fs::create_dir_all(antiga.join("sessions/a1")).unwrap();
        fs::write(antiga.join("accounts.json"), "[1]").unwrap();
        mover(&antiga, &nova);
        assert!(!antiga.exists());
        assert_eq!(fs::read_to_string(nova.join("accounts.json")).unwrap(), "[1]");
        assert!(nova.join("sessions/a1").is_dir());
        assert_eq!(efetiva(&antiga, &nova), nova);
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn junta_sem_sobrescrever() {
        // Windows: a pasta local antiga (navegador e logs) entra na nova, que já tem as contas.
        let t = pasta_de_teste("junta");
        let (antiga, nova) = (t.join("local"), t.join("Quati"));
        fs::create_dir_all(antiga.join("EBWebView")).unwrap();
        fs::create_dir_all(antiga.join("logs")).unwrap();
        fs::write(antiga.join("logs/quati.log"), "antigo").unwrap();
        fs::create_dir_all(nova.join("logs")).unwrap();
        fs::write(nova.join("logs/quati.log"), "novo").unwrap();
        fs::write(nova.join("accounts.json"), "[]").unwrap();
        mover(&antiga, &nova);
        assert!(nova.join("EBWebView").is_dir());
        assert_eq!(fs::read_to_string(nova.join("logs/quati.log")).unwrap(), "novo");
        assert!(nova.join("accounts.json").exists());
        // O que já existia na nova ficou na antiga, que não é apagada.
        assert!(antiga.join("logs/quati.log").exists());
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn sem_pasta_antiga_nao_faz_nada() {
        let t = pasta_de_teste("nada");
        let (antiga, nova) = (t.join("nao-existe"), t.join("Quati"));
        assert!(mover(&antiga, &nova).is_empty());
        assert!(!nova.exists());
        assert_eq!(efetiva(&antiga, &nova), nova);
        // Antiga ainda não movida: continua sendo usada.
        fs::create_dir_all(&antiga).unwrap();
        assert_eq!(efetiva(&antiga, &nova), antiga);
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn nome_da_pasta() {
        let esperado = if cfg!(target_os = "linux") { "quati" } else { "Quati" };
        assert_eq!(nome("app.idledeck.desktop"), esperado);
        assert_eq!(nome("app.idledeck.desktop.dev"), format!("{esperado}-dev"));
    }
}
