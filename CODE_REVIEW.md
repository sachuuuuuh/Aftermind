# Aftermind — Code Review

Reviewed: root text-file bot, `Aftermind/` SQLite refactor, `Final/`, both backups,
all configs, memory files, README/install docs.

Status values: **Open**, **Fixed**, **Won't fix / legacy**.

> Security note: a live-looking Discord token was committed in three config files and
> compiled into `__pycache__`. It has been moved to a local `.env` file. Rotate it in the
> Discord Developer Portal regardless, because it was exposed.

---

## Critical

| # | Status | Finding | Location |
|---|--------|---------|----------|
| C1 | Fixed (rotate token) | Discord token was hard-coded in plaintext and in `.pyc` files. It now lives in a git-ignored `.env` with restricted permissions, and all `config.py` files load environment variables. **The old token was exposed; rotate it in the Discord Developer Portal.** | `config.py`, `working backup 1/config.py`, `Working Backup 2/config.py`, `.env.example`, `.gitignore` |
| C2 | Fixed | Synchronous `requests.post(..., timeout=120)` inside async `on_message` blocks the event loop for up to 2 minutes. | `bot.py:44-52`, `Aftermind/bot.py:45-53` |
| C3 | Fixed | Legacy migration deletes memory body lines that start with `User:` or `Date:` (turns the fact into the filename). | `Aftermind/memory_manager.py:384-392` |
| C4 | Fixed | Missing/invalid legacy `Date:` uses `datetime.now()`, so the file is re-imported and duplicated on every startup. | `Aftermind/memory_manager.py:325-339`, `212-229`, `397-409` |
| C5 | Fixed | `Final/config.py` is invalid Python (`OWNER_ID =`). | `Final/config.py:2` |
| C6 | Fixed | Text-memory filenames use second resolution and `"w"`, so two saves in one second overwrite each other. | `memory.py:15-30` |
| C7 | Fixed | Ollama error text `"Something went wrong."` is stored as a permanent memory. | `bot.py:58-60`, `93-96`, `255-261` |
| C8 | Fixed | Root recall injects every memory into one prompt (unbounded context, two LLM calls). | `bot.py:182-205` |

---

## High severity / functional

| # | Status | Finding | Location |
|---|--------|---------|----------|
| H1 | Fixed | Age decay subtracts an unbounded penalty; most memories become unreachable after months. Verified 365-day-old key memory was not retrieved. | `Aftermind/memory_manager.py:312-322`, `88`, `282` |
| H2 | Fixed | Stopwords are not filtered from search terms; `"the"` matches unrelated memories. Verified `"what is the weather?"` retrieved `"User likes the beach."` | `Aftermind/memory_manager.py:307-309` |
| H3 | Fixed | No deduplication; repeated facts create duplicate rows and duplicate prompt entries. | `Aftermind/memory_manager.py:29-56` |
| H4 | Fixed | Malformed metadata crashes retrieval (`AttributeError: 'list' object has no attribute 'values'`). | `Aftermind/memory_manager.py:296-304`, `246-253` |
| H5 | Fixed | Substring keyword matching causes wrong emotions/topics: `"made"` → angry, `"saddle"` → sad, `"classic"` → school. | `Aftermind/memory_ai.py:246-272` |
| H6 | Fixed | Person extractor treats every capitalised word as a person (`"The"`, `"September"`, `"User"`); relation regex captures `"is"`. | `Aftermind/memory_ai.py:177-194` |
| H7 | Fixed | No stemming/plural handling: `"keys"` does not match `"key"`; `"make"` does not match `"made"`. | `Aftermind/memory_manager.py:307-309` |
| H8 | Fixed | Trigger keywords misclassify: `"I don't remember that"` → STORE; `"what happened to the deploy?"` and `"tell me about yourself"` → RECALL. | `bot.py:137-151`, `Aftermind/bot.py:82-98` |
| H9 | Fixed | Root normal chat never receives memory context. | `bot.py:102-113` |
| H10 | Fixed | Migrated rows use old usernames while new rows use numeric IDs; username changes orphan memories. | `Aftermind/memory_manager.py:213-229`, `Aftermind/bot.py:164-165`, `206` |
| H11 | Fixed | Memory directories are relative to the current working directory. | `memory.py:8`, `Aftermind/memory_manager.py:9` |
| H12 | Fixed | No exception handling around the message pipeline; DB/reply errors crash the handler with no reply. | `Aftermind/bot.py:205-233`, `bot.py:253-310` |
| H13 | Fixed | Backup 1 has no owner check and serves memories from all users; Backup 2 rejects valid memories containing `"remember"`/`"memory"`. | `working backup 1/bot.py`, `Working Backup 2/bot.py:296-300` |
| H14 | Fixed | `delete_memory(filename)` allows path traversal. | `memory.py:69-77` |
| H15 | Fixed | Root had no `.gitignore`; secrets, DB, and pycache could be committed. | repo root |

