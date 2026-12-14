//! Pontos de canal da Twitch ao longo do dia, para o resumo diário.
//!
//! `lives.rs` lê o saldo de cada live aberta a cada minuto, do jeito que a Twitch
//! mostra ("850", "12,3 mil", "1.2K"). Aqui ficam guardadas amostras das últimas
//! 24 h (`pontos.json`), e o ganho do dia é a soma das subidas do saldo: gastar
//! pontos não desconta. Acima de mil a Twitch arredonda o saldo, então o ganho
//! é aproximado.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const DIA: u64 = 24 * 3600;
/// Mesmo sem mudar, guarda uma amostra a cada tanto (marca o começo da janela).
const MARCAR: u64 = 30 * 60;

/// Saldo como número e se ele é arredondado ("12,3 mil").
pub fn valor(texto: &str) -> Option<(u64, bool)> {
    let t: String = texto.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let t = t.trim_end_matches('.');
    let (numero, mult) = [("mil", 1e3), ("mi", 1e6), ("bi", 1e9), ("k", 1e3), ("m", 1e6), ("b", 1e9)]
        .iter()
        .find_map(|(suf, m)| t.strip_suffix(suf).map(|n| (n, *m)))
        .unwrap_or((t, 1.0));
    if numero.is_empty() || !numero.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') {
        return None;
    }
    if mult == 1.0 {
        // Sem sufixo: número inteiro, talvez com separador de milhar ("1.234", "1,234").
        let n: String = numero.chars().filter(char::is_ascii_digit).collect();
        return n.parse().ok().map(|v| (v, false));
    }
    let n: f64 = numero.replace(',', ".").parse().ok()?;
    Some(((n * mult).round() as u64, true))
}

