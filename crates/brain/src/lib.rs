pub mod embeddings;
pub mod insights;
pub mod llm;
pub mod models;
pub mod search;

pub use embeddings::{BrainEmbedder, sync_note_embeddings};
pub use insights::generate_insights;
pub use llm::{ask_brain, list_local_gguf_models};
pub use models::*;
pub use search::{find_related_notes, hybrid_search};
