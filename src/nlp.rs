//! Light text analysis: tokens, term vectors, cosine similarity.
//! Lexical for now; the vector type is the only thing a multilingual embedding model would replace.

use std::collections::{HashMap, HashSet};

pub type Vector = HashMap<String, f32>;

const STOP: &[&str] = &[
    "le", "la", "les", "un", "une", "des", "du", "de", "et", "en", "au", "aux", "ce", "cet", "cette", "ces", "son", "sa", "ses", "leur",
    "leurs", "que", "qui", "quoi", "dans", "par", "pour", "sur", "sous", "avec", "sans", "plus", "moins", "est", "sont", "été", "etre",
    "avoir", "ont", "pas", "ne", "ou", "mais", "donc", "car", "ni", "il", "elle", "ils", "elles", "nous", "vous", "on", "se", "sera",
    "the", "and", "for", "with", "from", "that", "this", "are", "was", "were", "has", "have", "will", "its", "his", "her", "their",
    "apres", "avant", "entre", "vers", "chez", "tout", "tous", "toute", "toutes", "aussi", "selon", "comme", "cameroun", "camerounais",
    "camerounaise", "video", "videos", "photo", "photos", "lire", "suite", "actualite", "actualites", "news",
];

pub fn strip_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'À' | 'Â' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'e',
            'î' | 'ï' | 'í' | 'Î' => 'i',
            'ô' | 'ö' | 'ó' | 'Ô' => 'o',
            'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' => 'u',
            'ç' | 'Ç' => 'c',
            'œ' => 'o',
            c => c,
        })
        .collect()
}

pub fn tokens(text: &str) -> Vec<String> {
    let flat = strip_accents(&text.to_lowercase());
    flat.split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3 && !STOP.contains(t))
        .map(|t| {
            // Crude plural stripping so "attaques" and "attaque" meet.
            if t.len() > 4 && (t.ends_with('s') || t.ends_with('x')) { t[..t.len() - 1].to_string() } else { t.to_string() }
        })
        .collect()
}

/// Title words weigh double. `ignore` holds the tracked keywords: every post contains them,
/// so they say nothing about *which* story it is.
pub fn vector(title: &str, summary: &str, ignore: &HashSet<String>) -> Vector {
    let mut v = Vector::new();
    for (text, w) in [(title, 2.0f32), (summary, 1.0)] {
        for t in tokens(text) {
            if !ignore.contains(&t) {
                *v.entry(t).or_default() += w;
            }
        }
    }
    for x in v.values_mut() {
        *x = 1.0 + x.ln();
    }
    v
}

pub fn cosine(a: &Vector, b: &Vector) -> f32 {
    let (small, big) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let dot: f32 = small.iter().filter_map(|(k, x)| big.get(k).map(|y| x * y)).sum();
    let na: f32 = a.values().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.values().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na * nb) }
}

/// Adds `other` into `base`, keeping the strongest terms.
pub fn merge(base: &mut Vector, other: &Vector, keep: usize) {
    for (k, x) in other {
        *base.entry(k.clone()).or_default() += x;
    }
    if base.len() > keep {
        let mut all: Vec<(String, f32)> = base.drain().collect();
        all.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        all.truncate(keep);
        base.extend(all);
    }
}

pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a tracked keyword demands of a post. "armée camerounaise" means army news *about Cameroon*:
/// the topic words must appear and so must a Cameroonian marker (the country, a region or a main town).
#[derive(Debug, Clone)]
pub struct KeywordRule {
    topic: Vec<String>,
    country: bool,
}

fn norm_token(t: String) -> String {
    if t.starts_with("camerou") || t == "camerounai" { "cameroun".into() } else { t }
}

fn raw_tokens(text: &str) -> Vec<String> {
    strip_accents(&text.to_lowercase())
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3)
        .map(|t| if t.len() > 4 && (t.ends_with('s') || t.ends_with('x')) { t[..t.len() - 1].to_string() } else { t.to_string() })
        .map(norm_token)
        .collect()
}

pub fn rules(keywords: &[String]) -> Vec<KeywordRule> {
    keywords
        .iter()
        .filter_map(|k| {
            let all = raw_tokens(k);
            let country = all.iter().any(|t| t == "cameroun");
            let topic: Vec<String> = all.into_iter().filter(|t| t != "cameroun" && !STOP.contains(&t.as_str())).collect();
            (!topic.is_empty()).then_some(KeywordRule { topic, country })
        })
        .collect()
}

