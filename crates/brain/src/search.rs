use crate::embeddings::{
    BrainEmbedder, cosine_similarity, load_embeddings_map, sync_note_embeddings,
};
use crate::models::{BrainSearchHit, RelatedNote};
use anyhow::Result;
use mindhabit_core::{CoreDb, Note, NoteFilter};
use std::collections::{HashMap, HashSet};

/// Combines SQLite FTS5 BM25 keyword scores with vector cosine similarity.
pub fn hybrid_search(
    db: &mut CoreDb,
    embedder: &BrainEmbedder,
    query: &str,
    limit: usize,
) -> Result<Vec<BrainSearchHit>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    sync_note_embeddings(db, embedder)?;
    let max_hits = limit.clamp(1, 50);

    let fts_hits = db.search_notes_fts(trimmed, max_hits * 3)?;
    let max_fts = fts_hits
        .iter()
        .map(|h| h.score)
        .fold(0.0_f64, f64::max)
        .max(1e-6);

    let mut fts_scores: HashMap<String, f64> = HashMap::new();
    let mut notes_by_id: HashMap<String, Note> = HashMap::new();
    for h in fts_hits {
        let norm = (h.score / max_fts).clamp(0.0, 1.0);
        fts_scores.insert(h.note.id.clone(), norm);
        notes_by_id.insert(h.note.id.clone(), h.note);
    }

    let query_vec = embedder.embed(trimmed)?;
    let embeddings = load_embeddings_map(db, embedder.model_id())?;

    if notes_by_id.len() < embeddings.len() {
        for n in db.list_notes(NoteFilter {
            limit: Some(50_000),
            ..Default::default()
        })? {
            notes_by_id.entry(n.id.clone()).or_insert(n);
        }
    }

    let mut combined: Vec<BrainSearchHit> = Vec::new();
    for (id, note) in notes_by_id {
        let fts = fts_scores.get(&id).copied().unwrap_or(0.0);
        let sem = embeddings
            .get(&id)
            .map(|v| f64::from(cosine_similarity(&query_vec, v).max(0.0)))
            .unwrap_or(0.0);

        // Require at least a modest signal from FTS or semantic similarity
        if fts <= 0.0 && sem < 0.08 {
            continue;
        }

        let (score, matched_via) = if fts > 0.0 && sem > 0.12 {
            (0.45 * fts + 0.55 * sem, "hybrid")
        } else if fts > 0.0 {
            (0.45 * fts + 0.55 * sem, "fts")
        } else {
            (sem * 0.85, "semantic")
        };

        combined.push(BrainSearchHit {
            note,
            score,
            fts_score: fts,
            semantic_score: sem,
            matched_via: matched_via.to_string(),
        });
    }

    combined.sort_by(|a, b| b.score.total_cmp(&a.score));
    combined.truncate(max_hits);
    Ok(combined)
}

pub fn find_related_notes(
    db: &mut CoreDb,
    embedder: &BrainEmbedder,
    note_id: &str,
    limit: usize,
) -> Result<Vec<RelatedNote>> {
    sync_note_embeddings(db, embedder)?;
    let target = db.get_note(note_id)?;
    let embeddings = load_embeddings_map(db, embedder.model_id())?;
    let Some(target_vec) = embeddings.get(note_id) else {
        return Ok(Vec::new());
    };

    let target_tags: HashSet<&str> = target.tags.iter().map(String::as_str).collect();
    let all_notes = db.list_notes(NoteFilter {
        limit: Some(50_000),
        ..Default::default()
    })?;

    let mut related = Vec::new();
    for note in all_notes {
        if note.id == note_id {
            continue;
        }
        let sem = embeddings
            .get(&note.id)
            .map(|v| f64::from(cosine_similarity(target_vec, v).max(0.0)))
            .unwrap_or(0.0);
        let shared_tags = note
            .tags
            .iter()
            .filter(|t| target_tags.contains(t.as_str()))
            .count();
        let boost = (shared_tags as f64 * 0.08).min(0.24);
        let sim = (sem + boost).min(1.0);

        if sim >= 0.14 {
            related.push(RelatedNote {
                note_id: note.id,
                title: note.title,
                date: note.date,
                tags: note.tags,
                similarity: sim,
            });
        }
    }

    related.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    related.truncate(limit.clamp(1, 20));
    Ok(related)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindhabit_core::UpsertNoteInput;

    #[test]
    fn hybrid_search_and_related_notes_work() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let n1 = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Strength Training Log".into(),
                body_md: "Squats and deadlifts felt strong after creatine.".into(),
                tags: vec!["fitness".into(), "gym".into()],
                date: Some("2026-11-28".into()),
                habit_id: None,
                pinned: false,
            })
            .unwrap();
        let n2 = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Recovery & Protein".into(),
                body_md: "Gym recovery improved with extra sleep and protein.".into(),
                tags: vec!["fitness".into(), "nutrition".into()],
                date: Some("2026-11-29".into()),
                habit_id: None,
                pinned: false,
            })
            .unwrap();
        let _n3 = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Grocery List".into(),
                body_md: "Apples, milk, sourdough bread.".into(),
                tags: vec!["errands".into()],
                date: None,
                habit_id: None,
                pinned: false,
            })
            .unwrap();

        let embedder = BrainEmbedder::Lightweight;
        let hits = hybrid_search(&mut db, &embedder, "gym strength recovery", 5).unwrap();
        assert!(!hits.is_empty());
        assert!(hits[0].note.id == n1.id || hits[0].note.id == n2.id);

        let related = find_related_notes(&mut db, &embedder, &n1.id, 5).unwrap();
        assert!(!related.is_empty());
        assert_eq!(related[0].note_id, n2.id);
    }
}
