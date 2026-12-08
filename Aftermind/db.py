"""SQLite helpers for the memory store.

A single ``db_session()`` context manager commits on success, rolls back on
failure, and always closes the connection.  ``init_db()`` is idempotent and
only performs schema work once per database path.
"""

from contextlib import contextmanager
from pathlib import Path
import sqlite3

DB_PATH = Path(__file__).with_name("memory.db")

_initialized_paths: set[str] = set()
FTS_AVAILABLE = True


def get_connection() -> sqlite3.Connection:
    DB_PATH.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(DB_PATH, timeout=10)
    connection.row_factory = sqlite3.Row
    connection.execute("PRAGMA journal_mode=WAL")
    connection.execute("PRAGMA busy_timeout=5000")
    connection.execute("PRAGMA synchronous=NORMAL")
    return connection


@contextmanager
def db_session():
    """Yield a connection and guarantee it is closed afterwards."""
    connection = get_connection()
    try:
        yield connection
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()


def init_db() -> None:
    """Create/upgrade the schema once per database file."""
    key = str(DB_PATH.resolve())
    if key in _initialized_paths:
        return

    with db_session() as connection:
        connection.execute(
            """
            CREATE TABLE IF NOT EXISTS memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id TEXT NOT NULL,
                raw_memory TEXT NOT NULL,
                metadata TEXT,
                timestamp TEXT NOT NULL,
                search_text TEXT
            )
            """
        )

        columns = {
            row["name"]
            for row in connection.execute("PRAGMA table_info(memories)").fetchall()
        }
        if "search_text" not in columns:
            connection.execute("ALTER TABLE memories ADD COLUMN search_text TEXT")

        connection.execute(
            """
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )
            """
        )
        connection.execute(
            "CREATE INDEX IF NOT EXISTS idx_memories_user_id ON memories(user_id)"
        )
        connection.execute(
            "CREATE INDEX IF NOT EXISTS idx_memories_timestamp ON memories(timestamp)"
        )

        # Remove duplicates left by older versions before enforcing uniqueness.
        connection.execute(
            """
            DELETE FROM memories
            WHERE id NOT IN (
                SELECT MIN(id)
                FROM memories
                GROUP BY user_id, raw_memory, timestamp
            )
            """
        )
        connection.execute(
            """
            CREATE UNIQUE INDEX IF NOT EXISTS idx_memories_unique
            ON memories(user_id, raw_memory, timestamp)
            """
        )

        # Ensure every existing row has something for the FTS index.
        connection.execute(
            """
            UPDATE memories
            SET search_text = lower(raw_memory)
            WHERE search_text IS NULL OR search_text = ''
            """
        )

        fts_existed = connection.execute(
            """
            SELECT 1 FROM sqlite_master
            WHERE type = 'table' AND name = 'memories_fts'
            """
        ).fetchone() is not None

        try:
            connection.execute(
                """
                CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                    search_text,
                    content='memories',
                    content_rowid='id',
                    tokenize='porter unicode61'
                )
                """
            )
            connection.execute(
                """
                CREATE TRIGGER IF NOT EXISTS memories_fts_insert
                AFTER INSERT ON memories BEGIN
                    INSERT INTO memories_fts(rowid, search_text)
                    VALUES (new.id, new.search_text);
                END
                """
            )
            connection.execute(
                """
                CREATE TRIGGER IF NOT EXISTS memories_fts_delete
                AFTER DELETE ON memories BEGIN
                    INSERT INTO memories_fts(memories_fts, rowid, search_text)
                    VALUES ('delete', old.id, old.search_text);
                END
                """
            )
            connection.execute(
                """
                CREATE TRIGGER IF NOT EXISTS memories_fts_update
                AFTER UPDATE ON memories BEGIN
                    INSERT INTO memories_fts(memories_fts, rowid, search_text)
                    VALUES ('delete', old.id, old.search_text);
                    INSERT INTO memories_fts(rowid, search_text)
                    VALUES (new.id, new.search_text);
                END
                """
            )
            if not fts_existed:
                connection.execute(
                    "INSERT INTO memories_fts(memories_fts) VALUES ('rebuild')"
                )
        except sqlite3.OperationalError:
            # Some SQLite builds omit FTS5. The manager falls back to a scan.
            globals()["FTS_AVAILABLE"] = False

    _initialized_paths.add(key)
