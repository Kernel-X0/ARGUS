//! F8 base of official refutations: searchable, and suggested when a similar narrative shows up.

use crate::nlp;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Minimum similarity for a suggestion. Lower than the grouping threshold: a suggestion is only
/// a hint for the analyst, who decides.
const SUGGEST_MIN: f32 = 0.22;

pub fn suggest(conn: &Connection, label: &str, limit: usize) -> Vec<Value> {
    let ign = HashSet::new();
    let target = nlp::vector(label, "", &ign);
    let mut scored: Vec<(f32, Value)> = conn
        .prepare("SELECT id,title,body,url,created FROM refutations")
        .and_then(|mut s| {
            s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, i64>(4)?)))
                .map(|r| r.flatten().collect::<Vec<_>>())
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, title, body, url, created)| {
            let sim = nlp::cosine(&target, &nlp::vector(&title, &body, &ign));
            (sim >= SUGGEST_MIN).then(|| (sim, json!({ "id": id, "title": title, "body": body, "url": url, "created": created, "similarity": (sim * 100.0).round() / 100.0 })))
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similar_narrative_gets_the_matching_refutation_only() {
        let c = crate::db::open(":memory:").unwrap();
        for (t, b) in [("Démenti : pas d'attaque de caserne à Bamenda", "La vidéo diffusée est ancienne."), ("Démenti : recrutement frauduleux au nom du Mindef", "Aucun concours n'est ouvert.")] {
            c.execute("INSERT INTO refutations(title,body,created_by,created) VALUES (?1,?2,'t',1)", rusqlite::params![t, b]).unwrap();
        }
        let s = suggest(&c, "Vidéo d'une attaque de caserne à Bamenda qui circule", 3);
        assert_eq!(s.len(), 1, "{s:?}");
        assert!(s[0]["title"].as_str().unwrap().contains("Bamenda"));
        assert!(suggest(&c, "Match de football Lions indomptables", 3).is_empty());
    }
}
