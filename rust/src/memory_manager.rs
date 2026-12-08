//! Memory storage, migration, retrieval, and ranking.
//!
//! Faithful Rust port of the Python `memory_manager` module: the same schema,
//! scoring weights, deduplication rules, timestamp normalization, and legacy
//! text-memory migration behavior.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde_json::Value;

use crate::db;
use crate::memory_ai::{
    as_list, extract_memory_metadata, get_importance, normalize_metadata, normalize_token,
    tokenize_text, STOPWORDS,
};

pub const MAX_RETRIEVAL_RESULTS: usize = 5;
pub const MIN_RELEVANCE_SCORE: f64 = 1.75;
pub const SEARCH_TEXT_VERSION: &str = "2";
pub const MIGRATION_VERSION: &str = "2";

/// When no explicit timestamp is supplied, an identical memory saved within
/// this many seconds is treated as the same save. This closes the race where
/// two quick messages land on opposite sides of a one-second boundary.
const DUPLICATE_WINDOW_SECONDS: i64 = 5;

/// One stored memory plus its computed relevance score.
#[derive(Debug, Clone)]
pub struct MemoryRecord {
    pub id: i64,
    pub user_id: String,
    pub raw_memory: String,
    pub metadata: Value,
    pub timestamp: String,
    pub score: f64,
    pub created: bool,
}

/// Handle to the SQLite memory store. Cheap to clone and safe to share across
/// threads because every operation opens its own connection.
#[derive(Clone)]
pub struct Store {
    db_path: Arc<PathBuf>,
    initialized: Arc<Mutex<bool>>,
}

