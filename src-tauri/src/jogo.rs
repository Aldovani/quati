//! Queda dentro do jogo, em sites conhecidos (hoje o pokeidle.io).
//!
//! O watchdog da plataforma só enxerga a página: carregou, travou ou caiu. Mas o
//! jogo pode perder a conexão com o servidor com a página no ar, ou parar esperando
//! o jogador (conta aberta em outro lugar, sessão expirada). `jogos.js` lê esse
//! estado na própria página e aqui ele é consultado a cada 10s:
//!
//! - sem conexão com o servidor por 5 min -> recarrega a página (depois 10, 20, 30 min)
//! - conta aberta em outro lugar, aviso que bloqueia, tela de login (se a conta já
//!   estava jogando, ou depois de 10 min) -> marca a conta
//!   (o monitor avisa por notificação); a conta tomada só volta sozinha se a
//!   conta pedir (`retomar.rs`), para não brigar com o outro aparelho: o ↻ da
//!   conta recarrega e retoma
//! - aviso em que o jogo tenta sozinho (rede cheia) -> só marca a conta

use std::{
    collections::HashMap,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use chrono::NaiveDateTime;
use tauri::{AppHandle, Manager};

use crate::retomar::{self, Retomar};
use crate::{emit_status, platform, webview_label, AppState};

const SCRIPT: &str = include_str!("jogos.js");
/// Devolve o estado do jogo como texto ("" se o site não é conhecido).
const PROBE_JS: &str =
    "(function(){try{return String(window.__quatiJogo?window.__quatiJogo():'')}catch(e){return ''}})()";
const PROBE_EVERY: Duration = Duration::from_secs(10);
/// Leituras seguidas iguais antes de mudar o status (evita piscar em transições).
const CONFIRM: u32 = 2;
const MAX_RELOAD_WAIT: Duration = Duration::from_secs(30 * 60);
/// Conta que nunca entrou no jogo (acabou de ser adicionada) parada no login:
/// só marca depois deste tempo, para não avisar enquanto o jogador ainda entra.
const LOGIN_GRACE: Duration = Duration::from_secs(10 * 60);

/// Script injetado nas contas. Em desenvolvimento, `QUATI_JOGO_HOST` adiciona
/// um host de teste às regras do pokeidle.
pub fn script() -> String {
    #[cfg(debug_assertions)]
    if let Ok(host) = std::env::var("QUATI_JOGO_HOST") {
        return SCRIPT.replace(
            "/*QUATI_HOSTS*/ [",
            &format!("/*QUATI_HOSTS*/ [{}, ", serde_json::json!(host)),
        );
    }
    SCRIPT.to_string()
}

/// Espera sem conexão antes da recarga número `n` (0, 1, 2...): 5, 10, 20, 30 min.
fn reload_wait(n: u32) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("QUATI_JOGO_RECARGA_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Duration::from_secs(secs << n.min(3));
    }
    (Duration::from_secs(5 * 60) * 2u32.pow(n.min(3))).min(MAX_RELOAD_WAIT)
}

#[derive(Clone, Debug, PartialEq)]
enum Estado {
    Jogando,
    Entrando,
    Tomada,
    Bloqueada(String),
    Aviso(String),
    SemConexao,
}

fn parse(raw: &str) -> Option<Estado> {
    let (kind, text) = raw.split_once(':').unwrap_or((raw, ""));
    let text: String = text.trim().chars().take(120).collect();
    Some(match kind {
        "jogando" => Estado::Jogando,
        "entrando" => Estado::Entrando,
        "tomada" => Estado::Tomada,
        "bloqueada" => Estado::Bloqueada(text),
        "aviso" => Estado::Aviso(text),
        "sem-conexao" => Estado::SemConexao,
        _ => return None,
    })
}

fn or_default(text: &str, default: &str) -> String {
    if text.is_empty() { default.to_string() } else { text.to_string() }
}

