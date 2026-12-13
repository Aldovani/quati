//! Diagnóstico de quedas: anota cada etapa da vida de uma conta e permite
//! desligar, uma de cada vez, as partes suspeitas de derrubar o WebView2.
//!
//! As chaves vêm da variável de ambiente `QUATI_DIAG` ou do arquivo
//! `diagnostico.txt` na pasta dos registros (uma chave por linha ou separadas
//! por vírgula; linhas com `#` são comentário):
//!
//! - `sem-perfil`: no Windows, cada conta ganha uma pasta de dados própria em vez
//!   de um perfil dentro do navegador compartilhado. As contas começam
//!   deslogadas nesse modo (os logins de antes ficam guardados no perfil).
//! - `sem-scripts`: não injeta nenhum script do Quati nas páginas.
//! - `sem-janelas`: não trata as janelas novas que a página tenta abrir.
//! - `sem-args`: não passa os argumentos extras ao navegador.
//! - `sem-vigia`: não liga o vigia da conta (eventos de navegação e de queda).
//! - `sem-medicao`: não mede memória e CPU das contas.

use std::{path::Path, sync::OnceLock};

pub const CHAVES: [&str; 6] = ["sem-perfil", "sem-scripts", "sem-janelas", "sem-args", "sem-vigia", "sem-medicao"];

static LIGADAS: OnceLock<Vec<String>> = OnceLock::new();

fn ler(texto: &str) -> Vec<String> {
    texto
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(|l| l.split(','))
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| CHAVES.contains(&c.as_str()))
        .collect()
}

/// No `setup`, logo depois de a pasta dos registros ser conhecida.
pub fn carregar(dir_registros: &Path) {
    let mut chaves = std::env::var("QUATI_DIAG").map(|v| ler(&v)).unwrap_or_default();
    if let Ok(texto) = std::fs::read_to_string(dir_registros.join("diagnostico.txt")) {
        chaves.extend(ler(&texto));
    }
    chaves.sort();
    chaves.dedup();
    crate::diag!(
        "diagnóstico: {}",
        if chaves.is_empty() { "nenhuma chave ligada".to_string() } else { chaves.join(", ") }
    );
    let _ = LIGADAS.set(chaves);
}

pub fn ligada(chave: &str) -> bool {
    LIGADAS.get().is_some_and(|c| c.iter().any(|x| x == chave))
}

pub fn hora() -> String {
    chrono::Local::now().format("%H:%M:%S%.3f").to_string()
}

/// Só o host de uma URL (o caminho pode ter dados da conta).
pub fn host(url: &str) -> String {
    tauri::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.chars().take(40).collect())
}

/// Linha no log com hora (no Windows instalado vai para `quati.log`).
#[macro_export]
macro_rules! diag {
    ($($arg:tt)*) => {
        eprintln!("[diag {}] {}", $crate::diagnostico::hora(), format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_chaves_do_arquivo() {
        let t = "# comentário\nsem-perfil\nSEM-SCRIPTS, sem-args\nqualquer-coisa\n";
        assert_eq!(ler(t), vec!["sem-perfil", "sem-scripts", "sem-args"]);
        assert!(ler("# sem-perfil").is_empty());
    }

    #[test]
    fn host_sem_caminho() {
        assert_eq!(host("https://www.twitch.tv/canal?x=1"), "www.twitch.tv");
    }
}
