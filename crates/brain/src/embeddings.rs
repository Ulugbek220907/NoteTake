#[cfg(feature = "neural")]
use anyhow::Context;
use anyhow::Result;
use chrono::Utc;
use mindhabit_core::{CoreDb, Note, NoteFilter};
use rusqlite::params;
use std::collections::HashMap;
use std::path::Path;

pub const EMBEDDING_DIM: usize = 384;
pub const LIGHTWEIGHT_MODEL_ID: &str = "trigram-hash-v1";
pub const NEURAL_MODEL_ID: &str = "minilm-l6-v2";

#[cfg(feature = "neural")]
mod neural {
    use super::{EMBEDDING_DIM, Result};
    use candle_core::{Device, Tensor};
    use candle_nn::VarBuilder;
    use candle_transformers::models::bert::{BertModel, Config, DTYPE};
    use std::path::Path;
    use tokenizers::Tokenizer;

    pub struct MiniLmRunner {
        model: BertModel,
        tokenizer: Tokenizer,
        device: Device,
    }

    impl MiniLmRunner {
        pub fn try_load(model_dir: &Path) -> Result<Option<Self>> {
            let config_path = model_dir.join("config.json");
            let tokenizer_path = model_dir.join("tokenizer.json");
            let weights_path = model_dir.join("model.safetensors");

            if !config_path.exists() || !tokenizer_path.exists() || !weights_path.exists() {
                return Ok(None);
            }

            let config_str = std::fs::read_to_string(&config_path)
                .with_context_err("failed to read MiniLM config.json")?;
            let config: Config = serde_json::from_str(&config_str)?;
            let tokenizer = Tokenizer::from_file(&tokenizer_path)
                .map_err(|e| anyhow::anyhow!("failed to load MiniLM tokenizer.json: {e}"))?;

            let device = Device::Cpu;
            // Safety: weights file resides in app-private storage and is read-only during inference.
            let vb =
                unsafe { VarBuilder::from_mmaped_safetensors(&[weights_path], DTYPE, &device)? };
            let model = BertModel::load(vb, &config)?;

            Ok(Some(Self {
                model,
                tokenizer,
                device,
            }))
        }

        pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(vec![0.0; EMBEDDING_DIM]);
            }

            let encoding = self
                .tokenizer
                .encode(trimmed, true)
                .map_err(|e| anyhow::anyhow!("tokenizer encode failed: {e}"))?;

            let max_len = 256usize;
            let ids: Vec<u32> = encoding.get_ids().iter().copied().take(max_len).collect();
            let mask: Vec<u32> = encoding
                .get_attention_mask()
                .iter()
                .copied()
                .take(max_len)
                .collect();

            if ids.is_empty() || mask.iter().all(|&m| m == 0) {
                return Ok(vec![0.0; EMBEDDING_DIM]);
            }

            let token_ids = Tensor::new(ids.as_slice(), &self.device)?.unsqueeze(0)?;
            let attention_mask = Tensor::new(mask.as_slice(), &self.device)?.unsqueeze(0)?;
            let token_type_ids = token_ids.zeros_like()?;

            let hidden =
                self.model
                    .forward(&token_ids, &token_type_ids, Some(&attention_mask))?;

            let mask_f = attention_mask.to_dtype(DTYPE)?.unsqueeze(2)?;
            let sum_mask = mask_f.sum(1)?.clamp(1e-9, f64::MAX)?;
            let pooled = hidden.broadcast_mul(&mask_f)?.sum(1)?;
            let mean_pooled = pooled.broadcast_div(&sum_mask)?;
            let norm = mean_pooled
                .sqr()?
                .sum_keepdim(1)?
                .sqrt()?
                .clamp(1e-12, f64::MAX)?;
            let normalized = mean_pooled.broadcast_div(&norm)?;

