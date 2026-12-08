"""Memory storage, migration, retrieval, and ranking."""

from dataclasses import dataclass
from datetime import datetime, timezone
from functools import lru_cache
import json
from pathlib import Path
import sqlite3

from db import db_session, init_db
from memory_ai import (
    DEFAULT_IMPORTANCE,
    STOPWORDS,
    extract_memory_metadata,
    normalize_token,
    tokenize_text,
)

HERE = Path(__file__).resolve().parent
LEGACY_MEMORY_DIR = HERE / "memories"
LEGACY_FALLBACK_DIR = HERE.parent / "memories"

MAX_RETRIEVAL_RESULTS = 5
MIN_RELEVANCE_SCORE = 1.75
SEARCH_TEXT_VERSION = "2"
MIGRATION_VERSION = "2"


@dataclass
class MemoryRecord:
    id: int
    user_id: str
    raw_memory: str
    metadata: dict
    timestamp: str
    score: float = 0.0
    created: bool = True


def init_memory_system(default_user_id=None):
    init_db()
    _backfill_search_text()

    if _migration_done():
        return 0

    migrated = 0
    for directory in (LEGACY_MEMORY_DIR, LEGACY_FALLBACK_DIR):
        migrated += migrate_text_memories(
            memory_dir=directory,
            default_user_id=default_user_id,
        )

    _mark_migration_done()
    return migrated


def save_memory(user_id, raw_memory, metadata=None, timestamp=None):
    init_db()

    cleaned_memory = (raw_memory or "").strip()
    if not cleaned_memory:
        raise ValueError("raw_memory cannot be empty")

    resolved_metadata = (
        _normalize_metadata(metadata)
        if metadata is not None
        else extract_memory_metadata(cleaned_memory)
    )
    resolved_timestamp = _normalize_timestamp(timestamp)
    metadata_json = json.dumps(resolved_metadata, ensure_ascii=False)
    search_text = _build_search_text(cleaned_memory, resolved_metadata)

    with db_session() as connection:
        cursor = connection.execute(
            """
            INSERT OR IGNORE INTO memories
                (user_id, raw_memory, metadata, timestamp, search_text)
            VALUES (?, ?, ?, ?, ?)
            """,
            (
                str(user_id),
                cleaned_memory,
                metadata_json,
                resolved_timestamp,
                search_text,
            ),
        )

        if cursor.rowcount:
            return MemoryRecord(
                id=cursor.lastrowid,
                user_id=str(user_id),
                raw_memory=cleaned_memory,
                metadata=resolved_metadata,
                timestamp=resolved_timestamp,
                created=True,
            )

        row = connection.execute(
            """
            SELECT id, user_id, raw_memory, metadata, timestamp
            FROM memories
            WHERE user_id = ? AND raw_memory = ? AND timestamp = ?
            LIMIT 1
            """,
            (str(user_id), cleaned_memory, resolved_timestamp),
        ).fetchone()

    if row is None:
        # Should be unreachable, but never lose a save silently.
        return MemoryRecord(
            id=0,
            user_id=str(user_id),
            raw_memory=cleaned_memory,
            metadata=resolved_metadata,
            timestamp=resolved_timestamp,
            created=False,
        )

    record = _row_to_memory(row)
    record.created = False
    return record


def search_memories_for_user(user_ids, query, limit=MAX_RETRIEVAL_RESULTS):
    init_db()

    if not query or not query.strip():
        return []

    candidate_ids = _normalize_user_ids(user_ids)
    if not candidate_ids:
        return []

    query_metadata = extract_memory_metadata(query)
    query_terms = set(_search_terms_from_text(query))
    query_entities = _flatten_entities(query_metadata)
    query_topics = {str(topic).lower() for topic in query_metadata.get("topics", [])}
    query_keywords = {
        normalize_token(str(keyword))
        for keyword in query_metadata.get("keywords", [])
        if normalize_token(str(keyword))
    }

    if not (query_terms or query_entities or query_topics or query_keywords):
        return []

    try:
        resolved_limit = int(limit)
    except (TypeError, ValueError):
        resolved_limit = MAX_RETRIEVAL_RESULTS

    if resolved_limit <= 0:
        return []

    resolved_limit = min(resolved_limit, MAX_RETRIEVAL_RESULTS)

    memories = _load_candidates(candidate_ids, query_terms)
    scored_memories = []

    for memory in memories:
        score = _score_memory(
            memory=memory,
            query=query,
            query_terms=query_terms,
            query_entities=query_entities,
            query_topics=query_topics,
            query_keywords=query_keywords,
        )

        if score >= MIN_RELEVANCE_SCORE:
            memory.score = round(score, 3)
            scored_memories.append(memory)

    scored_memories.sort(
        key=lambda item: (
            item.score,
            _get_importance(item.metadata),
            item.timestamp,
        ),
        reverse=True,
    )

    return scored_memories[:resolved_limit]