/// With no rule configured everything passes.
/// `strict`: a rule must match in full (feeds and channels, which were not searched by keyword).
/// Otherwise the post came from a keyword search that already matched on the full text, which the
/// title and snippet do not always repeat: only the Cameroonian marker is checked.
pub fn relevant(rules: &[KeywordRule], title: &str, summary: &str, strict: bool) -> bool {
    if rules.is_empty() {
        return true;
    }
    let text = format!("{title} {summary}");
    let words: HashSet<String> = raw_tokens(&text).into_iter().collect();
    let cameroon = words.contains("cameroun") || ["cameroon", "anglophone", "ambazonie", "ambazonia"].iter().any(|m| words.contains(*m)) || region(&text).is_some();
    if !strict {
        return cameroon || !rules.iter().any(|r| r.country);
    }
    rules.iter().any(|r| r.topic.iter().all(|t| words.contains(t)) && (!r.country || cameroon))
}

const REGIONS: &[(&str, &str)] = &[
    ("extreme-nord", "Extrême-Nord"), ("maroua", "Extrême-Nord"), ("mora", "Extrême-Nord"), ("kousseri", "Extrême-Nord"),
    ("nord-ouest", "Nord-Ouest"), ("bamenda", "Nord-Ouest"), ("kumbo", "Nord-Ouest"),
    ("sud-ouest", "Sud-Ouest"), ("buea", "Sud-Ouest"), ("kumba", "Sud-Ouest"), ("limbe", "Sud-Ouest"), ("mamfe", "Sud-Ouest"),
    ("garoua", "Nord"), ("adamaoua", "Adamaoua"), ("ngaoundere", "Adamaoua"), ("bertoua", "Est"),
    ("littoral", "Littoral"), ("douala", "Littoral"), ("bafoussam", "Ouest"), ("ebolowa", "Sud"),
    ("yaounde", "Centre"),
    ("nkongsamba", "Littoral"), ("edea", "Littoral"), ("loum", "Littoral"), ("foumban", "Ouest"), ("dschang", "Ouest"), ("mbouda", "Ouest"),
    ("bangangte", "Ouest"), ("kribi", "Sud"), ("sangmelima", "Sud"), ("mbalmayo", "Centre"), ("bafia", "Centre"), ("obala", "Centre"),
    ("yagoua", "Extrême-Nord"), ("guider", "Nord"), ("tibati", "Adamaoua"), ("meiganga", "Adamaoua"),
    ("batouri", "Est"), ("abong-mbang", "Est"), ("tiko", "Sud-Ouest"), ("mundemba", "Sud-Ouest"), ("wum", "Nord-Ouest"), ("nkambe", "Nord-Ouest"),
    ("ndop", "Nord-Ouest"), ("batibo", "Nord-Ouest"), ("mbengwi", "Nord-Ouest"), ("bonaberi", "Littoral"),
    // Far North: the Boko Haram theatre in Cameroon, and its main localities.
    ("haram", "Extrême-Nord"), ("kolofata", "Extrême-Nord"), ("mokolo", "Extrême-Nord"), ("fotokol", "Extrême-Nord"), ("makary", "Extrême-Nord"),
    ("kaele", "Extrême-Nord"), ("bogo", "Extrême-Nord"), ("maga", "Extrême-Nord"), ("tokombere", "Extrême-Nord"), ("mayo-sava", "Extrême-Nord"),
    ("mayo-tsanaga", "Extrême-Nord"), ("diamare", "Extrême-Nord"), ("logone-et-chari", "Extrême-Nord"),
    ("poli", "Nord"), ("figuil", "Nord"), ("guider", "Nord"), ("rey-bouba", "Nord"), ("ngaoundal", "Adamaoua"), ("banyo", "Adamaoua"), ("tignere", "Adamaoua"),
    ("yokadouma", "Est"), ("garoua-boulai", "Est"), ("moloundou", "Est"), ("lomie", "Est"), ("betare-oya", "Est"),
    ("akonolinga", "Centre"), ("mbandjock", "Centre"), ("nanga-eboko", "Centre"), ("eseka", "Centre"), ("monatele", "Centre"), ("nkoteng", "Centre"), ("soa", "Centre"), ("mfoundi", "Centre"),
    ("ambam", "Sud"), ("djoum", "Sud"), ("kye-ossi", "Sud"), ("campo", "Sud"), ("lolodorf", "Sud"), ("zoetele", "Sud"),
    ("bafang", "Ouest"), ("bandjoun", "Ouest"), ("bamendjou", "Ouest"), ("noun", "Ouest"), ("menoua", "Ouest"), ("mifi", "Ouest"),
    ("yabassi", "Littoral"), ("manjo", "Littoral"), ("penja", "Littoral"), ("mbanga", "Littoral"), ("dibombari", "Littoral"), ("wouri", "Littoral"),
    ("muyuka", "Sud-Ouest"), ("tombel", "Sud-Ouest"), ("idenau", "Sud-Ouest"), ("bakassi", "Sud-Ouest"), ("fontem", "Sud-Ouest"), ("bangem", "Sud-Ouest"), ("ekondo-titi", "Sud-Ouest"),
    ("ndu", "Nord-Ouest"), ("bali", "Nord-Ouest"), ("fundong", "Nord-Ouest"), ("jakiri", "Nord-Ouest"), ("oku", "Nord-Ouest"), ("belo", "Nord-Ouest"), ("bafut", "Nord-Ouest")
];