impl Store {
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: Arc::new(db_path.into()),
            initialized: Arc::new(Mutex::new(false)),
        }
    }

    /// Database path from `AFTERMIND_DB`, falling back to `memory.db` in the
    /// current working directory.
    pub fn default_path() -> PathBuf {
        std::env::var("AFTERMIND_DB")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("memory.db"))
    }

    pub fn path(&self) -> &Path {
        self.db_path.as_path()
    }

    fn connect(&self) -> Result<Connection> {
        db::open(self.db_path.as_path())
    }

    /// Create/upgrade the schema once per store instance.
    pub fn init(&self) -> Result<()> {
        let mut guard = self
            .initialized
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if *guard {
            return Ok(());
        }

        let connection = self.connect()?;
        db::init_schema(&connection)?;
        *guard = true;
        Ok(())
    }

    /// Initialize the schema, refresh search text, and migrate legacy text
    /// memories the first time this database is seen.
    pub fn init_memory_system(
        &self,
        default_user_id: Option<&str>,
        legacy_dirs: &[PathBuf],
    ) -> Result<usize> {
        self.init()?;
        self.backfill_search_text()?;

        if self.migration_done()? {
            return Ok(0);
        }

        let mut migrated = 0;
        for directory in legacy_dirs {
            migrated += self.migrate_text_memories(directory, default_user_id)?;
        }

        self.mark_migration_done()?;
        Ok(migrated)
    }

    pub fn save_memory(&self, user_id: &str, raw_memory: &str) -> Result<MemoryRecord> {
        self.save_memory_with(user_id, raw_memory, None, None)
    }

    pub fn save_memory_with(
        &self,
        user_id: &str,
        raw_memory: &str,
        metadata: Option<Value>,
        timestamp: Option<&str>,
    ) -> Result<MemoryRecord> {
        self.save_internal(user_id, raw_memory, metadata, timestamp, None)
    }

    fn save_internal(
        &self,
        user_id: &str,
        raw_memory: &str,
        metadata: Option<Value>,
        timestamp: Option<&str>,
        fallback: Option<DateTime<Utc>>,
    ) -> Result<MemoryRecord> {
        self.init()?;

        let cleaned_memory = raw_memory.trim();
        if cleaned_memory.is_empty() {
            bail!("raw_memory cannot be empty");
        }

        let resolved_metadata = match metadata {
            Some(value) => normalize_metadata(&value),
            None => extract_memory_metadata(cleaned_memory),
        };
        let resolved_timestamp = normalize_timestamp(timestamp, fallback);
        let metadata_json =
            serde_json::to_string(&resolved_metadata).context("serializing memory metadata")?;
        let search_text = build_search_text(cleaned_memory, &resolved_metadata);

        let connection = self.connect()?;

        // Two quick "save now" calls can land on opposite sides of a second
        // boundary. Treat a recent identical memory as the same save.
        if timestamp.is_none() {
            let existing = connection
                .query_row(
                    "SELECT id, user_id, raw_memory, metadata, timestamp
                     FROM memories
                     WHERE user_id = ? AND raw_memory = ?
                     ORDER BY timestamp DESC
                     LIMIT 1",
                    params![user_id, cleaned_memory],
                    row_to_memory,
                )
                .optional()?;

            if let Some(mut record) = existing {
                let previous = parse_timestamp(&record.timestamp);
                let current = parse_timestamp(&resolved_timestamp);
                if let (Some(previous), Some(current)) = (previous, current) {
                    if (current - previous).num_seconds().abs() <= DUPLICATE_WINDOW_SECONDS {
                        record.created = false;
                        return Ok(record);
                    }
                }
            }
        }

        let inserted = connection.execute(
            "INSERT OR IGNORE INTO memories
                 (user_id, raw_memory, metadata, timestamp, search_text)
             VALUES (?, ?, ?, ?, ?)",
            params![
                user_id,
                cleaned_memory,
                metadata_json,
                resolved_timestamp,
                search_text
            ],
        )?;

        if inserted > 0 {
            return Ok(MemoryRecord {
                id: connection.last_insert_rowid(),
                user_id: user_id.to_string(),
                raw_memory: cleaned_memory.to_string(),
                metadata: resolved_metadata,
                timestamp: resolved_timestamp,
                score: 0.0,
                created: true,
            });
        }

        let row = connection
            .query_row(
                "SELECT id, user_id, raw_memory, metadata, timestamp
                 FROM memories
                 WHERE user_id = ? AND raw_memory = ? AND timestamp = ?
                 LIMIT 1",
                params![user_id, cleaned_memory, resolved_timestamp],
                row_to_memory,
            )
            .optional()?;

        match row {
            Some(mut record) => {
                record.created = false;
                Ok(record)
            }
            // Should be unreachable, but never lose a save silently.
            None => Ok(MemoryRecord {
                id: 0,
                user_id: user_id.to_string(),
                raw_memory: cleaned_memory.to_string(),
                metadata: resolved_metadata,
                timestamp: resolved_timestamp,
                score: 0.0,
                created: false,
            }),
        }
    }

    pub fn search_memories_for_user(
        &self,
        user_ids: &[String],
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemoryRecord>> {
        self.init()?;

        if query.trim().is_empty() {
            return Ok(Vec::new());
        }

        let candidate_ids = normalize_user_ids(user_ids);
        if candidate_ids.is_empty() {
            return Ok(Vec::new());
        }

        let query_metadata = extract_memory_metadata(query);
        let query_terms: HashSet<String> = search_terms_from_text(query).into_iter().collect();
        let query_entities = flatten_entities(&query_metadata);
        let query_topics: HashSet<String> =
            as_list(query_metadata.get("topics").unwrap_or(&Value::Null))
                .into_iter()
                .map(|topic| topic.to_lowercase())
                .collect();
        let query_keywords: HashSet<String> =
            as_list(query_metadata.get("keywords").unwrap_or(&Value::Null))
                .into_iter()
                .map(|keyword| normalize_token(&keyword))
                .filter(|keyword| !keyword.is_empty())
                .collect();

        if query_terms.is_empty()
            && query_entities.is_empty()
            && query_topics.is_empty()
            && query_keywords.is_empty()
        {
            return Ok(Vec::new());
        }

        if limit == 0 {
            return Ok(Vec::new());
        }

        let resolved_limit = limit.min(MAX_RETRIEVAL_RESULTS);
        let memories = self.load_candidates(&candidate_ids, &query_terms)?;
        let mut scored_memories = Vec::new();

        for mut memory in memories {
            let score = score_memory(
                &memory,
                query,
                &query_terms,
                &query_entities,
                &query_topics,
                &query_keywords,
            );

            if score >= MIN_RELEVANCE_SCORE {
                memory.score = round3(score);
                scored_memories.push(memory);
            }
        }

        scored_memories.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| get_importance(&right.metadata).cmp(&get_importance(&left.metadata)))
                .then_with(|| right.timestamp.cmp(&left.timestamp))
        });

        scored_memories.truncate(resolved_limit);
        Ok(scored_memories)
    }

    pub fn get_all_memories(&self, user_ids: Option<&[String]>) -> Result<Vec<MemoryRecord>> {
        self.init()?;

        let mut sql = String::from(
            "SELECT id, user_id, raw_memory, metadata, timestamp
             FROM memories",
        );
        let mut values: Vec<SqlValue> = Vec::new();

        if let Some(ids) = user_ids {
            let normalized_ids = normalize_user_ids(ids);
            if normalized_ids.is_empty() {
                return Ok(Vec::new());
            }
            sql.push_str(&format!(
                " WHERE user_id IN ({})",
                placeholders(normalized_ids.len())
            ));
            values.extend(normalized_ids.into_iter().map(SqlValue::Text));
        }

        sql.push_str(" ORDER BY timestamp DESC");

        let connection = self.connect()?;
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values.iter()), row_to_memory)?;
        let mut memories = Vec::new();
        for row in rows {
            memories.push(row?);
        }

        Ok(memories)
    }

    pub fn memory_count(&self, user_ids: Option<&[String]>) -> Result<usize> {
        self.init()?;
        let connection = self.connect()?;

        let count: i64 = match user_ids {
            None => connection.query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0))?,
            Some(ids) => {
                let normalized_ids = normalize_user_ids(ids);
                if normalized_ids.is_empty() {
                    return Ok(0);
                }
                let sql = format!(
                    "SELECT COUNT(*) FROM memories WHERE user_id IN ({})",
                    placeholders(normalized_ids.len())
                );
                let values: Vec<SqlValue> =
                    normalized_ids.into_iter().map(SqlValue::Text).collect();
                connection.query_row(&sql, params_from_iter(values.iter()), |row| row.get(0))?
            }
        };

        Ok(count.max(0) as usize)
    }

    pub fn delete_memory(&self, memory_id: i64) -> Result<bool> {
        self.init()?;
        let connection = self.connect()?;
        let deleted =
            connection.execute("DELETE FROM memories WHERE id = ?", params![memory_id])?;
        Ok(deleted > 0)
    }

    pub fn clear_memories(&self, user_ids: Option<&[String]>) -> Result<usize> {
        self.init()?;
        let connection = self.connect()?;

        let deleted = match user_ids {
            None => connection.execute("DELETE FROM memories", [])?,
            Some(ids) => {
                let normalized_ids = normalize_user_ids(ids);
                if normalized_ids.is_empty() {
                    return Ok(0);
                }
                let sql = format!(
                    "DELETE FROM memories WHERE user_id IN ({})",
                    placeholders(normalized_ids.len())
                );
                let values: Vec<SqlValue> =
                    normalized_ids.into_iter().map(SqlValue::Text).collect();
                connection.execute(&sql, params_from_iter(values.iter()))?
            }
        };

        Ok(deleted)
    }

    pub fn migrate_text_memories(
        &self,
        memory_dir: &Path,
        default_user_id: Option<&str>,
    ) -> Result<usize> {
        if !memory_dir.is_dir() {
            return Ok(0);
        }

        self.init()?;

        let mut files: Vec<PathBuf> = fs::read_dir(memory_dir)
            .with_context(|| format!("reading legacy memory directory {}", memory_dir.display()))?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .map(|extension| extension == "txt")
                    .unwrap_or(false)
            })
            .collect();
        files.sort();

        let mut migrated_count = 0;

        for file_path in files {
            let (legacy_user_id, raw_memory, timestamp) = parse_legacy_memory_file(&file_path);

            if raw_memory.is_empty() {
                continue;
            }

            let fallback_timestamp = fs::metadata(&file_path)
                .and_then(|metadata| metadata.modified())
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(|_| Utc::now());
            let normalized_timestamp =
                normalize_timestamp(timestamp.as_deref(), Some(fallback_timestamp));

            let lookup_user = legacy_user_id
                .clone()
                .unwrap_or_else(|| "legacy-import".to_string());
            let mut target_user = lookup_user.clone();

            if let (Some(default_user), Some(legacy_user)) =
                (default_user_id, legacy_user_id.as_deref())
            {
                if !legacy_user
                    .chars()
                    .all(|character| character.is_ascii_digit())
                {
                    target_user = default_user.to_string();
                }
            }

            let mut metadata = extract_memory_metadata(&raw_memory);
            if let Some(object) = metadata.as_object_mut() {
                object.insert(
                    "source".to_string(),
                    Value::String("legacy_txt_import".to_string()),
                );
                if target_user != lookup_user {
                    object.insert(
                        "legacy_user_label".to_string(),
                        Value::String(
                            legacy_user_id
                                .clone()
                                .unwrap_or_else(|| "legacy-import".to_string()),
                        ),
                    );
                }
            }

            let record = self.save_internal(
                &target_user,
                &raw_memory,
                Some(metadata),
                Some(&normalized_timestamp),
                None,
            )?;

            if record.created {
                migrated_count += 1;
            }
        }

        Ok(migrated_count)
    }

    fn load_candidates(
        &self,
        user_ids: &[String],
        query_terms: &HashSet<String>,
    ) -> Result<Vec<MemoryRecord>> {
        let mut terms: Vec<&str> = query_terms
            .iter()
            .filter(|term| !term.is_empty())
            .map(String::as_str)
            .collect();
        terms.sort_unstable();

        if terms.is_empty() {
            return Ok(Vec::new());
        }

        let match_query = terms
            .iter()
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" OR ");

        let sql = format!(
            "SELECT m.id, m.user_id, m.raw_memory, m.metadata, m.timestamp
             FROM memories_fts
             JOIN memories AS m ON m.id = memories_fts.rowid
             WHERE memories_fts MATCH ?
               AND m.user_id IN ({})
             ORDER BY m.timestamp DESC",
            placeholders(user_ids.len())
        );

        let mut values: Vec<SqlValue> = Vec::with_capacity(user_ids.len() + 1);
        values.push(SqlValue::Text(match_query));
        values.extend(user_ids.iter().cloned().map(SqlValue::Text));

        let connection = self.connect()?;
        let result = (|| -> Result<Vec<MemoryRecord>> {
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(values.iter()), row_to_memory)?;
            let mut memories = Vec::new();
            for row in rows {
                memories.push(row?);
            }
            Ok(memories)
        })();

        match result {
            Ok(memories) => Ok(memories),
            Err(_) => self.get_all_memories(Some(user_ids)),
        }
    }

    fn backfill_search_text(&self) -> Result<()> {
        let connection = self.connect()?;

        let current: Option<String> = connection
            .query_row(
                "SELECT value FROM meta WHERE key = 'search_text_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;

        if current.as_deref() == Some(SEARCH_TEXT_VERSION) {
            return Ok(());
        }

        let rows: Vec<(i64, String, Option<String>)> = {
            let mut statement =
                connection.prepare("SELECT id, raw_memory, metadata FROM memories")?;
            let mapped = statement.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };

        for (id, raw_memory, metadata_text) in rows {
            let metadata = load_metadata(metadata_text.as_deref());
            let search_text = build_search_text(&raw_memory, &metadata);
            connection.execute(
                "UPDATE memories SET search_text = ? WHERE id = ?",
                params![search_text, id],
            )?;
        }

        connection.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('search_text_version', ?)",
            params![SEARCH_TEXT_VERSION],
        )?;

        Ok(())
    }

    fn migration_done(&self) -> Result<bool> {
        let connection = self.connect()?;
        let value: Option<String> = connection
            .query_row(
                "SELECT value FROM meta WHERE key = 'legacy_migration_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;

        Ok(value.as_deref() == Some(MIGRATION_VERSION))
    }

    fn mark_migration_done(&self) -> Result<()> {
        let connection = self.connect()?;
        connection.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('legacy_migration_version', ?)",
            params![MIGRATION_VERSION],
        )?;
        Ok(())
    }
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn row_to_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRecord> {
    let metadata_text: Option<String> = row.get(3)?;
    Ok(MemoryRecord {
        id: row.get(0)?,
        user_id: row.get(1)?,
        raw_memory: row.get(2)?,
        metadata: load_metadata(metadata_text.as_deref()),
        timestamp: row.get(4)?,
        score: 0.0,
        created: true,
    })
}

