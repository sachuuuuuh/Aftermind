# Aftermind

A local-first Discord DM memory companion.

## Which code should I run?

- **Canonical / maintained (Rust rewrite):** `rust/` — the complete rewrite of
  every feature (Discord DMs, Ollama prompting, SQLite + FTS5 memory store,
  metadata extraction, ranking, and legacy migration).
  ```bash
  cd rust
  cargo run --release
  ```
- **Python reference implementation:** `Aftermind/` (same behavior, SQLite +
  FTS5 memory store).
  ```bash
  cd Aftermind
  python bot.py
  ```
- **Legacy text-file launcher:** root `bot.py` + `memory.py`.
- **Archives:** `Final/`, `working backup 1/`, `Working Backup 2/`. They are kept for reference and are not maintained.

See [`rust/README.md`](rust/README.md) for the Rust crate layout, behavior,
and testing notes.

## Configuration

Create `.env` in the project root (see `.env.example`):

```text
DISCORD_TOKEN=your-token
DISCORD_OWNER_ID=123456789012345678
BOT_NAME=Aftermind
OLLAMA_MODEL=qwen2.5:3b
OLLAMA_URL=http://localhost:11434/api/generate
```

`.env` is git-ignored. Never hard-code a token in `config.py` or any committed file. If a token was exposed, rotate it in the Discord Developer Portal.

## Review

See [`CODE_REVIEW.md`](CODE_REVIEW.md) for the full list of bugs and inefficiencies that were found and fixed.
