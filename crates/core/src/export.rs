use crate::db::CoreDb;
use crate::error::{CoreError, Result};
use crate::models::{AppExport, Habit, HabitLog, ImportStats, Note};
use chrono::Utc;
use crate::notes::validate_date;
use rusqlite::{OptionalExtension, params};
use std::path::Path;

impl CoreDb {
    pub fn export_json(&self) -> Result<String> {
        let export = AppExport {
            version: 1,
            exported_at: Utc::now().timestamp(),
            habits: self.list_habits(true)?,
            habit_logs: self.list_all_logs()?,
            daily_checkins: self.list_checkins()?,
            notes: self.list_notes(crate::models::NoteFilter {
                limit: Some(100_000),
                ..Default::default()
            })?,
        };
        Ok(serde_json::to_string_pretty(&export)?)
    }

    pub fn import_json(&mut self, json_str: &str, replace_existing: bool) -> Result<ImportStats> {
        let data: AppExport = serde_json::from_str(json_str)?;
        if data.version != 1 {
            return Err(CoreError::Validation(format!(
                "unsupported export version {}",
                data.version
            )));
        }

        let tx = self.conn.transaction()?;
        if replace_existing {
            tx.execute_batch(
                "
                DELETE FROM note_embeddings;
                DELETE FROM notes_fts;
                DELETE FROM notes;
                DELETE FROM daily_checkins;
                DELETE FROM active_timers;
                DELETE FROM habit_logs;
                DELETE FROM habits;
                ",
            )?;
        }

        for h in &data.habits {
            upsert_habit_tx(&tx, h)?;
        }
        let mut habit_logs = 0usize;
        for l in &data.habit_logs {
            // Skip orphaned or malformed logs instead of failing the whole import.
            if validate_date(&l.date).is_err() || !habit_exists(&tx, &l.habit_id)? {
                continue;
            }
            upsert_log_tx(&tx, l)?;
            habit_logs += 1;
        }
        let mut daily_checkins = 0usize;
        for c in &data.daily_checkins {
            if validate_date(&c.date).is_err() {
                continue;
            }
            daily_checkins += 1;
            tx.execute(
                "
                INSERT INTO daily_checkins (date, mood, energy, summary, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(date) DO UPDATE SET
                    mood = excluded.mood,
                    energy = excluded.energy,
                    summary = excluded.summary,
                    updated_at = excluded.updated_at
                ",
                params![
                    c.date,
                    c.mood.map(i64::from),
                    c.energy.map(i64::from),
                    c.summary,
                    c.updated_at
                ],
            )?;
        }
        for n in &data.notes {
            let mut note = n.clone();
            if let Some(ref hid) = note.habit_id {
                if !habit_exists(&tx, hid)? {
                    note.habit_id = None;
                }
            }
            upsert_note_tx(&tx, &note)?;
        }

        tx.commit()?;

        Ok(ImportStats {
            habits: data.habits.len(),
            habit_logs,
            daily_checkins,
            notes: data.notes.len(),
        })
    }

    /// Writes Obsidian/Git-friendly Markdown notes with YAML frontmatter plus JSON habit records.
    pub fn export_markdown_bundle<P: AsRef<Path>>(&self, output_dir: P) -> Result<usize> {
        let dir = output_dir.as_ref();
        let notes_dir = dir.join("notes");
        std::fs::create_dir_all(&notes_dir)?;

        let notes = self.list_notes(crate::models::NoteFilter {
            limit: Some(100_000),
            ..Default::default()
        })?;

        for note in &notes {
            let safe_slug: String = note
                .title
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect::<String>()
                .trim_matches('-')
                .chars()
                .take(48)
                .collect();
            let prefix = note.date.as_deref().unwrap_or("undated");
            let short_id: String = note.id.chars().take(8).collect();
            let filename = if safe_slug.is_empty() {
                format!("{prefix}-{short_id}.md")
            } else {
                format!("{prefix}-{safe_slug}-{short_id}.md")
            };

            let tags_yaml = serde_json::to_string(&note.tags)?;
            let frontmatter = format!(
                "---\nid: \"{}\"\ntitle: {}\ntags: {}\ndate: {}\nhabit_id: {}\npinned: {}\ncreated_at: {}\nupdated_at: {}\n---\n\n{}",
                note.id,
                serde_json::to_string(&note.title)?,
                tags_yaml,
                note.date.as_deref().unwrap_or("null"),
                note.habit_id.as_deref().unwrap_or("null"),
                note.pinned,
                note.created_at,
                note.updated_at,
                note.body_md
            );
            std::fs::write(notes_dir.join(filename), frontmatter)?;
        }

        let habits_json = serde_json::to_string_pretty(&self.list_habits(true)?)?;
        let logs_json = serde_json::to_string_pretty(&self.list_all_logs()?)?;
        let checkins_json = serde_json::to_string_pretty(&self.list_checkins()?)?;

        std::fs::write(dir.join("habits.json"), habits_json)?;
        std::fs::write(dir.join("habit_logs.json"), logs_json)?;
        std::fs::write(dir.join("daily_checkins.json"), checkins_json)?;

        Ok(notes.len())
    }
}

fn habit_exists(tx: &rusqlite::Transaction<'_>, habit_id: &str) -> Result<bool> {
    Ok(tx
        .query_row("SELECT 1 FROM habits WHERE id = ?1", params![habit_id], |_| Ok(()))
        .optional()?
        .is_some())
}

fn upsert_habit_tx(tx: &rusqlite::Transaction<'_>, h: &Habit) -> Result<()> {
    let sched = serde_json::to_string(&h.schedule)?;
    tx.execute(
        "
        INSERT INTO habits (id, name, description, kind, target_value, unit, schedule_json, color, archived, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            description = excluded.description,
            kind = excluded.kind,
            target_value = excluded.target_value,
            unit = excluded.unit,
            schedule_json = excluded.schedule_json,
            color = excluded.color,
            archived = excluded.archived
        ",
        params![
            h.id,
            h.name,
            h.description,
            h.kind.as_str(),
            h.target_value,
            h.unit,
            sched,
            h.color,
            i64::from(h.archived),
            h.created_at
        ],
    )?;
    Ok(())
}

fn upsert_log_tx(tx: &rusqlite::Transaction<'_>, l: &HabitLog) -> Result<()> {
    tx.execute(
        "
        INSERT INTO habit_logs (id, habit_id, date, value, duration_secs, note_id, logged_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(id) DO UPDATE SET
            value = excluded.value,
            duration_secs = excluded.duration_secs,
            note_id = excluded.note_id,
            logged_at = excluded.logged_at
        ",
        params![
            l.id,
            l.habit_id,
            l.date,
            l.value,
            l.duration_secs,
            l.note_id,
            l.logged_at
        ],
    )?;
    Ok(())
}

fn upsert_note_tx(tx: &rusqlite::Transaction<'_>, n: &Note) -> Result<()> {
    let tags_json = serde_json::to_string(&n.tags)?;
    let tags_fts = n.tags.join(" ");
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
            n.id,
            n.title,
            n.body_md,
            tags_json,
            n.date,
            n.habit_id,
            i64::from(n.pinned),
            n.created_at,
            n.updated_at
        ],
    )?;
    tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![n.id])?;
    tx.execute(
        "INSERT INTO notes_fts (note_id, title, body_md, tags) VALUES (?1, ?2, ?3, ?4)",
        params![n.id, n.title, n.body_md, tags_fts],
    )?;
    tx.execute("DELETE FROM note_embeddings WHERE note_id = ?1", params![n.id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CreateHabitInput, HabitKind, ScheduleKind, UpsertNoteInput};

    #[test]
    fn json_export_import_roundtrip() {
        let mut db1 = CoreDb::open_in_memory().unwrap();
        let h = db1
            .create_habit(CreateHabitInput {
                name: "Deep Work".into(),
                description: "".into(),
                kind: HabitKind::Boolean,
                target_value: 1.0,
                unit: "".into(),
                schedule: ScheduleKind::Daily,
                color: "#6366f1".into(),
            })
            .unwrap();
        db1.toggle_boolean_habit(&h.id, "2026-11-30").unwrap();
        db1.upsert_checkin("2026-11-30", Some(5), Some(4), "Solid")
            .unwrap();
        db1.upsert_note(UpsertNoteInput {
            id: None,
            title: "Project Plan".into(),
            body_md: "Offline brain design".into(),
            tags: vec!["rust".into()],
            date: Some("2026-11-30".into()),
            habit_id: Some(h.id.clone()),
            pinned: false,
        })
        .unwrap();

        let json = db1.export_json().unwrap();
        let mut db2 = CoreDb::open_in_memory().unwrap();
        let stats = db2.import_json(&json, true).unwrap();
        assert_eq!(stats.habits, 1);
        assert_eq!(stats.habit_logs, 1);
        assert_eq!(stats.daily_checkins, 1);
        assert_eq!(stats.notes, 1);

        let hits = db2.search_notes_fts("Offline", 5).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn merge_import_skips_orphans_instead_of_failing() {
        let json = r#"{
            "version": 1, "exported_at": 0, "habits": [], "daily_checkins": [],
            "habit_logs": [{"id":"l1","habit_id":"missing","date":"2026-11-30","value":1.0,"duration_secs":0,"note_id":null,"logged_at":0}],
            "notes": [{"id":"n1","title":"T","body_md":"b","tags":[],"date":null,"habit_id":"missing","pinned":false,"created_at":0,"updated_at":0}]
        }"#;
        let mut db = CoreDb::open_in_memory().unwrap();
        let stats = db.import_json(json, false).unwrap();
        assert_eq!(stats.habit_logs, 0);
        assert_eq!(stats.notes, 1);
        assert!(db.get_note("n1").unwrap().habit_id.is_none());
    }
}
