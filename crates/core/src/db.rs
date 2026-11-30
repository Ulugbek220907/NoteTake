use crate::error::Result;
use rusqlite::Connection;
use std::path::Path;

const SCHEMA_VERSION: i32 = 1;

/// Local SQLite store holding habits, logs, active timers, daily check-ins,
/// Markdown notes, FTS5 full-text indexes, and vector embeddings.
pub struct CoreDb {
    pub(crate) conn: Connection,
}

impl CoreDb {
    /// Opens (or creates) a SQLite database at `path` and runs schema migrations.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init_connection(conn)
    }

    /// Creates an in-memory database, primarily for unit tests.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            ",
        )?;

        let mut db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    fn migrate(&mut self) -> Result<()> {
        let current_version: i32 =
            self.conn
                .query_row("PRAGMA user_version;", [], |row| row.get(0))?;

        if current_version < SCHEMA_VERSION {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS habits (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    kind TEXT NOT NULL CHECK(kind IN ('boolean', 'numeric', 'timer')),
                    target_value REAL NOT NULL DEFAULT 1.0,
                    unit TEXT NOT NULL DEFAULT '',
                    schedule_json TEXT NOT NULL,
                    color TEXT NOT NULL DEFAULT '#6366f1',
                    archived INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS habit_logs (
                    id TEXT PRIMARY KEY,
                    habit_id TEXT NOT NULL,
                    date TEXT NOT NULL,
                    value REAL NOT NULL DEFAULT 0.0,
                    duration_secs INTEGER NOT NULL DEFAULT 0,
                    note_id TEXT,
                    logged_at INTEGER NOT NULL,
                    FOREIGN KEY (habit_id) REFERENCES habits(id) ON DELETE CASCADE
                );
                CREATE INDEX IF NOT EXISTS idx_habit_logs_habit_date
                    ON habit_logs(habit_id, date);
                CREATE INDEX IF NOT EXISTS idx_habit_logs_date
                    ON habit_logs(date);

                CREATE TABLE IF NOT EXISTS active_timers (
                    habit_id TEXT PRIMARY KEY,
                    started_at INTEGER NOT NULL,
                    FOREIGN KEY (habit_id) REFERENCES habits(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS daily_checkins (
                    date TEXT PRIMARY KEY,
                    mood INTEGER,
                    energy INTEGER,
                    summary TEXT NOT NULL DEFAULT '',
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS notes (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    body_md TEXT NOT NULL DEFAULT '',
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    date TEXT,
                    habit_id TEXT,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    FOREIGN KEY (habit_id) REFERENCES habits(id) ON DELETE SET NULL
                );
                CREATE INDEX IF NOT EXISTS idx_notes_updated ON notes(pinned DESC, updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_notes_date ON notes(date);

                CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                    note_id UNINDEXED,
                    title,
                    body_md,
                    tags,
                    tokenize = 'unicode61 remove_diacritics 2'
                );

                CREATE TABLE IF NOT EXISTS note_embeddings (
                    note_id TEXT NOT NULL,
                    model_id TEXT NOT NULL,
                    dim INTEGER NOT NULL,
                    vector_blob BLOB NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (note_id, model_id),
                    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
                );
                ",
            )?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }

        Ok(())
    }
}
