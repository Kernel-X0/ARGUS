//! Language and vision models, local or in the cloud, configured in the interface.
//!
//! Two protocols cover nearly everything: "openai" (the chat-completions API spoken by OpenAI, Ollama, LM Studio,
//! llama.cpp, vLLM, Mistral, Groq, OpenRouter…) and "anthropic" (the Messages API). A local model never leaves the
//! machine; a cloud one receives only the text or image of the item being analysed, and only when an analyst clicks.

use crate::settings;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    /// "openai" or "anthropic"
    pub kind: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub vision: bool,
}

pub fn providers() -> Vec<Provider> {
    settings::get("ai_providers").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// The provider chosen for text ("text") or images ("vision"); by default the first one that can.
pub fn active(role: &str) -> Option<Provider> {
    let all = providers();
    let chosen = settings::get(if role == "vision" { "ai_vision" } else { "ai_text" });
    chosen
        .and_then(|id| all.iter().find(|p| p.id == id).cloned())
        .or_else(|| all.iter().find(|p| role != "vision" || p.vision).cloned())
        .filter(|p| role != "vision" || p.vision)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent("ARGUS/0.1").timeout(std::time::Duration::from_secs(180)).build().expect("http client")
}

fn clip(s: &str) -> String {
    s.chars().take(300).collect()
}

pub fn is_local(p: &Provider) -> bool {
    let u = p.base_url.to_lowercase();
    ["localhost", "127.", "192.168.", "10.", "[::1]", "host.docker.internal"].iter().any(|m| u.contains(&format!("//{m}")) || (m.ends_with('.') && u.contains(&format!("//{m}"))))
}

/// One question to one model. `image` = (mime type, bytes).
pub async fn complete(p: &Provider, system: &str, user: &str, image: Option<(&str, &[u8])>) -> Result<String, String> {
    use data_encoding::BASE64;
    let base = p.base_url.trim_end_matches('/');
    let http = client();
    let (url, body, anth) = if p.kind == "anthropic" {
        let mut content = vec![serde_json::json!({ "type": "text", "text": user })];
        if let Some((mime, bytes)) = image {
            content.insert(0, serde_json::json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": BASE64.encode(bytes) } }));
        }
        (format!("{base}/v1/messages"), serde_json::json!({ "model": p.model, "max_tokens": 1500, "system": system, "messages": [{ "role": "user", "content": content }] }), true)
    } else {
        let mut content = vec![serde_json::json!({ "type": "text", "text": user })];
        if let Some((mime, bytes)) = image {
            content.push(serde_json::json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{}", BASE64.encode(bytes)) } }));
        }
        let user_msg = if image.is_some() { serde_json::json!({ "role": "user", "content": content }) } else { serde_json::json!({ "role": "user", "content": user }) };
        (format!("{base}/chat/completions"), serde_json::json!({ "model": p.model, "temperature": 0.2, "max_tokens": 1500, "messages": [{ "role": "system", "content": system }, user_msg] }), false)
    };
    let mut req = http.post(url).json(&body);
    if anth {
        req = req.header("x-api-key", &p.api_key).header("anthropic-version", "2023-06-01");
    } else if !p.api_key.is_empty() {
        req = req.bearer_auth(&p.api_key);
    }
    let resp = req.send().await.map_err(|e| format!("{} injoignable : {}", p.name, e.without_url()))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["error"]["message"].as_str().map(String::from).or_else(|| v["error"].as_str().map(String::from))).unwrap_or_else(|| clip(&text));
        return Err(format!("{} : HTTP {} — {}", p.name, status.as_u16(), clip(&detail)));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| format!("{} : réponse illisible", p.name))?;
    let out = if anth {
        v["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("")).unwrap_or_default()
    } else {
        v["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string()
    };
    if out.trim().is_empty() {
        return Err(format!("{} : réponse vide (modèle « {} » correct ?)", p.name, p.model));
    }
    Ok(out.trim().to_string())
}

/// Models offered by the server (so the user picks from a list instead of typing a name).
pub async fn models(p: &Provider) -> Result<Vec<String>, String> {
    let base = p.base_url.trim_end_matches('/');
    let http = client();
    let mut req = http.get(if p.kind == "anthropic" { format!("{base}/v1/models") } else { format!("{base}/models") });
    if p.kind == "anthropic" {
        req = req.header("x-api-key", &p.api_key).header("anthropic-version", "2023-06-01");
    } else if !p.api_key.is_empty() {
        req = req.bearer_auth(&p.api_key);
    }
    let resp = req.send().await.map_err(|e| format!("{} injoignable : {}", p.name, e.without_url()))?;
    if !resp.status().is_success() {
        return Err(format!("{} : HTTP {}", p.name, resp.status().as_u16()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|_| "réponse illisible".to_string())?;
    let mut out: Vec<String> = v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)).collect();
    out.sort();
    Ok(out)
}

pub const SYSTEM: &str = "Tu es un analyste de veille informationnelle pour un état-major. Tu réponds en français, de façon factuelle et concise. \
Tu ne dis jamais qu'une information est fausse sans preuve dans les éléments fournis : tu distingues ce qui est établi, ce qui est affirmé sans source et ce qui est invraisemblable. \
Tu indiques ton degré d'incertitude. Tu n'inventes aucun fait, aucune source ni aucune citation.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_servers_are_recognised() {
        let mk = |u: &str| Provider { id: "a".into(), name: "a".into(), kind: "openai".into(), base_url: u.into(), model: "m".into(), api_key: String::new(), vision: false };
        assert!(is_local(&mk("http://localhost:11434/v1")));
        assert!(is_local(&mk("http://192.168.1.20:1234/v1")));
        assert!(!is_local(&mk("https://api.openai.com/v1")));
    }
}