fn load_metadata(metadata_text: Option<&str>) -> Value {
    let Some(text) = metadata_text else {
        return extract_memory_metadata("");
    };

    if text.trim().is_empty() {
        return extract_memory_metadata("");
    }

    match serde_json::from_str::<Value>(text) {
        Ok(value) => normalize_metadata(&value),
        Err(_) => extract_memory_metadata(""),
    }
}

/// Score one memory against a query using the canonical weights.
pub fn score_memory(
    memory: &MemoryRecord,
    query: &str,
    query_terms: &HashSet<String>,
    query_entities: &HashSet<String>,
    query_topics: &HashSet<String>,
    query_keywords: &HashSet<String>,
) -> f64 {
    let memory_text = memory.raw_memory.to_lowercase();
    let normalized_query = query
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let memory_terms: HashSet<String> = search_terms_from_text(&memory.raw_memory)
        .into_iter()
        .collect();
    let memory_entities = flatten_entities(&memory.metadata);
    let memory_topics: HashSet<String> =
        as_list(memory.metadata.get("topics").unwrap_or(&Value::Null))
            .into_iter()
            .map(|topic| topic.to_lowercase())
            .collect();
    let memory_keywords: HashSet<String> =
        as_list(memory.metadata.get("keywords").unwrap_or(&Value::Null))
            .into_iter()
            .map(|keyword| normalize_token(&keyword))
            .filter(|keyword| !keyword.is_empty())
            .collect();

    let text_matches: HashSet<String> = query_terms.intersection(&memory_terms).cloned().collect();
    let keyword_matches = text_matches.len();
    let entity_matches = query_entities.intersection(&memory_entities).count();
    let topic_matches = query_topics.intersection(&memory_topics).count();
    // Only count metadata keywords that were not already counted through the
    // raw text, otherwise one word is scored twice.
    let keyword_metadata_matches = query_keywords
        .intersection(&memory_keywords)
        .filter(|keyword| !text_matches.contains(*keyword))
        .count();

    if keyword_matches == 0
        && entity_matches == 0
        && topic_matches == 0
        && keyword_metadata_matches == 0
    {
        return 0.0;
    }

    let mut score = 0.0;

    if !normalized_query.is_empty() && memory_text.contains(&normalized_query) {
        score += 3.0;
    }

    score += keyword_matches as f64 * 1.4;
    score += keyword_metadata_matches as f64 * 0.7;
    score += entity_matches as f64 * 2.2;
    score += topic_matches as f64 * 1.8;
    score += get_importance(&memory.metadata) as f64 * 0.15;
    score += recency_bonus(&memory.timestamp);

    score.max(0.0)
}

