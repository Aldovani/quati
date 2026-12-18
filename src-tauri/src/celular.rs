//! Avisos no celular: os mesmos avisos de conta fora do ar / voltou / precisa
//! de você, mandados para um link do Discord, Slack, Telegram ou ntfy.
//!
//! O jogador cola um link nas configurações de avisos e o tipo sai do próprio link:
//! - Discord: `https://discord.com/api/webhooks/…` (webhook do canal)
//! - Slack: `https://hooks.slack.com/…`
//! - Telegram: `https://api.telegram.org/bot<token>/sendMessage?chat_id=<id>`
//! - qualquer outro: tópico do ntfy (`https://ntfy.sh/<tópico>` ou um servidor próprio)

use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Url};

use crate::AppState;

const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    Discord(Url),
    Slack(Url),
    Telegram { url: Url, chat: String },
    /// Publica no tópico com JSON na raiz do servidor (aceita acentos no título).
    Ntfy { base: Url, topico: String },
}

/// Lê o link colado. `Ok(None)`: vazio (avisos no celular desligados).
pub fn parse(raw: &str) -> Result<Option<Destino>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let url = Url::parse(raw).map_err(|_| "Link inválido: cole o endereço completo, começando com https://".to_string())?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("O link precisa começar com https://".into());
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let path = url.path().to_string();
    if host == "discord.com" || host == "discordapp.com" || host.ends_with(".discord.com") {
        if !path.starts_with("/api/webhooks/") {
            return Err("Esse não é um webhook do Discord (o link tem /api/webhooks/)".into());
        }
        return Ok(Some(Destino::Discord(url)));
    }
    if host == "hooks.slack.com" {
        return Ok(Some(Destino::Slack(url)));
    }
    if host == "api.telegram.org" {
        let chat = url
            .query_pairs()
            .find(|(k, _)| k == "chat_id")
            .map(|(_, v)| v.into_owned())
            .filter(|v| !v.is_empty());
        let (Some(chat), true) = (chat, path.starts_with("/bot") && path.ends_with("/sendMessage")) else {
            return Err("Para o Telegram use https://api.telegram.org/bot<token>/sendMessage?chat_id=<id>".into());
        };
        let mut url = url;
        url.set_query(None);
        return Ok(Some(Destino::Telegram { url, chat }));
    }
    let topico = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or("Falta o tópico do ntfy no fim do link (ex.: https://ntfy.sh/meu-topico)")?;
    let mut base = url;
    base.set_query(None);
    base.path_segments_mut().map_err(|_| "Link inválido")?.pop().push("");
    Ok(Some(Destino::Ntfy { base, topico }))
}

/// Endereço e corpo (JSON) da mensagem para cada destino.
fn pedido(destino: &Destino, titulo: &str, corpo: &str) -> (Url, Value) {
    match destino {
        Destino::Discord(url) => (
            url.clone(),
            json!({ "username": "Quati", "content": format!("**{titulo}**\n{corpo}") }),
        ),
        Destino::Slack(url) => (url.clone(), json!({ "text": format!("*{titulo}*\n{corpo}") })),
        Destino::Telegram { url, chat } => (url.clone(), json!({ "chat_id": chat, "text": format!("{titulo}\n{corpo}") })),
        Destino::Ntfy { base, topico } => (
            base.clone(),
            json!({ "topic": topico, "title": titulo, "message": corpo, "tags": ["video_game"] }),
        ),
    }
}

/// O reqwest vem sem criptografia escolhida: sem isto ele entra em pânico ao
/// criar o cliente. Usa o *ring*, o mesmo do atualizador (o aws-lc-rs, sugerido
/// no lugar dele, é uma dependência em C pesada só pelo pós-quântico).
#[allow(deprecated)]
pub(crate) fn instalar_cripto() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

