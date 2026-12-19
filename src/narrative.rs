//! F2 grouping into narratives and F3 propagation detection.

use crate::{db, nlp};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// A post joins a narrative when its vocabulary is at least this close to it.
pub const JOIN_THRESHOLD: f32 = 0.42;
const WINDOW_HOURS: i64 = 72;

/// Groups every post that has no narrative yet. Returns how many were placed.
pub fn assign_pending(conn: &Connection, ignore: &HashSet<String>) -> anyhow::Result<usize> {
    let cutoff = db::now() - WINDOW_HOURS * 3600;
    let mut recent: Vec<(i64, nlp::Vector)> = {
        let mut st = conn.prepare("SELECT id, vec FROM narratives WHERE updated >= ?1")?;
        let rows = st.query_map(params![cutoff], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.filter_map(|r| r.ok()).map(|(id, v)| (id, serde_json::from_str(&v).unwrap_or_default())).collect()
    };
    let pending: Vec<(i64, String, String, i64)> = {
        let mut st = conn.prepare("SELECT id, title, summary, published FROM posts WHERE narrative_id IS NULL ORDER BY published")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let mut placed = 0;
    for (pid, title, summary, published) in pending {
        let v = nlp::vector(&title, &summary, ignore);
        let best = recent
            .iter()
            .enumerate()
            .map(|(i, (_, nv))| (i, nlp::cosine(&v, nv)))
            .filter(|(_, c)| *c >= JOIN_THRESHOLD)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let nid = match best {
            Some((i, _)) => {
                nlp::merge(&mut recent[i].1, &v, 60);
                let id = recent[i].0;
                conn.execute("UPDATE narratives SET vec=?1, updated=MAX(updated,?2) WHERE id=?3", params![serde_json::to_string(&recent[i].1)?, published, id])?;
                id
            }
            None => {
                conn.execute(
                    "INSERT INTO narratives(label,vec,created,updated) VALUES (?1,?2,?3,?3)",
                    params![title, serde_json::to_string(&v)?, published],
                )?;
                let id = conn.last_insert_rowid();
                recent.push((id, v));
                id
            }
        };
        conn.execute("UPDATE posts SET narrative_id=?1 WHERE id=?2", params![nid, pid])?;
        placed += 1;
    }
    Ok(placed)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Risk {
    pub level: &'static str,
    pub propagating: bool,
    pub score: u32,
}

/// `last_hour`: posts in the last 60 min; `baseline`: average posts per hour over the 6 h before.
/// Shares and views are not available from public feeds, so the publication rate is the signal.
pub fn risk(volume24: i64, last_hour: i64, baseline: f64, sources: i64) -> Risk {
    let propagating = last_hour >= 3 && (last_hour as f64) >= 3.0 * baseline.max(0.5);
    let mut score = 0;
    score += match volume24 { v if v >= 10 => 2, v if v >= 4 => 1, _ => 0 };
    score += match sources { s if s >= 4 => 2, s if s >= 2 => 1, _ => 0 };
    if propagating {
        score += 3;
    } else if last_hour >= 2 && (last_hour as f64) > 1.5 * baseline {
        score += 1;
    }
    let level = if score >= 5 { "élevé" } else if score >= 3 { "moyen" } else { "faible" };
    Risk { level, propagating, score }
}

pub fn overview(conn: &Connection) -> anyhow::Result<Vec<Value>> {
    overview_window(conn, 86400)
}

/// Narratives with at least one post in the last `window` seconds. Risk is always judged on the
/// last hour against the previous hours, whatever the window shown.
pub fn overview_window(conn: &Connection, window: i64) -> anyhow::Result<Vec<Value>> {
    let now = db::now();
    let mut daily: HashMap<i64, [i64; 7]> = HashMap::new();
    {
        let mut st = conn.prepare(
            "SELECT narrative_id, (?1 - published)/86400 AS b, COUNT(*) FROM posts
             WHERE narrative_id IS NOT NULL AND published >= ?1 - 7*86400 GROUP BY narrative_id, b",
        )?;
        for (n, b, c) in st.query_map(params![now], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?.flatten() {
            if (0..7).contains(&b) {
                daily.entry(n).or_insert([0; 7])[6 - b as usize] += c;
            }
        }
    }
    let mut spark: HashMap<i64, [i64; 24]> = HashMap::new();
    {
        let mut st = conn.prepare(
            "SELECT narrative_id, (?1 - published)/3600 AS b, COUNT(*) FROM posts
             WHERE narrative_id IS NOT NULL AND published >= ?1 - 86400 GROUP BY narrative_id, b",
        )?;
        let rows = st.query_map(params![now], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
        for (n, b, c) in rows.flatten() {
            if (0..24).contains(&b) {
                spark.entry(n).or_insert([0; 24])[23 - b as usize] += c;
            }
        }
    }
    // Most cited region of each narrative inside the window, when at least one post names one.
    let mut top_region: HashMap<i64, (String, i64)> = HashMap::new();
    {
        let mut st = conn.prepare(
            "SELECT narrative_id, region, COUNT(*) FROM posts
             WHERE narrative_id IS NOT NULL AND region IS NOT NULL AND published >= ?1 - ?2 GROUP BY narrative_id, region",
        )?;
        for (n, r, c) in st.query_map(params![now, window], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.flatten() {
            if top_region.get(&n).map_or(true, |(_, best)| c > *best) {
                top_region.insert(n, (r, c));
            }
        }
    }
    let mut st = conn.prepare(
        "SELECT n.id, n.label, n.status, n.note, n.refutation_url, n.created, n.updated,
                COUNT(p.id),
                SUM(CASE WHEN p.published >= ?1 - 3600 THEN 1 ELSE 0 END),
                SUM(CASE WHEN p.published >= ?1 - 25200 AND p.published < ?1 - 3600 THEN 1 ELSE 0 END),
                COUNT(DISTINCT p.source)
         FROM narratives n JOIN posts p ON p.narrative_id = n.id
         WHERE p.published >= ?1 - ?2 GROUP BY n.id",
    )?;
    let rows = st.query_map(params![now, window], |r| {
        Ok((
            r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get::<_, i64>(7)?,
            r.get::<_, i64>(8)?, r.get::<_, i64>(9)?, r.get::<_, i64>(10)?,
        ))
    })?;
    let mut out: Vec<(u32, i64, Value)> = Vec::new();
    for (id, label, status, note, refutation, created, updated, vol, last, prior, sources) in rows.flatten() {
        let base = prior as f64 / 6.0;
        let rk = risk(vol, last, base, sources);
        out.push((
            rk.score,
            updated,
            json!({
                "id": id, "label": label, "status": status, "note": note, "refutation_url": refutation,
                "created": created, "updated": updated, "volume24": vol, "last_hour": last, "baseline": (base * 10.0).round() / 10.0,
                "sources": sources, "risk": rk.level, "score": rk.score, "propagating": rk.propagating,
                "spark": spark.get(&id).map(|a| a.to_vec()).unwrap_or_else(|| vec![0; 24]),
                "daily": daily.get(&id).map(|a| a.to_vec()).unwrap_or_else(|| vec![0; 7]),
                "volume": vol,
                "region": top_region.get(&id).map(|x| x.0.clone()),
            }),
        ));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    Ok(out.into_iter().map(|(_, _, v)| v).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_story_is_low() {
        assert_eq!(risk(2, 0, 0.0, 1).level, "faible");
    }

    #[test]
    fn explosion_is_flagged() {
        let r = risk(14, 8, 0.5, 5);
        assert!(r.propagating);
        assert_eq!(r.level, "élevé");
    }

    #[test]
    fn steady_high_volume_is_not_propagation() {
        let r = risk(24, 4, 4.0, 3);
        assert!(!r.propagating);
        assert_eq!(r.level, "moyen");
    }

    #[test]
    fn groups_posts_and_flags_spread() {
        let conn = crate::db::open(":memory:").unwrap();
        let now = db::now();
        let add = |url: &str, title: &str, age_min: i64, src: &str| {
            conn.execute(
                "INSERT INTO posts(url,title,summary,source,platform,published,fetched) VALUES (?1,?2,'',?3,'presse',?4,?4)",
                params![url, title, src, now - age_min * 60],
            )
            .unwrap();
        };
        add("u1", "Fausse vidéo d'une attaque de caserne à Bamenda", 5, "A");
        add("u2", "Attaque de caserne à Bamenda : la vidéo est fausse", 10, "B");
        add("u3", "Bamenda : vidéo d'attaque de caserne détournée", 20, "C");
        add("u4", "Le ministre inaugure un hôpital militaire à Garoua", 30, "A");
        let ign: HashSet<String> = HashSet::new();
        assert_eq!(assign_pending(&conn, &ign).unwrap(), 4);
        let ov = overview(&conn).unwrap();
        assert_eq!(ov.len(), 2, "{ov:?}");
        assert_eq!(ov[0]["volume24"], 3);
        assert_eq!(ov[0]["propagating"], true);
    }
}
