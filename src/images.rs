//! Pictures of the articles: shown through ARGUS (the analyst's browser never contacts the outlet), fingerprinted,
//! and compared so that a recycled or widely relayed picture is flagged.
//!
//! The fingerprint is a 64-bit difference hash: the picture is shrunk to 9×8 grey pixels and each bit says whether a
//! pixel is brighter than its right-hand neighbour. Two copies of a picture (re-compressed, resized, lightly cropped)
//! differ by a few bits; unrelated pictures by about thirty.

use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Hamming distance up to which two pictures count as the same.
pub const SAME: u32 = 6;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(db_path: &str) {
    let dir = std::path::Path::new(db_path).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("img");
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR.set(dir);
}

fn cache_path(url: &str) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    DIR.get().map(|d| d.join(data_encoding::HEXLOWER.encode(&Sha256::digest(url.as_bytes()))))
}

/// "image/jpeg" etc. from the first bytes; anything else (SVG, HTML, scripts) is refused.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Refuses addresses that point at the machine itself or a private network (a feed can contain anything).
pub fn public_url(u: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(u).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.trim_matches(|c| c == '[' || c == ']').to_lowercase();
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let bad = match ip {
            std::net::IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast(),
            std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unspecified() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
        };
        if bad {
            return None;
        }
    } else if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") || host.ends_with(".localhost") || !host.contains('.') {
        return None;
    }
    Some(url)
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || low.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = &tag[at + name.len()..];
        let rest_t = rest.trim_start();
        if before_ok && rest_t.starts_with('=') {
            let v = rest_t[1..].trim_start();
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let end = v[1..].find(q)?;
                return Some(v[1..1 + end].to_string());
            }
            return Some(v.split(|c: char| c.is_whitespace() || c == '>').next()?.to_string());
        }
        from = at + name.len();
    }
    None
}

/// The picture an article page declares for sharing (Open Graph or Twitter card), as an absolute address.
pub fn page_image(html: &str, base: &reqwest::Url) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    let low = html.to_lowercase();
    let mut pos = 0;
    while let Some(i) = low[pos..].find("<meta") {
        let start = pos + i;
        let end = low[start..].find('>').map_or(low.len(), |e| start + e);
        let tag = &html[start..end];
        pos = end.max(start + 5);
        let key = attr(tag, "property").or_else(|| attr(tag, "name")).unwrap_or_default().to_lowercase();
        let rank = match key.as_str() {
            "og:image" | "og:image:url" => 3,
            "og:image:secure_url" => 2,
            "twitter:image" | "twitter:image:src" => 1,
            _ => continue,
        };
        if let Some(c) = attr(tag, "content").map(|c| c.replace("&amp;", "&")).filter(|c| !c.trim().is_empty()) {
            if let Ok(abs) = base.join(c.trim()) {
                let a = abs.to_string();
                if !a.ends_with(".svg") && best.as_ref().map_or(true, |b| rank > b.0) {
                    best = Some((rank, a));
                }
            }
        }
    }
    best.map(|b| b.1).filter(|u| u.len() < 700)
}