/// "850", "2,9 mil", "1,2 mi".
pub fn texto(v: u64) -> String {
    let curto = |x: f64, suf: &str| {
        let s = format!("{x:.1}").replace('.', ",");
        format!("{} {suf}", s.strip_suffix(",0").unwrap_or(&s))
    };
    match v {
        0..1_000 => v.to_string(),
        1_000..1_000_000 => curto(v as f64 / 1e3, "mil"),
        _ => curto(v as f64 / 1e6, "mi"),
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct Canal {
    /// (segundos desde 1970, saldo, arredondado).
    amostras: Vec<(u64, u64, bool)>,
    /// Último saldo como a Twitch mostra.
    saldo: String,
}

impl Canal {
    /// Guarda o saldo lido. Devolve se mudou algo para salvar.
    fn registrar(&mut self, texto: &str, agora: u64) -> bool {
        let Some((v, aprox)) = valor(texto) else { return false };
        let ultima = self.amostras.last().copied();
        let mudou = ultima.is_none_or(|(t, u, _)| u != v || agora.saturating_sub(t) >= MARCAR);
        if mudou {
            self.amostras.push((agora, v, aprox));
            // Fica o que está na janela de 24 h e a última amostra de antes dela (a base).
            let desde = agora.saturating_sub(DIA);
            if let Some(i) = self.amostras.iter().rposition(|(t, _, _)| *t < desde) {
                self.amostras.drain(..i);
            }
        }
        let texto_mudou = self.saldo != texto;
        self.saldo = texto.to_string();
        mudou || texto_mudou
    }

    /// Pontos ganhos nas 24 h até `agora` e se o número é aproximado.
    fn ganho(&self, agora: u64) -> (u64, bool) {
        let desde = agora.saturating_sub(DIA);
        let mut ganho = 0;
        let mut aprox = false;
        for par in self.amostras.windows(2) {
            let ((_, a, aa), (t, b, ab)) = (par[0], par[1]);
            if t >= desde && b > a {
                ganho += b - a;
                aprox |= aa || ab;
            }
        }
        (ganho, aprox)
    }
}

/// Ganho do dia de uma live: pontos, se é aproximado e o saldo de agora.
pub struct Dia {
    pub ganho: u64,
    pub aprox: bool,
    pub saldo: String,
}

impl Dia {
    /// "≈ +2,9 mil pontos (saldo 15,2 mil)".
    pub fn texto(&self) -> String {
        let ganho = if self.ganho == 0 {
            "nenhum ponto novo".to_string()
        } else {
            format!("{}+{} pontos", if self.aprox { "≈ " } else { "" }, texto(self.ganho))
        };
        format!("{ganho} (saldo {})", self.saldo)
    }
}

/// A chave é da conta: `id` (live de um canal só) ou `id/canal` (fila de canais).
fn da_conta(chave: &str, id: &str) -> bool {
    chave.strip_prefix(id).is_some_and(|resto| resto.is_empty() || resto.starts_with('/'))
}

/// Dia da conta: numa fila, os ganhos de todos os canais somados e o saldo de cada um.
fn dia_da_conta(canais: &HashMap<String, Canal>, id: &str, agora: u64) -> Option<Dia> {
    let mut dela: Vec<(&str, &Canal)> = canais
        .iter()
        .filter(|(chave, c)| da_conta(chave, id) && !c.amostras.is_empty())
        .map(|(chave, c)| (chave.as_str(), c))
        .collect();
    dela.sort_by_key(|(chave, _)| *chave);
    if dela.is_empty() {
        return None;
    }
    let (mut ganho, mut aprox) = (0, false);
    for (_, c) in &dela {
        let (g, a) = c.ganho(agora);
        ganho += g;
        aprox |= a;
    }
    let saldo = match dela.as_slice() {
        [(chave, c)] if *chave == id => c.saldo.clone(),
        _ => dela
            .iter()
            .map(|(chave, c)| format!("{} {}", chave.rsplit('/').next().unwrap_or(chave), c.saldo))
            .collect::<Vec<_>>()
            .join(", "),
    };
    Some(Dia { ganho, aprox, saldo })
}

pub struct Pontos {
    arquivo: PathBuf,
    canais: Mutex<HashMap<String, Canal>>,
}

fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Pontos {
    pub fn new(arquivo: PathBuf) -> Self {
        let canais = fs::read_to_string(&arquivo)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { arquivo, canais: Mutex::new(canais) }
    }

    pub fn registrar(&self, id: &str, saldo: &str) {
        let mut canais = self.canais.lock().unwrap();
        if canais.entry(id.to_string()).or_default().registrar(saldo, agora()) {
            self.salvar(&canais);
        }
    }

    pub fn forget(&self, id: &str) {
        let mut canais = self.canais.lock().unwrap();
        let antes = canais.len();
        canais.retain(|chave, _| !da_conta(chave, id));
        if canais.len() != antes {
            self.salvar(&canais);
        }
    }

    /// Como foi o dia da live (None: nunca leu o saldo dela).
    pub fn dia(&self, id: &str) -> Option<Dia> {
        dia_da_conta(&self.canais.lock().unwrap(), id, agora())
    }

    fn salvar(&self, canais: &HashMap<String, Canal>) {
        let Ok(json) = serde_json::to_string(canais) else { return };
        let tmp = self.arquivo.with_extension("json.tmp");
        if fs::write(&tmp, json).and_then(|_| fs::rename(&tmp, &self.arquivo)).is_err() {
            eprintln!("[idle-deck] não consegui salvar os pontos das lives");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fila_soma_os_canais_da_conta() {
        let mut canais = HashMap::new();
        let mut c = |chave: &str, a: &str, b: &str| {
            let mut x = Canal::default();
            x.registrar(a, 0);
            x.registrar(b, 3600);
            canais.insert(chave.to_string(), x);
        };
        c("a", "100", "150");
        c("f/gaules", "900", "1000");
        c("f/casimiro", "50", "80");
        c("fx", "1", "999"); // outra conta com id parecido
        let a = dia_da_conta(&canais, "a", 7200).unwrap();
        assert_eq!((a.ganho, a.saldo.as_str()), (50, "150"));
        let f = dia_da_conta(&canais, "f", 7200).unwrap();
        assert_eq!((f.ganho, f.saldo.as_str()), (130, "casimiro 80, gaules 1000"));
        assert!(dia_da_conta(&canais, "z", 7200).is_none());
        assert!(da_conta("f/gaules", "f") && da_conta("f", "f") && !da_conta("fx", "f"));
    }

    #[test]
    fn le_o_saldo_como_a_twitch_mostra() {
        assert_eq!(valor("850"), Some((850, false)));
        assert_eq!(valor("1.234"), Some((1234, false)));
        assert_eq!(valor("12,3 mil"), Some((12300, true)));
        assert_eq!(valor("12,3\u{a0}mil"), Some((12300, true)));
        assert_eq!(valor("1,2 mi"), Some((1_200_000, true)));
        assert_eq!(valor("12.3K"), Some((12300, true)));
        assert_eq!(valor("1.2M"), Some((1_200_000, true)));
        assert_eq!(valor("123 mil"), Some((123_000, true)));
        assert_eq!(valor(""), None);
        assert_eq!(valor("pontos"), None);
    }

    #[test]
    fn texto_curto() {
        assert_eq!(texto(850), "850");
        assert_eq!(texto(2900), "2,9 mil");
        assert_eq!(texto(3000), "3 mil");
        assert_eq!(texto(1_250_000), "1,2 mi");
    }

    #[test]
    fn ganho_e_a_soma_das_subidas() {
        let mut c = Canal::default();
        let h = 3600;
        assert!(c.registrar("900", 0));
        assert!(!c.registrar("900", 60)); // igual e recente: não guarda
        assert!(c.registrar("950", 2 * h));
        assert!(c.registrar("1,1 mil", 3 * h));
        assert!(c.registrar("300", 4 * h)); // gastou: não desconta
        assert!(c.registrar("450", 5 * h));
        assert_eq!(c.ganho(5 * h), (50 + 150 + 150, true));
        assert_eq!(c.saldo, "450");
        // Passadas 24 h, as subidas antigas saem da conta (fica a base).
        assert!(c.registrar("500", 27 * h + 30));
        assert_eq!(c.ganho(27 * h + 30), (150 + 50, false));
        assert_eq!(c.amostras.first().map(|a| a.0), Some(3 * h));
        // Leitura que não é número não estraga nada.
        assert!(!c.registrar("", 28 * h));
    }

    #[test]
    fn texto_do_dia() {
        let d = Dia { ganho: 2900, aprox: true, saldo: "15,2 mil".into() };
        assert_eq!(d.texto(), "≈ +2,9 mil pontos (saldo 15,2 mil)");
        let d = Dia { ganho: 0, aprox: false, saldo: "850".into() };
        assert_eq!(d.texto(), "nenhum ponto novo (saldo 850)");
    }
}