def get_all_memories(user_ids=None):
    init_db()

    query = """
        SELECT id, user_id, raw_memory, metadata, timestamp, search_text
        FROM memories
    """
    parameters = []

    if user_ids is not None:
        normalized_ids = _normalize_user_ids(user_ids)
        if not normalized_ids:
            return []
        placeholders = ", ".join("?" for _ in normalized_ids)
        query += f" WHERE user_id IN ({placeholders})"
        parameters.extend(normalized_ids)

    query += " ORDER BY timestamp DESC"

    with db_session() as connection:
        rows = connection.execute(query, parameters).fetchall()

    return [_row_to_memory(row) for row in rows]


def memory_count(user_ids=None):
    init_db()

    with db_session() as connection:
        if user_ids is None:
            result = connection.execute("SELECT COUNT(*) FROM memories").fetchone()
        else:
            normalized_ids = _normalize_user_ids(user_ids)
            if not normalized_ids:
                return 0
            placeholders = ", ".join("?" for _ in normalized_ids)
            result = connection.execute(
                f"SELECT COUNT(*) FROM memories WHERE user_id IN ({placeholders})",
                normalized_ids,
            ).fetchone()

    return int(result[0])


def delete_memory(memory_id):
    init_db()

    with db_session() as connection:
        cursor = connection.execute(
            "DELETE FROM memories WHERE id = ?", (memory_id,)
        )

    return cursor.rowcount > 0


def clear_memories(user_ids=None):
    init_db()

    with db_session() as connection:
        if user_ids is None:
            cursor = connection.execute("DELETE FROM memories")
        else:
            normalized_ids = _normalize_user_ids(user_ids)
            if not normalized_ids:
                return 0
            placeholders = ", ".join("?" for _ in normalized_ids)
            cursor = connection.execute(
                f"DELETE FROM memories WHERE user_id IN ({placeholders})",
                normalized_ids,
            )

    return cursor.rowcount


def format_memories_for_prompt(memories):
    if not memories:
        return "No relevant memories."

    sections = []

    for index, memory in enumerate(memories, start=1):
        metadata = memory.metadata if isinstance(memory.metadata, dict) else {}
        entities = metadata.get("entities", {})
        if not isinstance(entities, dict):
            entities = {}

        lines = [
            f"[{index}] Timestamp: {memory.timestamp}",
            f"Memory: {memory.raw_memory}",
        ]

        people = _as_list(entities.get("people", []))
        places = _as_list(entities.get("places", []))
        topics = _as_list(metadata.get("topics", []))

        if people:
            lines.append(f"People: {', '.join(str(item) for item in people)}")
        if places:
            lines.append(f"Places: {', '.join(str(item) for item in places)}")
        if topics:
            lines.append(f"Topics: {', '.join(str(item) for item in topics)}")

        sections.append("\n".join(lines))

    return "\n\n".join(sections)