            Ok(normalized.squeeze(0)?.to_vec1::<f32>()?)
        }
    }

    trait ContextExt<T> {
        fn with_context_err(self, msg: &str) -> anyhow::Result<T>;
    }

    impl<T, E: std::error::Error + Send + Sync + 'static> ContextExt<T> for std::result::Result<T, E> {
        fn with_context_err(self, msg: &str) -> anyhow::Result<T> {
            self.map_err(|e| anyhow::anyhow!("{msg}: {e}"))
        }
    }
}

pub enum BrainEmbedder {
    Lightweight,
    #[cfg(feature = "neural")]
    MiniLm(Box<neural::MiniLmRunner>),
}

impl BrainEmbedder {
    /// Initializes the best available offline embedder from `models_dir/minilm`.
    /// Falls back cleanly to the zero-download pure-Rust trigram hash embedder.
    pub fn load(models_dir: &Path) -> Self {
        #[cfg(feature = "neural")]
        {
            let minilm_dir = models_dir.join("minilm");
            if let Ok(Some(runner)) = neural::MiniLmRunner::try_load(&minilm_dir) {
                return Self::MiniLm(Box::new(runner));
            }
        }
        #[cfg(not(feature = "neural"))]
        let _ = models_dir;

        Self::Lightweight
    }

    pub fn model_id(&self) -> &'static str {
        match self {
            Self::Lightweight => LIGHTWEIGHT_MODEL_ID,
            #[cfg(feature = "neural")]
            Self::MiniLm(_) => NEURAL_MODEL_ID,
        }
    }

    pub fn is_neural(&self) -> bool {
        match self {
            Self::Lightweight => false,
            #[cfg(feature = "neural")]
            Self::MiniLm(_) => true,
        }
    }

    pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
        match self {
            Self::Lightweight => Ok(embed_lightweight(text)),
            #[cfg(feature = "neural")]
            Self::MiniLm(runner) => runner
                .embed(text)
                .with_context(|| "neural MiniLM embedding failed"),
        }
    }
}

pub fn note_to_embed_text(note: &Note) -> String {
    if note.tags.is_empty() {
        format!("{}\n{}", note.title, note.body_md)
    } else {
        format!(
            "{}\nTags: {}\n{}",
            note.title,
            note.tags.join(", "),
            note.body_md
        )
    }
}

/// Fast zero-dependency 384-dim signed feature-hashing embedder over word unigrams,
/// word bigrams, and character trigrams. Provides instant fuzzy semantic recall even
/// before any neural model weights are downloaded.
pub fn embed_lightweight(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; EMBEDDING_DIM];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.chars().count() >= 2)
        .collect();

    for w in &words {
        accumulate_feature(&mut vec, w.as_bytes(), 2.2);
        let chars: Vec<char> = w.chars().collect();
        if chars.len() >= 3 {
            for win in chars.windows(3) {
                let trigram: String = win.iter().collect();
                accumulate_feature(&mut vec, trigram.as_bytes(), 1.0);
            }
        }
    }

    for pair in words.windows(2) {
        let bigram = format!("{} {}", pair[0], pair[1]);
        accumulate_feature(&mut vec, bigram.as_bytes(), 1.6);
    }

    normalize_l2(&mut vec);
    vec
}

fn accumulate_feature(vec: &mut [f32], bytes: &[u8], weight: f32) {
    let h1 = fnv1a_64(bytes, 0xcbf2_9ce4_8422_2325);
    let h2 = fnv1a_64(bytes, 0x8422_2325_cbf2_9ce4);
    let idx = (h1 as usize) % vec.len();
    let sign = if (h2 & 1) == 0 { 1.0 } else { -1.0 };
    vec[idx] += sign * weight;
}

