//! F2 grouping into narratives and F3 propagation detection.

use crate::{db, embed, nlp};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// A post joins a narrative when its vocabulary is at least this close to it.
pub const JOIN_THRESHOLD: f32 = 0.42;
const WINDOW_HOURS: i64 = 72;

/// With embeddings, a post joins a narrative when the meaning is close (cosine of the vectors),
/// or when it is moderately close and the vocabulary confirms it. Thresholds were set on a small
/// labelled set (tools/regroupement-eval.tsv) and favour precision: a wrong merge would inflate
/// a narrative and could trigger a false alert.
pub const EMB_JOIN: f32 = 0.70;
pub const EMB_ASSIST: f32 = 0.58;
pub const LEX_ASSIST: f32 = 0.35;

/// `emb`: cosine between the post and the narrative centre, when both have a vector.
pub fn joins(lex: f32, emb: Option<f32>) -> bool {
    match emb {
        Some(e) => e >= EMB_JOIN || (e >= EMB_ASSIST && lex >= LEX_ASSIST),
        None => lex >= JOIN_THRESHOLD,
    }
}

struct Cand {
    id: i64,
    lex: nlp::Vector,
    emb: Option<Vec<f32>>,
    n: i64,
}

/// Groups every post that has no narrative yet. Returns how many were placed.
pub fn assign_pending(conn: &Connection, ignore: &HashSet<String>) -> anyhow::Result<usize> {
    let cutoff = db::now() - WINDOW_HOURS * 3600;
    let mut recent: Vec<Cand> = {
        let mut st = conn.prepare("SELECT id, vec, emb, emb_n FROM narratives WHERE updated >= ?1")?;
        let rows = st.query_map(params![cutoff], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<Vec<u8>>>(2)?, r.get::<_, i64>(3)?)))?;
        rows.filter_map(|r| r.ok())
            .map(|(id, v, e, n)| Cand { id, lex: serde_json::from_str(&v).unwrap_or_default(), emb: e.and_then(|b| embed::from_blob(&b)), n })
            .collect()
    };
    // Narratives created before embeddings existed get their centre from the vectors of their posts.
    for c in recent.iter_mut().filter(|c| c.emb.is_none()) {
        let mut st = conn.prepare("SELECT emb FROM posts WHERE narrative_id=?1 AND emb IS NOT NULL")?;
        let vs: Vec<Vec<f32>> = st.query_map(params![c.id], |r| r.get::<_, Vec<u8>>(0))?.flatten().filter_map(|b| embed::from_blob(&b)).collect();
        if let Some(first) = vs.first() {
            let mut centre = first.clone();
            for (i, v) in vs.iter().enumerate().skip(1) {
                centre = embed::fold(&centre, i as i64, v);
            }
            c.n = vs.len() as i64;
            c.emb = Some(centre);
        }
    }
    let pending: Vec<(i64, String, String, i64, Option<Vec<u8>>)> = {
        let mut st = conn.prepare("SELECT id, title, summary, published, emb FROM posts WHERE narrative_id IS NULL ORDER BY published")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let mut placed = 0;
    for (pid, title, summary, published, blob) in pending {
        let v = nlp::vector(&title, &summary, ignore);
        let pe = blob.and_then(|b| embed::from_blob(&b));
        let best = recent
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let lex = nlp::cosine(&v, &c.lex);
                let emb = pe.as_ref().zip(c.emb.as_ref()).map(|(a, b)| embed::cos(a, b));
                joins(lex, emb).then(|| (i, emb.unwrap_or(lex)))
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let nid = match best {
            Some((i, _)) => {
                nlp::merge(&mut recent[i].lex, &v, 60);
                if let Some(e) = &pe {
                    recent[i].emb = Some(match &recent[i].emb {
                        Some(c) => embed::fold(c, recent[i].n, e),
                        None => e.clone(),
                    });
                    recent[i].n += 1;
                }
                let c = &recent[i];
                conn.execute(
                    "UPDATE narratives SET vec=?1, emb=?2, emb_n=?3, updated=MAX(updated,?4) WHERE id=?5",
                    params![serde_json::to_string(&c.lex)?, c.emb.as_ref().map(|e| embed::to_blob(e)), c.n, published, c.id],
                )?;
                c.id
            }
            None => {
                conn.execute(
                    "INSERT INTO narratives(label,vec,emb,emb_n,created,updated) VALUES (?1,?2,?3,?4,?5,?5)",
                    params![title, serde_json::to_string(&v)?, pe.as_ref().map(|e| embed::to_blob(e)), pe.is_some() as i64, published],
                )?;
                let id = conn.last_insert_rowid();
                recent.push(Cand { id, lex: v, emb: pe.clone(), n: pe.is_some() as i64 });
                id
            }
        };
        conn.execute("UPDATE posts SET narrative_id=?1 WHERE id=?2", params![nid, pid])?;
        placed += 1;
    }
    Ok(placed)
}