/// Same lookup as `region`, also returning the word that triggered it (shown to analysts as the reason).
pub fn region_term(text: &str) -> Option<(&'static str, &'static str)> {
    let flat = strip_accents(&text.to_lowercase());
    let words: Vec<&str> = flat.split(|c: char| !(c.is_alphanumeric() || c == '-')).collect();
    REGIONS.iter().find(|(k, _)| words.contains(k)).map(|(k, r)| (*k, *r))
}

/// Cameroonian region named in a text, from compound region names and main towns only.
pub fn region(text: &str) -> Option<&'static str> {
    let flat = strip_accents(&text.to_lowercase());
    let words: Vec<&str> = flat.split(|c: char| !(c.is_alphanumeric() || c == '-')).collect();
    REGIONS.iter().find(|(k, _)| words.contains(k)).map(|(_, r)| *r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenises_without_accents_or_stopwords() {
        let t = tokens("Les attaques de l'armée à Bamenda");
        assert!(t.contains(&"attaque".to_string()) && t.contains(&"armee".to_string()) && t.contains(&"bamenda".to_string()));
        assert!(!t.contains(&"les".to_string()));
    }

    #[test]
    fn same_story_is_close_other_is_far() {
        let ign: HashSet<String> = ["armee".to_string()].into();
        let a = vector("Une vidéo truquée d'une attaque à Bamenda circule", "", &ign);
        let b = vector("Attaque à Bamenda : la vidéo qui circule est truquée", "", &ign);
        let c = vector("Le ministre inaugure une caserne à Garoua", "", &ign);
        assert!(cosine(&a, &b) > 0.5, "{}", cosine(&a, &b));
        assert!(cosine(&a, &c) < 0.2);
    }

    #[test]
    fn more_localities_and_the_far_north_theatre() {
        assert_eq!(region("Attaque de Boko Haram contre un poste militaire"), Some("Extrême-Nord"));
        assert_eq!(region("Un convoi attaqué près de Kolofata"), Some("Extrême-Nord"));
        assert_eq!(region("Reunion à Yokadouma"), Some("Est"));
        assert_eq!(region("Le ministère signe un partenariat avec Hysacam"), None);
    }

    #[test]
    fn regions_from_towns() {
        assert_eq!(region("Tirs signalés à Bamenda ce matin"), Some("Nord-Ouest"));
        assert_eq!(region("la ville de Buea"), Some("Sud-Ouest"));
        assert_eq!(region("nord et sud"), None);
    }

    #[test]
    fn relevance_needs_topic_and_country() {
        let r = rules(&["armée camerounaise".to_string(), "Mindef Cameroun".to_string(), "forces de défense Cameroun".to_string()]);
        assert!(relevant(&r, "L'armée camerounaise dément une attaque", "", true));
        assert!(relevant(&r, "Tirs à Bamenda : l'armée déployée", "", true)); // a Cameroonian town stands for the country
        assert!(relevant(&r, "Le Mindef publie un communiqué", "au Cameroun", true));
        assert!(!relevant(&r, "L'armée russe avance près de Pokrovsk", "", true));
        assert!(!relevant(&r, "Antonio Guterres présente sa vision pour l'humanité", "", true));
        assert!(relevant(&[], "n'importe quoi", "", true));
        // Loose mode (keyword search results): the story needs a Cameroonian anchor, not the exact words.
        assert!(relevant(&r, "Dans l'Extrême-Nord, la peur au bord des routes", "", false));
        assert!(!relevant(&r, "Antonio Guterres présente sa vision pour l'humanité", "", false));
        assert!(relevant(&r, "Nkongsamba: 100 nouveaux artilleurs prêts", "", false));
        assert!(relevant(&r, "Anglophone crisis: army denies video", "", false));
        // The same text is rejected from an unsearched feed, which must match in full.
        assert!(!relevant(&r, "Dans l'Extrême-Nord, la peur au bord des routes", "", true));
    }

    #[test]
    fn html_is_stripped() {
        assert_eq!(strip_html("<p>Bonjour&nbsp;<b>le</b> monde</p>"), "Bonjour le monde");
    }
}
