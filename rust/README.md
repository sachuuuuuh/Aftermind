# Aftermind (Rust)

A complete Rust rewrite of the Aftermind Discord DM memory companion. It keeps
every behavior from the Python implementation while using an async Discord
gateway client, an async HTTP client for Ollama, and a bundled SQLite build
with FTS5.

## Features

- **Owner-only Discord DMs** — ignores bots, guild channels, and `!` commands.
- **Three-way routing** — `STORE`, `RECALL`, and `CHAT`, decided by fast local
  patterns first and a local Ollama classification prompt as a fallback.
- **Persistent memory** — SQLite with WAL mode, a unique
  `(user_id, raw_memory, timestamp)` index for idempotent saves, and FTS5
  candidate retrieval.
- **Lightweight metadata extraction** — people, places, objects, subjects,
  topics, emotion, importance, and keywords, with word-boundary matching so
  `class` does not match `classic`.
- **Relevance ranking** — exact-phrase, keyword, entity, topic, importance,
  and soft recency signals with the same threshold and weights as the Python
  implementation.
- **Legacy migration** — imports `memories/*.txt` files (header and
  header-less formats) exactly once, preserving `User:`-prefixed bodies and
  remapping legacy usernames to the configured owner ID.
- **Prompt-injection boundaries** — retrieved memories are wrapped in
  `<memories>...</memories>` and explicitly treated as untrusted data.

## Requirements

- Rust 1.89 or newer (tested with 1.93).
- A Discord bot token with the **Message Content** privileged intent enabled.
- A local Ollama server (`http://localhost:11434` by default).

SQLite is compiled in via `rusqlite`'s `bundled` feature, so no system SQLite
development package is required. FTS5 is included in the bundled build; if a
custom SQLite build lacks it, retrieval automatically falls back to a full
scan.

## Configuration

Create `.env` in the repository root (or in `rust/`). Real environment
variables take precedence.

```text
DISCORD_TOKEN=your-token
DISCORD_OWNER_ID=123456789012345678
BOT_NAME=Aftermind
OLLAMA_MODEL=qwen2.5:3b
OLLAMA_URL=http://localhost:11434/api/generate
```

Optional:

```text
# SQLite database path. Defaults to ./memory.db in the working directory.
AFTERMIND_DB=/path/to/memory.db
```

`.env` is git-ignored. Never commit real tokens. If a token was ever exposed,
rotate it in the Discord Developer Portal.

## Run

```bash
cd rust
cargo run --release
```

The binary looks for legacy text memories in `memories/`,
`Aftermind/memories/`, `../memories/`, and `../Aftermind/memories/` relative to
the working directory, so running from either the repository root or `rust/`
works.

## Test

```bash
cd rust
cargo test
```

The suite ports the 13 Python regression tests (duplicate saves, plural and
irregular retrieval, stopword isolation, old-memory retrieval, malformed
metadata, empty user lists, zero limits, migration body preservation and
idempotency, metadata false positives, adjective/verb object filtering,
double-counting, Unicode tokens) and adds checks for WAL mode, timestamp
normalization, second-boundary duplicate saves, trigger routing,
trigger-phrase cleaning, prompt delimiters, and the Ollama classification
path (against a local mock server).

## Layout

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Logging setup and entry point. |
| `src/config.rs` | `.env`/environment loading and validation. |
| `src/db.rs` | SQLite connection pragmas, schema, dedup index, FTS5 triggers. |
| `src/memory_ai.rs` | Tokenizer, stemming, entity/topic/emotion/importance extraction. |
| `src/memory_manager.rs` | Save/search/rank, timestamp handling, migration, prompt formatting. |
| `src/bot.rs` | Serenity event handler, action routing, Ollama calls, prompts. |
| `src/system_prompt.rs` | Persona prompt shared by chat and recall. |

## Behavior notes

- Timestamps are normalized to UTC ISO-8601 seconds. Naive timestamps are
  interpreted in the current local offset, matching the Python implementation;
  legacy files without a date use the file modification time so re-running
  migration is idempotent.
- Retrieval clamps limits to 5, treats `0` as “no results”, and requires a
  score of at least `1.75`. Old memories stay retrievable because the recency
  signal only adds up to `+0.5` and never subtracts.
- Saves without an explicit timestamp deduplicate identical text from the same
  user within five seconds, so two quick messages cannot slip past the
  one-second timestamp boundary. Explicit timestamps (migration) still use the
  exact `(user_id, raw_memory, timestamp)` unique index.
- Replies are truncated to 1900 characters before sending.
- A typing indicator is refreshed while a model response is being generated.
