//! Ported regression tests from the Python suite.

use std::collections::HashSet;

use serde_json::{json, Value};
use tempfile::TempDir;

use aftermind::memory_ai::{as_list, extract_memory_metadata, tokenize_text};
use aftermind::memory_manager::{score_memory, MemoryRecord, Store};

fn ids(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn new_store(dir: &TempDir) -> Store {
    let store = Store::new(dir.path().join("test.db"));
    store.init().expect("initialize store");
    store
}

#[test]
fn duplicate_save_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    let first = store.save_memory("1", "User's key is in the box.").unwrap();
    let second = store.save_memory("1", "User's key is in the box.").unwrap();

    assert!(first.created);
    assert!(!second.created);
    assert_eq!(store.memory_count(Some(&ids(&["1"]))).unwrap(), 1);
}

#[test]
fn duplicate_save_across_second_boundary_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    // Simulate one save landing a couple of seconds before the other without
    // relying on the test runner to cross a real second boundary.
    let earlier = (chrono::Utc::now() - chrono::Duration::seconds(2))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);

    let first = store
        .save_memory_with("1", "A repeated fact.", None, Some(&earlier))
        .unwrap();
    let second = store.save_memory("1", "A repeated fact.").unwrap();

    assert!(first.created);
    assert!(!second.created);
    assert_eq!(store.memory_count(Some(&ids(&["1"]))).unwrap(), 1);
}

#[test]
fn plural_and_irregular_retrieval() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    store.save_memory("1", "User's key is in the box.").unwrap();
    store.save_memory("1", "User made a cake.").unwrap();

    assert!(!store
        .search_memories_for_user(&ids(&["1"]), "where are my keys?", 5)
        .unwrap()
        .is_empty());
    assert!(!store
        .search_memories_for_user(&ids(&["1"]), "what did I make?", 5)
        .unwrap()
        .is_empty());
}

#[test]
fn stopwords_do_not_match_unrelated_memories() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    store.save_memory("1", "User likes the beach.").unwrap();

    assert!(store
        .search_memories_for_user(&ids(&["1"]), "what is the weather?", 5)
        .unwrap()
        .is_empty());
}

#[test]
fn old_memories_remain_retrievable() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    store
        .save_memory_with(
            "1",
            "User's passport is in the drawer.",
            None,
            Some("2015-01-01T00:00:00+00:00"),
        )
        .unwrap();

    let results = store
        .search_memories_for_user(&ids(&["1"]), "where is my passport?", 5)
        .unwrap();
    assert!(!results.is_empty());
}

#[test]
fn malformed_metadata_does_not_crash() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    {
        let connection = aftermind::db::open(&dir.path().join("test.db")).unwrap();
        connection
            .execute(
                "INSERT INTO memories
                     (user_id, raw_memory, metadata, timestamp, search_text)
                 VALUES (?, ?, ?, ?, ?)",
                rusqlite::params![
                    "1",
                    "User likes tea.",
                    json!({"entities": ["oops"], "topics": "bad"}).to_string(),
                    "2026-01-01T00:00:00+00:00",
                    "user likes tea",
                ],
            )
            .unwrap();
    }

    let results = store
        .search_memories_for_user(&ids(&["1"]), "do I like tea?", 5)
        .unwrap();
    assert!(!results.is_empty());
}

#[test]
fn empty_user_list_means_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);
    let empty: Vec<String> = Vec::new();

    store.save_memory("1", "User likes tea.").unwrap();

    assert!(store.get_all_memories(Some(&empty)).unwrap().is_empty());
    assert_eq!(store.memory_count(Some(&empty)).unwrap(), 0);
}

#[test]
fn zero_limit_returns_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    store.save_memory("1", "User's key is in the box.").unwrap();

    assert!(store
        .search_memories_for_user(&ids(&["1"]), "where is my key?", 0)
        .unwrap()
        .is_empty());
}

