//! Themes by meaning: each theme is described by a few typical sentences, embedded once with the model that is
//! already loaded; an article takes the theme(s) whose description it is closest to. It completes the keyword
//! rules of `nlp::themes`, which miss every article that does not use one of their words.

use crate::embed;
use rusqlite::{params, Connection};
use std::sync::{Mutex, OnceLock};

const PROTOTYPES: &[(&str, &[&str])] = &[
    ("Défense", &[
        "L'armée reçoit de nouveaux équipements militaires",
        "Le ministre de la Défense inspecte les troupes et les unités de la gendarmerie",
        "Des soldats du bataillon d'intervention rapide en opération",
        "The army and defence forces announce a military operation",
        "Recrutement, formation et promotion des officiers des forces armées",
    ]),
    ("Sécurité", &[
        "Une attaque de Boko Haram fait des morts dans l'Extrême-Nord",
        "Des séparatistes armés enlèvent des civils dans les régions anglophones",
        "Des hommes armés ont tué des habitants lors d'une attaque nocturne",
        "Gunmen attack a village and kill civilians in the north",
        "Banditisme, enlèvements et insécurité : la population vit dans la peur",
    ]),
    ("Politique", &[
        "Le président de la République signe un décret et nomme de nouveaux ministres",
        "Les partis d'opposition contestent la liste électorale et saisissent le Conseil constitutionnel",
        "Élections, campagne, candidats et résultats du scrutin",
        "Le parlement et le gouvernement débattent d'un projet de loi",
        "The ruling party and the opposition clash ahead of the vote",
        "Rejet de la candidature d'un opposant : contentieux pré-électoral devant le Conseil constitutionnel",
        "Listes de candidats aux municipales et aux législatives, invalidations et recours",
    ]),
    ("Économie", &[
        "Le budget de l'État, la dette et les accords avec le FMI",
        "Hausse des prix du carburant, des denrées et du coût de la vie",
        "Investissements, entreprises, banques et exportations de cacao et de pétrole",
        "The economy grows as exports and investment rise",
        "Chômage, emploi, marché du travail et pouvoir d'achat des ménages",
        "Les banques augmentent leurs crédits, leurs garanties et l'épargne régionale",
        "Une agence de notation évalue la dette de l'État ; entreprises, privatisation et rachat de sociétés",
        "Télécoms, agro-industrie, sucre, coton et plateformes numériques : l'activité des entreprises",
    ]),
    ("Santé", &[
        "Une épidémie de choléra touche plusieurs districts de santé",
        "Les hôpitaux manquent de médicaments et de personnel soignant",
        "Campagne de vaccination contre le paludisme et la rougeole",
        "Health ministry warns of a new outbreak and urges vaccination",
    ]),
    ("Sport", &[
        "Les Lions Indomptables remportent le match de qualification",
        "Championnat de football, transferts de joueurs et résultats de la journée",
        "L'équipe nationale à la Coupe d'Afrique des nations et au Mondial",
        "Athlétisme, basketball, boxe et jeux olympiques : médailles nationales",
        "The national football team coach announces the squad",
    ]),
    ("Société", &[
        "La rentrée scolaire, les enseignants et les examens du baccalauréat",
        "Un tribunal juge une affaire de détournement de fonds publics",
        "Grève des transporteurs et des enseignants, revendications sociales",
        "Faits divers : accident, incendie, meurtre et arrestation à Douala",
        "Culture, musique, cinéma, religion et vie des communautés",
        "Décès d'une personnalité, nécrologie, hommage et obsèques",
        "Fêtes de fin d'année, traditions, patrimoine et chefferies",
    ]),
    ("Infrastructures et climat", &[
        "Des inondations et des glissements de terrain font des victimes et des sans-abri",
        "Construction d'une route, d'un pont, d'un barrage ou d'un port",
        "Coupures d'électricité et d'eau potable dans la ville",
        "Climate change, floods and drought threaten harvests",
    ]),
    ("Diplomatie", &[
        "Le chef de l'État reçoit l'ambassadeur lors d'une visite officielle",
        "Accord de coopération signé entre deux pays partenaires",
        "Sommet de l'Union africaine, des Nations unies et sanctions internationales",
        "Foreign minister meets counterparts to discuss bilateral relations",
    ]),
];

/// A theme is kept when its similarity reaches `MIN` and stays within `MARGIN` of the best one.
pub const MIN: f32 = 0.13;
pub const MARGIN: f32 = 0.04;

