//! Settings edited in the interface instead of a `.env` file.
//!
//! Values live in the database; secrets (passwords, tokens, API keys) are sealed with ChaCha20-Poly1305 under a key
//! kept in `argus.key` beside the database (created on first start, readable by its owner only). The interface never
//! receives a secret back: it only learns that one is set. An environment variable still works as a fallback, so
//! existing installations keep running; a value saved in the interface wins.

use chacha20poly1305::{aead::{Aead, KeyInit}, ChaCha20Poly1305, Nonce};
use rand::RngCore;
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    /// "text" | "password" | "bool" | "select"
    pub kind: &'static str,
    pub help: &'static str,
    pub options: &'static [&'static str],
}

const F: fn(&'static str, &'static str, &'static str, &'static str, &'static str) -> Field = |key, label, group, kind, help| Field { key, label, group, kind, help, options: &[] };

pub fn fields() -> Vec<Field> {
    vec![
        F("SMTP_HOST", "Serveur d’envoi", "email", "text", "Par exemple smtp.gmail.com ou smtp.office365.com"),
        F("SMTP_PORT", "Port", "email", "text", "587 (le plus courant) ou 465"),
        Field { key: "SMTP_SECURITY", label: "Chiffrement", group: "email", kind: "select", help: "starttls pour le port 587, tls pour le port 465", options: &["starttls", "tls", "none"] },
        F("SMTP_USER", "Identifiant", "email", "text", "Souvent votre adresse e-mail"),
        F("SMTP_PASSWORD", "Mot de passe", "email", "password", "Pour Gmail : un mot de passe d’application, pas votre mot de passe habituel"),
        F("SMTP_FROM", "Adresse d’expédition", "email", "text", "Ce qui s’affiche comme expéditeur, par exemple ARGUS <alertes@exemple.org>"),
        F("TWILIO_ACCOUNT_SID", "Identifiant de compte Twilio", "sms", "text", "Commence par AC. Sert aux SMS et à WhatsApp"),
        F("TWILIO_AUTH_TOKEN", "Jeton Twilio", "sms", "password", ""),
        F("TWILIO_FROM", "Numéro d’envoi des SMS", "sms", "text", "Au format international : +1…"),
        F("TWILIO_WHATSAPP_FROM", "Expéditeur WhatsApp", "sms", "text", "L’expéditeur WhatsApp approuvé par Twilio"),
        F("SMS_WEBHOOK_URL", "Ou passerelle SMS locale (adresse)", "sms", "text", "Pour un opérateur local : ARGUS lui envoie un message JSON"),
        F("SMS_WEBHOOK_TOKEN", "Jeton de la passerelle SMS", "sms", "password", ""),
        F("TELEGRAM_BOT_TOKEN", "Jeton du robot Telegram", "social", "password", "Obtenu auprès de @BotFather. Sert à lire des canaux et à envoyer des alertes"),
        F("YOUTUBE_API_KEY", "Clé API YouTube", "social", "password", "Obtenue dans la console Google Cloud (API YouTube Data v3)"),
        F("ARGUS_INGEST_TOKEN", "Jeton d’entrée des publications", "social", "password", "Autorise un fournisseur de données à envoyer des publications (16 caractères au moins)"),
        F("ARGUS_SHOW_ACCOUNTS", "Afficher signatures et noms de comptes", "general", "bool", "Désactivé : les comptes sociaux restent des pseudonymes irréversibles et les signatures ne sont pas conservées"),
        F("ARGUS_PUBLIC_URL", "Adresse publique d’ARGUS", "general", "text", "Insérée dans les alertes pour ouvrir le récit, par exemple https://argus.exemple.org"),
    ]
}

pub const GROUPS: &[(&str, &str)] = &[
    ("email", "E-mail"),
    ("sms", "SMS et WhatsApp"),
    ("social", "Réseaux sociaux et entrées"),
    ("general", "Général"),
];

struct State {
    key: [u8; 32],
    cache: RwLock<HashMap<String, String>>,
}

static STATE: OnceLock<State> = OnceLock::new();

fn state() -> &'static State {
    STATE.get_or_init(|| State { key: random_key(), cache: RwLock::new(HashMap::new()) })
}

fn random_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut k);
    k
}

