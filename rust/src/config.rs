//! Configuration loaded from environment variables or a local `.env` file.
//!
//! Secrets are never hard-coded. Put them in `.env` in the project root (or
//! the crate directory when running with `cargo run`):
//!
//! ```text
//! DISCORD_TOKEN=your-token
//! DISCORD_OWNER_ID=123456789012345678
//! BOT_NAME=Aftermind
//! OLLAMA_MODEL=qwen2.5:3b
//! OLLAMA_URL=http://localhost:11434/api/generate
//! ```
//!
//! Real environment variables take precedence over `.env` values.

use std::path::PathBuf;

use anyhow::{bail, Result};

use crate::memory_manager::Store;

#[derive(Debug, Clone)]
pub struct Config {
    pub token: String,
    pub owner_id: u64,
    pub name: String,
    pub ollama_model: String,
    pub ollama_url: String,
    pub db_path: PathBuf,
}

impl Config {
    /// Load `.env` (searching the current directory and its ancestors) and
    /// read the configuration.
    pub fn load() -> Result<Self> {
        dotenvy::dotenv().ok();
        Self::from_env()
    }

    pub fn from_env() -> Result<Self> {
        let token = env_string("DISCORD_TOKEN", "");
        let owner_id = std::env::var("DISCORD_OWNER_ID")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let name = env_string("BOT_NAME", "Aftermind");
        let ollama_model = env_string("OLLAMA_MODEL", "qwen2.5:3b");
        let ollama_url = env_string("OLLAMA_URL", "http://localhost:11434/api/generate");
        let db_path = Store::default_path();

        Ok(Self {
            token,
            owner_id,
            name: if name.is_empty() {
                "Aftermind".to_string()
            } else {
                name
            },
            ollama_model: if ollama_model.is_empty() {
                "qwen2.5:3b".to_string()
            } else {
                ollama_model
            },
            ollama_url: if ollama_url.is_empty() {
                "http://localhost:11434/api/generate".to_string()
            } else {
                ollama_url
            },
            db_path,
        })
    }

    /// Fail early with a readable list of missing settings.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Vec::new();

        if self.token.trim().is_empty()
            || matches!(
                self.token.as_str(),
                "your_token_here" | "your-bot-token-here"
            )
        {
            problems.push("Set DISCORD_TOKEN in .env or the environment.");
        }

        if self.owner_id == 0 {
            problems.push("Set DISCORD_OWNER_ID in .env or the environment.");
        }

        if self.name.trim().is_empty() {
            problems.push("Set BOT_NAME in .env or the environment.");
        }

        if self.ollama_model.trim().is_empty() {
            problems.push("Set OLLAMA_MODEL in .env or the environment.");
        }

        if self.ollama_url.trim().is_empty() {
            problems.push("Set OLLAMA_URL in .env or the environment.");
        }

        if !problems.is_empty() {
            let joined = problems
                .iter()
                .map(|problem| format!("- {problem}"))
                .collect::<Vec<_>>()
                .join("\n");
            bail!("Update config before running the bot:\n{joined}");
        }

        Ok(())
    }
}

fn env_string(key: &str, default: &str) -> String {
    std::env::var(key)
        .map(|value| value.trim().to_string())
        .unwrap_or_else(|_| default.to_string())
}
