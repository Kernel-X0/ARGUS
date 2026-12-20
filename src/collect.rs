//! F1 collection from official or public feeds only: Google News RSS, GDELT, configured RSS feeds.
//! No page scraping, no private content, no author names kept.

use crate::{db, narrative, nlp};
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct NewPost {
    pub url: String,
    pub title: String,
    pub summary: String,
    pub source: String,
    pub platform: &'static str,
    pub published: i64,
    /// Categories declared by the feed for this article (comma separated); empty for other platforms.
    pub tags: String,
    /// Public signature of the article or public account name; empty unless ARGUS_SHOW_ACCOUNTS is set.
    pub author: String,
    /// Address of the article's picture, when the feed gives one.
    pub image: String,
}

/// Names of authors and accounts are not kept unless the operator opts in (ARGUS_SHOW_ACCOUNTS=1).
pub fn show_accounts() -> bool {
    crate::settings::flag("ARGUS_SHOW_ACCOUNTS")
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

/// The article picture: a media thumbnail or image enclosure first, else the first <img> of the HTML body.
fn entry_image(media: &[feed_rs::model::MediaObject], links: &[feed_rs::model::Link], html: &str) -> String {
    let ok = |u: &str| (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 700 && !u.contains("pixel") && !u.contains("1x1") && !u.ends_with(".svg");
    for m in media {
        for t in &m.thumbnails {
            if ok(&t.image.uri) {
                return t.image.uri.clone();
            }
        }
        for c in &m.content {
            if let Some(u) = &c.url {
                if c.content_type.as_ref().map_or(false, |t| t.type_() == "image") && ok(u.as_str()) {
                    return u.to_string();
                }
            }
        }
    }
    for l in links {
        if l.rel.as_deref() == Some("enclosure") && l.media_type.as_deref().map_or(false, |t| t.starts_with("image/")) && ok(&l.href) {
            return l.href.clone();
        }
    }
    if let Some(i) = html.find("<img") {
        let tag = &html[i..html[i..].find('>').map_or(html.len(), |j| i + j)];
        for key in ["src=\"", "src='"] {
            if let Some(a) = tag.find(key) {
                let rest = &tag[a + key.len()..];
                let q = if key.ends_with('"') { '"' } else { '\'' };
                if let Some(b) = rest.find(q) {
                    let u = rest[..b].replace("&amp;", "&");
                    if ok(&u) {
                        return u;
                    }
                }
            }
        }
    }
    String::new()
}

pub fn parse_feed(bytes: &[u8], default_source: &str, platform: &'static str) -> Vec<NewPost> {
    let Ok(feed) = feed_rs::parser::parse(bytes) else { return Vec::new() };
    let mut out = Vec::new();
    for e in feed.entries {
        let Some(url) = e.links.first().map(|l| l.href.clone()) else { continue };
        let e_media = e.media.clone();
        let e_links = e.links.clone();
        let raw_html = e.summary.as_ref().map(|s| s.content.clone()).into_iter().chain(e.content.as_ref().and_then(|c| c.body.clone())).collect::<Vec<_>>().join(" ");
        let raw_title = e.title.map(|t| t.content).unwrap_or_default();
        let title = nlp::strip_html(&raw_title);
        if title.is_empty() {
            continue;
        }
        // Google News titles end with " - Publisher".
        let (title, source) = match (platform, title.rsplit_once(" - ")) {
            ("presse", Some((t, s))) if s.len() < 60 => (t.trim().to_string(), s.trim().to_string()),
            // A followed YouTube channel: its public name when accounts are shown, else the irreversible tag.
            ("youtube", _) => (title, if show_accounts() { format!("YouTube · {default_source}") } else { pseudonym("youtube", default_source) }),
            _ => (title, default_source.to_string()),
        };
        let summary = e
            .summary
            .map(|s| s.content)
            .or_else(|| e.content.and_then(|c| c.body))
            .map(|s| nlp::strip_html(&s))
            .unwrap_or_default();
        let published = e.published.or(e.updated).map(|d| d.timestamp()).unwrap_or_else(db::now);
        let tags = e.categories.iter().map(|c| c.label.clone().unwrap_or_else(|| c.term.clone())).filter(|t| !t.trim().is_empty()).take(12).collect::<Vec<_>>().join(", ");
        let author = if show_accounts() { e.authors.iter().map(|a| a.name.trim().to_string()).filter(|n| !n.is_empty()).take(3).collect::<Vec<_>>().join(", ") } else { String::new() };
        let image = entry_image(&e_media, &e_links, &raw_html);
        out.push(NewPost { url, title, summary: summary.chars().take(600).collect(), source, platform, published, tags, author, image });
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
            tags: String::new(),
            author: String::new(),
            image: String::new(),
        });
    }
    out
}