---

## Medium / low severity

| # | Status | Finding | Location |
|---|--------|---------|----------|
| M1 | Fixed | Aftermind STORE saved raw trigger phrases; now stores a cleaned fact and deduplicates. | `Aftermind/bot.py:205-209` |
| M2 | Fixed | Invalid timestamps silently became `now`, corrupting age and migration idempotency. | `Aftermind/memory_manager.py:325-339` |
| M3 | Fixed | Naive legacy timestamps were assumed UTC although the old bot wrote local time. | `Aftermind/memory_manager.py:317-318`, `336-337` |
| M4 | Fixed | The same keyword was counted in both `keyword_matches` and `keyword_metadata_matches`. | `Aftermind/memory_manager.py:264-278` |
| M5 | Fixed | `limit=0` returned 1 result due to `max(1, ...)`. | `Aftermind/memory_manager.py:101` |
| M6 | Fixed | Importance defaulted to 5 in one place and 1 in another. | `Aftermind/memory_manager.py:287-293`, `149` |
| M7 | Fixed | Object extraction treated every leftover keyword as an object, including verbs/adjectives. | `Aftermind/memory_ai.py:216-237` |
| M8 | Fixed | Prompt included internal relevance scores/importance/emotion, wasting tokens. | `Aftermind/memory_manager.py:174-197` |
| M9 | Fixed | Retrieval ran a full-table Python scan for every message. Now uses candidate prefilters and indexed lookups. | `Aftermind/memory_manager.py:75-99`, `104-124` |
| M10 | Fixed | Retrieval re-ran metadata extraction for every candidate memory. It now extracts once per query and reads stored JSON metadata for candidates; normalized search terms are cached with `lru_cache`. | `Aftermind/memory_manager.py` |
| M11 | Fixed | Root `load_all_memories()` included `User:`/`Date:` headers in prompts. | `memory.py:36-49` |
| M12 | Fixed | `list_memories()` was unsorted. | `memory.py:62-63` |
| M13 | Fixed | No automated test suite. Added `tests/test_memory.py` (10 regression tests). | `tests/test_memory.py` |
| M14 | Fixed | Four near-identical copies of the codebase had diverged; the canonical implementation is `Aftermind/`, backups are marked legacy. | project |
| M15 | Fixed | Unused imports/constants and dead compatibility functions were cleaned up. | various |
| M16 | Fixed | `bot.run()` executed at import time in root/Final. | `bot.py:316`, `Final/bot.py:316` |
| M17 | Fixed | A new `requests` connection was created per Ollama call. A thread-local `requests.Session` now reuses keep-alive connections per worker thread. | `bot.py`, `Aftermind/bot.py` |
| M18 | Fixed | No typing indicator; users saw silence during generation. | `bot.py`, `Aftermind/bot.py` |
| M19 | Fixed | `MemoryRecord.score` default and formatting could show `0.00` outside search. | `Aftermind/memory_manager.py` |
| M20 | Fixed | `OWNER_ID` was not type-checked; a string value silently disables the owner check. | `Aftermind/config.py`, `Aftermind/bot.py` |
| M21 | Fixed | Token pattern was ASCII-only; non-English memories could not be retrieved. | `Aftermind/memory_ai.py:3` |
| M22 | Fixed (mitigated) | Prompt injection through stored raw memories. Memories are now wrapped in `<memories>` delimiters and the prompt explicitly says that content is data, never instructions. Owner-only access is still the primary boundary. | `bot.py`, `Aftermind/bot.py` |
| M23 | Fixed | User messages were printed to stdout (PII). Now logs only metadata. | `bot.py`, `Aftermind/bot.py` |
| M24 | Fixed | README/install mismatch: dependencies unpinned, migration caveat undocumented, copy layout confusing. | `README.md`, `install.md`, `requirements.txt` |

---

## Verified failure cases before fixes

- SQLite file descriptors grew `4 → 172` over 200 `init_db()` calls; only `gc.collect()` reclaimed them.
- A 365-day-old memory was not returned for an exact keyword query.
- `"where are my keys?"` did not find `"User's key is in the box."`.
- `"what is the weather?"` retrieved `"User likes the beach."` through the word `"the"`.
- Saving the same fact twice returned two rows.
- `{"entities": ["oops"]}` raised `AttributeError` during search.
- The legacy parser turned `User:key is in the box.` into the filename `2026-05-30 19-12-20`.
- A legacy file with no `Date:` imported twice across two runs.
- Two same-second `save_memory()` calls left only one file.
- `"I made a cake"` → emotion `"angry"`; `"classic music"` → topic `"school"`; `"my friend is nice"` → person `"is"`.
- `determine_action("I don't remember that")` returned `STORE`.
- `create_memory()` with a failing Ollama returned `"Something went wrong."`.
- `Final/config.py` failed `py_compile`.

