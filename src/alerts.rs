//! F6 alerts by e-mail and SMS when a narrative crosses a risk threshold.
//! Only the narrative's title and counters are sent: no names, no private data.

use crate::{db, narrative};
use rusqlite::{params, Connection};
use serde_json::Value;
use std::sync::Mutex;

/// Rank of a narrative: 0 = nothing to say, 1 = medium, 2 = high, 3 = fast spread.
pub fn rank(n: &Value) -> u8 {
    if n["propagating"] == true {
        3
    } else {
        match n["risk"].as_str() {
            Some("élevé") => 2,
            Some("moyen") => 1,
            _ => 0,
        }
    }
}

pub fn level_rank(level: &str) -> u8 {
    match level {
        "propagation" => 3,
        "élevé" => 2,
        _ => 1,
    }
}

pub const LEVELS: &[&str] = &["moyen", "élevé", "propagation"];


/// Silence after an alert before the same narrative may raise the same alert again.
const REPEAT_AFTER_SECS: i64 = 12 * 3600;

#[derive(Debug, Clone)]
pub struct Recipient {
    pub kind: String,
    pub address: String,
    pub min_rank: u8,
}

#[derive(Debug, Clone)]
pub struct Due {
    pub narrative_id: i64,
    pub rank: u8,
    pub subject: String,
    pub body: String,
    pub sms: String,
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end()) }
}

pub fn compose(n: &Value, base_url: &str) -> (String, String, String) {
    let label = n["label"].as_str().unwrap_or("");
    let level = match rank(n) { 3 => "PROPAGATION RAPIDE", 2 => "RISQUE ÉLEVÉ", _ => "RISQUE MOYEN" };
    let (vol, last, src) = (n["volume24"].as_i64().unwrap_or(0), n["last_hour"].as_i64().unwrap_or(0), n["sources"].as_i64().unwrap_or(0));
    let link = if base_url.is_empty() { String::new() } else { format!("\n\nOuvrir le tableau de bord : {base_url}") };
    let subject = format!("[ARGUS] {level} : {}", clip(label, 90));
    let body = format!(
        "Un récit a franchi le seuil d'alerte.\n\nRécit : {label}\nNiveau : {level}\nPublications sur 24 h : {vol}\nDernière heure : {last}\nSources distinctes : {src}\n\n\
Ce message est un signalement automatique : un analyste doit qualifier le récit avant toute communication.{link}"
    );
    let sms = format!("ARGUS {level}: {} ({vol} pubs/24h, {last} derniere heure){}", clip(label, 80), if base_url.is_empty() { String::new() } else { format!(" {base_url}") });
    (subject, body, sms)
}

/// Decides, from the current state, which narratives need an alert now.
/// A narrative already qualified by an analyst is not alerted: a human is on it.
pub fn due(conn: &Connection, base_url: &str) -> anyhow::Result<Vec<Due>> {
    let now = db::now();
    let mut out = Vec::new();
    for n in narrative::overview(conn)? {
        let r = rank(&n);
        if r == 0 || !n["status"].is_null() {
            continue;
        }
        let id = n["id"].as_i64().unwrap_or(0);
        let last: Option<(i64, i64)> = conn
            .query_row("SELECT MAX(rank), MAX(ts) FROM alert_log WHERE narrative_id=?1", params![id], |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)))
            .ok()
            .and_then(|(a, b)| Some((a?, b?)));
        let fire = match last {
            None => true,
            Some((lr, lts)) => (r as i64) > lr || now - lts >= REPEAT_AFTER_SECS,
        };
        if fire {
            let (subject, body, sms) = compose(&n, base_url);
            out.push(Due { narrative_id: id, rank: r, subject, body, sms });
        }
    }
    Ok(out)
}

pub fn recipients(conn: &Connection) -> Vec<Recipient> {
    conn.prepare("SELECT kind,address,min_level FROM recipients WHERE active=1")
        .and_then(|mut s| {
            s.query_map([], |r| Ok(Recipient { kind: r.get(0)?, address: r.get(1)?, min_rank: level_rank(&r.get::<_, String>(2)?) })).map(|r| r.flatten().collect())
        })
        .unwrap_or_default()
}

/// E-mail addresses that asked for the daily report.
pub fn recipients_daily(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT address FROM recipients WHERE active=1 AND kind='email' AND daily=1")
        .and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
        .unwrap_or_default()
}