/// Flatten every entity list into a lowercase set.
pub fn flatten_entities(metadata: &Value) -> HashSet<String> {
    let mut result = HashSet::new();

    let Some(entities) = metadata.get("entities").and_then(Value::as_object) else {
        return result;
    };

    for entity_list in entities.values() {
        for item in as_list(entity_list) {
            result.insert(item.to_lowercase());
        }
    }

    result
}

/// Tokenize and lightly stem text for retrieval comparison.
pub fn search_terms_from_text(text: &str) -> Vec<String> {
    tokenize_text(text)
        .into_iter()
        .map(|token| normalize_token(&token))
        .filter(|token| token.chars().count() > 2 && !STOPWORDS.contains(token.as_str()))
        .collect()
}

fn recency_bonus(timestamp_text: &str) -> f64 {
    let Some(timestamp) = parse_timestamp(timestamp_text) else {
        return 0.0;
    };

    let age_in_days = (Utc::now() - timestamp).num_seconds().max(0) as f64 / 86_400.0;
    (1.0 - (age_in_days / 365.0)).max(0.0) * 0.5
}

fn normalize_timestamp(timestamp: Option<&str>, fallback: Option<DateTime<Utc>>) -> String {
    let resolved = timestamp
        .and_then(parse_timestamp)
        .or(fallback)
        .unwrap_or_else(Utc::now);

    resolved.to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn parse_timestamp(timestamp_text: &str) -> Option<DateTime<Utc>> {
    let text = timestamp_text.trim();
    if text.is_empty() {
        return None;
    }

    // Unix timestamps in seconds or milliseconds.
    if text.chars().all(|character| character.is_ascii_digit())
        && (text.len() == 10 || text.len() == 13)
    {
        let mut value: i64 = text.parse().ok()?;
        if text.len() == 13 {
            value /= 1000;
        }
        return DateTime::<Utc>::from_timestamp(value, 0);
    }

    for format in ["%Y-%m-%dT%H:%M:%S%z", "%Y-%m-%dT%H:%M:%S%:z"] {
        if let Ok(parsed) = DateTime::parse_from_str(text, format) {
            return Some(parsed.with_timezone(&Utc));
        }
    }

    for format in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H-%M-%S",
    ] {
        if let Ok(parsed) = NaiveDateTime::parse_from_str(text, format) {
            return Some(localize(parsed));
        }
    }

    if let Ok(parsed) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return parsed.and_hms_opt(0, 0, 0).map(localize);
    }

    // Python's `datetime.fromisoformat` fallback.
    if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
        return Some(parsed.with_timezone(&Utc));
    }
    if let Ok(parsed) = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f") {
        return Some(localize(parsed));
    }

    None
}