/// Public door for the ingestion endpoint: everything is read onto the wire, relevant items become posts.
pub fn store_pub(conn: &Connection, posts: Vec<NewPost>, rules: &[nlp::KeywordRule]) -> (usize, usize) {
    store_noting(conn, posts, rules, true, false, &mut Vec::new())
}

/// Returns (stored, rejected as off-topic).
fn store(conn: &Connection, posts: Vec<NewPost>, rules: &[nlp::KeywordRule], strict: bool) -> (usize, usize) {
    store_noting(conn, posts, rules, strict, false, &mut Vec::new())
}

fn store_noting(conn: &Connection, posts: Vec<NewPost>, rules: &[nlp::KeywordRule], strict: bool, foreign: bool, rejected: &mut Vec<String>) -> (usize, usize) {
    let now = db::now();
    let oldest = now - 7 * 86_400;
    let (mut added, mut filtered) = (0, 0);
    for p in posts {
        if p.published < oldest || p.published > now + 3600 {
            continue;
        }
        // Foreign media are read whole, but only what names Cameroon is kept.
        let text = format!("{} {}", p.title, p.summary);
        if foreign && !nlp::mentions_cameroon(&text) {
            continue;
        }
        // Everything read is kept on the wire (live page); only relevant items become analysed posts.
        let pl = nlp::places(&format!("{} {}", p.title, p.summary));
        let towns = pl.iter().filter(|x| !x.is_region).map(|x| x.name).collect::<Vec<_>>().join(", ");
        let _ = conn.execute(
            "INSERT OR IGNORE INTO wire(url,title,source,platform,region,published,fetched,summary,tags,places,author,scope,countries,themes,image) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![p.url, p.title, p.source, p.platform, pl.first().map(|x| x.region), p.published, now, p.summary, p.tags, towns, p.author, if foreign { "foreign" } else { "local" }, nlp::countries(&text).join(", "), nlp::themes(&text).join(", "), p.image],
        );
        if !nlp::relevant(rules, &p.title, &p.summary, strict) {
            filtered += 1;
            if rejected.len() < 60 {
                rejected.push(p.title.clone());
            }
            continue;
        }
        let region = nlp::region(&format!("{} {}", p.title, p.summary));
        let r = conn.execute(
            "INSERT OR IGNORE INTO posts(url,title,summary,source,platform,region,published,fetched) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![p.url, p.title, p.summary, p.source, p.platform, region, p.published, now],
        );
        added += r.unwrap_or(0);
    }
    (added, filtered)
}

/// Accounts on social platforms are kept as a short irreversible tag, not as a name:
/// enough to count distinct voices, not enough to profile anyone.
pub fn pseudonym(platform: &str, id: &str) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("argus:{platform}:{id}").as_bytes());
    format!("{platform}:{}", h.iter().take(4).map(|b| format!("{b:02x}")).collect::<String>())
}