pub fn valid_email(a: &str) -> bool {
    let a = a.trim();
    let Some((l, d)) = a.split_once('@') else { return false };
    !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.') && a.len() <= 254 && !a.chars().any(|c| c.is_whitespace() || c == ',' || c == ';' || c == '<' || c == '>')
}

/// International format, e.g. +237 6xx xx xx xx written as +2376XXXXXXXX.
pub fn valid_phone(a: &str) -> bool {
    let d = a.strip_prefix('+').unwrap_or("");
    (8..=15).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit()) && !d.starts_with('0')
}

// ---- channels

#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub security: String, // starttls | tls | none
    pub user: Option<String>,
    pub password: Option<String>,
    pub from: String,
}

#[derive(Clone)]
pub enum Sms {
    Twilio { sid: String, token: String, from: String },
    Webhook { url: String, token: Option<String> },
}

pub struct Channels {
    pub smtp: Option<Smtp>,
    pub sms: Option<Sms>,
    /// Bot token for Telegram alerts (the same TELEGRAM_BOT_TOKEN as the reading connector).
    pub telegram: Option<String>,
    /// Twilio sender enabled for WhatsApp (TWILIO_WHATSAPP_FROM, with the Twilio credentials above).
    pub whatsapp: Option<(String, String, String)>,
    pub base_url: String,
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn channels() -> Channels {
    let smtp = env("SMTP_HOST").zip(env("SMTP_FROM")).map(|(host, from)| Smtp {
        host,
        port: env("SMTP_PORT").and_then(|p| p.parse().ok()).unwrap_or(587),
        security: env("SMTP_SECURITY").unwrap_or_else(|| "starttls".into()).to_lowercase(),
        user: env("SMTP_USER"),
        password: env("SMTP_PASSWORD"),
        from,
    });
    let sms = match (env("TWILIO_ACCOUNT_SID"), env("TWILIO_AUTH_TOKEN"), env("TWILIO_FROM"), env("SMS_WEBHOOK_URL")) {
        (Some(sid), Some(token), Some(from), _) => Some(Sms::Twilio { sid, token, from }),
        (_, _, _, Some(url)) => Some(Sms::Webhook { url, token: env("SMS_WEBHOOK_TOKEN") }),
        _ => None,
    };
    let whatsapp = match (env("TWILIO_ACCOUNT_SID"), env("TWILIO_AUTH_TOKEN"), env("TWILIO_WHATSAPP_FROM")) {
        (Some(sid), Some(token), Some(from)) => Some((sid, token, from)),
        _ => None,
    };
    Channels { smtp, sms, telegram: env("TELEGRAM_BOT_TOKEN"), whatsapp, base_url: env("ARGUS_PUBLIC_URL").unwrap_or_default() }
}

pub async fn send_email_pdf(c: &Smtp, to: &str, subject: &str, body: &str, file: &str, pdf: Vec<u8>) -> Result<(), String> {
    use lettre::message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart};
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
    let from: Mailbox = c.from.parse().map_err(|_| "SMTP_FROM invalide".to_string())?;
    let to: Mailbox = to.parse().map_err(|_| "adresse invalide".to_string())?;
    let part = MultiPart::mixed().singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body(body.to_string())).singlepart(Attachment::new(file.to_string()).body(pdf, ContentType::parse("application/pdf").unwrap()));
    let msg = Message::builder().from(from).to(to).subject(subject).multipart(part).map_err(|e| e.to_string())?;
    let builder = match c.security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&c.host).map_err(|e| e.to_string())?,
        "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&c.host),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&c.host).map_err(|e| e.to_string())?,
    };
    let mut builder = builder.port(c.port).timeout(Some(std::time::Duration::from_secs(30)));
    if let (Some(u), Some(p)) = (&c.user, &c.password) {
        builder = builder.credentials(Credentials::new(u.clone(), p.clone()));
    }
    builder.build().send(msg).await.map(|_| ()).map_err(|e| format!("SMTP : {e}"))
}

pub async fn send_email(c: &Smtp, to: &str, subject: &str, body: &str) -> Result<(), String> {
    use lettre::message::{header::ContentType, Mailbox};
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
    let from: Mailbox = c.from.parse().map_err(|_| "SMTP_FROM invalide".to_string())?;
    let to: Mailbox = to.parse().map_err(|_| "adresse invalide".to_string())?;
    let msg = Message::builder().from(from).to(to).subject(subject).header(ContentType::TEXT_PLAIN).body(body.to_string()).map_err(|e| e.to_string())?;
    let builder = match c.security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&c.host).map_err(|e| e.to_string())?,
        "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&c.host),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&c.host).map_err(|e| e.to_string())?,
    };
    let mut builder = builder.port(c.port).timeout(Some(std::time::Duration::from_secs(20)));
    if let (Some(u), Some(p)) = (&c.user, &c.password) {
        builder = builder.credentials(Credentials::new(u.clone(), p.clone()));
    }
    builder.build().send(msg).await.map(|_| ()).map_err(|e| format!("SMTP : {e}"))
}