fn localize(naive: NaiveDateTime) -> DateTime<Utc> {
    // Mirror Python: naive timestamps get the current local offset.
    let offset = *Local::now().offset();
    offset
        .from_local_datetime(&naive)
        .single()
        .expect("a fixed offset always resolves")
        .with_timezone(&Utc)
}

fn build_search_text(raw_memory: &str, metadata: &Value) -> String {
    let mut values: Vec<String> = tokenize_text(raw_memory);

    for item in as_list(metadata.get("keywords").unwrap_or(&Value::Null)) {
        values.push(item);
    }
    for item in as_list(metadata.get("topics").unwrap_or(&Value::Null)) {
        values.push(item);
    }
    if let Some(entities) = metadata.get("entities").and_then(Value::as_object) {
        for entity_list in entities.values() {
            for item in as_list(entity_list) {
                values.push(item);
            }
        }
    }

    let mut normalized = Vec::new();
    for value in values {
        for token in tokenize_text(&value) {
            let term = normalize_token(&token);
            if !term.is_empty() && !STOPWORDS.contains(term.as_str()) {
                normalized.push(term);
            }
        }
    }

    unique_list(normalized).join(" ")
}

fn unique_list(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();

    for value in values {
        let cleaned = value.trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        let key = cleaned.to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        result.push(cleaned);
    }

    result
}

