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

/// The picture bytes, from the disk cache or downloaded once (4 MB at most).
pub async fn load(http: &reqwest::Client, url: &str) -> Result<(&'static str, Vec<u8>), String> {
    if let Some(p) = cache_path(url) {
        if let Ok(b) = std::fs::read(&p) {
            if let Some(m) = sniff(&b) {
                return Ok((m, b));
            }
        }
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
    fn only_real_pictures_are_served() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff(b"<svg onload=alert(1)>"), None);
        assert_eq!(sniff(b"<html>"), None);
    }
}