/// Loads (or creates) the key file next to the database, then every saved setting.
pub fn init(db_path: &str, conn: &Connection) {
    let key = if db_path == ":memory:" {
        random_key()
    } else {
        let path = std::path::Path::new(db_path).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("argus.key");
        match std::fs::read(&path).ok().filter(|b| b.len() == 32) {
            Some(b) => b.try_into().unwrap(),
            None => {
                let k = random_key();
                if std::fs::write(&path, k).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                    }
                }
                k
            }
        }
    };
    // `STATE` is set once per process; tests may call init again with the key already chosen.
    let _ = STATE.set(State { key, cache: RwLock::new(HashMap::new()) });
    reload(conn);
}

pub fn key_bytes() -> [u8; 32] {
    state().key
}

pub fn seal(plain: &[u8]) -> Vec<u8> {
    let c = ChaCha20Poly1305::new((&state().key).into());
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let mut out = nonce.to_vec();
    out.extend(c.encrypt(Nonce::from_slice(&nonce), plain).unwrap_or_default());
    out
}

pub fn unseal(blob: &[u8]) -> Option<Vec<u8>> {
    if blob.len() < 13 {
        return None;
    }
    ChaCha20Poly1305::new((&state().key).into()).decrypt(Nonce::from_slice(&blob[..12]), &blob[12..]).ok()
}

fn is_secret(key: &str) -> bool {
    key == "ai_providers" || fields().iter().any(|f| f.key == key && f.kind == "password")
}

pub fn reload(conn: &Connection) {
    let mut map = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT key,value,secret FROM settings") {
        for (k, v, s) in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).into_iter().flatten().flatten() {
            let val = if s == 1 { data_encoding::HEXLOWER.decode(v.as_bytes()).ok().and_then(|b| unseal(&b)).and_then(|b| String::from_utf8(b).ok()) } else { Some(v) };
            if let Some(val) = val {
                map.insert(k, val);
            }
        }
    }
    *state().cache.write().unwrap() = map;
}

/// A value saved in the interface, else the environment variable of the same name.
pub fn get(key: &str) -> Option<String> {
    let saved = state().cache.read().unwrap().get(key).cloned();
    saved.or_else(|| std::env::var(key).ok()).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Where the effective value comes from: "réglage", "environnement" or "".
pub fn origin(key: &str) -> &'static str {
    if state().cache.read().unwrap().get(key).map_or(false, |v| !v.trim().is_empty()) {
        "réglage"
    } else if std::env::var(key).map_or(false, |v| !v.trim().is_empty()) {
        "environnement"
    } else {
        ""
    }
}

pub fn set(conn: &Connection, key: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        let _ = conn.execute("DELETE FROM settings WHERE key=?1", params![key]);
    } else if is_secret(key) {
        let _ = conn.execute("INSERT INTO settings(key,value,secret) VALUES (?1,?2,1) ON CONFLICT(key) DO UPDATE SET value=?2, secret=1", params![key, data_encoding::HEXLOWER.encode(&seal(value.as_bytes()))]);
    } else {
        let _ = conn.execute("INSERT INTO settings(key,value,secret) VALUES (?1,?2,0) ON CONFLICT(key) DO UPDATE SET value=?2, secret=0", params![key, value]);
    }
    reload(conn);
}

pub fn flag(key: &str) -> bool {
    get(key).map_or(false, |v| matches!(v.as_str(), "1" | "true" | "oui" | "on"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_sealed_at_rest_and_saved_values_beat_the_environment() {
        let c = crate::db::open(":memory:").unwrap();
        init(":memory:", &c);
        std::env::set_var("SMTP_HOST", "depuis-env");
        assert_eq!(get("SMTP_HOST").as_deref(), Some("depuis-env"));
        assert_eq!(origin("SMTP_HOST"), "environnement");
        set(&c, "SMTP_HOST", "depuis-interface");
        assert_eq!(get("SMTP_HOST").as_deref(), Some("depuis-interface"));
        set(&c, "SMTP_PASSWORD", "mot-de-passe-secret");
        let stored: String = c.query_row("SELECT value FROM settings WHERE key='SMTP_PASSWORD'", [], |r| r.get(0)).unwrap();
        assert!(!stored.contains("secret") && stored.len() > 40);
        assert_eq!(get("SMTP_PASSWORD").as_deref(), Some("mot-de-passe-secret"));
        set(&c, "SMTP_HOST", "");
        assert_eq!(get("SMTP_HOST").as_deref(), Some("depuis-env"));
        let blob = seal(b"abc");
        assert_eq!(unseal(&blob).as_deref(), Some(&b"abc"[..]));
        let mut bad = blob.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(unseal(&bad).is_none());
    }
}
