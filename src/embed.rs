//! Sentence embeddings, run locally (no foreign AI service): the multilingual MiniLM model
//! `paraphrase-multilingual-MiniLM-L12-v2` (50+ languages, French and English included),
//! executed on the CPU with candle. Weights are downloaded once by `argus model install`.

use anyhow::{anyhow, Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use std::path::{Path, PathBuf};
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

pub const DIM: usize = 384;
const HF: &str = "https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2/resolve/main";
const FILES: &[(&str, u64)] = &[("config.json", 100), ("tokenizer.json", 1_000_000), ("model.safetensors", 400_000_000)];

static GLOBAL: std::sync::OnceLock<std::sync::Arc<Embedder>> = std::sync::OnceLock::new();

/// Loads the model once for the whole process. False when it is not installed.
pub fn init(dir: &Path) -> bool {
    if !installed(dir) {
        return false;
    }
    match Embedder::load(dir) {
        Ok(e) => GLOBAL.set(std::sync::Arc::new(e)).is_ok(),
        Err(e) => {
            eprintln!("modèle d'embeddings illisible : {e:#}");
            false
        }
    }
}

pub fn get() -> Option<std::sync::Arc<Embedder>> {
    GLOBAL.get().cloned()
}

/// Embeds, outside of the database lock, the recent posts that have no vector yet.
pub async fn fill_missing(db: &std::sync::Mutex<rusqlite::Connection>) -> usize {
    let Some(e) = get() else { return 0 };
    let rows: Vec<(i64, String)> = {
        let c = db.lock().unwrap();
        let cutoff = crate::db::now() - 4 * 86400;
        c.prepare("SELECT id,title,summary FROM posts WHERE emb IS NULL AND published>=?1 ORDER BY published DESC LIMIT 400")
            .and_then(|mut s| s.query_map([cutoff], |r| Ok((r.get::<_, i64>(0)?, post_text(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?)))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    if rows.is_empty() {
        return 0;
    }
    let texts: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
    let vecs = match tokio::task::spawn_blocking(move || e.embed(&texts)).await {
        Ok(Ok(v)) => v,
        _ => return 0,
    };
    let c = db.lock().unwrap();
    let mut n = 0;
    for ((id, _), v) in rows.iter().zip(vecs) {
        if c.execute("UPDATE posts SET emb=?1 WHERE id=?2", rusqlite::params![to_blob(&v), id]).is_ok() {
            n += 1;
        }
    }
    n
}

pub struct Embedder {
    model: BertModel,
    tok: Tokenizer,
    dev: Device,
}

pub fn model_dir(db_path: &str) -> PathBuf {
    if let Ok(d) = std::env::var("ARGUS_MODEL_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    Path::new(db_path).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).join("models/minilm-l12-multilingual")
}

pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|(f, min)| std::fs::metadata(dir.join(f)).map(|m| m.len() >= *min).unwrap_or(false))
}

impl Embedder {
    pub fn load(dir: &Path) -> Result<Self> {
        let dev = Device::Cpu;
        let config: Config = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json"))?).context("config.json")?;
        let mut tok = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| anyhow!("tokenizer : {e}"))?;
        tok.with_padding(Some(PaddingParams { strategy: PaddingStrategy::BatchLongest, pad_id: 1, pad_token: "<pad>".into(), ..Default::default() }));
        tok.with_truncation(Some(TruncationParams { max_length: 128, ..Default::default() })).map_err(|e| anyhow!("{e}"))?;
        // SAFETY: the weight file is read-only for the life of the process.
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DType::F32, &dev)? };
        let model = BertModel::load(vb, &config).context("chargement du modèle")?;
        Ok(Self { model, tok, dev })
    }

    /// One unit-length vector per text (mean pooling over the real tokens, then L2 normalisation).
    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(16) {
            let enc = self.tok.encode_batch(chunk.to_vec(), true).map_err(|e| anyhow!("{e}"))?;
            let n = enc[0].get_ids().len();
            let ids: Vec<u32> = enc.iter().flat_map(|e| e.get_ids().iter().copied()).collect();
            let mask: Vec<u32> = enc.iter().flat_map(|e| e.get_attention_mask().iter().copied()).collect();
            let b = chunk.len();
            let ids = Tensor::from_vec(ids, (b, n), &self.dev)?;
            let mask = Tensor::from_vec(mask, (b, n), &self.dev)?;
            let types = ids.zeros_like()?;
            let hidden = self.model.forward(&ids, &types, Some(&mask))?; // (b, n, h)
            let m = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
            let sum = hidden.broadcast_mul(&m)?.sum(1)?;
            let cnt = m.sum(1)?.clamp(1e-9, f64::MAX)?;
            let mean = sum.broadcast_div(&cnt)?;
            for row in mean.to_vec2::<f32>()? {
                out.push(normalise(row));
            }
        }
        Ok(out)
    }
}

