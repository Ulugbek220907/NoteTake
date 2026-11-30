pub mod embeddings;
pub mod insights;
pub mod llm;
pub mod models;
pub mod search;

pub use embeddings::{BrainEmbedder, sync_note_embeddings};
pub use insights::generate_insights;
pub use llm::{
    BrainContext, answer_with_context, ask_brain, list_local_gguf_models, prepare_brain_context,
};
pub use models::*;
pub use search::{find_related_notes, hybrid_search};
