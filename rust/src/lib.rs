//! Aftermind — a local-first Discord DM memory companion.
//!
//! This crate is a faithful Rust rewrite of the Python `Aftermind` package:
//! Discord DM handling, Ollama prompting, SQLite storage with FTS5 candidate
//! retrieval, lightweight metadata extraction, relevance ranking, and legacy
//! text-memory migration.

pub mod bot;
pub mod config;
pub mod db;
pub mod memory_ai;
pub mod memory_manager;
pub mod system_prompt;

pub use config::Config;
pub use memory_manager::{MemoryRecord, Store};
