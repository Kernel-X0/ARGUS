//! F9 weekly report: a PDF summary for the people who do not open the dashboard every day.

use crate::{db, pdf};
use chrono::{DateTime, Datelike, TimeZone, Utc};
use rusqlite::{params, Connection};

const INK: (f32, f32, f32) = (0.1, 0.14, 0.2);
const MUTED: (f32, f32, f32) = (0.4, 0.45, 0.52);

fn date(ts: i64) -> String {
    Utc.timestamp_opt(ts, 0).single().map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default()
}

fn q1(c: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> i64 {
    c.query_row(sql, p, |r| r.get::<_, i64>(0)).unwrap_or(0)
}

pub fn status_label(s: &str) -> &'static str {
    match s {
        "vrai" => "vrai",
        "faux" => "faux",
        "trompeur" => "trompeur",
        _ => "à vérifier",
    }
}

/// Builds the report for the `days` days that end now.
pub fn build(c: &Connection, days: i64) -> Vec<u8> {
    let now = db::now();
    let from = now - days * 86400;
    let prev = from - days * 86400;
    let mut d = pdf::Doc::new("ARGUS - document interne, diffusion restreinte");

    // header band
    d.rect(0.0, pdf::H - 92.0, pdf::W, 92.0, (0.02, 0.07, 0.13));
    d.rect(0.0, pdf::H - 94.0, pdf::W, 2.0, (0.0, 0.7, 0.95));
    d.text_at(pdf::MARGIN, pdf::H - 52.0, 26.0, true, (0.55, 0.9, 1.0), "ARGUS");
    d.text_at(pdf::MARGIN, pdf::H - 72.0, 11.0, false, (0.75, 0.85, 0.92), &format!("Rapport de veille des récits publics - du {} au {}", date(from), date(now)));
    d.y = pdf::H - 112.0;
    d.para(&format!("Édité le {}. Les chiffres portent sur les publications publiques collectées (presse, flux RSS, GDELT, YouTube et Telegram si activés).", date(now)), 9.0, false, MUTED, 0.0);

    // key figures
    let posts = q1(c, "SELECT COUNT(*) FROM posts WHERE published>=?1", &[&from]);
    let posts_prev = q1(c, "SELECT COUNT(*) FROM posts WHERE published>=?1 AND published<?2", &[&prev, &from]);
    let narr = q1(c, "SELECT COUNT(DISTINCT narrative_id) FROM posts WHERE published>=?1 AND narrative_id IS NOT NULL", &[&from]);
    let sources = q1(c, "SELECT COUNT(DISTINCT source) FROM posts WHERE published>=?1", &[&from]);
    let alerts = q1(c, "SELECT COUNT(*) FROM alert_log WHERE ts>=?1", &[&from]);
    let new_ref = q1(c, "SELECT COUNT(*) FROM refutations WHERE created>=?1", &[&from]);
    let trend = if posts_prev == 0 { "pas de période précédente comparable".to_string() } else { format!("{:+.0} % par rapport à la période précédente ({posts_prev})", (posts - posts_prev) as f64 * 100.0 / posts_prev as f64) };
    d.heading("Chiffres clés");
    d.para(&format!("Publications collectées : {posts} ({trend})"), 10.0, false, INK, 0.0);
    d.para(&format!("Récits actifs : {narr}, à partir de {sources} sources distinctes"), 10.0, false, INK, 0.0);
    d.para(&format!("Alertes envoyées : {alerts}"), 10.0, false, INK, 0.0);
    d.para(&format!("Démentis ajoutés à la base : {new_ref}"), 10.0, false, INK, 0.0);

    // per day
    d.heading("Activité par jour");
    let mut per_day: Vec<(String, i64)> = Vec::new();
    for i in (0..days.min(14)).rev() {
        let (a, b) = (now - (i + 1) * 86400, now - i * 86400);
        let label = Utc.timestamp_opt(b, 0).single().map(|t: DateTime<Utc>| format!("{:02}/{:02}", t.day(), t.month())).unwrap_or_default();
        per_day.push((label, q1(c, "SELECT COUNT(*) FROM posts WHERE published>=?1 AND published<?2", &[&a, &b])));
    }
    d.bars(&per_day, 50.0);

    // platform / region
    let group = |sql: &str| -> Vec<(String, i64)> {
        c.prepare(sql)
            .and_then(|mut s| s.query_map(params![from], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    d.heading("Répartition par plateforme");
    d.bars(&group("SELECT platform, COUNT(*) FROM posts WHERE published>=?1 GROUP BY platform ORDER BY 2 DESC LIMIT 8"), 90.0);
    let regions = group("SELECT region, COUNT(*) FROM posts WHERE published>=?1 AND region IS NOT NULL GROUP BY region ORDER BY 2 DESC LIMIT 10");
    d.heading("Régions citées");
    if regions.is_empty() {
        d.para("Aucune région identifiée dans les titres de la période.", 10.0, false, MUTED, 0.0);
    } else {
        d.bars(&regions, 90.0);
        d.para("La région est déduite des noms de régions et de villes cités dans le texte : c'est un indice, pas une localisation de l'auteur.", 8.5, false, MUTED, 0.0);
    }

    // narratives
    struct N {
        label: String,
        status: Option<String>,
        note: Option<String>,
        url: Option<String>,
        n: i64,
        src: i64,
        first: i64,
        last: i64,
    }
    let list: Vec<N> = c
        .prepare(
            "SELECT n.label,n.status,n.note,n.refutation_url,COUNT(p.id),COUNT(DISTINCT p.source),MIN(p.published),MAX(p.published)
             FROM narratives n JOIN posts p ON p.narrative_id=n.id WHERE p.published>=?1 GROUP BY n.id ORDER BY COUNT(p.id) DESC, COUNT(DISTINCT p.source) DESC LIMIT 12",
        )
        .and_then(|mut s| {
            s.query_map(params![from], |r| Ok(N { label: r.get(0)?, status: r.get(1)?, note: r.get(2)?, url: r.get(3)?, n: r.get(4)?, src: r.get(5)?, first: r.get(6)?, last: r.get(7)? }))
                .map(|r| r.flatten().collect())
        })
        .unwrap_or_default();
    d.heading("Principaux récits de la période");
    if list.is_empty() {
        d.para("Aucun récit sur la période. Vérifiez que la collecte tourne (onglet Sources).", 10.0, false, MUTED, 0.0);
    }
    for (i, n) in list.iter().enumerate() {
        d.room(60.0);
        d.gap(5.0);
        d.para(&format!("{}. {}", i + 1, n.label), 10.0, true, INK, 0.0);
        let st = n.status.as_deref().map(|s| format!("qualifié : {}", status_label(s))).unwrap_or_else(|| "non qualifié".into());
        d.para(&format!("{} publications, {} sources, du {} au {} - {st}", n.n, n.src, date(n.first), date(n.last)), 9.0, false, MUTED, 10.0);
        if let Some(note) = n.note.as_deref().filter(|s| !s.is_empty()) {
            d.para(&format!("Note de l'analyste : {note}"), 9.0, false, INK, 10.0);
        }
        if let Some(u) = n.url.as_deref().filter(|s| !s.is_empty()) {
            d.para(&format!("Communiqué officiel : {u}"), 9.0, false, INK, 10.0);
        }
    }

    // qualification summary
    let q = group_q(c, from);
    d.heading("Qualifications de la période");
    if q.is_empty() {
        d.para("Aucun récit qualifié sur la période.", 10.0, false, MUTED, 0.0);
    } else {
        d.bars(&q, 90.0);
    }
    let todo = q1(c, "SELECT COUNT(*) FROM narratives n WHERE n.status IS NULL AND EXISTS (SELECT 1 FROM posts p WHERE p.narrative_id=n.id AND p.published>=?1)", &[&from]);
    d.para(&format!("Récits actifs restant à qualifier : {todo}."), 10.0, true, INK, 0.0);

    // refutations added
    let refs: Vec<(String, String)> = c
        .prepare("SELECT title, COALESCE(url,'') FROM refutations WHERE created>=?1 ORDER BY created DESC LIMIT 15")
        .and_then(|mut s| s.query_map(params![from], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    d.heading("Démentis ajoutés à la base");
    if refs.is_empty() {
        d.para("Aucun nouveau démenti sur la période.", 10.0, false, MUTED, 0.0);
    }
    for (t, u) in refs {
        d.para(&format!("- {t}"), 10.0, false, INK, 0.0);
        if !u.is_empty() {
            d.para(&u, 8.5, false, MUTED, 12.0);
        }
    }

    d.heading("Limites de lecture");
    for s in [
        "Le regroupement en récits est lexical : deux publications très différentes dans leur formulation peuvent ne pas être rapprochées.",
        "La vitesse de propagation est mesurée par le rythme de publication des sources suivies ; les partages et réactions sur les réseaux ne sont pas comptés.",
        "Un volume élevé indique un sujet très repris, pas qu'il soit faux : seule la qualification d'un analyste fait foi.",
    ] {
        d.para(&format!("- {s}"), 9.0, false, MUTED, 0.0);
    }
    d.finish(&format!("ARGUS - rapport du {} au {}", date(from), date(now)))
}

fn group_q(c: &Connection, from: i64) -> Vec<(String, i64)> {
    c.prepare("SELECT status, COUNT(*) FROM narratives WHERE status IS NOT NULL AND qualified_at>=?1 GROUP BY status ORDER BY 2 DESC")
        .and_then(|mut s| s.query_map(params![from], |r| Ok((status_label(&r.get::<_, String>(0)?).to_string(), r.get::<_, i64>(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default()
}

pub fn file_name(ts: i64) -> String {
    format!("argus-rapport-{}.pdf", Utc.timestamp_opt(ts, 0).single().map(|d| d.format("%Y%m%d").to_string()).unwrap_or_default())
}

/// Called after each collection cycle: writes the weekly report once per 7 days.
pub fn weekly_if_due(c: &Connection, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let now = db::now();
    let last: i64 = db::meta_get(c, "report_last").and_then(|v| v.parse().ok()).unwrap_or(0);
    if last != 0 && now - last < 7 * 86400 {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(file_name(now));
    std::fs::write(&path, build(c, 7)).ok()?;
    db::meta_set(c, "report_last", &now.to_string());
    db::audit(c, "système", "rapport hebdomadaire", &file_name(now));
    Some(path)
}

/// The daily report is due once per day after 07:00 UTC.
pub fn daily_due(c: &Connection) -> bool {
    let now = db::now();
    let last: i64 = db::meta_get(c, "daily_last").and_then(|v| v.parse().ok()).unwrap_or(0);
    let today = now - now % 86400;
    now % 86400 >= 7 * 3600 && last < today
}

/// A plain-language summary of the last 24 hours, written from the data (no model involved), for the mail body.
pub fn digest_text(c: &Connection) -> String {
    let now = db::now();
    let since = now - 86400;
    let posts = q1(c, "SELECT COUNT(*) FROM wire WHERE published>=?1", &[&since]);
    let kept = q1(c, "SELECT COUNT(*) FROM posts WHERE published>=?1", &[&since]);
    let outlets = q1(c, "SELECT COUNT(DISTINCT source) FROM wire WHERE published>=?1", &[&since]);
    let mut out = format!("ARGUS — synthèse des dernières 24 heures\n\n{posts} articles lus sur {outlets} médias, dont {kept} retenus par l'analyse.\n");
    let top: Vec<(String, i64)> = c
        .prepare("SELECT n.label,COUNT(*) FROM posts p JOIN narratives n ON n.id=p.narrative_id WHERE p.published>=?1 GROUP BY n.id ORDER BY COUNT(*) DESC LIMIT 5")
        .and_then(|mut st| st.query_map(rusqlite::params![since], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    if top.is_empty() {
        out += "\nAucun récit actif sur la période.\n";
    } else {
        out += "\nRécits les plus actifs :\n";
        for (l, n) in top {
            out += &format!("- {l} ({n} publication{})\n", if n > 1 { "s" } else { "" });
        }
    }
    let regions: Vec<(String, i64)> = c
        .prepare("SELECT region,COUNT(*) FROM wire WHERE region IS NOT NULL AND published>=?1 GROUP BY region ORDER BY COUNT(*) DESC LIMIT 3")
        .and_then(|mut st| st.query_map(rusqlite::params![since], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    if !regions.is_empty() {
        out += &format!("\nRégions les plus citées : {}.\n", regions.iter().map(|(r, n)| format!("{r} ({n})")).collect::<Vec<_>>().join(", "));
    }
    let down = q1(c, "SELECT COUNT(*) FROM feed_status WHERE fails>=3", &[]);
    if down > 0 {
        out += &format!("\nAttention : {down} source(s) en panne.\n");
    }
    out + "\nLe rapport détaillé est en pièce jointe."
}

pub fn mark_daily(c: &Connection) {
    db::meta_set(c, "daily_last", &db::now().to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_database_still_gives_a_report() {
        let c = db::open(":memory:").unwrap();
        let pdf = build(&c, 7);
        assert!(pdf.starts_with(b"%PDF") && pdf.len() > 1500);
    }

    #[test]
    fn weekly_runs_once_per_week() {
        let c = db::open(":memory:").unwrap();
        let dir = std::env::temp_dir().join(format!("argus-rep-{}", std::process::id()));
        assert!(weekly_if_due(&c, &dir).is_some());
        assert!(weekly_if_due(&c, &dir).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