/// Reads the pages of articles that came without a picture (a few per round, one request each, never Google redirects).
pub async fn enrich_pending(db: &Mutex<Connection>, http: &reqwest::Client, limit: usize) -> usize {
    let todo: Vec<String> = {
        let c = db.lock().unwrap();
        c.prepare("SELECT url FROM wire WHERE image='' AND image_tried=0 AND url NOT LIKE '%news.google.com%' AND scope<>'x' ORDER BY published DESC LIMIT ?1")
            .and_then(|mut st| st.query_map(params![limit as i64], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    let mut found = 0;
    for url in todo {
        let img = match public_url(&url) {
            Some(base) => fetch_page_image(http, &base).await,
            None => None,
        };
        {
            let c = db.lock().unwrap();
            let _ = c.execute("UPDATE wire SET image=?1, image_tried=1 WHERE url=?2", params![img.clone().unwrap_or_default(), url]);
        }
        if img.is_some() {
            found += 1;
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    found
}

async fn fetch_page_image(http: &reqwest::Client, base: &reqwest::Url) -> Option<String> {
    let mut resp = http.get(base.clone()).header("accept", "text/html").timeout(std::time::Duration::from_secs(8)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    // Only the head of the page is needed: stop after 300 KB.
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        buf.extend_from_slice(&chunk);
        if buf.len() > 300_000 || String::from_utf8_lossy(&buf).to_lowercase().contains("</head>") {
            break;
        }
    }
    let html = String::from_utf8_lossy(&buf).to_string();
    let img = page_image(&html, resp.url())?;
    public_url(&img).map(|u| u.to_string())
}

/// The picture bytes, from the disk cache or downloaded once (4 MB at most).
pub async fn load(http: &reqwest::Client, url: &str) -> Result<(&'static str, Vec<u8>), String> {
    if let Some(p) = cache_path(url) {
        if let Ok(b) = std::fs::read(&p) {
            if let Some(m) = sniff(&b) {
                return Ok((m, b));
            }
        }
    }
    if public_url(url).is_none() {
        return Err("adresse d'image refusée".into());
    }
    let mut resp = http.get(url).header("accept", "image/*").timeout(std::time::Duration::from_secs(12)).send().await.map_err(|e| e.without_url().to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.without_url().to_string())? {
        buf.extend_from_slice(&chunk);
        if buf.len() > MAX_BYTES {
            return Err("image trop lourde".into());
        }
    }
    let mime = sniff(&buf).ok_or_else(|| "format d'image non pris en charge".to_string())?;
    if let Some(p) = cache_path(url) {
        let _ = std::fs::write(p, &buf);
    }
    Ok((mime, buf))
}

pub fn dhash(bytes: &[u8]) -> Option<u64> {
    let img = image::load_from_memory(bytes).ok()?;
    let g = img.resize_exact(9, 8, image::imageops::FilterType::Triangle).to_luma8();
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h <<= 1;
            if g.get_pixel(x, y)[0] > g.get_pixel(x + 1, y)[0] {
                h |= 1;
            }
        }
    }
    Some(h)
}

/// Fingerprints the newest pictures not yet seen. A picture that cannot be read is recorded without a fingerprint so it is not retried.
pub async fn hash_pending(db: &Mutex<Connection>, http: &reqwest::Client, limit: usize) -> usize {
    let todo: Vec<String> = {
        let c = db.lock().unwrap();
        c.prepare("SELECT DISTINCT w.image FROM wire w WHERE w.image<>'' AND w.image NOT IN (SELECT url FROM images) ORDER BY w.published DESC LIMIT ?1")
            .and_then(|mut st| st.query_map(params![limit as i64], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    let mut done = 0;
    for url in todo {
        let h = match load(http, &url).await {
            Ok((_, b)) => tokio::task::spawn_blocking(move || dhash(&b)).await.ok().flatten(),
            Err(_) => None,
        };
        let _ = db.lock().unwrap().execute("INSERT OR IGNORE INTO images(url,phash,ts) VALUES (?1,?2,?3)", params![url, h.map(|x| x as i64), crate::db::now()]);
        done += 1;
    }
    done
}

/// Other articles carrying the same picture: (article url, title, source, published, distance).
pub fn same_picture(c: &Connection, image_url: &str, article_url: &str) -> Vec<(String, String, String, i64, u32)> {
    let Some(me) = c.query_row("SELECT phash FROM images WHERE url=?1", params![image_url], |r| r.get::<_, Option<i64>>(0)).ok().flatten() else { return Vec::new() };
    let all: Vec<(String, i64)> = c
        .prepare("SELECT url,phash FROM images WHERE phash IS NOT NULL")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let mut out = Vec::new();
    for (u, h) in all {
        let d = ((h ^ me) as u64).count_ones();
        if d <= SAME {
            if let Ok(mut st) = c.prepare("SELECT url,title,source,published FROM wire WHERE image=?1 AND url<>?2 ORDER BY published LIMIT 6") {
                for row in st.query_map(params![u, article_url], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))).into_iter().flatten().flatten() {
                    out.push((row.0, row.1, row.2, row.3, d));
                }
            }
        }
    }
    out.sort_by_key(|r| r.3);
    out.truncate(12);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(shift: u8, noise: u8) -> Vec<u8> {
        let img = image::RgbImage::from_fn(96, 64, |x, y| {
            let v = (((x * 3 + y * 2) % 200) as u8).saturating_add(shift).wrapping_add(if (x * 7 + y * 13) % 11 == 0 { noise } else { 0 });
            image::Rgb([v, v / 2, 255 - v])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_recompressed_copy_stays_close_and_a_different_picture_does_not() {
        let a = dhash(&picture(0, 0)).unwrap();
        let near = dhash(&picture(3, 4)).unwrap();
        assert!((a ^ near).count_ones() <= SAME, "{}", (a ^ near).count_ones());
        let other = image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([((x * y) % 251) as u8, (x % 7 * 30) as u8, (y * 5 % 255) as u8]));
        let mut out = std::io::Cursor::new(Vec::new());
        other.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let b = dhash(&out.into_inner()).unwrap();
        assert!((a ^ b).count_ones() > SAME + 8);
    }

    #[test]
    fn page_pictures_and_private_addresses() {
        let base = reqwest::Url::parse("https://www.exemple.cm/politique/article-1").unwrap();
        let html = r#"<html><head><meta name="twitter:image" content="/t.jpg"><meta content="/media/a.jpg?x=1&amp;y=2" property="og:image"><meta property="og:image:width" content="800"></head>"#;
        assert_eq!(page_image(html, &base).as_deref(), Some("https://www.exemple.cm/media/a.jpg?x=1&y=2"));
        assert_eq!(page_image("<head></head>", &base), None);
        assert!(public_url("http://127.0.0.1:8080/x").is_none() && public_url("http://192.168.1.5/a").is_none() && public_url("http://localhost/a").is_none() && public_url("file:///etc/passwd").is_none());
        assert!(public_url("https://www.rfi.fr/a").is_some());
    }

    #[test]
    fn only_real_pictures_are_served() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff(b"<svg onload=alert(1)>"), None);
        assert_eq!(sniff(b"<html>"), None);
    }
}