fn normalize_user_ids(user_ids: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    let mut seen = HashSet::new();

    for user_id in user_ids {
        let cleaned = user_id.trim();
        if cleaned.is_empty() {
            continue;
        }
        if seen.insert(cleaned.to_string()) {
            normalized.push(cleaned.to_string());
        }
    }

    normalized
}

/// Format memories as the untrusted context block shown to the model.
pub fn format_memories_for_prompt(memories: &[MemoryRecord]) -> String {
    if memories.is_empty() {
        return "No relevant memories.".to_string();
    }

    let mut sections = Vec::new();

    for (index, memory) in memories.iter().enumerate() {
        let entities = memory.metadata.get("entities").and_then(Value::as_object);
        let people = entities
            .and_then(|map| map.get("people"))
            .map(as_list)
            .unwrap_or_default();
        let places = entities
            .and_then(|map| map.get("places"))
            .map(as_list)
            .unwrap_or_default();
        let topics = as_list(memory.metadata.get("topics").unwrap_or(&Value::Null));

        let mut lines = vec![
            format!("[{}] Timestamp: {}", index + 1, memory.timestamp),
            format!("Memory: {}", memory.raw_memory),
        ];

        if !people.is_empty() {
            lines.push(format!("People: {}", people.join(", ")));
        }
        if !places.is_empty() {
            lines.push(format!("Places: {}", places.join(", ")));
        }
        if !topics.is_empty() {
            lines.push(format!("Topics: {}", topics.join(", ")));
        }

        sections.push(lines.join("\n"));
    }

    sections.join("\n\n")
}

