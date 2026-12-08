//! SQLite helpers for the memory store.
//!
//! Connections are opened per operation (like the Python implementation) so
//! the store stays `Send + Sync` without sharing a connection. WAL mode and a
//! busy timeout keep concurrent readers/writers from failing under load.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::Connection;

/// Open a configured connection to the given database file.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating database directory {}", parent.display()))?;
        }
    }

    let connection =
        Connection::open(path).with_context(|| format!("opening database {}", path.display()))?;

    connection
        .execute_batch(
            "PRAGMA journal_mode=WAL;\n\
             PRAGMA busy_timeout=5000;\n\
             PRAGMA synchronous=NORMAL;",
        )
        .context("configuring SQLite pragmas")?;

    Ok(connection)
}

/// Create or upgrade the schema. Safe to call repeatedly.
pub fn init_schema(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS memories (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             user_id TEXT NOT NULL,
             raw_memory TEXT NOT NULL,
             metadata TEXT,
             timestamp TEXT NOT NULL,
             search_text TEXT
         );

         CREATE TABLE IF NOT EXISTS meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );

         CREATE INDEX IF NOT EXISTS idx_memories_user_id ON memories(user_id);
         CREATE INDEX IF NOT EXISTS idx_memories_timestamp ON memories(timestamp);",
    )?;

    // Older databases may predate the search_text column.
    let columns: HashSet<String> = {
        let mut statement = connection.prepare("PRAGMA table_info(memories)")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
        let mut names = HashSet::new();
        for row in rows {
            names.insert(row?);
        }
        names
    };

    if !columns.contains("search_text") {
        connection.execute("ALTER TABLE memories ADD COLUMN search_text TEXT", [])?;
    }

    // Remove duplicates left by older versions before enforcing uniqueness.
    connection.execute(
        "DELETE FROM memories
         WHERE id NOT IN (
             SELECT MIN(id)
             FROM memories
             GROUP BY user_id, raw_memory, timestamp
         )",
        [],
    )?;
    connection.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_memories_unique
         ON memories(user_id, raw_memory, timestamp)",
        [],
    )?;

    // Ensure every existing row has something for the FTS index.
    connection.execute(
        "UPDATE memories
         SET search_text = lower(raw_memory)
         WHERE search_text IS NULL OR search_text = ''",
        [],
    )?;

    let fts_existed = connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memories_fts'",
            [],
            |_| Ok(()),
        )
        .is_ok();

    // Some SQLite builds omit FTS5. When that happens indexing is skipped and
    // retrieval falls back to a full scan.
    let fts_setup = (|| -> Result<()> {
        connection.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                 search_text,
                 content='memories',
                 content_rowid='id',
                 tokenize='porter unicode61'
             );

             CREATE TRIGGER IF NOT EXISTS memories_fts_insert
             AFTER INSERT ON memories BEGIN
                 INSERT INTO memories_fts(rowid, search_text)
                 VALUES (new.id, new.search_text);
             END;

             CREATE TRIGGER IF NOT EXISTS memories_fts_delete
             AFTER DELETE ON memories BEGIN
                 INSERT INTO memories_fts(memories_fts, rowid, search_text)
                 VALUES ('delete', old.id, old.search_text);
             END;

             CREATE TRIGGER IF NOT EXISTS memories_fts_update
             AFTER UPDATE ON memories BEGIN
                 INSERT INTO memories_fts(memories_fts, rowid, search_text)
                 VALUES ('delete', old.id, old.search_text);
                 INSERT INTO memories_fts(rowid, search_text)
                 VALUES (new.id, new.search_text);
             END;",
        )?;

        if !fts_existed {
            connection.execute(
                "INSERT INTO memories_fts(memories_fts) VALUES ('rebuild')",
                [],
            )?;
        }

        Ok(())
    })();

    if fts_setup.is_err() {
        tracing::warn!("FTS5 unavailable; memory retrieval will use a full scan");
    }

    Ok(())
}