async fn mandar(destino: &Destino, titulo: &str, corpo: &str) -> Result<(), String> {
    instalar_cripto();
    let (url, body) = pedido(destino, titulo, corpo);
    let resp = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "o serviço não respondeu".to_string()
            } else if e.is_connect() {
                "sem conexão com o serviço".to_string()
            } else {
                e.to_string()
            }
        })?;
    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    Err(match status.as_u16() {
        401 | 403 => "o serviço recusou o link (confira o token)".into(),
        404 => "o serviço não achou esse link (webhook apagado?)".into(),
        429 => "o serviço pediu para esperar (muitas mensagens)".into(),
        _ => format!("o serviço respondeu {status}"),
    })
}

/// Manda um aviso para o celular, se houver link configurado (sem esperar).
pub fn enviar(app: &AppHandle, titulo: &str, corpo: &str) {
    let link = app.state::<AppState>().settings.lock().unwrap().celular.clone();
    let Ok(Some(destino)) = parse(&link) else { return };
    let (titulo, corpo) = (titulo.to_string(), corpo.to_string());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = mandar(&destino, &titulo, &corpo).await {
            eprintln!("[quati] aviso no celular falhou: {e}");
        }
    });
}

/// Manda uma mensagem para o link (ainda não salvo) e diz se chegou.
pub async fn mandar_para(link: &str, titulo: &str, corpo: &str) -> Result<(), String> {
    let destino = parse(link)?.ok_or("Cole um link primeiro")?;
    mandar(&destino, titulo, corpo).await.map_err(|e| format!("Não chegou: {e}"))
}

/// Manda uma mensagem de teste para o link (ainda não salvo) e diz se chegou.
pub async fn testar(link: &str) -> Result<(), String> {
    mandar_para(link, "Quati conectado", "Os avisos das contas vão chegar aqui.").await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn destino(s: &str) -> Destino {
        parse(s).unwrap().unwrap()
    }

    #[test]
    fn vazio_desliga() {
        assert_eq!(parse("  "), Ok(None));
    }

    #[test]
    fn reconhece_cada_servico() {
        assert!(matches!(destino("https://discord.com/api/webhooks/1/abc"), Destino::Discord(_)));
        assert!(matches!(destino("https://canary.discord.com/api/webhooks/1/abc"), Destino::Discord(_)));
        assert!(matches!(destino("https://hooks.slack.com/services/T/B/x"), Destino::Slack(_)));
        assert!(parse("https://discord.com/channels/1/2").is_err());
        assert!(parse("ftp://ntfy.sh/x").is_err());
        assert!(parse("ntfy.sh/x").is_err());
        assert!(parse("https://ntfy.sh/").is_err());
    }

    #[test]
    fn telegram_tira_o_chat_do_link() {
        let d = destino("https://api.telegram.org/bot123:ABC/sendMessage?chat_id=-1001");
        let (url, body) = pedido(&d, "T", "c");
        assert_eq!(url.as_str(), "https://api.telegram.org/bot123:ABC/sendMessage");
        assert_eq!(body["chat_id"], "-1001");
        assert_eq!(body["text"], "T\nc");
        assert!(parse("https://api.telegram.org/bot123:ABC/sendMessage").is_err());
    }

    #[test]
    fn ntfy_publica_na_raiz_com_o_topico() {
        let (url, body) = pedido(&destino("https://ntfy.sh/meu-topico"), "Conta 2 está fora do ar", "Há 2 min");
        assert_eq!(url.as_str(), "https://ntfy.sh/");
        assert_eq!(body["topic"], "meu-topico");
        assert_eq!(body["title"], "Conta 2 está fora do ar");
        let (url, body) = pedido(&destino("http://casa.lan:8080/ntfy/jogos?x=1"), "a", "b");
        assert_eq!(url.as_str(), "http://casa.lan:8080/ntfy/");
        assert_eq!(body["topic"], "jogos");
    }

    #[test]
    fn discord_junta_titulo_e_corpo() {
        let (_, body) = pedido(&destino("https://discord.com/api/webhooks/1/abc"), "Caiu", "Há 2 min");
        assert_eq!(body["content"], "**Caiu**\nHá 2 min");
    }
}
