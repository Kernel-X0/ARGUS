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


/// Foreign countries named in a text (French and English spellings), canonical French name, Cameroon excluded.
const COUNTRIES: &[(&str, &str)] = &[
    ("France", "France"), ("États-Unis", "États-Unis"), ("Etats-Unis", "États-Unis"), ("United States", "États-Unis"), ("Washington", "États-Unis"),
    ("Royaume-Uni", "Royaume-Uni"), ("United Kingdom", "Royaume-Uni"), ("Britain", "Royaume-Uni"), ("Londres", "Royaume-Uni"), ("London", "Royaume-Uni"),
    ("Nigeria", "Nigeria"), ("Abuja", "Nigeria"), ("Tchad", "Tchad"), ("Chad", "Tchad"), ("N'Djamena", "Tchad"), ("Centrafrique", "Centrafrique"), ("Central African Republic", "Centrafrique"),
    ("Gabon", "Gabon"), ("Guinée équatoriale", "Guinée équatoriale"), ("Equatorial Guinea", "Guinée équatoriale"), ("RDC", "RD Congo"), ("RD Congo", "RD Congo"), ("Congo", "Congo"),
    ("Chine", "Chine"), ("China", "Chine"), ("Pékin", "Chine"), ("Beijing", "Chine"), ("Russie", "Russie"), ("Russia", "Russie"), ("Moscou", "Russie"), ("Moscow", "Russie"),
    ("Allemagne", "Allemagne"), ("Germany", "Allemagne"), ("Belgique", "Belgique"), ("Belgium", "Belgique"), ("Bruxelles", "Belgique"), ("Canada", "Canada"),
    ("Israël", "Israël"), ("Israel", "Israël"), ("Maroc", "Maroc"), ("Morocco", "Maroc"), ("Algérie", "Algérie"), ("Algeria", "Algérie"), ("Mali", "Mali"), ("Niger", "Niger"),
    ("Burkina Faso", "Burkina Faso"), ("Côte d'Ivoire", "Côte d’Ivoire"), ("Ivory Coast", "Côte d’Ivoire"), ("Sénégal", "Sénégal"), ("Senegal", "Sénégal"), ("Turquie", "Turquie"), ("Turkey", "Turquie"),
    ("Inde", "Inde"), ("India", "Inde"), ("Ukraine", "Ukraine"), ("Iran", "Iran"), ("Italie", "Italie"), ("Italy", "Italie"), ("Espagne", "Espagne"), ("Spain", "Espagne"), ("Suisse", "Suisse"), ("Switzerland", "Suisse"),
    ("Afrique du Sud", "Afrique du Sud"), ("South Africa", "Afrique du Sud"), ("Brésil", "Brésil"), ("Brazil", "Brésil"), ("Emirats", "Émirats arabes unis"), ("Émirats", "Émirats arabes unis"), ("Dubaï", "Émirats arabes unis"),
];

