//! Disinformation classifier learned from the analysts' own decisions.
//!
//! No data is invented: the examples are the narratives an analyst qualified (faux or trompeur = positive,
//! vrai = negative) plus the refuted claims entered in the démentis register (positive). A logistic regression
//! over the sentence embeddings is fitted on them, scored by cross-validation grouped by narrative, and only
//! switched on once each class has enough narratives. Until then the interface shows the progress instead of a score.

use crate::{db, embed};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Narratives needed in each class before the model is trusted enough to show a score.
pub const MIN_PER_CLASS: usize = 5;
const META: &str = "clf_model";

#[derive(Serialize, Deserialize, Clone)]
pub struct Model {
    pub w: Vec<f32>,
    pub b: f32,
    pub trained: i64,
    pub n_pos: usize,
    pub n_neg: usize,
    /// Narrative-level accuracy, precision and recall (on the positive class) from grouped cross-validation.
    pub cv_acc: f32,
    pub cv_prec: f32,
    pub cv_rec: f32,
}

#[derive(Clone)]
struct Example {
    group: i64,
    x: Vec<f32>,
    y: bool,
    weight: f32,
}

fn sigmoid(z: f32) -> f32 {
    1.0 / (1.0 + (-z).exp())
}

pub fn prob(m: &Model, x: &[f32]) -> f32 {
    sigmoid(m.w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>() + m.b)
}

/// Full-batch gradient descent on a class-balanced, L2-regularised logistic loss.
fn fit(ex: &[&Example]) -> (Vec<f32>, f32) {
    let d = embed::DIM;
    let (mut w, mut b) = (vec![0f32; d], 0f32);
    let pos: f32 = ex.iter().filter(|e| e.y).map(|e| e.weight).sum::<f32>().max(1e-6);
    let neg: f32 = ex.iter().filter(|e| !e.y).map(|e| e.weight).sum::<f32>().max(1e-6);
    let total = pos + neg;
    for _ in 0..500 {
        let (mut gw, mut gb) = (vec![0f32; d], 0f32);
        for e in ex {
            let cw = e.weight * if e.y { total / (2.0 * pos) } else { total / (2.0 * neg) };
            let err = (sigmoid(w.iter().zip(&e.x).map(|(a, b)| a * b).sum::<f32>() + b) - if e.y { 1.0 } else { 0.0 }) * cw;
            for (g, v) in gw.iter_mut().zip(&e.x) {
                *g += err * v;
            }
            gb += err;
        }
        for (wi, g) in w.iter_mut().zip(&gw) {
            *wi -= 4.0 * (g / total + 0.002 * *wi);
        }
        b -= 4.0 * gb / total;
    }
    (w, b)
}

fn examples(c: &Connection) -> Vec<Example> {
    let mut out = Vec::new();
    let mut per: HashMap<i64, usize> = HashMap::new();
    let rows: Vec<(i64, Vec<u8>, String)> = c
        .prepare("SELECT p.narrative_id,p.emb,n.status FROM posts p JOIN narratives n ON n.id=p.narrative_id WHERE n.status IN ('vrai','faux','trompeur') AND p.emb IS NOT NULL")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    for (g, _, _) in &rows {
        *per.entry(*g).or_default() += 1;
    }
    for (g, blob, status) in rows {
        if let Some(x) = embed::from_blob(&blob) {
            // A narrative counts once, however many posts it holds.
            out.push(Example { group: g, x, y: status != "vrai", weight: 1.0 / per[&g] as f32 });
        }
    }
    let refs: Vec<(i64, Vec<u8>)> = c
        .prepare("SELECT id,emb FROM refutations WHERE emb IS NOT NULL AND validated_by IS NOT NULL")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    for (id, blob) in refs {
        if let Some(x) = embed::from_blob(&blob) {
            out.push(Example { group: -id, x, y: true, weight: 1.0 });
        }
    }
    out
}

