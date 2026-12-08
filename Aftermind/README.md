# Aftermind

Aftermind is a local-first Discord DM memory companion built with Python, Ollama, and SQLite.

The bot talks to one verified user through Discord DMs, stores memories in a local SQLite database, extracts lightweight metadata, and retrieves only the most relevant memories before sending context to Ollama.

This directory is the canonical implementation. The root `bot.py` is a legacy text-file launcher; `Final/` and the two backup folders are archives.

## Architecture

Discord DM -> `bot.py` -> `memory_manager.py` -> `memory.db` -> FTS candidate retrieval -> relevance scoring -> prompt builder -> Ollama -> Discord reply

## Features

- Local-first SQLite storage with WAL and a closed-connection session helper
- Exact raw-memory preservation plus JSON metadata
- Deduplication through a unique `(user_id, raw_memory, timestamp)` index
- FTS5 candidate retrieval with the Porter tokenizer, plus lightweight stemming and irregular-verb normalization
- Ranking based on keyword/entity/topic overlap, importance, and a small recency bonus
- Strict recall mode that avoids invented memory details
- One-time migration of legacy `.txt` memories (from `Aftermind/memories/` and the parent `memories/` folder)
- Legacy usernames are mapped to the configured owner ID during migration

## Project structure

- `bot.py`: Discord controller, action routing, prompt construction, Ollama calls
- `config.py`: environment/.env loading
- `db.py`: SQLite schema, connection lifetime, FTS index, WAL
- `memory_manager.py`: saving, migration, retrieval, ranking
- `memory_ai.py`: lightweight metadata extraction (entities, topics, emotion, importance)
- `memory.py`: compatibility wrapper
- `system_prompt.py`: assistant behavior rules

## Setup

1. Install Python 3.10+ and Ollama.
2. Create a local `.env` (or copy `.env.example`):

   ```text
   DISCORD_TOKEN=your-token
   DISCORD_OWNER_ID=123456789012345678
   BOT_NAME=Aftermind
   OLLAMA_MODEL=qwen2.5:3b
   OLLAMA_URL=http://localhost:11434/api/generate
   ```

3. Install dependencies:

   ```bash
   pip install -r requirements.txt
   ```

4. Pull/run the model:

   ```bash
   ollama run qwen2.5:3b
   ```

5. Run the bot:

   ```bash
   python bot.py
   ```

`.env` is git-ignored. Never commit real tokens. If a token was ever committed or shared, rotate it in the Discord Developer Portal.

## Memory schema

SQLite database file: `memory.db` (next to `db.py`).

Table: `memories`

- `id INTEGER PRIMARY KEY AUTOINCREMENT`
- `user_id TEXT NOT NULL`
- `raw_memory TEXT NOT NULL`
- `metadata TEXT`
- `timestamp TEXT NOT NULL`
- `search_text TEXT` (normalized text used by the FTS index)

Example metadata:

```json
{
  "entities": {
    "people": ["Jason"],
    "objects": ["coffee", "shirt"],
    "places": [],
    "subjects": ["accident"]
  },
  "topics": ["accident", "funny", "food"],
  "emotion": "funny",
  "importance": 7,
  "keywords": ["jason", "coffee", "shirt", "accident"]
}
```

## Behavior rules

- If no relevant memory exists, the bot does not pretend it remembers.
- If memory context is empty during normal chat, the bot responds normally.
- If the user asks a memory question, the answer is constrained to retrieved memory context only.
- The bot does not invent people, times, places, or details that are not present in memory context.
- Old memories remain retrievable; recency is only a small ranking bonus.

## Migration notes

Legacy `.txt` files are migrated once and recorded in the `meta` table. The migration parser preserves memory bodies that begin with `User:` or `Date:`. If a legacy file has no valid date, the file modification time is used so repeated startups do not duplicate it.
