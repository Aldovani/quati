//! Registro de erros em arquivo, para descobrir por que o app fechou numa
//! máquina onde não dá para ver o terminal (no Windows e no macOS o app
//! instalado não tem console).
//!
//! Na pasta de logs do app (`app_log_dir`, no Windows
//! `%LOCALAPPDATA%\app.idledeck.desktop\logs`):
//! - `erros.log`: cada pânico do Rust (mensagem, arquivo e linha, thread) e, no
//!   Windows, cada exceção nativa que derrubaria o processo (código e módulo).
//! - `quati.log` (só no Windows instalado): tudo que o app escreve com
//!   `eprintln!`, que sem console se perderia.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const ERROS: &str = "erros.log";
#[cfg_attr(not(all(windows, not(debug_assertions))), allow(dead_code))]
const SAIDA: &str = "quati.log";
/// Acima disso o arquivo vira `<nome>.old` e começa de novo.
const LIMITE: u64 = 2 * 1024 * 1024;

static PASTA: OnceLock<PathBuf> = OnceLock::new();

fn agora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Pasta dos logs. Antes de o app saber a pasta dele (pânico logo no início),
/// usa a pasta temporária.
pub(crate) fn pasta() -> PathBuf {
    PASTA.get().cloned().unwrap_or_else(std::env::temp_dir)
}

fn abrir(nome: &str) -> std::io::Result<File> {
    let caminho = pasta().join(nome);
    if fs::metadata(&caminho).is_ok_and(|m| m.len() > LIMITE) {
        let _ = fs::rename(&caminho, caminho.with_extension("old.log"));
    }
    OpenOptions::new().create(true).append(true).open(caminho)
}

fn anotar_erro(texto: &str) {
    if let Ok(mut f) = abrir(ERROS) {
        let _ = writeln!(f, "[{}] Quati {} ({})\n{texto}\n", agora(), env!("CARGO_PKG_VERSION"), std::env::consts::OS);
    }
}

/// Primeira coisa do `run()`: pânicos passam a ir para `erros.log`, além do
/// comportamento normal (mensagem no terminal).
pub fn instalar() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(sem mensagem)".into());
        let onde = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "?".into());
        anotar_erro(&format!(
            "PÂNICO na thread '{}' em {onde}: {msg}\n{}",
            thread.name().unwrap_or("sem nome"),
            std::backtrace::Backtrace::force_capture()
        ));
        anterior(info);
    }));
    #[cfg(windows)]
    windows_excecoes::instalar();
}

/// No `setup`, quando a pasta de logs do app é conhecida.
pub fn iniciar(dir: &Path) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let _ = PASTA.set(dir.to_path_buf());
    #[cfg(all(windows, not(debug_assertions)))]
    redirecionar_saida();
    eprintln!("[idle-deck] {} Quati {} iniciado", agora(), env!("CARGO_PKG_VERSION"));
}

/// "Abrir pasta dos registros" nas configurações.
#[tauri::command]
pub fn abrir_registros(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = pasta();
    let _ = fs::create_dir_all(&dir);
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Sem console, o `eprintln!` do app instalado no Windows não vai para lugar
/// nenhum. O Rust pega o "stderr" do sistema a cada escrita, então trocá-lo por
/// um arquivo faz todas as mensagens irem para `quati.log`.
#[cfg(all(windows, not(debug_assertions)))]
fn redirecionar_saida() {
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::Console::{SetStdHandle, STD_ERROR_HANDLE},
    };
    let Ok(f) = abrir(SAIDA) else { return };
    // O arquivo fica aberto até o app fechar.
    let handle = HANDLE(f.into_raw_handle());
    unsafe {
        let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
    }
}

/// Exceções nativas (acesso inválido à memória dentro de uma DLL, por exemplo)
/// não passam pelo gancho de pânico: o Windows chama este filtro antes de
/// fechar o processo. Anota o código e o módulo e deixa o Windows seguir
/// (o erro continua aparecendo no Visualizador de Eventos).
#[cfg(windows)]
mod windows_excecoes {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::HMODULE,
            System::{
                Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS},
                LibraryLoader::{
                    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                },
            },
        },
    };

    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

    pub fn instalar() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filtro));
        }
    }

    unsafe extern "system" fn filtro(info: *const EXCEPTION_POINTERS) -> i32 {
        let registro = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
        let (codigo, endereco) = registro
            .map(|r| (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize))
            .unwrap_or((0, 0));
        super::anotar_erro(&format!(
            "EXCEÇÃO NATIVA 0x{codigo:08X} no endereço 0x{endereco:X}, módulo: {}",
            modulo(endereco)
        ));
        EXCEPTION_CONTINUE_SEARCH
    }

    fn modulo(endereco: usize) -> String {
        let mut h = HMODULE::default();
        let ok = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                PCWSTR(endereco as *const u16),
                &mut h,
            )
        };
        if ok.is_err() {
            return "desconhecido".into();
        }
        let mut buf = [0u16; 520];
        let n = unsafe { GetModuleFileNameW(Some(h), &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panico_vai_para_erros_log() {
        let dir = std::env::temp_dir().join(format!("quati-registro-teste-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = PASTA.set(dir.clone());
        // O teste só vale se esta pasta foi a escolhida (outro teste pode ter setado antes).
        if PASTA.get() != Some(&dir) {
            return;
        }
        anotar_erro("teste de erro");
        let texto = fs::read_to_string(dir.join(ERROS)).unwrap();
        assert!(texto.contains("teste de erro"));
        assert!(texto.contains(env!("CARGO_PKG_VERSION")));
        let _ = fs::remove_dir_all(dir);
    }
}