fn counts(ex: &[Example]) -> (usize, usize) {
    let mut g: HashMap<i64, bool> = HashMap::new();
    for e in ex {
        g.insert(e.group, e.y);
    }
    (g.values().filter(|y| **y).count(), g.values().filter(|y| !**y).count())
}

/// Grouped cross-validation: every narrative is predicted by a model that never saw it.
fn cross_validate(ex: &[Example]) -> (f32, f32, f32) {
    let mut groups: Vec<(i64, bool)> = ex.iter().map(|e| (e.group, e.y)).collect::<HashMap<_, _>>().into_iter().collect();
    groups.sort();
    let folds = 5.min(groups.len()).max(2);
    // Stratified round-robin so every fold holds both classes.
    let mut fold_of: HashMap<i64, usize> = HashMap::new();
    for class in [true, false] {
        for (i, (g, _)) in groups.iter().filter(|g| g.1 == class).enumerate() {
            fold_of.insert(*g, i % folds);
        }
    }
    let (mut tp, mut fp, mut tn, mut fneg) = (0f32, 0f32, 0f32, 0f32);
    for f in 0..folds {
        let train: Vec<&Example> = ex.iter().filter(|e| fold_of[&e.group] != f).collect();
        if train.iter().all(|e| e.y) || train.iter().all(|e| !e.y) {
            continue;
        }
        let (w, b) = fit(&train);
        let m = Model { w, b, trained: 0, n_pos: 0, n_neg: 0, cv_acc: 0.0, cv_prec: 0.0, cv_rec: 0.0 };
        let mut sums: HashMap<i64, (f32, f32, bool)> = HashMap::new();
        for e in ex.iter().filter(|e| fold_of[&e.group] == f) {
            let s = sums.entry(e.group).or_insert((0.0, 0.0, e.y));
            s.0 += prob(&m, &e.x);
            s.1 += 1.0;
        }
        for (p, n, y) in sums.values() {
            match (p / n >= 0.5, *y) {
                (true, true) => tp += 1.0,
                (true, false) => fp += 1.0,
                (false, false) => tn += 1.0,
                (false, true) => fneg += 1.0,
            }
        }
    }
    let n = (tp + fp + tn + fneg).max(1.0);
    ((tp + tn) / n, if tp + fp > 0.0 { tp / (tp + fp) } else { 0.0 }, if tp + fneg > 0.0 { tp / (tp + fneg) } else { 0.0 })
}

/// A score is shown only when cross-validation says the model beats guessing by a clear margin.
pub const MIN_ACCURACY: f32 = 0.7;

pub fn usable(m: &Model) -> bool {
    m.cv_acc >= MIN_ACCURACY
}

pub fn load(c: &Connection) -> Option<Model> {
    db::meta_get(c, META).and_then(|s| serde_json::from_str(&s).ok())
}

/// Refit on every qualified narrative. Returns the model when there are enough examples, otherwise clears it.
pub fn retrain(c: &Connection) -> Option<Model> {
    let ex = examples(c);
    let (n_pos, n_neg) = counts(&ex);
    if n_pos < MIN_PER_CLASS || n_neg < MIN_PER_CLASS {
        db::meta_set(c, META, "");
        return None;
    }
    let (cv_acc, cv_prec, cv_rec) = cross_validate(&ex);
    let all: Vec<&Example> = ex.iter().collect();
    let (w, b) = fit(&all);
    let m = Model { w, b, trained: db::now(), n_pos, n_neg, cv_acc, cv_prec, cv_rec };
    db::meta_set(c, META, &serde_json::to_string(&m).unwrap_or_default());
    Some(m)
}