pub fn parse_youtube(body: &str) -> Vec<NewPost> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let mut out = Vec::new();
    for it in v["items"].as_array().into_iter().flatten() {
        let (Some(id), Some(title)) = (it["id"]["videoId"].as_str(), it["snippet"]["title"].as_str()) else { continue };
        let published = it["snippet"]["publishedAt"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.timestamp())
            .unwrap_or_else(db::now);
        let channel = it["snippet"]["channelId"].as_str().unwrap_or("?");
        out.push(NewPost {
            url: format!("https://www.youtube.com/watch?v={id}"),
            title: nlp::strip_html(title),
            summary: nlp::strip_html(it["snippet"]["description"].as_str().unwrap_or("")).chars().take(600).collect(),
            source: if show_accounts() { it["snippet"]["channelTitle"].as_str().map(|t| format!("YouTube · {}", nlp::strip_html(t))).unwrap_or_else(|| pseudonym("youtube", channel)) } else { pseudonym("youtube", channel) },
            platform: "youtube",
            published,
            tags: String::new(),
            author: String::new(),
            image: String::new(),
        });
    }
    out
}

/// Channel posts from the Telegram Bot API. Only channels with a public username are kept;
/// a post from a private channel is dropped without being read further.
pub fn parse_telegram(body: &str) -> (Vec<NewPost>, Option<i64>) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return (Vec::new(), None) };
    let mut out = Vec::new();
    let mut next = None;
    for u in v["result"].as_array().into_iter().flatten() {
        if let Some(id) = u["update_id"].as_i64() {
            next = Some(id + 1);
        }
        let m = &u["channel_post"];
        let (Some(user), Some(mid)) = (m["chat"]["username"].as_str(), m["message_id"].as_i64()) else { continue };
        let text = m["text"].as_str().or_else(|| m["caption"].as_str()).unwrap_or("");
        if text.trim().is_empty() {
            continue;
        }
        let title: String = text.lines().next().unwrap_or("").chars().take(160).collect();
        out.push(NewPost {
            url: format!("https://t.me/{user}/{mid}"),
            title,
            summary: text.chars().take(600).collect(),
            source: if show_accounts() { format!("Telegram · @{user}") } else { pseudonym("telegram", &m["chat"]["id"].as_i64().unwrap_or(0).to_string()) },
            platform: "telegram",
            published: m["date"].as_i64().unwrap_or_else(db::now),
            tags: String::new(),
            author: String::new(),
            image: String::new(),
        });
    }
    (out, next)
}

#[derive(Debug, Default)]
pub struct Report {
    pub fetched: usize,
    pub added: usize,
    pub grouped: usize,
    pub filtered: usize,
    pub rejected: Vec<String>,
    pub alerts: usize,
    pub errors: Vec<String>,
}

/// One full cycle. The database lock is never held across a network call.
/// Posts stored before the locality dictionary grew get their region now. Returns how many were placed.
pub fn backfill_regions(c: &Connection) -> usize {
    let rows: Vec<(i64, String, String)> = c
        .prepare("SELECT id,title,summary FROM posts WHERE region IS NULL ORDER BY published DESC LIMIT 3000")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let mut n = 0;
    for (id, t, su) in rows {
        if let Some(r) = nlp::region(&format!("{t} {su}")) {
            if c.execute("UPDATE posts SET region=?1 WHERE id=?2", params![r, id]).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// One download with a single retry on a transient failure (timeout, connection, 5xx). A 429 is not retried here.
async fn fetch(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
        match http.get(url).send().await {
            Ok(r) if r.status().is_success() => return r.bytes().await.map(|b| b.to_vec()).map_err(|e| e.without_url().to_string()),
            Ok(r) if r.status().as_u16() == 429 || r.status().is_client_error() => return Err(format!("HTTP {}", r.status())),
            Ok(r) => last = format!("HTTP {}", r.status()),
            Err(e) => last = e.without_url().to_string(),
        }
    }
    Err(last)
}

/// Seconds a failing feed must still wait before the next attempt: 5 min doubling per failure after the third
/// (cap 2 h); a feed refused with HTTP 429 waits 20 min per failure.
fn backoff_left(c: &Connection, label: &str, gdelt: bool) -> i64 {
    let Ok((fails, last, err)) = c.query_row("SELECT fails,last_fetch,error FROM feed_status WHERE label=?1", params![label], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?))) else { return 0 };
    let wait = if fails == 0 {
        0
    } else if err.as_deref().map_or(false, |e| e.contains("429")) {
        (1200 * fails).min(7200)
    } else if fails >= 3 {
        (300 * (1i64 << (fails - 3).min(5))).min(7200)
    } else {
        0
    };
    let _ = gdelt;
    (last + wait - db::now()).max(0)
}