static PROTOS: OnceLock<Vec<(&'static str, Vec<f32>)>> = OnceLock::new();

/// One vector per typical sentence (not one averaged vector per theme: an average of varied sentences is a blur
/// that is mildly close to everything, and the broadest themes would attract every article).
fn protos(e: &embed::Embedder) -> &'static Vec<(&'static str, Vec<f32>)> {
    PROTOS.get_or_init(|| {
        let mut out = Vec::new();
        for (name, sents) in PROTOTYPES {
            let texts: Vec<String> = sents.iter().map(|s| s.to_string()).collect();
            for v in e.embed(&texts).unwrap_or_default() {
                out.push((*name, v));
            }
        }
        out
    })
}

/// Best similarity of an article to each theme (its best-matching sentence).
pub fn scores(e: &embed::Embedder, v: &[f32]) -> Vec<(&'static str, f32)> {
    let mut best: std::collections::BTreeMap<&'static str, f32> = Default::default();
    for (n, p) in protos(e) {
        let s = embed::cos(v, p);
        let slot = best.entry(n).or_insert(f32::MIN);
        if s > *slot {
            *slot = s;
        }
    }
    best.into_iter().collect()
}

/// Mean score of each theme over a sample of articles. Some themes are described with broad, everyday words and
/// are mildly close to everything: what counts is how much *above its own average* an article scores.
pub type Means = std::collections::BTreeMap<&'static str, f32>;