fn fnv1a_64(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = seed;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

pub fn normalize_l2(vec: &mut [f32]) {
    let norm: f32 = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for v in vec.iter_mut() {
            *v /= norm;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|y| y * y).sum::<f32>().sqrt();
    if na <= 1e-12 || nb <= 1e-12 {
        0.0
    } else {
        (dot / (na * nb)).clamp(-1.0, 1.0)
    }
}

pub fn pack_f32_le(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

pub fn unpack_f32_le(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

/// Incrementally computes and caches embeddings for any notes that are new or updated
/// for the active embedding engine.
pub fn sync_note_embeddings(db: &mut CoreDb, embedder: &BrainEmbedder) -> Result<usize> {
    let model_id = embedder.model_id();
    let notes = db.list_notes(NoteFilter {
        limit: Some(50_000),
        ..Default::default()
    })?;

    let mut existing: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = db.conn().prepare(
            "SELECT note_id, updated_at FROM note_embeddings WHERE model_id = ?1",
        )?;
        let rows = stmt.query_map(params![model_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        for r in rows {
            let (id, ts) = r?;
            existing.insert(id, ts);
        }
    }

    let stale: Vec<&Note> = notes
        .iter()
        .filter(|n| existing.get(&n.id).copied().unwrap_or(-1) < n.updated_at)
        .collect();

    if stale.is_empty() {
        return Ok(0);
    }

    let mut computed = Vec::with_capacity(stale.len());
    for note in stale {
        let vec = embedder.embed(&note_to_embed_text(note))?;
        computed.push((note.id.clone(), note.updated_at, vec));
    }

    let now = Utc::now().timestamp();
    let count = computed.len();
    let tx = db.conn_mut().transaction()?;
    for (note_id, note_updated_at, vec) in computed {
        let ts = now.max(note_updated_at);
        let blob = pack_f32_le(&vec);
        tx.execute(
            "
            INSERT INTO note_embeddings (note_id, model_id, dim, vector_blob, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(note_id, model_id) DO UPDATE SET
                dim = excluded.dim,
                vector_blob = excluded.vector_blob,
                updated_at = excluded.updated_at
            ",
            params![note_id, model_id, vec.len() as i64, blob, ts],
        )?;
    }
    tx.commit()?;

    Ok(count)
}

pub fn count_indexed_notes(db: &CoreDb, model_id: &str) -> Result<usize> {
    let count: i64 = db.conn().query_row(
        "SELECT COUNT(*) FROM note_embeddings WHERE model_id = ?1",
        params![model_id],
        |r| r.get(0),
    )?;
    Ok(count as usize)
}

pub fn load_embeddings_map(db: &CoreDb, model_id: &str) -> Result<HashMap<String, Vec<f32>>> {
    let mut stmt = db.conn().prepare(
        "SELECT note_id, vector_blob FROM note_embeddings WHERE model_id = ?1",
    )?;
    let rows = stmt.query_map(params![model_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
    })?;
    let mut map = HashMap::new();
    for r in rows {
        let (id, blob) = r?;
        map.insert(id, unpack_f32_le(&blob));
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindhabit_core::UpsertNoteInput;

    #[test]
    fn lightweight_embedder_ranks_semantic_overlap_higher() {
        let a = embed_lightweight("morning running workout cardio fitness park");
        let b = embed_lightweight("jogging and cardio exercise in the morning");
        let c = embed_lightweight("rust sqlite database migration schema");

        assert!(cosine_similarity(&a, &b) > cosine_similarity(&a, &c));
    }

    #[test]
    fn sync_note_embeddings_indexes_once_and_updates_on_edit() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let note = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Sleep & Focus".into(),
                body_md: "Deep work goes smoothly after 8 hours of sleep.".into(),
                tags: vec!["sleep".into()],
                date: Some("2026-11-30".into()),
                habit_id: None,
                pinned: false,
            })
            .unwrap();

        let embedder = BrainEmbedder::Lightweight;
        assert_eq!(sync_note_embeddings(&mut db, &embedder).unwrap(), 1);
        assert_eq!(sync_note_embeddings(&mut db, &embedder).unwrap(), 0);
        assert_eq!(count_indexed_notes(&db, LIGHTWEIGHT_MODEL_ID).unwrap(), 1);
        assert!(load_embeddings_map(&db, LIGHTWEIGHT_MODEL_ID).unwrap().contains_key(&note.id));
    }
}
