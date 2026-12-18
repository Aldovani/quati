//! Backup da lista de contas (`accounts.json`).
//!
//! - Antes de sobrescrever o arquivo, guarda uma cópia do conteúdo atual: no máximo
//!   uma por hora, e sempre antes de remover uma conta. Ficam as 20 mais recentes.
//! - As cópias ficam na pasta de dados (`~/.local/share/quati/backups`, `%APPDATA%\Quati\backups`),
//!   separada da pasta de configuração onde está o `accounts.json`.
//! - Ao abrir: se o `accounts.json` sumiu ou está corrompido, restaura a cópia mais
//!   recente que esteja válida. O arquivo corrompido é renomeado, nunca apagado.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::de::DeserializeOwned;

const KEEP: usize = 20;
const EVERY: Duration = Duration::from_secs(60 * 60);
const PREFIX: &str = "accounts-";

fn millis(t: SystemTime) -> u128 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()
}

pub struct Backups {
    dir: PathBuf,
    last: Mutex<Option<SystemTime>>,
}

/// De onde veio a lista de contas ao abrir o app.
#[derive(Debug, PartialEq)]
pub enum Origem {
    /// Do `accounts.json`, normalmente.
    Arquivo,
    /// Primeira vez (sem arquivo e sem backup).
    Nova,
    /// O arquivo sumiu ou estava corrompido e foi restaurado de um backup.
    Restaurada {
        de: SystemTime,
        corrompido: Option<PathBuf>,
    },
    /// O arquivo estava corrompido e não havia backup.
    Corrompida(PathBuf),
}

impl Backups {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            last: Mutex::new(None),
        }
    }

    /// Chamado antes de sobrescrever `file`. Guarda uma cópia do conteúdo atual se
    /// a última cópia tem mais de 1h ou se `force`.
    pub fn before_write(&self, file: &Path, force: bool) {
        let mut last = self.last.lock().unwrap();
        let due = force || last.is_none_or(|t| t.elapsed().unwrap_or_default() >= EVERY);
        if !due {
            return;
        }
        let Ok(current) = fs::read(file) else { return }; // ainda não existe
        match self.snapshot(&current, SystemTime::now()) {
            Ok(()) => *last = Some(SystemTime::now()),
            Err(e) => eprintln!("[quati] não consegui fazer backup das contas: {e}"),
        }
    }

    fn snapshot(&self, bytes: &[u8], now: SystemTime) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let list = self.list();
        // Igual à cópia mais recente: não precisa de outra.
        if let Some((_, newest)) = list.first() {
            if fs::read(newest).ok().as_deref() == Some(bytes) {
                return Ok(());
            }
        }
        let mut ms = millis(now);
        if let Some((newest, _)) = list.first() {
            ms = ms.max(newest + 1); // relógio voltou ou duas cópias no mesmo ms
        }
        let path = self.dir.join(format!("{PREFIX}{ms}.json"));
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &path)?;
        for (_, old) in self.list().into_iter().skip(KEEP) {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    /// Cópias existentes, da mais nova para a mais velha.
    fn list(&self) -> Vec<(u128, PathBuf)> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut list: Vec<(u128, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let ms = name.strip_prefix(PREFIX)?.strip_suffix(".json")?.parse().ok()?;
                Some((ms, e.path()))
            })
            .collect();
        list.sort_by(|a, b| b.0.cmp(&a.0));
        list
    }

    /// Lê a lista de contas, restaurando do backup se preciso.
    pub fn load<T: DeserializeOwned>(&self, file: &Path) -> (Vec<T>, Origem) {
        let corrompido = match fs::read_to_string(file) {
            Ok(text) => match serde_json::from_str::<Vec<T>>(&text) {
                Ok(list) => return (list, Origem::Arquivo),
                Err(e) => {
                    eprintln!("[quati] {} corrompido: {e}", file.display());
                    let ext = format!("json.corrompido-{}", millis(SystemTime::now()));
                    let moved = file.with_extension(ext);
                    match fs::rename(file, &moved) {
                        Ok(()) => Some(moved),
                        // Não deu para tirar do caminho (permissão?): segue com a lista vazia.
                        Err(_) => return (Vec::new(), Origem::Corrompida(file.to_path_buf())),
                    }
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("[quati] não consegui ler {}: {e}", file.display());
                None
            }
        };
        for (ms, path) in self.list() {
            let restored = fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Vec<T>>(&text).ok());
            if let Some(list) = restored {
                let de = UNIX_EPOCH + Duration::from_millis(ms as u64);
                return (list, Origem::Restaurada { de, corrompido });
            }
        }
        match corrompido {
            Some(path) => (Vec::new(), Origem::Corrompida(path)),
            None => (Vec::new(), Origem::Nova),
        }
    }
}