pub fn normalise(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= n);
    v
}

/// Both vectors are unit length: the dot product is the cosine.
pub fn cos(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn from_blob(b: &[u8]) -> Option<Vec<f32>> {
    (b.len() == DIM * 4).then(|| b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

/// Running mean of unit vectors, kept at unit length: the centre of a narrative.
pub fn fold(centre: &[f32], n: i64, v: &[f32]) -> Vec<f32> {
    let n = n.max(1) as f32;
    normalise(centre.iter().zip(v).map(|(c, x)| c * n + x).collect())
}

/// Drops what every title of a feed carries and says nothing about the story: a leading country
/// tag ("Cameroun :") and the trailing outlet name ("… - Actu Cameroun"). Left in, they make
/// unrelated stories look alike.
pub fn clean_title(title: &str) -> String {
    let mut t = title.trim().trim_end_matches(['-', '–', '|', ' ']).trim().to_string();
    for tag in ["Cameroun", "Cameroon"] {
        if let Some(rest) = t.strip_prefix(tag) {
            let r = rest.trim_start();
            if let Some(after) = r.strip_prefix([':', '-', '–']) {
                t = after.trim_start().to_string();
                break;
            }
        }
    }
    for sep in [" - ", " – ", " | "] {
        if let Some(i) = t.rfind(sep) {
            let tail = t[i + sep.len()..].trim();
            if i > 12 && tail.split_whitespace().count() <= 4 && tail.chars().count() <= 32 {
                t = t[..i].trim_end().to_string();
            }
        }
    }
    t
}

/// Text embedded for a post: the title carries the story, the summary adds context.
pub fn post_text(title: &str, summary: &str) -> String {
    let title = clean_title(title);
    let s: String = summary.chars().take(240).collect();
    if s.trim().is_empty() { title } else { format!("{title}. {s}") }
}

/// Downloads the three model files (public Hugging Face repository). Nothing about the
/// installation is sent: it is three plain GET requests.
pub async fn install(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(3600)).build()?;
    for (f, min) in FILES {
        let path = dir.join(f);
        if std::fs::metadata(&path).map(|m| m.len() >= *min).unwrap_or(false) {
            println!("  {f} : déjà présent");
            continue;
        }
        println!("  {f} : téléchargement…");
        let mut resp = http.get(format!("{HF}/{f}")).send().await?.error_for_status().map_err(|e| anyhow!("{}", e.without_url()))?;
        let tmp = dir.join(format!("{f}.part"));
        let mut file = std::fs::File::create(&tmp)?;
        use std::io::Write;
        while let Some(chunk) = resp.chunk().await.map_err(|e| anyhow!("{}", e.without_url()))? {
            file.write_all(&chunk)?;
        }
        drop(file);
        if std::fs::metadata(&tmp)?.len() < *min {
            std::fs::remove_file(&tmp).ok();
            anyhow::bail!("{f} : fichier incomplet");
        }
        std::fs::rename(&tmp, &path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_round_trip_and_fold_stay_unit_length() {
        let a = normalise((0..DIM).map(|i| (i % 7) as f32 - 3.0).collect());
        let b = normalise((0..DIM).map(|i| (i % 5) as f32 - 2.0).collect());
        assert_eq!(from_blob(&to_blob(&a)).unwrap(), a);
        assert!(from_blob(&[0u8; 12]).is_none());
        let c = fold(&a, 3, &b);
        assert!((cos(&c, &c) - 1.0).abs() < 1e-4);
        assert!((cos(&a, &a) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn titles_lose_country_tag_and_outlet_name() {
        assert_eq!(clean_title("Cameroun : une quinzaine de morts dans des combats - Actu Cameroun"), "une quinzaine de morts dans des combats");
        assert_eq!(clean_title("Cameroun: Lutte contre Boko Haram - Hommage aux forces armées camerounaises"), "Lutte contre Boko Haram - Hommage aux forces armées camerounaises");
        assert_eq!(clean_title("Cameroun/RDC • Les discrets prestataires"), "Cameroun/RDC • Les discrets prestataires");
        assert_eq!(clean_title("Cameroon army denies a coup attempt - ACTUALITÉS -"), "Cameroon army denies a coup attempt");
    }

    #[test]
    fn post_text_adds_a_short_summary() {
        assert_eq!(post_text("Titre", ""), "Titre");
        assert!(post_text("Titre", "Résumé").starts_with("Titre. "));
    }
}