/// Telegram Bot API `sendMessage`. The base address can be overridden (TELEGRAM_API_BASE) to test against a local stub.
pub async fn send_telegram(http: &reqwest::Client, token: &str, chat: &str, text: &str) -> Result<(), String> {
    let base = env("TELEGRAM_API_BASE").unwrap_or_else(|| "https://api.telegram.org".into());
    match http.post(format!("{base}/bot{token}/sendMessage")).json(&serde_json::json!({ "chat_id": chat, "text": text, "disable_web_page_preview": true })).send().await {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(format!("Telegram : HTTP {}", r.status())),
        Err(e) => Err(format!("Telegram : {}", e.without_url())),
    }
}

/// WhatsApp through Twilio: same API as SMS with `whatsapp:` addresses.
pub async fn send_whatsapp(http: &reqwest::Client, c: &(String, String, String), to: &str, text: &str) -> Result<(), String> {
    let base = env("TWILIO_API_BASE").unwrap_or_else(|| "https://api.twilio.com".into());
    let from = if c.2.starts_with("whatsapp:") { c.2.clone() } else { format!("whatsapp:{}", c.2) };
    match http.post(format!("{base}/2010-04-01/Accounts/{}/Messages.json", c.0)).basic_auth(&c.0, Some(&c.1)).form(&[("To", format!("whatsapp:{to}")), ("From", from), ("Body", text.to_string())]).send().await {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(format!("WhatsApp : HTTP {}", r.status())),
        Err(e) => Err(format!("WhatsApp : {}", e.without_url())),
    }
}