/// "há 5 min", "há 3 h", "há 2 dias".
pub fn ago(t: SystemTime) -> String {
    let secs = t.elapsed().unwrap_or_default().as_secs();
    match secs {
        0..=59 => "agora há pouco".into(),
        60..=3599 => format!("há {} min", secs / 60),
        3600..=86399 => format!("há {} h", secs / 3600),
        _ => {
            let days = secs / 86400;
            format!("há {days} {}", if days == 1 { "dia" } else { "dias" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Pasta temporária própria de cada teste (nunca os dados do app).
    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "quati-teste-backup-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tmp(dir)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn setup() -> (Tmp, PathBuf, Backups) {
        let tmp = Tmp::new();
        let file = tmp.0.join("accounts.json");
        let backups = Backups::new(tmp.0.join("backups"));
        (tmp, file, backups)
    }

    #[test]
    fn primeira_vez_comeca_vazia() {
        let (_tmp, file, b) = setup();
        assert_eq!(b.load::<String>(&file), (vec![], Origem::Nova));
    }

    #[test]
    fn copia_no_maximo_uma_por_hora_mas_sempre_quando_forcada() {
        let (_tmp, file, b) = setup();
        b.before_write(&file, false); // arquivo ainda não existe
        assert_eq!(b.list().len(), 0);
        fs::write(&file, r#"["a"]"#).unwrap();
        b.before_write(&file, false);
        assert_eq!(b.list().len(), 1);
        fs::write(&file, r#"["a","b"]"#).unwrap();
        b.before_write(&file, false); // menos de 1h depois
        assert_eq!(b.list().len(), 1);
        b.before_write(&file, true); // antes de remover conta
        assert_eq!(b.list().len(), 2);
        b.before_write(&file, true); // conteúdo igual ao último backup
        assert_eq!(b.list().len(), 2);
    }

    #[test]
    fn guarda_so_as_mais_recentes() {
        let (_tmp, _file, b) = setup();
        let t0 = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for i in 0..(KEEP + 5) {
            b.snapshot(format!("[\"{i}\"]").as_bytes(), t0 + Duration::from_secs(i as u64)).unwrap();
        }
        let list = b.list();
        assert_eq!(list.len(), KEEP);
        let newest = fs::read_to_string(&list[0].1).unwrap();
        assert_eq!(newest, format!("[\"{}\"]", KEEP + 4));
    }

    #[test]
    fn arquivo_sumiu_restaura_o_backup_mais_recente() {
        let (_tmp, file, b) = setup();
        let t0 = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        b.snapshot(br#"["velha"]"#, t0).unwrap();
        b.snapshot(br#"["nova"]"#, t0 + Duration::from_secs(60)).unwrap();
        let (list, origem) = b.load::<String>(&file);
        assert_eq!(list, vec!["nova".to_string()]);
        assert_eq!(
            origem,
            Origem::Restaurada { de: t0 + Duration::from_secs(60), corrompido: None }
        );
    }

    #[test]
    fn arquivo_corrompido_e_guardado_e_pula_backup_invalido() {
        let (tmp, file, b) = setup();
        let t0 = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        b.snapshot(br#"["boa"]"#, t0).unwrap();
        b.snapshot(b"{lixo", t0 + Duration::from_secs(60)).unwrap();
        fs::write(&file, "{\"pela metade").unwrap();
        let (list, origem) = b.load::<String>(&file);
        assert_eq!(list, vec!["boa".to_string()]);
        let Origem::Restaurada { corrompido: Some(moved), .. } = origem else {
            panic!("esperava restaurar: {origem:?}")
        };
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&moved).unwrap(), "{\"pela metade");
        assert!(moved.starts_with(&tmp.0));
    }

    #[test]
    fn corrompido_sem_backup_nao_apaga_nada() {
        let (_tmp, file, b) = setup();
        fs::write(&file, "nada a ver").unwrap();
        let (list, origem) = b.load::<String>(&file);
        assert!(list.is_empty());
        let Origem::Corrompida(moved) = origem else { panic!("{origem:?}") };
        assert_eq!(fs::read_to_string(moved).unwrap(), "nada a ver");
    }

    #[test]
    fn lista_vazia_de_proposito_nao_restaura() {
        let (_tmp, file, b) = setup();
        b.snapshot(br#"["antiga"]"#, SystemTime::now()).unwrap();
        fs::write(&file, "[]").unwrap();
        assert_eq!(b.load::<String>(&file), (vec![], Origem::Arquivo));
    }
}