#[derive(Debug, Default, PartialEq)]
struct Acao {
    status: Option<(&'static str, Option<String>)>,
    recarregar: bool,
}

#[derive(Default)]
struct Track {
    pendente: Option<Estado>,
    vezes: u32,
    emitido: Option<Estado>,
    sem_conexao_desde: Option<Instant>,
    entrando_desde: Option<Instant>,
    /// Já esteve no jogo desde que o app abriu (não zera ao recarregar).
    ja_jogou: bool,
    /// Recargas seguidas sem o jogo voltar a conectar (não zera ao recarregar).
    recargas: u32,
    /// Horário local em que a conta apareceu tomada.
    tomada_desde: Option<NaiveDateTime>,
    /// Prazo para retomar que já foi mostrado no status.
    prazo_mostrado: Option<NaiveDateTime>,
}

fn detalhe_tomada(prazo: Option<NaiveDateTime>, agora: NaiveDateTime) -> String {
    match prazo {
        Some(p) => format!("conta aberta em outro lugar; volta sozinha {}", retomar::quando(p, agora)),
        None => "conta aberta em outro lugar; ↻ retoma aqui".into(),
    }
}

impl Track {
    /// A página recarregou: o estado anterior não vale mais.
    fn limpar(&mut self) {
        let (recargas, ja_jogou) = (self.recargas, self.ja_jogou);
        *self = Track { recargas, ja_jogou, ..Track::default() };
    }

    /// `now` mede as esperas; `agora` (horário local) e `ret` servem para retomar
    /// a conta tomada.
    fn observar(&mut self, est: Option<Estado>, now: Instant, agora: NaiveDateTime, ret: Retomar) -> Acao {
        let mut acao = Acao::default();
        let Some(est) = est else {
            self.limpar();
            return acao;
        };
        if self.pendente.as_ref() == Some(&est) {
            self.vezes += 1;
        } else {
            self.pendente = Some(est.clone());
            self.vezes = 1;
        }
        if est == Estado::SemConexao {
            self.sem_conexao_desde.get_or_insert(now);
        } else {
            self.sem_conexao_desde = None;
        }
        if est == Estado::Entrando {
            self.entrando_desde.get_or_insert(now);
        } else {
            self.entrando_desde = None;
        }
        if est == Estado::Tomada {
            self.tomada_desde.get_or_insert(agora);
        } else {
            self.tomada_desde = None;
            self.prazo_mostrado = None;
        }
        let prazo = self.tomada_desde.and_then(|d| retomar::prazo(ret, d));
        if est == Estado::Jogando {
            self.recargas = 0;
            self.ja_jogou = true;
        } else if self.vezes < CONFIRM {
            return acao;
        }

        if self.emitido.as_ref() != Some(&est) {
            acao.status = match &est {
                // Só precisa avisar que voltou se antes marcamos algo errado.
                Estado::Jogando => self.emitido.is_some().then_some(("ok", None)),
                Estado::Entrando => {
                    let esperando = self.entrando_desde.map(|t| now.saturating_duration_since(t));
                    (self.ja_jogou || esperando >= Some(LOGIN_GRACE))
                        .then(|| ("login", Some("esperando entrar na conta".into())))
                }
                Estado::Tomada => {
                    self.prazo_mostrado = prazo;
                    Some(("taken", Some(detalhe_tomada(prazo, agora))))
                }
                Estado::Bloqueada(t) => Some(("blocked", Some(or_default(t, "aviso do jogo")))),
                Estado::Aviso(t) => Some(("waiting", Some(or_default(t, "aviso do jogo")))),
                Estado::SemConexao => Some((
                    "retrying",
                    Some("jogo sem conexão com o servidor".into()),
                )),
            };
            // Login ainda na tolerância: reavalia na próxima leitura.
            if acao.status.is_some() || est != Estado::Entrando {
                self.emitido = Some(est.clone());
            }
        }

        if est == Estado::Tomada && self.emitido == Some(Estado::Tomada) {
            if prazo.is_some_and(|p| agora >= p) {
                // Recarregar retoma a conta (o jogo entra de novo neste aparelho).
                // Se o outro tomar de novo, o prazo recomeça.
                self.tomada_desde = None;
                self.prazo_mostrado = None;
                acao.recarregar = true;
                acao.status = Some(("taken", Some("retomando a conta aqui".into())));
            } else if prazo != self.prazo_mostrado {
                // A configuração da conta mudou enquanto estava tomada.
                self.prazo_mostrado = prazo;
                acao.status = Some(("taken", Some(detalhe_tomada(prazo, agora))));
            }
        }

        if let Some(since) = self.sem_conexao_desde {
            let waited = now.saturating_duration_since(since);
            if waited >= reload_wait(self.recargas) {
                self.recargas += 1;
                self.sem_conexao_desde = None;
                acao.recarregar = true;
                acao.status = Some((
                    "retrying",
                    Some(format!(
                        "jogo sem conexão com o servidor há {} min, recarregando",
                        waited.as_secs().div_ceil(60)
                    )),
                ));
            }
        }
        acao
    }
}

#[derive(Default)]
pub struct Jogo {
    contas: Mutex<HashMap<String, Track>>,
}

impl Jogo {
    /// Chamado quando a página da conta começa a carregar.
    pub fn reset(&self, id: &str) {
        if let Some(t) = self.contas.lock().unwrap().get_mut(id) {
            t.limpar();
        }
    }