#[test]
fn migration_preserves_user_prefixed_body() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    let memory_dir = dir.path().join("legacy");
    std::fs::create_dir_all(&memory_dir).unwrap();
    std::fs::write(
        memory_dir.join("a.txt"),
        "User: sachu\nDate: 2026-05-30 19-12-20\n\nUser:key is in the box.\n",
    )
    .unwrap();

    assert_eq!(
        store
            .migrate_text_memories(&memory_dir, Some("42"))
            .unwrap(),
        1
    );

    let records = store.get_all_memories(None).unwrap();
    assert_eq!(records[0].raw_memory, "User:key is in the box.");
    assert_eq!(records[0].user_id, "42");
}

#[test]
fn migration_without_date_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    let memory_dir = dir.path().join("legacy");
    std::fs::create_dir_all(&memory_dir).unwrap();
    std::fs::write(memory_dir.join("a.txt"), "User: sachu\n\nI have a cat.\n").unwrap();

    assert_eq!(
        store
            .migrate_text_memories(&memory_dir, Some("42"))
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .migrate_text_memories(&memory_dir, Some("42"))
            .unwrap(),
        0
    );
    assert_eq!(store.memory_count(None).unwrap(), 1);
}

#[test]
fn metadata_false_positives() {
    let made = extract_memory_metadata("I made a cake");
    let classic = extract_memory_metadata("classic music");
    let friend = extract_memory_metadata("my friend is nice");

    assert_eq!(made["emotion"], "neutral");
    assert!(!as_list(&classic["topics"])
        .iter()
        .any(|topic| topic == "school"));
    assert!(!as_list(&friend["entities"]["people"])
        .iter()
        .any(|person| person == "is"));
    assert_eq!(
        as_list(&friend["entities"]["objects"]),
        Vec::<String>::new()
    );
}

#[test]
fn objects_skip_adjectives_and_verbs() {
    let metadata = extract_memory_metadata("I bought a new red car");
    assert_eq!(
        as_list(&metadata["entities"]["objects"]),
        vec!["car".to_string()]
    );
}

#[test]
fn metadata_keyword_is_not_double_counted() {
    let base: Value = json!({
        "entities": {
            "people": [],
            "objects": [],
            "places": [],
            "subjects": [],
        },
        "topics": [],
        "emotion": "neutral",
        "importance": 3,
    });

    let score = |keywords: Vec<&str>| -> f64 {
        let mut metadata = base.clone();
        metadata["keywords"] = json!(keywords);
        let memory = MemoryRecord {
            id: 1,
            user_id: "1".to_string(),
            raw_memory: "User made a cake.".to_string(),
            metadata,
            timestamp: "2026-01-01T00:00:00+00:00".to_string(),
            score: 0.0,
            created: true,
        };
        let terms: HashSet<String> = ["cake".to_string()].into_iter().collect();
        let empty: HashSet<String> = HashSet::new();
        score_memory(&memory, "cake", &terms, &empty, &empty, &terms)
    };

    assert!((score(vec!["cake"]) - score(vec![])).abs() < 1e-9);
}

#[test]
fn timestamps_are_normalized_to_utc_iso_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let store = new_store(&dir);

    let iso = store
        .save_memory_with("1", "One fact.", None, Some("2026-01-01T00:00:00+00:00"))
        .unwrap();
    assert_eq!(iso.timestamp, "2026-01-01T00:00:00+00:00");

    let unix_seconds = store
        .save_memory_with("1", "Second fact.", None, Some("1767225600"))
        .unwrap();
    assert_eq!(unix_seconds.timestamp, "2026-01-01T00:00:00+00:00");

    let unix_millis = store
        .save_memory_with("1", "Third fact.", None, Some("1767225600000"))
        .unwrap();
    assert_eq!(unix_millis.timestamp, "2026-01-01T00:00:00+00:00");
}

#[test]
fn database_uses_wal_mode() {
    let dir = tempfile::tempdir().unwrap();
    let connection = aftermind::db::open(&dir.path().join("wal.db")).unwrap();
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
}

#[test]
fn unicode_tokens() {
    let tokens = tokenize_text("Café señor");
    assert!(tokens.contains(&"café".to_string()));
    assert!(tokens.contains(&"señor".to_string()));
}