/// Parse a legacy text memory file into `(user_id, body, timestamp)`.
fn parse_legacy_memory_file(file_path: &Path) -> (Option<String>, String, Option<String>) {
    let content = match fs::read_to_string(file_path) {
        Ok(content) => content.trim().to_string(),
        Err(_) => return (None, String::new(), None),
    };

    if content.is_empty() {
        return (None, String::new(), None);
    }

    let lines: Vec<&str> = content.lines().collect();

    match legacy_header_bounds(&lines) {
        None => (Some("legacy-import".to_string()), content, None),
        Some((start, user_id, timestamp)) => {
            let raw_memory = lines[start..].join("\n").trim().to_string();
            if raw_memory.is_empty() {
                (Some(user_id), String::new(), timestamp)
            } else {
                (Some(user_id), raw_memory, timestamp)
            }
        }
    }
}

/// Return `(body_start, user_id, timestamp)` only for a real header block.
///
/// Old files look like:
///
/// ```text
/// User: sachu
/// Date: 2026-05-30 17-55-56
///
/// The actual memory.
/// ```
///
/// A memory body may legitimately start with `User:`, so a `User:` line is
/// only treated as a header when a Date/Timestamp line follows it (or a blank
/// line separates it from the body).
fn legacy_header_bounds(lines: &[&str]) -> Option<(usize, String, Option<String>)> {
    let mut first = 0;
    while first < lines.len() && lines[first].trim().is_empty() {
        first += 1;
    }

    if first >= lines.len() {
        return None;
    }

    let first_line = lines[first].trim();
    let mut next_index = first + 1;
    while next_index < lines.len() && lines[next_index].trim().is_empty() {
        next_index += 1;
    }
    let next_line = lines.get(next_index).map(|line| line.trim()).unwrap_or("");

    let has_user = first_line.starts_with("User:");
    let has_date = first_line.starts_with("Date:") || first_line.starts_with("Timestamp:");
    let next_has_date = next_line.starts_with("Date:") || next_line.starts_with("Timestamp:");
    let followed_by_blank = first + 1 < lines.len() && lines[first + 1].trim().is_empty();

    if !has_date && !(has_user && (next_has_date || followed_by_blank)) {
        return None;
    }

    let mut index = first;
    let mut user_id = "legacy-import".to_string();
    let mut timestamp: Option<String> = None;

    if has_user {
        let value = first_line
            .strip_prefix("User:")
            .unwrap_or("")
            .trim()
            .to_string();
        if !value.is_empty() {
            user_id = value;
        }
        index += 1;
        while index < lines.len() && lines[index].trim().is_empty() {
            index += 1;
        }
    }

    if let Some(date_line) = lines.get(index).map(|line| line.trim()) {
        if let Some(rest) = date_line.strip_prefix("Date:") {
            let value = rest.trim();
            timestamp = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            };
            index += 1;
        } else if let Some(rest) = date_line.strip_prefix("Timestamp:") {
            let value = rest.trim();
            timestamp = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            };
            index += 1;
        }
    }

    while index < lines.len() && lines[index].trim().is_empty() {
        index += 1;
    }

    Some((index, user_id, timestamp))
}
