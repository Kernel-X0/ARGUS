//! F1 collection from official or public feeds only: Google News RSS, GDELT, configured RSS feeds.
//! No page scraping, no private content, no author names kept.

use crate::{db, narrative, nlp};
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::sync::Mutex;

pub struct NewPost {
    pub url: String,
    pub title: String,
    pub summary: String,
    pub source: String,
    pub platform: &'static str,
    pub published: i64,
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("ARGUS/0.1 (veille de contenus publics)")
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .expect("http client")
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn parse_feed(bytes: &[u8], default_source: &str, platform: &'static str) -> Vec<NewPost> {
    let Ok(feed) = feed_rs::parser::parse(bytes) else { return Vec::new() };
    let mut out = Vec::new();
    for e in feed.entries {
        let Some(url) = e.links.first().map(|l| l.href.clone()) else { continue };
        let raw_title = e.title.map(|t| t.content).unwrap_or_default();
        let title = nlp::strip_html(&raw_title);
        if title.is_empty() {
            continue;
        }
        // Google News titles end with " - Publisher".
        let (title, source) = match (platform, title.rsplit_once(" - ")) {
            ("presse", Some((t, s))) if s.len() < 60 => (t.trim().to_string(), s.trim().to_string()),
            _ => (title, default_source.to_string()),
        };
        let summary = e
            .summary
            .map(|s| s.content)
            .or_else(|| e.content.and_then(|c| c.body))
            .map(|s| nlp::strip_html(&s))
            .unwrap_or_default();
        let published = e.published.or(e.updated).map(|d| d.timestamp()).unwrap_or_else(db::now);
        out.push(NewPost { url, title, summary: summary.chars().take(600).collect(), source, platform, published });
    }
    out
}

pub fn parse_gdelt(body: &str) -> Vec<NewPost> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let mut out = Vec::new();
    for a in v["articles"].as_array().into_iter().flatten() {
        let (Some(url), Some(title)) = (a["url"].as_str(), a["title"].as_str()) else { continue };
        let published = a["seendate"]
            .as_str()
            .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%SZ").ok())
            .map(|d| d.and_utc().timestamp())
            .unwrap_or_else(db::now);
        out.push(NewPost {
            url: url.to_string(),
            title: nlp::strip_html(title),
            summary: String::new(),
            source: a["domain"].as_str().unwrap_or("gdelt").to_string(),
            platform: "presse",
            published,
        });
    }
    out
}

fn store(conn: &Connection, posts: Vec<NewPost>) -> usize {
    let now = db::now();
    let oldest = now - 7 * 86_400;
    let mut added = 0;
    for p in posts {
        if p.published < oldest || p.published > now + 3600 {
            continue;
        }
        let region = nlp::region(&format!("{} {}", p.title, p.summary));
        let r = conn.execute(
            "INSERT OR IGNORE INTO posts(url,title,summary,source,platform,region,published,fetched) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![p.url, p.title, p.summary, p.source, p.platform, region, p.published, now],
        );
        added += r.unwrap_or(0);
    }
    added
}

#[derive(Debug, Default)]
pub struct Report {
    pub fetched: usize,
    pub added: usize,
    pub grouped: usize,
    pub errors: Vec<String>,
}

/// One full cycle. The database lock is never held across a network call.
pub async fn run_cycle(db: &Mutex<Connection>, http: &reqwest::Client) -> Report {
    let mut rep = Report::default();
    let (keywords, feeds): (Vec<String>, Vec<(String, String)>) = {
        let c = db.lock().unwrap();
        let k = c
            .prepare("SELECT term FROM keywords WHERE active=1")
            .and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        let f = c
            .prepare("SELECT name, url FROM sources WHERE active=1")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        (k, f)
    };
    let mut jobs: Vec<(String, String, &'static str, bool)> = Vec::new(); // (label, url, platform, is_gdelt)
    for k in &keywords {
        let q = encode(k);
        jobs.push((format!("Google Actualités « {k} »"), format!("https://news.google.com/rss/search?q={q}%20when%3A7d&hl=fr&gl=FR&ceid=FR:fr"), "presse", false));
        jobs.push((format!("GDELT « {k} »"), format!("https://api.gdeltproject.org/api/v2/doc/doc?query=%22{q}%22&mode=artlist&maxrecords=50&timespan=7d&format=json"), "presse", true));
    }
    for (name, url) in feeds {
        jobs.push((name, url, "rss", false));
    }
    for (label, url, platform, gdelt) in jobs {
        let mut res = http.get(&url).send().await;
        if gdelt && matches!(&res, Ok(r) if r.status().as_u16() == 429) {
            // GDELT limits each client to one request per 5 s; wait out a refusal once.
            tokio::time::sleep(std::time::Duration::from_secs(12)).await;
            res = http.get(&url).send().await;
        }
        let body = match res {
            Ok(r) if r.status().is_success() => r.bytes().await.ok(),
            Ok(r) => {
                rep.errors.push(format!("{label} : HTTP {}", r.status()));
                None
            }
            Err(e) => {
                rep.errors.push(format!("{label} : {}", e.without_url()));
                None
            }
        };
        if let Some(bytes) = body {
            let posts = if gdelt { parse_gdelt(&String::from_utf8_lossy(&bytes)) } else { parse_feed(&bytes, &label, platform) };
            rep.fetched += posts.len();
            rep.added += store(&db.lock().unwrap(), posts);
        }
        if gdelt {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await; // GDELT asks for one request per 5 s
        }
    }
    let ignore: HashSet<String> = keywords.iter().flat_map(|k| nlp::tokens(k)).collect();
    let c = db.lock().unwrap();
    rep.grouped = narrative::assign_pending(&c, &ignore).unwrap_or(0);
    let _ = db::purge_old(&c);
    db::audit(&c, "système", "collecte", &format!("{} lues, {} nouvelles, {} regroupées, {} erreurs", rep.fetched, rep.added, rep.grouped, rep.errors.len()));
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_news_titles_give_publisher() {
        let xml = br#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title>
          <item><title>Attaque &amp; rumeurs - Cameroon Tribune</title><link>https://x.test/a</link><pubDate>Fri, 19 Dec 2026 10:00:00 GMT</pubDate><description>&lt;p&gt;Texte&lt;/p&gt;</description></item>
        </channel></rss>"#;
        let p = parse_feed(xml, "GN", "presse");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].source, "Cameroon Tribune");
        assert_eq!(p[0].title, "Attaque & rumeurs");
        assert_eq!(p[0].summary, "Texte");
    }

    #[test]
    fn gdelt_json() {
        let j = r#"{"articles":[{"url":"https://a.test/1","title":"Un titre","seendate":"20261219T101500Z","domain":"a.test"}]}"#;
        let p = parse_gdelt(j);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].source, "a.test");
        assert!(parse_gdelt("<html>rate limited</html>").is_empty());
    }

    #[test]
    fn urls_are_encoded() {
        assert_eq!(encode("armée BIR"), "arm%C3%A9e%20BIR");
    }
}