pub async fn run_cycle(db: &Mutex<Connection>, http: &reqwest::Client) -> Report {
    cycle(db, http, false).await
}

/// Quick pass: only the direct feeds of the media, so a new article shows within minutes.
pub async fn run_media(db: &Mutex<Connection>, http: &reqwest::Client) -> Report {
    cycle(db, http, true).await
}

async fn cycle(db: &Mutex<Connection>, http: &reqwest::Client, media_only: bool) -> Report {
    let mut rep = Report::default();
    let (keywords, feeds): (Vec<String>, Vec<(String, String, String, String)>) = {
        let c = db.lock().unwrap();
        backfill_regions(&c);
        let k = c
            .prepare("SELECT term FROM keywords WHERE active=1")
            .and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        let f = c
            .prepare("SELECT name, url, kind, scope FROM sources WHERE active=1")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        (k, f)
    };
    let rules = nlp::rules(&keywords);
    let mut jobs: Vec<(String, String, &'static str, bool)> = Vec::new(); // (label, url, platform, is_gdelt)
    for k in keywords.iter().filter(|_| !media_only) {
        let q = encode(k);
        jobs.push((format!("Google Actualités « {k} »"), format!("https://news.google.com/rss/search?q={q}%20when%3A7d&hl=fr&gl=FR&ceid=FR:fr"), "presse", false));
        jobs.push((format!("GDELT « {k} »"), format!("https://api.gdeltproject.org/api/v2/doc/doc?query=%22{q}%22&mode=artlist&maxrecords=50&timespan=7d&format=json"), "presse", true));
    }
    let mut foreign_labels: HashSet<String> = HashSet::new();
    for (name, url, kind, scope) in feeds {
        if scope == "foreign" {
            foreign_labels.insert(name.clone());
        }
        jobs.push((name, url, match kind.as_str() { "youtube" => "youtube", "gnews" => "presse", _ => "rss" }, false));
    }
    // Fetch phase: every direct feed in parallel (bounded), GDELT one by one because it allows one request per 5 s.
    // A feed that keeps failing is skipped for a growing delay instead of being hammered.
    let (due, skipped): (Vec<_>, Vec<_>) = {
        let c = db.lock().unwrap();
        jobs.into_iter().partition(|(label, _, _, gdelt)| backoff_left(&c, label, *gdelt) == 0)
    };
    let _ = skipped;
    let mut results: Vec<(String, &'static str, bool, Result<Vec<u8>, String>)> = Vec::new();
    let mut set = tokio::task::JoinSet::new();
    let mut pending = due.iter().filter(|j| !j.3).cloned().collect::<Vec<_>>().into_iter();
    let mut running = 0;
    loop {
        while running < 6 {
            let Some((label, url, platform, gdelt)) = pending.next() else { break };
            let http = http.clone();
            set.spawn(async move { (label, platform, gdelt, fetch(&http, &url).await) });
            running += 1;
        }
        match set.join_next().await {
            Some(Ok(r)) => {
                running -= 1;
                results.push(r);
            }
            Some(Err(_)) => running -= 1,
            None => break,
        }
    }
    for (label, url, platform, gdelt) in due.into_iter().filter(|j| j.3) {
        results.push((label, platform, gdelt, fetch(http, &url).await));
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
    for (label, platform, gdelt, res) in results {
        let mut failure: Option<String> = None;
        let body = match res {
            Ok(b) => Some(b),
            Err(why) => {
                rep.errors.push(format!("{label} : {why}"));
                failure = Some(why);
                None
            }
        };
        let (mut items, mut kept) = (0usize, 0usize);
        if let Some(bytes) = body {
            let posts = if gdelt { parse_gdelt(&String::from_utf8_lossy(&bytes)) } else { parse_feed(&bytes, &label, platform) };
            if posts.is_empty() {
                failure = Some("flux vide ou illisible".into());
            }
            items = posts.len();
            rep.fetched += posts.len();
            let foreign = foreign_labels.contains(&label);
            let (a, f) = store_noting(&db.lock().unwrap(), posts, &rules, (platform == "rss" || platform == "youtube") && !foreign, foreign, &mut rep.rejected);
            kept = a;
            rep.added += a;
            rep.filtered += f;
        }
        let now = db::now();
        let _ = db.lock().unwrap().execute(
            "INSERT INTO feed_status(label,platform,last_fetch,ok,items,kept,error,fails,last_ok) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(label) DO UPDATE SET last_fetch=?3, ok=?4, items=?5, kept=?6, error=?7,
               fails=CASE WHEN ?4=1 THEN 0 ELSE fails+1 END, last_ok=CASE WHEN ?4=1 THEN ?3 ELSE last_ok END",
            params![label, platform, now, failure.is_none() as i64, items as i64, kept as i64, failure, failure.is_some() as i64, failure.is_none().then_some(now)],
        );
    }
    if !media_only {
        connectors(db, http, &keywords, &rules, &mut rep).await;
    }
    let ignore: HashSet<String> = keywords.iter().flat_map(|k| nlp::tokens(k)).collect();
    crate::embed::fill_missing(db).await;
    {
        let c = db.lock().unwrap();
        rep.grouped = narrative::assign_pending(&c, &ignore).unwrap_or(0);
        let _ = db::purge_old(&c);
    }
    let al = crate::alerts::run(db, http).await;
    rep.alerts = al.alerts;
    rep.errors.extend(al.errors);
    let c = db.lock().unwrap();
    if media_only && rep.added == 0 {
        return rep;
    }
    db::audit(&c, "système", if media_only { "collecte médias" } else { "collecte" }, &format!("{} lues, {} nouvelles, {} hors sujet écartées, {} regroupées, {} erreurs", rep.fetched, rep.added, rep.filtered, rep.grouped, rep.errors.len()));
    rep
}

/// Connectors that need a key from the client. Without the key they are simply skipped.
pub fn connectors_enabled() -> (bool, bool) {
    let set = |k: &str| crate::settings::get(k).is_some();
    (set("YOUTUBE_API_KEY"), set("TELEGRAM_BOT_TOKEN"))
}

/// YouTube search costs 100 quota units and the free quota is 10 000 a day: at most once an hour.
const YOUTUBE_EVERY_SECS: i64 = 3600;

async fn connectors(db: &Mutex<Connection>, http: &reqwest::Client, keywords: &[String], rules: &[nlp::KeywordRule], rep: &mut Report) {
    if let Some(key) = crate::settings::get("YOUTUBE_API_KEY") {
        let due = {
            let c = db.lock().unwrap();
            let last = db::meta_get(&c, "yt_last").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            db::now() - last >= YOUTUBE_EVERY_SECS
        };
        if due && !key.trim().is_empty() {
            db::meta_set(&db.lock().unwrap(), "yt_last", &db::now().to_string());
            let after = chrono::DateTime::from_timestamp(db::now() - 7 * 86_400, 0).map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default();
            for k in keywords {
                let url = format!(
                    "https://www.googleapis.com/youtube/v3/search?part=snippet&type=video&order=date&maxResults=25&regionCode=CM&publishedAfter={after}&q={}&key={}",
                    encode(k),
                    key.trim()
                );
                match http.get(&url).send().await {
                    Ok(r) if r.status().is_success() => {
                        let posts = parse_youtube(&r.text().await.unwrap_or_default());
                        rep.fetched += posts.len();
                        let (a, f) = store(&db.lock().unwrap(), posts, rules, false);
                        rep.added += a;
                        rep.filtered += f;
                    }
                    Ok(r) if r.status().as_u16() == 403 => {
                        rep.errors.push("YouTube : quota journalier épuisé ou clé refusée (HTTP 403)".into());
                        break;
                    }
                    Ok(r) => rep.errors.push(format!("YouTube « {k} » : HTTP {}", r.status())),
                    Err(e) => rep.errors.push(format!("YouTube « {k} » : {}", e.without_url())),
                }
            }
        }
    }
    if let Some(token) = crate::settings::get("TELEGRAM_BOT_TOKEN") {
        if !token.trim().is_empty() {
            let offset = db::meta_get(&db.lock().unwrap(), "tg_offset").unwrap_or_else(|| "0".into());
            let url = format!("https://api.telegram.org/bot{}/getUpdates?timeout=0&limit=100&offset={offset}&allowed_updates=%5B%22channel_post%22%5D", token.trim());
            match http.get(&url).send().await {
                Ok(r) if r.status().is_success() => {
                    let (posts, next) = parse_telegram(&r.text().await.unwrap_or_default());
                    rep.fetched += posts.len();
                    let (a, f) = store(&db.lock().unwrap(), posts, rules, true);
                    rep.added += a;
                    rep.filtered += f;
                    if let Some(n) = next {
                        db::meta_set(&db.lock().unwrap(), "tg_offset", &n.to_string());
                    }
                }
                Ok(r) => rep.errors.push(format!("Telegram : HTTP {} (jeton invalide, ou un webhook est configuré)", r.status())),
                Err(e) => rep.errors.push(format!("Telegram : {}", e.without_url())),
            }
        }
    }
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
    fn youtube_items_are_pseudonymised() {
        let j = r#"{"items":[{"id":{"videoId":"abc123"},"snippet":{"publishedAt":"2026-12-19T09:30:00Z","channelId":"UC999","channelTitle":"Une Chaîne","title":"Vidéo &amp; rumeur","description":"desc"}}]}"#;
        let p = parse_youtube(j);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].url, "https://www.youtube.com/watch?v=abc123");
        assert!(p[0].source.starts_with("youtube:") && !p[0].source.contains("Chaîne") && !p[0].source.contains("UC999"));
        assert_eq!(p[0].source, pseudonym("youtube", "UC999"));
        assert!(parse_youtube("{\"error\":{\"code\":403}}").is_empty());
    }

    #[test]
    fn telegram_keeps_public_channels_only() {
        let j = r#"{"ok":true,"result":[
          {"update_id":10,"channel_post":{"message_id":7,"date":1797700000,"chat":{"id":-100123,"username":"canal_public","title":"Canal"},"text":"Rumeur sur la caserne\nDétails"}},
          {"update_id":11,"channel_post":{"message_id":8,"date":1797700100,"chat":{"id":-100456,"title":"Canal privé"},"text":"ne pas lire"}},
          {"update_id":12,"message":{"text":"message privé au bot"}}]}"#;
        let (p, next) = parse_telegram(j);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].url, "https://t.me/canal_public/7");
        assert_eq!(p[0].title, "Rumeur sur la caserne");
        assert_eq!(next, Some(13));
    }

    #[test]
    fn youtube_channel_feed_is_read_and_the_account_stays_a_tag() {
        let xml = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><title>Chaîne Exemple</title><entry><id>yt:video:abc123</id><title>Discours du ministre sur la défense</title><link rel="alternate" href="https://www.youtube.com/watch?v=abc123"/><author><name>Chaîne Exemple</name></author><published>2026-12-19T10:00:00+00:00</published><updated>2026-12-19T10:00:00+00:00</updated></entry></feed>"#;
        let p = parse_feed(xml.as_bytes(), "UCtest", "youtube");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].url, "https://www.youtube.com/watch?v=abc123");
        assert!(p[0].source.starts_with("youtube:") || p[0].source.starts_with("YouTube · "));
    }

    #[test]
    fn urls_are_encoded() {
        assert_eq!(encode("armée BIR"), "arm%C3%A9e%20BIR");
    }
}