    pub fn forget(&self, id: &str) {
        self.contas.lock().unwrap().remove(id);
    }

    fn observar(&self, id: &str, raw: &str, ret: Retomar) -> Acao {
        let agora = chrono::Local::now().naive_local();
        self.contas
            .lock()
            .unwrap()
            .entry(id.to_string())
            .or_default()
            .observar(parse(raw), Instant::now(), agora, ret)
    }
}

fn apply(app: &AppHandle, id: &str, acao: Acao) {
    if let Some((status, detail)) = acao.status {
        emit_status(app, id, status, detail);
    }
    if acao.recarregar {
        if let Some(wv) = app.get_webview(&webview_label(id)) {
            platform::hard_reload(&wv);
        }
    }
}

/// Inicia a consulta periódica do estado dos jogos.
pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(PROBE_EVERY);
        let ids: Vec<(String, Retomar)> = {
            let state = app.state::<AppState>();
            let accounts = state.accounts.lock().unwrap();
            accounts
                .iter()
                .map(|a| (a.id.clone(), retomar::parse(&a.retake).unwrap_or(Retomar::Nunca)))
                .collect()
        };
        for (id, ret) in ids {
            let Some(wv) = app.get_webview(&webview_label(&id)) else { continue };
            let handle = app.clone();
            let _ = wv.eval_with_callback(PROBE_JS, move |json| {
                // O resultado vem serializado em JSON (uma string).
                let raw: String = serde_json::from_str(&json).unwrap_or_default();
                let acao = handle.state::<Jogo>().observar(&id, &raw, ret);
                apply(&handle, &id, acao);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passo(t: &mut Track, raw: &str, now: Instant) -> Acao {
        t.observar(parse(raw), now, hora(10, 14, 0), Retomar::Nunca)
    }

    fn hora(d: u32, h: u32, m: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn interpreta_o_estado() {
        assert_eq!(parse("jogando"), Some(Estado::Jogando));
        assert_eq!(parse("bloqueada: Sessão expirou "), Some(Estado::Bloqueada("Sessão expirou".into())));
        assert_eq!(parse("aviso:"), Some(Estado::Aviso(String::new())));
        assert_eq!(parse(""), None);
        assert_eq!(parse("outra-coisa"), None);
    }

    #[test]
    fn jogando_normal_nao_emite_nada() {
        let mut t = Track::default();
        let now = Instant::now();
        for i in 0..5 {
            assert_eq!(passo(&mut t, "jogando", now + PROBE_EVERY * i), Acao::default());
        }
    }

    #[test]
    fn conta_tomada_precisa_de_duas_leituras_e_volta_com_ok() {
        let mut t = Track::default();
        let now = Instant::now();
        passo(&mut t, "jogando", now);
        assert_eq!(passo(&mut t, "tomada", now + PROBE_EVERY).status, None);
        let a = passo(&mut t, "tomada", now + PROBE_EVERY * 2);
        assert_eq!(a.status.unwrap().0, "taken");
        assert!(!a.recarregar);
        // Continua tomada: não repete o status nem recarrega.
        assert_eq!(passo(&mut t, "tomada", now + PROBE_EVERY * 100), Acao::default());
        let a = passo(&mut t, "jogando", now + PROBE_EVERY * 101);
        assert_eq!(a.status, Some(("ok", None)));
    }

    #[test]
    fn conta_tomada_volta_sozinha_no_prazo() {
        let mut t = Track::default();
        let now = Instant::now();
        let ret = retomar::parse("23:30").unwrap();
        let mut passo = |raw: &str, i: u32, agora: NaiveDateTime, ret: Retomar| {
            t.observar(parse(raw), now + PROBE_EVERY * i, agora, ret)
        };
        passo("jogando", 0, hora(10, 14, 0), ret);
        passo("tomada", 1, hora(10, 14, 0), ret);
        let a = passo("tomada", 2, hora(10, 14, 0), ret);
        assert_eq!(a.status.unwrap().1.unwrap(), "conta aberta em outro lugar; volta sozinha às 23:30");
        assert_eq!(passo("tomada", 3, hora(10, 23, 29), ret), Acao::default());

        // Mudou a configuração enquanto estava tomada: o status mostra o novo prazo.
        let a = passo("tomada", 4, hora(10, 23, 29), Retomar::Nunca);
        assert_eq!(a.status.unwrap().1.unwrap(), "conta aberta em outro lugar; ↻ retoma aqui");
        let a = passo("tomada", 5, hora(10, 23, 29), ret);
        assert!(a.status.unwrap().1.unwrap().ends_with("às 23:30"));

        // Venceu: recarrega uma vez só.
        let a = passo("tomada", 6, hora(10, 23, 30), ret);
        assert!(a.recarregar);
        assert_eq!(a.status.unwrap().1.unwrap(), "retomando a conta aqui");
        // Ainda tomada antes de a página recarregar: o prazo recomeça (amanhã).
        let a = passo("tomada", 7, hora(10, 23, 30), ret);
        assert!(!a.recarregar);
        assert!(a.status.unwrap().1.unwrap().ends_with("amanhã às 23:30"));
    }

    #[test]
    fn conta_tomada_sem_retomar_nunca_recarrega() {
        let mut t = Track::default();
        let now = Instant::now();
        for i in 0..10 {
            let a = t.observar(parse("tomada"), now + PROBE_EVERY * i, hora(10 + i, 3, 0), Retomar::Nunca);
            assert!(!a.recarregar);
        }
    }

    #[test]
    fn sem_conexao_recarrega_depois_da_espera_com_espera_crescente() {
        let mut t = Track::default();
        let now = Instant::now();
        passo(&mut t, "jogando", now);
        passo(&mut t, "sem-conexao", now + Duration::from_secs(10));
        let a = passo(&mut t, "sem-conexao", now + Duration::from_secs(20));
        assert_eq!(a.status.unwrap().0, "retrying");
        assert!(!a.recarregar);
        assert!(!passo(&mut t, "sem-conexao", now + Duration::from_secs(10 + 299)).recarregar);
        let a = passo(&mut t, "sem-conexao", now + Duration::from_secs(10 + 300));
        assert!(a.recarregar);
        assert!(a.status.unwrap().1.unwrap().contains("5 min"));

        // A página recarrega e o jogo continua sem conexão: agora espera 10 min.
        t.limpar();
        let base = now + Duration::from_secs(400);
        passo(&mut t, "entrando", base);
        passo(&mut t, "sem-conexao", base + Duration::from_secs(10));
        assert!(!passo(&mut t, "sem-conexao", base + Duration::from_secs(10 + 599)).recarregar);
        assert!(passo(&mut t, "sem-conexao", base + Duration::from_secs(10 + 600)).recarregar);

        // Voltou a conectar: a próxima queda espera 5 min de novo.
        t.limpar();
        passo(&mut t, "jogando", base + Duration::from_secs(700));
        assert_eq!(t.recargas, 0);
    }

    #[test]
    fn login_so_marca_se_ja_jogou_ou_depois_da_tolerancia() {
        let now = Instant::now();
        // Conta nova parada no login: nada até 10 min.
        let mut t = Track::default();
        passo(&mut t, "entrando", now);
        assert_eq!(passo(&mut t, "entrando", now + PROBE_EVERY).status, None);
        assert_eq!(passo(&mut t, "entrando", now + LOGIN_GRACE - PROBE_EVERY).status, None);
        assert_eq!(passo(&mut t, "entrando", now + LOGIN_GRACE).status.unwrap().0, "login");

        // Conta que estava jogando e caiu no login (mesmo depois de recarregar).
        let mut t = Track::default();
        passo(&mut t, "jogando", now);
        t.limpar();
        passo(&mut t, "entrando", now + PROBE_EVERY);
        let a = passo(&mut t, "entrando", now + PROBE_EVERY * 2);
        assert_eq!(a.status.unwrap().0, "login");
    }

    #[test]
    fn site_desconhecido_nao_faz_nada() {
        let mut t = Track::default();
        let now = Instant::now();
        for i in 0..50 {
            assert_eq!(passo(&mut t, "", now + PROBE_EVERY * i), Acao::default());
        }
    }

    #[test]
    fn aviso_do_jogo_usa_o_titulo() {
        let mut t = Track::default();
        let now = Instant::now();
        passo(&mut t, "aviso:Limite de contas na rede", now);
        let a = passo(&mut t, "aviso:Limite de contas na rede", now + PROBE_EVERY);
        assert_eq!(a.status, Some(("waiting", Some("Limite de contas na rede".into()))));
        let mut t = Track::default();
        passo(&mut t, "bloqueada:", now);
        let a = passo(&mut t, "bloqueada:", now + PROBE_EVERY);
        assert_eq!(a.status, Some(("blocked", Some("aviso do jogo".into()))));
    }
}