def migrate_text_memories(memory_dir=LEGACY_MEMORY_DIR, default_user_id=None):
    memory_dir = Path(memory_dir)
    if not memory_dir.exists() or not memory_dir.is_dir():
        return 0

    migrated_count = 0

    for file_path in sorted(memory_dir.glob("*.txt")):
        legacy_user_id, raw_memory, timestamp = _parse_legacy_memory_file(file_path)

        if not raw_memory:
            continue

        try:
            fallback_timestamp = datetime.fromtimestamp(
                file_path.stat().st_mtime, tz=timezone.utc
            )
        except OSError:
            fallback_timestamp = datetime.now(timezone.utc)

        normalized_timestamp = _normalize_timestamp(
            timestamp, fallback=fallback_timestamp
        )
        lookup_user = legacy_user_id or "legacy-import"
        target_user = lookup_user

        if default_user_id is not None and legacy_user_id and not str(legacy_user_id).isdigit():
            target_user = str(default_user_id)

        metadata = extract_memory_metadata(raw_memory)
        metadata["source"] = "legacy_txt_import"
        if target_user != legacy_user_id:
            metadata["legacy_user_label"] = str(legacy_user_id)

        record = save_memory(
            user_id=target_user,
            raw_memory=raw_memory,
            metadata=metadata,
            timestamp=normalized_timestamp,
        )
        if record.created:
            migrated_count += 1

    return migrated_count


def _load_candidates(user_ids, query_terms):
    """Use FTS5 when available, otherwise fall back to a full scan."""
    terms = sorted({term for term in query_terms if term})
    if not terms:
        return []

    match_query = " OR ".join(f'"{term.replace(chr(34), chr(34) * 2)}"' for term in terms)
    placeholders = ", ".join("?" for _ in user_ids)

    try:
        with db_session() as connection:
            rows = connection.execute(
                f"""
                SELECT m.id, m.user_id, m.raw_memory, m.metadata, m.timestamp
                FROM memories_fts
                JOIN memories AS m ON m.id = memories_fts.rowid
                WHERE memories_fts MATCH ?
                  AND m.user_id IN ({placeholders})
                ORDER BY m.timestamp DESC
                """,
                [match_query, *user_ids],
            ).fetchall()
    except sqlite3.OperationalError:
        return get_all_memories(user_ids=user_ids)

    return [_row_to_memory(row) for row in rows]


def _row_to_memory(row):
    metadata = _load_metadata(row["metadata"])
    return MemoryRecord(
        id=row["id"],
        user_id=row["user_id"],
        raw_memory=row["raw_memory"],
        metadata=metadata,
        timestamp=row["timestamp"],
    )


def _load_metadata(metadata_text):
    if not metadata_text:
        return extract_memory_metadata("")

    try:
        parsed = json.loads(metadata_text)
    except (json.JSONDecodeError, TypeError):
        return extract_memory_metadata("")

    return _normalize_metadata(parsed)


def _normalize_metadata(metadata):
    if not isinstance(metadata, dict):
        return extract_memory_metadata("")

    entities = metadata.get("entities", {})
    if not isinstance(entities, dict):
        entities = {}

    normalized_entities = {}
    for key in ("people", "objects", "places", "subjects"):
        value = entities.get(key, [])
        normalized_entities[key] = _as_list(value)

    normalized = {
        "entities": normalized_entities,
        "topics": _as_list(metadata.get("topics", [])),
        "emotion": (
            metadata.get("emotion")
            if isinstance(metadata.get("emotion"), str)
            else "neutral"
        ),
        "importance": _get_importance(metadata),
        "keywords": _as_list(metadata.get("keywords", [])),
    }

    # Preserve provenance fields without letting malformed extra data break us.
    for key, value in metadata.items():
        if key not in normalized:
            normalized[key] = value

    return normalized


def _as_list(value):
    if value is None:
        return []
    if isinstance(value, str):
        return [value] if value.strip() else []
    if isinstance(value, (list, tuple, set)):
        return [str(item).strip() for item in value if str(item).strip()]
    return []


def _score_memory(memory, query, query_terms, query_entities, query_topics, query_keywords):
    memory_text = memory.raw_memory.lower()
    normalized_query = " ".join(query.lower().split())
    memory_terms = set(_search_terms_from_text(memory.raw_memory))
    metadata = memory.metadata if isinstance(memory.metadata, dict) else {}
    memory_entities = _flatten_entities(metadata)
    memory_topics = {
        str(topic).lower() for topic in metadata.get("topics", [])
    }
    memory_keywords = {
        normalize_token(str(keyword))
        for keyword in metadata.get("keywords", [])
        if normalize_token(str(keyword))
    }

    text_matches = query_terms & memory_terms
    keyword_matches = len(text_matches)
    entity_matches = len(query_entities & memory_entities)
    topic_matches = len(query_topics & memory_topics)
    # Only count metadata keywords that were not already counted through the
    # raw text, otherwise one word is scored twice.
    keyword_metadata_matches = len((query_keywords & memory_keywords) - text_matches)

    if (
        keyword_matches == 0
        and entity_matches == 0
        and topic_matches == 0
        and keyword_metadata_matches == 0
    ):
        return 0.0

    score = 0.0

    if normalized_query and normalized_query in memory_text:
        score += 3.0

    score += keyword_matches * 1.4
    score += keyword_metadata_matches * 0.7
    score += entity_matches * 2.2
    score += topic_matches * 1.8
    score += _get_importance(memory.metadata) * 0.15
    score += _recency_bonus(memory.timestamp)

    return max(score, 0.0)


