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

const REGIONS: &[(&str, &str)] = &[
    ("extreme-nord", "Extrême-Nord"), ("maroua", "Extrême-Nord"), ("mora", "Extrême-Nord"), ("kousseri", "Extrême-Nord"),
    ("nord-ouest", "Nord-Ouest"), ("bamenda", "Nord-Ouest"), ("kumbo", "Nord-Ouest"),
    ("sud-ouest", "Sud-Ouest"), ("buea", "Sud-Ouest"), ("kumba", "Sud-Ouest"), ("limbe", "Sud-Ouest"), ("mamfe", "Sud-Ouest"),
    ("garoua", "Nord"), ("adamaoua", "Adamaoua"), ("ngaoundere", "Adamaoua"), ("bertoua", "Est"),
    ("littoral", "Littoral"), ("douala", "Littoral"), ("bafoussam", "Ouest"), ("ebolowa", "Sud"),
    ("yaounde", "Centre"),
];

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
    fn regions_from_towns() {
        assert_eq!(region("Tirs signalés à Bamenda ce matin"), Some("Nord-Ouest"));
        assert_eq!(region("la ville de Buea"), Some("Sud-Ouest"));
        assert_eq!(region("nord et sud"), None);
    }

    #[test]
    fn html_is_stripped() {
        assert_eq!(strip_html("<p>Bonjour&nbsp;<b>le</b> monde</p>"), "Bonjour le monde");
    }
}