/// Probability (0-100) that each narrative is disinformation: mean over its posts' embeddings.
pub fn score_narratives(c: &Connection, m: &Model, since: i64) -> HashMap<i64, i64> {
    let mut sums: HashMap<i64, (f32, f32)> = HashMap::new();
    if let Ok(mut st) = c.prepare("SELECT narrative_id,emb FROM posts WHERE narrative_id IS NOT NULL AND emb IS NOT NULL AND published>=?1") {
        for (n, blob) in st.query_map(params![since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))).into_iter().flatten().flatten() {
            if let Some(x) = embed::from_blob(&blob) {
                let s = sums.entry(n).or_default();
                s.0 += prob(m, &x);
                s.1 += 1.0;
            }
        }
    }
    sums.into_iter().map(|(n, (p, k))| (n, (p / k * 100.0).round() as i64)).collect()
}

/// Status of the learning, and what to qualify next: when the model is on, the narratives it is least sure about
/// (a decision there teaches it the most); before that, the biggest unqualified ones.
pub fn status(c: &Connection) -> Value {
    let ex = examples(c);
    let (n_pos, n_neg) = counts(&ex);
    let model = load(c);
    let mut rows: Vec<(i64, String, i64)> = c
        .prepare("SELECT n.id,n.label,COUNT(p.id) FROM narratives n JOIN posts p ON p.narrative_id=n.id WHERE n.status IS NULL GROUP BY n.id ORDER BY COUNT(p.id) DESC, n.updated DESC LIMIT 200")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let suggestions: Vec<Value>;
    if let Some(m) = model.as_ref().filter(|m| usable(m)) {
        let sc = score_narratives(c, m, 0);
        rows.sort_by_key(|r| (sc.get(&r.0).copied().unwrap_or(50) - 50).abs());
        suggestions = rows.iter().take(8).map(|r| json!({ "id": r.0, "label": r.1, "posts": r.2, "p": sc.get(&r.0) })).collect();
    } else {
        suggestions = rows.iter().take(8).map(|r| json!({ "id": r.0, "label": r.1, "posts": r.2, "p": null })).collect();
    }
    json!({
        "active": model.is_some(), "reliable": model.as_ref().map_or(false, usable), "min_accuracy": MIN_ACCURACY, "need": MIN_PER_CLASS, "n_pos": n_pos, "n_neg": n_neg, "embeddings": embed::get().is_some(),
        "trained": model.as_ref().map(|m| m.trained),
        "cv": model.as_ref().map(|m| json!({ "accuracy": m.cv_acc, "precision": m.cv_prec, "recall": m.cv_rec })),
        "suggestions": suggestions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(seed: usize, dir: usize) -> Vec<f32> {
        // Deterministic pseudo-random unit vector with a bump on one axis: class 0 on axis 3, class 1 on axis 7.
        let mut v: Vec<f32> = (0..embed::DIM).map(|i| (((i * 31 + seed * 17) % 13) as f32 - 6.0) / 40.0).collect();
        v[if dir == 1 { 7 } else { 3 }] += 0.8;
        embed::normalise(v)
    }

    #[test]
    fn learns_a_separable_signal_and_is_scored_without_leakage() {
        let mut ex = Vec::new();
        for g in 0..12 {
            for k in 0..3 {
                ex.push(Example { group: g, x: unit(g as usize * 5 + k, (g % 2) as usize), y: g % 2 == 1, weight: 1.0 / 3.0 });
            }
        }
        assert_eq!(counts(&ex), (6, 6));
        let (acc, prec, rec) = cross_validate(&ex);
        assert!(acc > 0.9 && prec > 0.9 && rec > 0.9, "{acc} {prec} {rec}");
        let refs: Vec<&Example> = ex.iter().collect();
        let (w, b) = fit(&refs);
        let m = Model { w, b, trained: 0, n_pos: 6, n_neg: 6, cv_acc: acc, cv_prec: prec, cv_rec: rec };
        assert!(prob(&m, &unit(99, 1)) > 0.8 && prob(&m, &unit(98, 0)) < 0.2);
    }

    #[test]
    fn stays_off_until_each_class_has_enough_narratives() {
        let c = db::open(":memory:").unwrap();
        assert!(retrain(&c).is_none());
        let s = status(&c);
        assert_eq!(s["active"], false);
        assert_eq!(s["need"], MIN_PER_CLASS);
    }
}