/// Telegram chat identifiers: a number (user, group, channel) or @channelname.
pub fn valid_chat(a: &str) -> bool {
    let digits = a.strip_prefix('-').unwrap_or(a);
    (!digits.is_empty() && digits.len() <= 20 && digits.chars().all(|c| c.is_ascii_digit()))
        || (a.starts_with('@') && a.len() >= 6 && a.len() <= 33 && a[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// One alert to one recipient, whatever the channel.
pub async fn deliver(ch: &Channels, http: &reqwest::Client, kind: &str, addr: &str, subject: &str, body: &str, short: &str) -> Result<(), String> {
    match kind {
        "email" => match &ch.smtp {
            Some(s) => send_email(s, addr, subject, body).await,
            None => Err("e-mail non configuré (SMTP_HOST, SMTP_FROM)".into()),
        },
        "sms" => match &ch.sms {
            Some(s) => send_sms(http, s, addr, short).await,
            None => Err("SMS non configuré (TWILIO_* ou SMS_WEBHOOK_URL)".into()),
        },
        "telegram" => match &ch.telegram {
            Some(t) => send_telegram(http, t, addr, &format!("{subject}\n{short}\n{}", ch.base_url)).await,
            None => Err("Telegram non configuré (TELEGRAM_BOT_TOKEN)".into()),
        },
        "whatsapp" => match &ch.whatsapp {
            Some(w) => send_whatsapp(http, w, addr, short).await,
            None => Err("WhatsApp non configuré (TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN, TWILIO_WHATSAPP_FROM)".into()),
        },
        _ => Err("type de destinataire inconnu".into()),
    }
}

pub async fn send_sms(http: &reqwest::Client, c: &Sms, to: &str, text: &str) -> Result<(), String> {
    let resp = match c {
        Sms::Twilio { sid, token, from } => {
            http.post(format!("https://api.twilio.com/2010-04-01/Accounts/{sid}/Messages.json"))
                .basic_auth(sid, Some(token))
                .form(&[("To", to), ("From", from.as_str()), ("Body", text)])
                .send()
                .await
        }
        Sms::Webhook { url, token } => {
            let mut r = http.post(url).json(&serde_json::json!({ "to": to, "message": text }));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r.send().await
        }
    };
    match resp {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(format!("SMS : HTTP {}", r.status())),
        Err(e) => Err(format!("SMS : {}", e.without_url())),
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub alerts: usize,
    pub sent: usize,
    pub errors: Vec<String>,
}

/// Evaluates and sends. Nothing is recorded as sent unless at least one delivery worked, so a
/// failed attempt is retried at the next cycle.
pub async fn run(db: &Mutex<Connection>, http: &reqwest::Client) -> Outcome {
    let ch = channels();
    let mut out = Outcome::default();
    let (due, rcpts) = {
        let c = db.lock().unwrap();
        (due(&c, &ch.base_url).unwrap_or_default(), recipients(&c))
    };
    for d in due {
        let targets: Vec<&Recipient> = rcpts.iter().filter(|r| r.min_rank <= d.rank).collect();
        if targets.is_empty() {
            continue;
        }
        let mut delivered = 0;
        for r in targets {
            let res = deliver(&ch, http, &r.kind, &r.address, &d.subject, &d.body, &d.sms).await;
            match res {
                Ok(()) => delivered += 1,
                Err(e) => out.errors.push(format!("{} {} : {e}", r.kind, mask(&r.address))),
            }
        }
        let c = db.lock().unwrap();
        if delivered > 0 {
            let _ = c.execute("INSERT INTO alert_log(narrative_id,rank,ts) VALUES (?1,?2,?3)", params![d.narrative_id, d.rank, db::now()]);
            db::audit(&c, "système", "alerte envoyée", &format!("récit {} · niveau {} · {delivered} envoi(s)", d.narrative_id, d.rank));
            out.alerts += 1;
            out.sent += delivered;
        }
    }
    out
}

/// Addresses are masked in logs and errors.
pub fn mask(a: &str) -> String {
    if let Some((l, d)) = a.split_once('@') {
        format!("{}***@{d}", l.chars().next().unwrap_or('*'))
    } else {
        let n = a.chars().count();
        format!("{}***{}", a.chars().take(4).collect::<String>(), a.chars().skip(n.saturating_sub(2)).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ranks() {
        assert_eq!(rank(&json!({"propagating": true, "risk": "faible"})), 3);
        assert_eq!(rank(&json!({"propagating": false, "risk": "élevé"})), 2);
        assert_eq!(rank(&json!({"propagating": false, "risk": "faible"})), 0);
    }

    #[test]
    fn validators() {
        assert!(valid_email("analyste@mindef.cm") && !valid_email("a@b") && !valid_email("a b@c.cm") && !valid_email("x@y.cm,z@y.cm"));
        assert!(valid_phone("+237612345678") && !valid_phone("0612345678") && !valid_phone("+23"));
        assert_eq!(mask("analyste@mindef.cm"), "a***@mindef.cm");
    }

    #[test]
    fn sms_is_short_and_has_no_markup() {
        let n = json!({"label": "x".repeat(300), "propagating": true, "risk": "élevé", "volume24": 12, "last_hour": 9, "sources": 4});
        let (subject, body, sms) = compose(&n, "https://argus.exemple.cm");
        assert!(subject.chars().count() < 140 && sms.chars().count() < 200, "{}", sms.chars().count());
        assert!(body.contains("analyste doit qualifier"));
    }

    #[test]
    fn fires_once_then_only_on_escalation() {
        let conn = crate::db::open(":memory:").unwrap();
        let now = db::now();
        for i in 0..8 {
            conn.execute(
                "INSERT INTO posts(url,title,summary,source,platform,published,fetched) VALUES (?1,?2,'',?3,'presse',?4,?4)",
                params![format!("u{i}"), "Fausse vidéo d'attaque de caserne à Bamenda : la rumeur circule", format!("S{}", i % 5), now - 60 * (3 + i * 4)],
            )
            .unwrap();
        }
        narrative::assign_pending(&conn, &Default::default()).unwrap();
        let first = due(&conn, "").unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].rank, 3);
        conn.execute("INSERT INTO alert_log(narrative_id,rank,ts) VALUES (?1,3,?2)", params![first[0].narrative_id, now]).unwrap();
        assert!(due(&conn, "").unwrap().is_empty(), "no repeat while already at the top level");
        conn.execute("UPDATE alert_log SET ts=?1", params![now - 13 * 3600]).unwrap();
        assert_eq!(due(&conn, "").unwrap().len(), 1, "alerts again after 12 h of silence");
        conn.execute("UPDATE narratives SET status='faux'", []).unwrap();
        assert!(due(&conn, "").unwrap().is_empty(), "a qualified narrative is handled by a human");
    }
}
