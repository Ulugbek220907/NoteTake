use crate::db::CoreDb;
use crate::error::{CoreError, Result};
use crate::models::{DailyCheckin, Note, NoteFilter, NoteHit, UpsertNoteInput};
use chrono::{NaiveDate, Utc};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

pub fn validate_date(date: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| CoreError::Validation(format!("invalid date '{date}', expected YYYY-MM-DD")))
}

fn sanitize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in tags {
        let cleaned = raw.trim().trim_start_matches('#').to_lowercase();
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
        }
    }
    out
}

fn row_to_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    let tags_json: String = row.get(3)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    let pinned_int: i64 = row.get(6)?;
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body_md: row.get(2)?,
        tags,
        date: row.get(4)?,
        habit_id: row.get(5)?,
        pinned: pinned_int != 0,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

impl CoreDb {
    pub fn upsert_checkin(
        &mut self,
        date: &str,
        mood: Option<u8>,
        energy: Option<u8>,
        summary: &str,
    ) -> Result<DailyCheckin> {
        validate_date(date)?;
        if let Some(m) = mood {
            if !(1..=5).contains(&m) {
                return Err(CoreError::Validation("mood must be between 1 and 5".into()));
            }
        }
        if let Some(e) = energy {
            if !(1..=5).contains(&e) {
                return Err(CoreError::Validation(
                    "energy must be between 1 and 5".into(),
                ));
            }
        }

        let now = Utc::now().timestamp();
        self.conn.execute(
            "
            INSERT INTO daily_checkins (date, mood, energy, summary, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(date) DO UPDATE SET
                mood = excluded.mood,
                energy = excluded.energy,
                summary = excluded.summary,
                updated_at = excluded.updated_at
            ",
            params![date, mood.map(i64::from), energy.map(i64::from), summary.trim(), now],
        )?;

        self.get_checkin(date)
    }

    pub fn get_checkin(&self, date: &str) -> Result<DailyCheckin> {
        validate_date(date)?;
        let existing = self
            .conn
            .query_row(
                "SELECT date, mood, energy, summary, updated_at FROM daily_checkins WHERE date = ?1",
                params![date],
                |row| {
                    let mood: Option<i64> = row.get(1)?;
                    let energy: Option<i64> = row.get(2)?;
                    Ok(DailyCheckin {
                        date: row.get(0)?,
                        mood: mood.map(|v| v as u8),
                        energy: energy.map(|v| v as u8),
                        summary: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;

        Ok(existing.unwrap_or(DailyCheckin {
            date: date.to_string(),
            mood: None,
            energy: None,
            summary: String::new(),
            updated_at: 0,
        }))
    }

    pub fn list_checkins(&self) -> Result<Vec<DailyCheckin>> {
        let mut stmt = self.conn.prepare(
            "SELECT date, mood, energy, summary, updated_at FROM daily_checkins ORDER BY date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let mood: Option<i64> = row.get(1)?;
            let energy: Option<i64> = row.get(2)?;
            Ok(DailyCheckin {
                date: row.get(0)?,
                mood: mood.map(|v| v as u8),
                energy: energy.map(|v| v as u8),
                summary: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_note(&mut self, input: UpsertNoteInput) -> Result<Note> {
        if let Some(ref date) = input.date {
            if !date.trim().is_empty() {
                validate_date(date)?;
            }
        }
        let title = input.title.trim().to_string();
        if title.is_empty() && input.body_md.trim().is_empty() {
            return Err(CoreError::Validation(
                "note must have a title or body".into(),
            ));
        }

        let now = Utc::now().timestamp();
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let tags = sanitize_tags(input.tags);
        let tags_json = serde_json::to_string(&tags)?;
        let tags_fts = tags.join(" ");
        let date_opt = input.date.filter(|s| !s.trim().is_empty());
        let habit_opt = input.habit_id.filter(|s| !s.trim().is_empty());
        let final_title = if title.is_empty() {
            "Untitled Note".to_string()
        } else {
            title
        };

        let tx = self.conn.transaction()?;
        let habit_opt = match habit_opt {
            Some(h) => tx
                .query_row("SELECT id FROM habits WHERE id = ?1", params![h], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?,
            None => None,
        };
        let existing_created: Option<i64> = tx
            .query_row(
                "SELECT created_at FROM notes WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let created_at = existing_created.unwrap_or(now);

        tx.execute(
            "
            INSERT INTO notes (id, title, body_md, tags_json, date, habit_id, pinned, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                body_md = excluded.body_md,
                tags_json = excluded.tags_json,
                date = excluded.date,
                habit_id = excluded.habit_id,
                pinned = excluded.pinned,
                updated_at = excluded.updated_at
            ",
            params![
                id,
                final_title,
                input.body_md,
                tags_json,
                date_opt,
                habit_opt,
                i64::from(input.pinned),
                created_at,
                now
            ],
        )?;

        tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![id])?;
        tx.execute(
            "INSERT INTO notes_fts (note_id, title, body_md, tags) VALUES (?1, ?2, ?3, ?4)",
            params![id, final_title, input.body_md, tags_fts],
        )?;
        // Content changed: drop cached vectors so the brain re-embeds this note
        // (timestamps alone miss edits made within the same second).
        tx.execute("DELETE FROM note_embeddings WHERE note_id = ?1", params![id])?;
        tx.commit()?;

        self.get_note(&id)
    }

    pub fn get_note(&self, id: &str) -> Result<Note> {
        self.conn
            .query_row(
                "
                SELECT id, title, body_md, tags_json, date, habit_id, pinned, created_at, updated_at
                FROM notes WHERE id = ?1
                ",
                params![id],
                row_to_note,
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("note '{id}' not found")))
    }

    pub fn delete_note(&mut self, id: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("note '{id}' not found")));
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_notes(&self, filter: NoteFilter) -> Result<Vec<Note>> {
        use rusqlite::types::Value;

        // Filters are applied in SQL so that LIMIT counts matching notes only.
        let mut sql = String::from(
            "SELECT id, title, body_md, tags_json, date, habit_id, pinned, created_at, updated_at
             FROM notes WHERE 1 = 1",
        );
        let mut args: Vec<Value> = Vec::new();

        if let Some(d) = filter.date.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            sql.push_str(" AND date = ?");
            args.push(Value::Text(d.to_string()));
        }
        if let Some(h) = filter.habit_id.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
            sql.push_str(" AND habit_id = ?");
            args.push(Value::Text(h.to_string()));
        }
        if let Some(tag) = filter
            .tag
            .as_deref()
            .map(|t| t.trim().trim_start_matches('#').to_lowercase())
            .filter(|t| !t.is_empty())
        {
            sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(notes.tags_json) WHERE json_each.value = ?)");
            args.push(Value::Text(tag));
        }
        sql.push_str(" ORDER BY pinned DESC, updated_at DESC LIMIT ?");
        args.push(Value::Integer(filter.limit.unwrap_or(200).max(1) as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), row_to_note)?;
        let mut notes = Vec::new();
        for row in rows {
            notes.push(row?);
        }
        Ok(notes)
    }

    /// Safe FTS5 full-text search returning matching notes ordered by weighted BM25 score.
    pub fn search_notes_fts(&self, raw_query: &str, limit: usize) -> Result<Vec<NoteHit>> {
        let fts_query = build_safe_fts_query(raw_query);
        let Some(query) = fts_query else {
            return Ok(Vec::new());
        };

        let mut stmt = self.conn.prepare(
            "
            SELECT n.id, n.title, n.body_md, n.tags_json, n.date, n.habit_id, n.pinned, n.created_at, n.updated_at,
                   -bm25(notes_fts, 3.0, 1.0, 2.0) AS score
            FROM notes_fts
            JOIN notes n ON n.id = notes_fts.note_id
            WHERE notes_fts MATCH ?1
            ORDER BY score DESC, n.updated_at DESC
            LIMIT ?2
            ",
        )?;

        let rows = stmt.query_map(params![query, limit.max(1) as i64], |row| {
            let note = row_to_note(row)?;
            let score: f64 = row.get(9)?;
            Ok(NoteHit { note, score })
        })?;

        let mut hits = Vec::new();
        for row in rows {
            hits.push(row?);
        }
        Ok(hits)
    }

    pub fn list_all_tags(&self) -> Result<Vec<String>> {
        let notes = self.list_notes(NoteFilter {
            limit: Some(5000),
            ..Default::default()
        })?;
        let mut tags = Vec::new();
        for n in notes {
            for t in n.tags {
                if !tags.contains(&t) {
                    tags.push(t);
                }
            }
        }
        tags.sort();
        Ok(tags)
    }
}

fn build_safe_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|s| s.chars().count() >= 2)
        .take(12)
        .map(|s| format!("\"{}\"*", s.to_lowercase()))
        .collect();

    if tokens.is_empty() {
        let fallback: Vec<String> = raw
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .take(4)
            .map(|s| format!("\"{}\"*", s.to_lowercase()))
            .collect();
        if fallback.is_empty() {
            None
        } else {
            Some(fallback.join(" OR "))
        }
    } else {
        Some(tokens.join(" OR "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_crud_and_fts_search_work_with_punctuation() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let n1 = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Morning Run Reflection".into(),
                body_md: "Felt energized after running 5km in the park.".into(),
                tags: vec!["#Fitness".into(), "running".into()],
                date: Some("2026-11-30".into()),
                habit_id: None,
                pinned: true,
            })
            .unwrap();

        let _n2 = db
            .upsert_note(UpsertNoteInput {
                id: None,
                title: "Late Sleep Note".into(),
                body_md: "Slept late and felt tired during focus session.".into(),
                tags: vec!["sleep".into()],
                date: Some("2026-11-29".into()),
                habit_id: None,
                pinned: false,
            })
            .unwrap();

        assert_eq!(n1.tags, vec!["fitness", "running"]);

        // Punctuation like '?', '-', ':' must never crash FTS5
        let hits = db
            .search_notes_fts("Why did I feel energized: running?", 10)
            .unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].note.id, n1.id);

        db.delete_note(&n1.id).unwrap();
        let hits_after = db.search_notes_fts("energized", 10).unwrap();
        assert!(hits_after.is_empty());
    }

    #[test]
    fn list_notes_filters_before_limit() {
        let mut db = CoreDb::open_in_memory().unwrap();
        for i in 0..5 {
            db.upsert_note(UpsertNoteInput {
                id: None,
                title: format!("Plain {i}"),
                body_md: "x".into(),
                tags: vec![],
                date: None,
                habit_id: None,
                pinned: false,
            })
            .unwrap();
        }
        db.upsert_note(UpsertNoteInput {
            id: None,
            title: "Tagged".into(),
            body_md: "y".into(),
            tags: vec!["focus".into()],
            date: None,
            habit_id: None,
            pinned: false,
        })
        .unwrap();
        // Make the tagged note the oldest so a post-LIMIT filter would miss it.
        db.conn
            .execute("UPDATE notes SET updated_at = 0 WHERE title = 'Tagged'", [])
            .unwrap();
        let hits = db
            .list_notes(NoteFilter {
                tag: Some("#Focus".into()),
                limit: Some(2),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Tagged");
    }

    #[test]
    fn checkin_validates_bounds() {
        let mut db = CoreDb::open_in_memory().unwrap();
        assert!(db.upsert_checkin("2026-11-30", Some(6), Some(3), "").is_err());
        let c = db
            .upsert_checkin("2026-11-30", Some(4), Some(5), "Great focus")
            .unwrap();
        assert_eq!(c.mood, Some(4));
        assert_eq!(c.energy, Some(5));
    }
}