def _get_importance(metadata):
    if not isinstance(metadata, dict):
        return DEFAULT_IMPORTANCE

    try:
        importance = int(metadata.get("importance", DEFAULT_IMPORTANCE))
    except (TypeError, ValueError, AttributeError):
        return DEFAULT_IMPORTANCE

    return max(1, min(importance, 10))


def _flatten_entities(metadata):
    if not isinstance(metadata, dict):
        return set()

    entities = metadata.get("entities", {})
    if not isinstance(entities, dict):
        return set()

    values = []

    for entity_list in entities.values():
        values.extend(_as_list(entity_list))

    return {str(item).lower() for item in values}


@lru_cache(maxsize=4096)
def _search_terms_from_text(text):
    terms = []

    for token in tokenize_text(text or ""):
        normalized = normalize_token(token)
        if len(normalized) > 2 and normalized not in STOPWORDS:
            terms.append(normalized)

    return tuple(terms)


def _recency_bonus(timestamp_text):
    """Small boost for recent memories; old memories stay retrievable."""
    timestamp = _parse_timestamp(timestamp_text)
    if not timestamp:
        return 0.0

    if timestamp.tzinfo is None:
        timestamp = timestamp.replace(tzinfo=timezone.utc)

    age_in_days = max(
        (datetime.now(timezone.utc) - timestamp).total_seconds(), 0
    ) / 86400

    return max(0.0, 1.0 - (age_in_days / 365.0)) * 0.5


def _normalize_timestamp(timestamp, fallback=None):
    if isinstance(timestamp, datetime):
        resolved = timestamp
    elif timestamp:
        resolved = _parse_timestamp(timestamp)
    else:
        resolved = None

    if resolved is None:
        if isinstance(fallback, datetime):
            resolved = fallback
        else:
            resolved = datetime.now(timezone.utc)

    if resolved.tzinfo is None:
        resolved = resolved.replace(tzinfo=datetime.now().astimezone().tzinfo)

    return resolved.astimezone(timezone.utc).replace(microsecond=0).isoformat()


def _parse_timestamp(timestamp_text):
    if not timestamp_text:
        return None

    if isinstance(timestamp_text, datetime):
        return timestamp_text

    timestamp_text = str(timestamp_text).strip()

    if timestamp_text.isdigit() and len(timestamp_text) in (10, 13):
        value = int(timestamp_text)
        if len(timestamp_text) == 13:
            value /= 1000
        try:
            return datetime.fromtimestamp(value, tz=timezone.utc)
        except (OverflowError, OSError, ValueError):
            return None

    for fmt in (
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H-%M-%S",
        "%Y-%m-%d",
    ):
        try:
            parsed = datetime.strptime(timestamp_text, fmt)
            if parsed.tzinfo is None:
                parsed = parsed.replace(tzinfo=datetime.now().astimezone().tzinfo)
            return parsed
        except ValueError:
            continue

    try:
        parsed = datetime.fromisoformat(timestamp_text)
    except ValueError:
        return None

    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=datetime.now().astimezone().tzinfo)

    return parsed


def _parse_legacy_memory_file(file_path):
    try:
        content = file_path.read_text(encoding="utf-8").strip()
    except (OSError, UnicodeDecodeError):
        return None, "", None

    if not content:
        return None, "", None

    lines = content.splitlines()
    header = _legacy_header_bounds(lines)

    if header is None:
        return "legacy-import", content, None

    start, user_id, timestamp = header
    raw_memory = "\n".join(lines[start:]).strip()

    if not raw_memory:
        return user_id, "", timestamp

    return user_id, raw_memory, timestamp


