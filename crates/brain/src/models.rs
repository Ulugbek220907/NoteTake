use mindhabit_core::Note;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainSearchHit {
    pub note: Note,
    pub score: f64,
    pub fts_score: f64,
    pub semantic_score: f64,
    pub matched_via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelatedNote {
    pub note_id: String,
    pub title: String,
    pub date: Option<String>,
    pub tags: Vec<String>,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HabitInsight {
    pub category: String,
    pub habit_id: Option<String>,
    pub habit_name: Option<String>,
    pub title: String,
    pub message: String,
    pub impact_score: f64,
    pub sample_days: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklySnapshot {
    pub period_start: String,
    pub period_end: String,
    pub completion_rate: f64,
    pub prev_completion_rate: f64,
    pub avg_mood: Option<f64>,
    pub avg_energy: Option<f64>,
    pub focus_minutes: i64,
    pub notes_written: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightsReport {
    pub snapshot: WeeklySnapshot,
    pub insights: Vec<HabitInsight>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalModelInfo {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainStatus {
    pub embedding_engine: String,
    pub neural_model_installed: bool,
    pub indexed_notes: usize,
    pub total_notes: usize,
    pub llm_supported: bool,
    pub gguf_models: Vec<LocalModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainAnswer {
    pub answer: String,
    pub sources: Vec<BrainSearchHit>,
    pub used_llm: bool,
    pub model_name: Option<String>,
    pub elapsed_ms: u64,
}