/// Dissolves the narratives nobody has qualified yet and groups their posts again. Qualified
/// narratives, and what an analyst wrote about them, are never touched.
pub fn regroup(conn: &Connection, ignore: &HashSet<String>) -> anyhow::Result<(usize, usize)> {
    let loose: i64 = conn.query_row("SELECT COUNT(*) FROM narratives WHERE status IS NULL", [], |r| r.get(0))?;
    conn.execute("UPDATE posts SET narrative_id=NULL WHERE narrative_id IN (SELECT id FROM narratives WHERE status IS NULL)", [])?;
    conn.execute("DELETE FROM narratives WHERE status IS NULL", [])?;
    let placed = assign_pending(conn, ignore)?;
    Ok((loose as usize, placed))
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
/// Coordinated relay: at least 3 different outlets publishing a near-identical headline within an hour.
/// `posts` = (source, published, title). Returns the strongest burst found.
pub fn coordination(posts: &[(String, i64, String)]) -> Option<serde_json::Value> {
    let vecs: Vec<_> = posts.iter().map(|p| crate::nlp::vector(&p.2, "", &Default::default())).collect();
    let mut order: Vec<usize> = (0..posts.len()).collect();
    order.sort_by_key(|i| posts[*i].1);
    let mut best: Option<(usize, i64, f32)> = None;
    for (a, &i) in order.iter().enumerate() {
        let mut srcs = std::collections::HashSet::new();
        let (mut last, mut sim_sum, mut k) = (posts[i].1, 0f32, 0f32);
        srcs.insert(posts[i].0.as_str());
        for &j in &order[a + 1..] {
            if posts[j].1 - posts[i].1 > 3600 {
                break;
            }
            let sim = crate::nlp::cosine(&vecs[i], &vecs[j]);
            if sim >= 0.8 && srcs.insert(posts[j].0.as_str()) {
                last = posts[j].1;
                sim_sum += sim;
                k += 1.0;
            }
        }
        if srcs.len() >= 3 && best.map_or(true, |b| srcs.len() > b.0) {
            best = Some((srcs.len(), last - posts[i].1, if k > 0.0 { sim_sum / k } else { 1.0 }));
        }
    }
    best.map(|(n, span, sim)| serde_json::json!({ "sources": n, "span_min": (span as f64 / 60.0).round() as i64, "similarity": (sim * 100.0).round() as i64 }))
}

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
mod coord_tests {
    use super::coordination;

    #[test]
    fn three_outlets_in_an_hour_is_a_burst_but_a_slow_story_is_not() {
        let t = "Le gouvernement annonce la fermeture de la frontière avec le Tchad dès demain";
        let burst = vec![("A".to_string(), 1000, t.to_string()), ("B".to_string(), 1300, t.to_string()), ("C".to_string(), 1900, format!("{t} !"))];
        assert_eq!(coordination(&burst).unwrap()["sources"], 3);
        let slow = vec![("A".to_string(), 1000, t.to_string()), ("B".to_string(), 90_000, t.to_string()), ("C".to_string(), 190_000, t.to_string())];
        assert!(coordination(&slow).is_none());
        let other = vec![("A".to_string(), 1000, t.to_string()), ("B".to_string(), 1100, "Football : le match a été reporté".to_string()), ("C".to_string(), 1200, "Météo : fortes pluies à Douala".to_string())];
        assert!(coordination(&other).is_none());
    }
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

    fn unit(i: usize, mix: Option<(usize, f32)>) -> Vec<f32> {
        let mut v = vec![0.0; embed::DIM];
        v[i] = 1.0;
        if let Some((j, w)) = mix {
            v[j] = w;
        }
        embed::normalise(v)
    }

    #[test]
    fn meaning_beats_vocabulary_when_vectors_exist() {
        assert!(joins(0.0, Some(0.9)), "close meaning, no shared word");
        assert!(!joins(0.8, Some(0.2)), "same words, different meaning");
        assert!(joins(0.5, Some(0.62)) && !joins(0.1, Some(0.62)), "moderate: vocabulary must confirm");
        assert!(joins(0.5, None) && !joins(0.3, None), "no vectors: the lexical rule applies");
    }

    #[test]
    fn groups_by_embedding_and_keeps_centres() {
        let conn = crate::db::open(":memory:").unwrap();
        let now = db::now();
        let add = |url: &str, title: &str, e: Vec<f32>| {
            conn.execute("INSERT INTO posts(url,title,summary,source,platform,published,fetched,emb) VALUES (?1,?2,'','S','presse',?3,?3,?4)", params![url, title, now - 60, embed::to_blob(&e)]).unwrap();
        };
        // a and b share no word but their vectors are close; c shares words with a but is far away
        add("a", "Soldats tués dans une embuscade", unit(0, None));
        add("b", "Deux militaires morts lors d'une attaque", unit(0, Some((1, 0.3))));
        add("c", "Soldats tués dans un accident de la route", unit(5, None));
        let ign: HashSet<String> = HashSet::new();
        assert_eq!(assign_pending(&conn, &ign).unwrap(), 3);
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM narratives", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        let same: i64 = conn.query_row("SELECT COUNT(DISTINCT narrative_id) FROM posts WHERE url IN ('a','b')", [], |r| r.get(0)).unwrap();
        assert_eq!(same, 1);
        let centre_n: i64 = conn.query_row("SELECT MAX(emb_n) FROM narratives", [], |r| r.get(0)).unwrap();
        assert_eq!(centre_n, 2);
    }

    #[test]
    fn regroup_spares_qualified_narratives() {
        let conn = crate::db::open(":memory:").unwrap();
        let now = db::now();
        for (u, t) in [("a", "Fausse vidéo de caserne à Bamenda"), ("b", "Vidéo de caserne à Bamenda : c'est faux")] {
            conn.execute("INSERT INTO posts(url,title,summary,source,platform,published,fetched) VALUES (?1,?2,'','S','presse',?3,?3)", params![u, t, now - 60]).unwrap();
        }
        let ign: HashSet<String> = HashSet::new();
        assign_pending(&conn, &ign).unwrap();
        conn.execute("UPDATE narratives SET status='faux', note='vu'", []).unwrap();
        conn.execute("INSERT INTO posts(url,title,summary,source,platform,published,fetched) VALUES ('c','Autre sujet sans rapport','','S','presse',?1,?1)", params![now]).unwrap();
        assign_pending(&conn, &ign).unwrap();
        let (dissolved, placed) = regroup(&conn, &ign).unwrap();
        assert_eq!((dissolved, placed), (1, 1));
        let kept: i64 = conn.query_row("SELECT COUNT(*) FROM narratives WHERE status='faux' AND note='vu'", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
    }
}