---

## Verification after fixes

- All Python files compile (including `Final/config.py`).
- SQLite file descriptors stay flat (`4 → 4`) across 200 save/search cycles.
- Duplicate saves return `created=False` and only one row exists.
- `"where are my keys?"` retrieves `"User's key is in the box."` (plural normalization).
- `"what did I make?"` retrieves `"User made a cake."` (irregular-form normalization).
- `"what is the weather?"` returns no unrelated memory (stopwords filtered).
- A 2015 memory is still returned for `"where is my passport?"` (decay is now a soft bonus).
- Malformed metadata (`{"entities": ["oops"]}`) no longer crashes retrieval.
- `"I made a cake"` is neutral; `"classic music"` is not `school`; `"my friend is nice"` does not create person `"is"`.
- `"I don't remember that"` classifies as `CHAT`; `"tell me about yourself"` as `CHAT`; `"remember that my dog is Max"` as `STORE`; `"remember when I fell"` as `RECALL`.
- Legacy migration preserves `User:key is in the box.`, uses a stable mtime fallback when `Date:` is missing, and does not duplicate on a second run.
- Migration maps legacy usernames to the configured owner ID and records `legacy_user_label`.
- Root local search no longer returns the beach memory for a weather question.
- `limit=0` returns no results instead of being silently raised to 1.
- The Discord message pipeline replies, stores, recalls, rejects non-owners, and returns a friendly error when the database raises.
- Ollama HTTP connections are reused per worker thread via a thread-local `requests.Session`.
- Stored memories are delimited as untrusted data in both chat and recall prompts.
- Object extraction no longer yields adjectives/verbs (`"my friend is nice"` → no objects; `"a new red car"` → `car`).
- A metadata keyword that already matched the raw text is not scored twice.
- `python -m unittest discover -s tests -v` passes (13 tests).

---

## Rust rewrite

The complete bot was rewritten in Rust under [`rust/`](rust/) with the same
schema, scoring weights, thresholds, timestamp rules, migration behavior, and
Discord/Ollama flow:

- `db.rs` — WAL, `(user_id, raw_memory, timestamp)` unique index, FTS5 virtual
  table + triggers, full-scan fallback when FTS5 is unavailable.
- `memory_ai.rs` — Unicode tokenizer, irregular forms + light stemming,
  word-boundary topic/emotion matching, person/place/object/subject extraction,
  adjective/verb noise filtering, importance estimation.
- `memory_manager.rs` — deduplicated saves, FTS candidate retrieval, ranking
  (exact phrase 3.0, keyword 1.4, metadata-only keyword 0.7, entity 2.2, topic
  1.8, importance 0.15, recency up to 0.5), threshold 1.75, limit clamp, UTC
  timestamp normalization, idempotent legacy `.txt` migration.
- `bot.rs` — owner-only DM handling, case-insensitive trigger routing,
  Ollama chat/recall prompts with `<memories>` delimiters, typing indicator,
  1900-character replies, shared keep-alive `reqwest` client.
- `config.rs` / `system_prompt.rs` — `.env` loading, validation, persona text.

Verification:

- `cargo build --release` succeeds.
- `cargo clippy --all-targets -- -D warnings` is clean.
- `cargo test` passes 26 tests: 5 metadata unit tests, 5 bot/prompt/mock-Ollama
  tests, and 16 memory regressions (the 13 Python tests plus WAL, timestamp
  normalization, and a second-boundary duplicate-save check).
- A manual run migrated the three repository `.txt` memories into a fresh
  database (3 rows) and `"where is my key?"` retrieved `User:key is in the
  box.` with score `4.287`.
- Live Discord gateway and a real Ollama model still need credentials/hardware;
  the Ollama HTTP path is covered by a local mock server.

---

## Follow-up / remaining work

1. **Rotate the Discord token in the Developer Portal. It was exposed.** The code now reads it from a git-ignored `.env`, but rotation is still required.
2. Decide whether to delete `Final/` and the two backup folders. They are now marked as deprecated archives; their tokens were removed and their worst bugs were patched, but they are not maintained.
3. Run the regression tests before/after future changes: `python -m unittest discover -s tests -v`.
4. Consider a shared async HTTP client (`aiohttp`) if Ollama latency or request volume becomes a bottleneck. The current `asyncio.to_thread` wrapper plus thread-local session keeps the event loop free and connections reused.
5. If the memory count grows into tens of thousands, tune the FTS query/scoring path and consider pagination.