pub fn means(all: &[Vec<(&'static str, f32)>]) -> Means {
    let mut m: Means = Default::default();
    for sc in all {
        for (t, s) in sc {
            *m.entry(t).or_default() += s / all.len().max(1) as f32;
        }
    }
    m
}

/// Themes of an article, best first (two at most): above-average score of at least `MIN`, within `MARGIN` of the best.
pub fn pick(sc: &[(&'static str, f32)], mu: &Means) -> Vec<(&'static str, f32)> {
    let mut adj: Vec<(&'static str, f32)> = sc.iter().map(|(t, s)| (*t, s - mu.get(t).copied().unwrap_or(0.0))).collect();
    adj.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(b.0)));
    let top = adj.first().map_or(0.0, |x| x.1);
    adj.into_iter().filter(|(_, s)| *s >= MIN && *s >= top - MARGIN).take(2).collect()
}

static MU: OnceLock<Means> = OnceLock::new();

/// Averages kept in the database after the first round, so that later rounds of a few articles use the same scale.
fn load_means(c: &Connection, e: &embed::Embedder) -> &'static Means {
    MU.get_or_init(|| {
        if let Some(j) = crate::db::meta_get(c, "themes_mu_v1") {
            if let Ok(m) = serde_json::from_str::<std::collections::BTreeMap<String, f32>>(&j) {
                let known: Vec<&'static str> = PROTOTYPES.iter().map(|p| p.0).collect();
                let m: Means = known.into_iter().filter_map(|k| m.get(k).map(|v| (k, *v))).collect();
                if m.len() == PROTOTYPES.len() {
                    return m;
                }
            }
        }
        let rows: Vec<(String, String)> = c
            .prepare("SELECT title,summary FROM wire ORDER BY published DESC LIMIT 400")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        let texts: Vec<String> = rows.iter().map(|r| embed::post_text(&r.0, &r.1)).collect();
        let vs = e.embed(&texts).unwrap_or_default();
        let sc: Vec<_> = vs.iter().map(|v| scores(e, v)).collect();
        let m = means(&sc);
        if sc.len() >= 100 {
            let _ = crate::db::meta_set(c, "themes_mu_v1", &serde_json::to_string(&m).unwrap_or_default());
        }
        m
    })
}

/// Keyword themes first, then the semantic ones, without duplicates, three at most.
pub fn merge(keyword: &str, semantic: &[(&'static str, f32)]) -> String {
    let mut out: Vec<String> = keyword.split(", ").filter(|t| !t.is_empty()).map(String::from).collect();
    for (t, _) in semantic {
        if !out.iter().any(|o| o == t) {
            out.push(t.to_string());
        }
    }
    out.truncate(3);
    out.join(", ")
}

/// Classifies by meaning the wire articles not done yet (newest first, a few hundred a round).
pub async fn fill_pending(db: &Mutex<Connection>) -> usize {
    let Some(e) = embed::get() else { return 0 };
    let rows: Vec<(String, String, String, String)> = {
        let c = db.lock().unwrap();
        load_means(&c, &e);
        c.prepare("SELECT url,title,summary,themes FROM wire WHERE themes_sem=0 ORDER BY published DESC LIMIT 300")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    if rows.is_empty() {
        return 0;
    }
    let urls: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let texts: Vec<String> = rows.iter().map(|r| embed::post_text(&r.1, &r.2)).collect();
    let e2 = e.clone();
    let result = tokio::task::spawn_blocking(move || -> Option<Vec<String>> {
        let vs = e2.embed(&texts).ok()?;
        Some(vs.iter().zip(&rows).map(|(v, r)| merge(&r.3, &pick(&scores(&e2, v), MU.get().unwrap()))).collect())
    })
    .await
    .ok()
    .flatten();
    let Some(merged) = result else { return 0 };
    let c = db.lock().unwrap();
    for (url, themes) in urls.iter().zip(&merged) {
        let _ = c.execute("UPDATE wire SET themes=?1, themes_sem=1 WHERE url=?2", params![themes, url]);
    }
    merged.len()
}

/// Tuning aid: `argus themes`. Shows how often the semantic theme agrees with the keyword rules where those fired,
/// and what it gives to the articles the rules left without a theme.
pub fn report(c: &Connection) {
    let Some(e) = embed::get() else { return println!("modèle d'embeddings absent : argus model install") };
    let rows: Vec<(String, String, String)> = c
        .prepare("SELECT title,summary,themes FROM wire ORDER BY published DESC LIMIT 600")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let texts: Vec<String> = rows.iter().map(|r| embed::post_text(&r.0, &r.1)).collect();
    let vs = e.embed(&texts).unwrap_or_default();
    let all: Vec<_> = vs.iter().map(|v| scores(&e, v)).collect();
    let mu = means(&all);
    let (mut with_kw, mut agree, mut none_before, mut none_after) = (0, 0, 0, 0);
    let mut shown = 0;
    let mut dist: std::collections::BTreeMap<&str, usize> = Default::default();
    for (idx, (_v, r)) in vs.iter().zip(&rows).enumerate() {
        let sem = pick(&all[idx], &mu);
        let kw: Vec<&str> = r.2.split(", ").filter(|t| !t.is_empty()).collect();
        if kw.is_empty() {
            none_before += 1;
            if sem.is_empty() {
                none_after += 1;
            } else if shown < 40 {
                shown += 1;
                println!("  {:<28} {:.2}  {}", sem.iter().map(|x| x.0).collect::<Vec<_>>().join("+"), sem[0].1, r.0.chars().take(90).collect::<String>());
            }
        } else {
            with_kw += 1;
            if sem.first().map_or(false, |s| kw.contains(&s.0)) {
                agree += 1;
            }
        }
        for s in &sem {
            *dist.entry(s.0).or_default() += 1;
        }
    }
    println!("\n{} articles ; règles de mots-clés : {} avec thème. Accord du thème sémantique avec les règles : {}/{} ({} %)", rows.len(), with_kw, agree, with_kw, agree * 100 / with_kw.max(1));
    println!("Sans thème : {none_before} avant, {none_after} après (seuil {MIN}, marge {MARGIN})");
    println!("Répartition : {dist:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_keyword_themes_first_and_caps_at_three() {
        assert_eq!(merge("Défense", &[("Sécurité", 0.2), ("Défense", 0.2)]), "Défense, Sécurité");
        assert_eq!(merge("", &[("Sport", 0.2)]), "Sport");
        assert_eq!(merge("A, B, C", &[("D", 0.2)]), "A, B, C");
    }

    #[test]
    fn a_broad_theme_must_beat_its_own_average() {
        let mu: Means = [("Sport", 0.50), ("Politique", 0.20)].into_iter().collect();
        // Sport scores higher in absolute terms but is only average for it; Politique is well above its own average.
        let sc = [("Sport", 0.52), ("Politique", 0.40)];
        let got = pick(&sc, &mu);
        assert_eq!(got[0].0, "Politique");
        assert!(!got.iter().any(|g| g.0 == "Sport"));
        // Nothing above average enough: no theme rather than a wrong one.
        assert!(pick(&[("Sport", 0.55), ("Politique", 0.22)], &mu).is_empty());
    }
}