def _legacy_header_bounds(lines):
    """Return (body_start, user_id, timestamp) only for a real header block.

    Old files look like:

        User: sachu
        Date: 2026-05-30 17-55-56

        The actual memory.

    A memory body may legitimately start with "User:", so a "User:" line is
    only treated as a header when a Date/Timestamp line follows it.
    """

    first = 0
    while first < len(lines) and not lines[first].strip():
        first += 1

    if first >= len(lines):
        return None

    first_line = lines[first].strip()
    next_index = first + 1
    while next_index < len(lines) and not lines[next_index].strip():
        next_index += 1
    next_line = lines[next_index].strip() if next_index < len(lines) else ""

    has_user = first_line.startswith("User:")
    has_date = first_line.startswith(("Date:", "Timestamp:"))
    next_has_date = next_line.startswith(("Date:", "Timestamp:"))
    followed_by_blank = first + 1 < len(lines) and not lines[first + 1].strip()

    if not has_date and not (has_user and (next_has_date or followed_by_blank)):
        return None

    index = first
    user_id = "legacy-import"
    timestamp = None

    if has_user:
        user_id = first_line.replace("User:", "", 1).strip() or "legacy-import"
        index += 1
        while index < len(lines) and not lines[index].strip():
            index += 1

    if index < len(lines):
        date_line = lines[index].strip()
        if date_line.startswith("Date:"):
            timestamp = date_line.replace("Date:", "", 1).strip() or None
            index += 1
        elif date_line.startswith("Timestamp:"):
            timestamp = date_line.replace("Timestamp:", "", 1).strip() or None
            index += 1

    while index < len(lines) and not lines[index].strip():
        index += 1

    return index, user_id, timestamp


def _build_search_text(raw_memory, metadata):
    values = list(tokenize_text(raw_memory))

    if isinstance(metadata, dict):
        values.extend(_as_list(metadata.get("keywords", [])))
        values.extend(_as_list(metadata.get("topics", [])))

        entities = metadata.get("entities", {})
        if isinstance(entities, dict):
            for entity_list in entities.values():
                values.extend(_as_list(entity_list))

    normalized = []
    for value in values:
        for token in tokenize_text(str(value)):
            term = normalize_token(token)
            if term and term not in STOPWORDS:
                normalized.append(term)

    return " ".join(_unique_list(normalized))


def _backfill_search_text():
    with db_session() as connection:
        row = connection.execute(
            "SELECT value FROM meta WHERE key = 'search_text_version'"
        ).fetchone()
        if row is not None and row["value"] == SEARCH_TEXT_VERSION:
            return

        rows = connection.execute(
            "SELECT id, raw_memory, metadata FROM memories"
        ).fetchall()

        for row in rows:
            metadata = _load_metadata(row["metadata"])
            search_text = _build_search_text(row["raw_memory"], metadata)
            connection.execute(
                "UPDATE memories SET search_text = ? WHERE id = ?",
                (search_text, row["id"]),
            )

        connection.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
            ("search_text_version", SEARCH_TEXT_VERSION),
        )


def _migration_done():
    with db_session() as connection:
        row = connection.execute(
            "SELECT value FROM meta WHERE key = 'legacy_migration_version'"
        ).fetchone()

    return row is not None and row["value"] == MIGRATION_VERSION


def _mark_migration_done():
    with db_session() as connection:
        connection.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
            ("legacy_migration_version", MIGRATION_VERSION),
        )


def _unique_list(values):
    seen = set()
    result = []

    for value in values:
        cleaned = str(value).strip()
        if not cleaned:
            continue
        key = cleaned.lower()
        if key in seen:
            continue
        seen.add(key)
        result.append(cleaned)

    return result


def _normalize_user_ids(user_ids):
    if user_ids is None:
        return []

    if isinstance(user_ids, (str, int)):
        candidates = [user_ids]
    else:
        candidates = user_ids

    normalized = []
    seen = set()

    for user_id in candidates:
        cleaned = str(user_id).strip()
        if cleaned and cleaned not in seen:
            seen.add(cleaned)
            normalized.append(cleaned)

    return normalized