pub fn countries(text: &str) -> Vec<&'static str> {
    let norm = format!(" {} ", strip_accents(&text.to_lowercase()).split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let mut hits: Vec<(usize, &'static str)> = Vec::new();
    for (k, c) in COUNTRIES {
        let key = strip_accents(&k.to_lowercase()).split(|ch: char| !(ch.is_alphanumeric() || ch == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        if let Some(i) = norm.find(&format!(" {key} ")) {
            hits.push((i, c));
        }
    }
    hits.sort();
    let mut out: Vec<&'static str> = Vec::new();
    for (_, c) in hits {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// True when the text is about Cameroon: the country itself, the Anglophone crisis, or a known Cameroonian place.
pub fn mentions_cameroon(text: &str) -> bool {
    let words: HashSet<String> = raw_tokens(text).into_iter().collect();
    ["cameroun", "cameroon", "ambazonie", "ambazonia", "anglophone"].iter().any(|m| words.contains(*m)) || !places(text).is_empty()
}

const THEMES: &[(&str, &[&str])] = &[
    ("Défense", &["armee", "militaire", "military", "army", "soldat", "soldier", "defense", "defence", "mindef", "bir", "gendarmerie", "forces armees", "etat-major", "armement", "troops"]),
    ("Sécurité", &["boko haram", "attaque", "attack", "terroriste", "terrorist", "separatiste", "separatist", "secessionniste", "ambazonie", "ambazonia", "attentat", "enlevement", "kidnapping", "securite", "security", "conflit", "conflict", "insecurite"]),
    ("Politique", &["president", "election", "gouvernement", "government", "ministre", "minister", "assemblee", "parlement", "parti", "biya", "politique", "political", "senat", "opposition", "decret"]),
    ("Économie", &["economie", "economy", "budget", "banque", "bank", "entreprise", "investissement", "investment", "prix", "finance", "croissance", "commerce", "petrole", "cacao", "cafe", "fcfa"]),
    ("Santé", &["sante", "health", "hopital", "hospital", "epidemie", "cholera", "covid", "vaccin", "medecin", "paludisme"]),
    ("Sport", &["football", "can", "lions indomptables", "match", "sport", "fifa", "ballon", "caf", "championnat", "basketball"]),
    ("Société", &["ecole", "education", "justice", "tribunal", "greve", "universite", "jeunesse", "culture", "religion", "famille", "violence"]),
    ("Infrastructures et climat", &["route", "pont", "inondation", "flood", "climat", "climate", "barrage", "electricite", "pluie", "glissement", "port", "chemin de fer"]),
    ("Diplomatie", &["ambassadeur", "ambassador", "cooperation", "sommet", "summit", "onu", "union africaine", "visite officielle", "diplomatie", "traite", "sanctions", "accord"]),
];

/// Up to three themes of a text, strongest first. Keyword counts, nothing hidden: the rule is the list above.
pub fn themes(text: &str) -> Vec<&'static str> {
    let norm = format!(" {} ", strip_accents(&text.to_lowercase()).split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let mut scored: Vec<(usize, &'static str)> = THEMES.iter().map(|(t, kws)| (kws.iter().filter(|k| norm.contains(&format!(" {k} "))).count(), *t)).filter(|x| x.0 > 0).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(3).map(|x| x.1).collect()
}

/// Gazetteer: (name as written, region). Region names themselves are listed with kind "region".
/// Ambiguous words (Bali, Soa, Poli, Campo, Belo...) are left out on purpose: a place that is
/// sometimes something else would put foreign news on the map.
const PLACES: &[(&str, &str)] = &[
    // Adamaoua
    ("Ngaoundéré", "Adamaoua"), ("Meiganga", "Adamaoua"), ("Tibati", "Adamaoua"), ("Banyo", "Adamaoua"), ("Tignère", "Adamaoua"), ("Ngaoundal", "Adamaoua"),
    ("Djohong", "Adamaoua"), ("Mbéré", "Adamaoua"), ("Djerem", "Adamaoua"),
    // Centre
    ("Yaoundé", "Centre"), ("Mbalmayo", "Centre"), ("Bafia", "Centre"), ("Obala", "Centre"), ("Akonolinga", "Centre"), ("Mbandjock", "Centre"), ("Nanga-Eboko", "Centre"),
    ("Eséka", "Centre"), ("Monatélé", "Centre"), ("Nkoteng", "Centre"), ("Ntui", "Centre"), ("Makénéné", "Centre"), ("Mfou", "Centre"), ("Mbankomo", "Centre"),
    ("Ngoumou", "Centre"), ("Okola", "Centre"), ("Bokito", "Centre"), ("Ombessa", "Centre"), ("Mfoundi", "Centre"), ("Lekié", "Centre"), ("Mbam-et-Inoubou", "Centre"),
    ("Nyong-et-Kéllé", "Centre"), ("Nyong-et-Mfoumou", "Centre"), ("Etoudi", "Centre"), ("Nsimalen", "Centre"), ("Mvolyé", "Centre"), ("Mendong", "Centre"), ("Biyem-Assi", "Centre"),
    // Est
    ("Bertoua", "Est"), ("Batouri", "Est"), ("Abong-Mbang", "Est"), ("Yokadouma", "Est"), ("Garoua-Boulaï", "Est"), ("Moloundou", "Est"), ("Lomié", "Est"),
    ("Bélabo", "Est"), ("Doumé", "Est"), ("Betaré-Oya", "Est"), ("Dimako", "Est"), ("Ngoura", "Est"), ("Kadey", "Est"), ("Haut-Nyong", "Est"), ("Boumba-et-Ngoko", "Est"), ("Lom-et-Djérem", "Est"),
    // Extrême-Nord
    ("Maroua", "Extrême-Nord"), ("Mora", "Extrême-Nord"), ("Kousséri", "Extrême-Nord"), ("Yagoua", "Extrême-Nord"), ("Mokolo", "Extrême-Nord"), ("Kaélé", "Extrême-Nord"),
    ("Bogo", "Extrême-Nord"), ("Kolofata", "Extrême-Nord"), ("Fotokol", "Extrême-Nord"), ("Makary", "Extrême-Nord"), ("Tokombéré", "Extrême-Nord"), ("Mayo-Sava", "Extrême-Nord"),
    ("Mayo-Tsanaga", "Extrême-Nord"), ("Mayo-Danay", "Extrême-Nord"), ("Mayo-Kani", "Extrême-Nord"), ("Diamaré", "Extrême-Nord"), ("Logone-et-Chari", "Extrême-Nord"),
    ("Guidiguis", "Extrême-Nord"), ("Blangoua", "Extrême-Nord"), ("Waza", "Extrême-Nord"), ("Amchidé", "Extrême-Nord"), ("Limani", "Extrême-Nord"), ("Bourrha", "Extrême-Nord"),
        // Littoral
    ("Douala", "Littoral"), ("Edéa", "Littoral"), ("Nkongsamba", "Littoral"), ("Loum", "Littoral"), ("Mbanga", "Littoral"), ("Manjo", "Littoral"), ("Melong", "Littoral"),
    ("Penja", "Littoral"), ("Njombé-Penja", "Littoral"), ("Dibombari", "Littoral"), ("Yabassi", "Littoral"), ("Bonabéri", "Littoral"), ("Logbaba", "Littoral"), ("Ndogbong", "Littoral"),
    ("Japoma", "Littoral"), ("Moungo", "Littoral"), ("Wouri", "Littoral"), ("Nkam", "Littoral"), ("Sanaga-Maritime", "Littoral"), ("Akwa", "Littoral"), ("Bonanjo", "Littoral"),
    // Nord
    ("Garoua", "Nord"), ("Guider", "Nord"), ("Figuil", "Nord"), ("Rey-Bouba", "Nord"), ("Tcholliré", "Nord"), ("Touboro", "Nord"), ("Pitoa", "Nord"), ("Lagdo", "Nord"),
    ("Mayo-Oulo", "Nord"), ("Bibemi", "Nord"), ("Benoué", "Nord"), ("Mayo-Louti", "Nord"), ("Mayo-Rey", "Nord"), ("Faro", "Nord"),
    // Nord-Ouest
    ("Bamenda", "Nord-Ouest"), ("Kumbo", "Nord-Ouest"), ("Wum", "Nord-Ouest"), ("Nkambe", "Nord-Ouest"), ("Ndop", "Nord-Ouest"), ("Batibo", "Nord-Ouest"), ("Mbengwi", "Nord-Ouest"),
    ("Fundong", "Nord-Ouest"), ("Jakiri", "Nord-Ouest"), ("Bafut", "Nord-Ouest"), ("Mezam", "Nord-Ouest"), ("Boyo", "Nord-Ouest"), ("Donga-Mantung", "Nord-Ouest"),
    ("Menchum", "Nord-Ouest"), ("Ngoketunjia", "Nord-Ouest"), ("Babessi", "Nord-Ouest"), ("Njinikom", "Nord-Ouest"), ("Mankon", "Nord-Ouest"), ("Nkwen", "Nord-Ouest"),
    // Ouest
    ("Bafoussam", "Ouest"), ("Dschang", "Ouest"), ("Foumban", "Ouest"), ("Mbouda", "Ouest"), ("Bangangté", "Ouest"), ("Bafang", "Ouest"), ("Bandjoun", "Ouest"), ("Foumbot", "Ouest"),
    ("Kékem", "Ouest"), ("Bamendjou", "Ouest"), ("Batié", "Ouest"), ("Menoua", "Ouest"), ("Mifi", "Ouest"), ("Haut-Nkam", "Ouest"), ("Hauts-Plateaux", "Ouest"),
    ("Koung-Khi", "Ouest"), ("Bamboutos", "Ouest"),
    // Sud
    ("Ebolowa", "Sud"), ("Kribi", "Sud"), ("Sangmélima", "Sud"), ("Ambam", "Sud"), ("Djoum", "Sud"), ("Kyé-Ossi", "Sud"), ("Lolodorf", "Sud"), ("Zoétélé", "Sud"),
    ("Meyomessala", "Sud"), ("Bipindi", "Sud"), ("Mvila", "Sud"), ("Dja-et-Lobo", "Sud"), ("Vallée-du-Ntem", "Sud"), ("Lobé", "Sud"),
    // Sud-Ouest
    ("Buea", "Sud-Ouest"), ("Limbé", "Sud-Ouest"), ("Kumba", "Sud-Ouest"), ("Mamfe", "Sud-Ouest"), ("Tiko", "Sud-Ouest"), ("Muyuka", "Sud-Ouest"), ("Mundemba", "Sud-Ouest"),
    ("Idenau", "Sud-Ouest"), ("Ekondo-Titi", "Sud-Ouest"), ("Fontem", "Sud-Ouest"), ("Bangem", "Sud-Ouest"), ("Tombel", "Sud-Ouest"), ("Nguti", "Sud-Ouest"), ("Mbonge", "Sud-Ouest"),
    ("Akwaya", "Sud-Ouest"), ("Eyumojock", "Sud-Ouest"), ("Fako", "Sud-Ouest"), ("Manyu", "Sud-Ouest"), ("Lebialem", "Sud-Ouest"), ("Ndian", "Sud-Ouest"),
    ("Kupe-Muanenguba", "Sud-Ouest"), ("Bakassi", "Sud-Ouest"), ("Menji", "Sud-Ouest"), ("Mont Cameroun", "Sud-Ouest"), ("Mount Cameroon", "Sud-Ouest"),
];

/// Region names, French and English spellings.
const REGION_NAMES: &[(&str, &str)] = &[
    ("Extrême-Nord", "Extrême-Nord"), ("Far North", "Extrême-Nord"), ("Far-North", "Extrême-Nord"),
    ("Nord-Ouest", "Nord-Ouest"), ("North West", "Nord-Ouest"), ("North-West", "Nord-Ouest"), ("Northwest", "Nord-Ouest"), ("NOSO", "Nord-Ouest"),
    ("Sud-Ouest", "Sud-Ouest"), ("South West", "Sud-Ouest"), ("South-West", "Sud-Ouest"), ("Southwest", "Sud-Ouest"),
    ("Adamaoua", "Adamaoua"), ("Adamawa", "Adamaoua"), ("Littoral", "Littoral"),
    ("Boko Haram", "Extrême-Nord"), ("Lac Tchad", "Extrême-Nord"), ("Lake Chad", "Extrême-Nord"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Name as it should be displayed.
    pub name: &'static str,
    pub region: &'static str,
    /// True when the name is a region, false for a town, a department or a landmark.
    pub is_region: bool,
}

fn gazetteer() -> &'static Vec<(String, Place)> {
    static G: std::sync::OnceLock<Vec<(String, Place)>> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        let key = |n: &str| strip_accents(&n.to_lowercase()).split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        let mut v: Vec<(String, Place)> = PLACES.iter().map(|(n, r)| (key(n), Place { name: n, region: r, is_region: false })).collect();
        v.extend(REGION_NAMES.iter().map(|(n, r)| (key(n), Place { name: r, region: r, is_region: true })));
        // The bare regions that are also common words only count when written as a region name.
        v
    })
}

/// Every place named in a text, in order of appearance, without repeats. Towns and departments come with
/// their region; the word "centre", "est", "ouest", "nord" or "sud" alone is never taken for a region.
pub fn places(text: &str) -> Vec<Place> {
    let norm = format!(" {} ", strip_accents(&text.to_lowercase()).split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let mut hits: Vec<(usize, &Place)> = Vec::new();
    for (k, p) in gazetteer() {
        if let Some(i) = norm.find(&format!(" {k} ")) {
            hits.push((i, p));
        }
    }
    hits.sort_by_key(|h| h.0);
    let mut out: Vec<Place> = Vec::new();
    for (_, p) in hits {
        if !out.iter().any(|o| o.name == p.name) {
            out.push(p.clone());
        }
    }
    out
}

/// Same lookup as `region`, also returning the place that triggered it (shown to analysts as the reason).
pub fn region_term(text: &str) -> Option<(&'static str, &'static str)> {
    places(text).first().map(|p| (p.name, p.region))
}

/// Cameroonian region named in a text, from the first place it mentions.
pub fn region(text: &str) -> Option<&'static str> {
    places(text).first().map(|p| p.region)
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
    fn places_come_with_names_in_order_and_english_spellings() {
        let p = places("Clashes in Kumbo, North West region, then fighting reached Bamenda and Kumbo again");
        assert_eq!(p.iter().map(|x| x.name).collect::<Vec<_>>(), vec!["Kumbo", "Nord-Ouest", "Bamenda"]);
        assert_eq!(places("Ngaoundéré et Garoua-Boulaï")[0].region, "Adamaoua");
        assert!(places("Séisme à Bali, en Indonésie").is_empty());
        assert!(places("Le centre de la ville, à l'est du pays").is_empty());
        assert_eq!(region_term("Visite à Etoudi"), Some(("Etoudi", "Centre")));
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
    fn foreign_countries_themes_and_cameroon_mentions() {
        assert_eq!(countries("la Chine et le Nigeria observent"), vec!["Chine", "Nigeria"]);
        assert!(mentions_cameroon("Fighting in Bamenda as Cameroon troops advance"));
        assert!(!mentions_cameroon("Football : le match de Lyon reporté"));
        assert!(themes("Attaque de Boko Haram : l'armée riposte").contains(&"Sécurité"));
        assert!(themes("L'armée camerounaise reçoit du matériel").contains(&"Défense"));
    }

    #[test]
    fn html_is_stripped() {
        assert_eq!(strip_html("<p>Bonjour&nbsp;<b>le</b> monde</p>"), "Bonjour le monde");
    }
}
