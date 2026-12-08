"""Focused regression tests for the memory store.

Run from the project root:

    python -m unittest discover -s tests -v
"""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "Aftermind"))

import db  # noqa: E402
import memory_ai  # noqa: E402
import memory_manager as mm  # noqa: E402


class MemoryStoreTests(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.db_path = Path(self.temp_dir.name) / "test.db"
        db.DB_PATH = self.db_path
        db._initialized_paths.clear()
        mm._search_terms_from_text.cache_clear()
        mm.init_db()

    def tearDown(self):
        for suffix in ("", "-wal", "-shm"):
            Path(str(self.db_path) + suffix).unlink(missing_ok=True)
        db._initialized_paths.clear()
        mm._search_terms_from_text.cache_clear()
        self.temp_dir.cleanup()

    def test_duplicate_save_is_idempotent(self):
        first = mm.save_memory("1", "User's key is in the box.")
        second = mm.save_memory("1", "User's key is in the box.")

        self.assertTrue(first.created)
        self.assertFalse(second.created)
        self.assertEqual(mm.memory_count("1"), 1)

    def test_plural_and_irregular_retrieval(self):
        mm.save_memory("1", "User's key is in the box.")
        mm.save_memory("1", "User made a cake.")

        self.assertTrue(mm.search_memories_for_user(["1"], "where are my keys?"))
        self.assertTrue(mm.search_memories_for_user(["1"], "what did I make?"))

    def test_stopwords_do_not_match_unrelated_memories(self):
        mm.save_memory("1", "User likes the beach.")
        self.assertEqual(mm.search_memories_for_user(["1"], "what is the weather?"), [])

    def test_old_memories_remain_retrievable(self):
        mm.save_memory(
            "1",
            "User's passport is in the drawer.",
            timestamp="2015-01-01T00:00:00+00:00",
        )
        results = mm.search_memories_for_user(["1"], "where is my passport?")
        self.assertTrue(results)

    def test_malformed_metadata_does_not_crash(self):
        with db.db_session() as connection:
            connection.execute(
                """
                INSERT INTO memories
                    (user_id, raw_memory, metadata, timestamp, search_text)
                VALUES (?, ?, ?, ?, ?)
                """,
                (
                    "1",
                    "User likes tea.",
                    json.dumps({"entities": ["oops"], "topics": "bad"}),
                    "2026-01-01T00:00:00+00:00",
                    "user likes tea",
                ),
            )

        results = mm.search_memories_for_user(["1"], "do I like tea?")
        self.assertTrue(results)

    def test_empty_user_list_means_none(self):
        mm.save_memory("1", "User likes tea.")
        self.assertEqual(mm.get_all_memories([]), [])
        self.assertEqual(mm.memory_count([]), 0)

    def test_zero_limit_returns_nothing(self):
        mm.save_memory("1", "User's key is in the box.")
        self.assertEqual(
            mm.search_memories_for_user(["1"], "where is my key?", limit=0),
            [],
        )

    def test_migration_preserves_user_prefixed_body(self):
        memory_dir = Path(self.temp_dir.name) / "legacy"
        memory_dir.mkdir()
        (memory_dir / "a.txt").write_text(
            "User: sachu\nDate: 2026-05-30 19-12-20\n\nUser:key is in the box.\n",
            encoding="utf-8",
        )

        self.assertEqual(mm.migrate_text_memories(memory_dir, default_user_id="42"), 1)
        records = mm.get_all_memories()
        self.assertEqual(records[0].raw_memory, "User:key is in the box.")
        self.assertEqual(records[0].user_id, "42")

    def test_migration_without_date_is_idempotent(self):
        memory_dir = Path(self.temp_dir.name) / "legacy"
        memory_dir.mkdir()
        path = memory_dir / "a.txt"
        path.write_text("User: sachu\n\nI have a cat.\n", encoding="utf-8")

        self.assertEqual(mm.migrate_text_memories(memory_dir, default_user_id="42"), 1)
        self.assertEqual(mm.migrate_text_memories(memory_dir, default_user_id="42"), 0)
        self.assertEqual(mm.memory_count(), 1)

    def test_metadata_false_positives(self):
        made = memory_ai.extract_memory_metadata("I made a cake")
        classic = memory_ai.extract_memory_metadata("classic music")
        friend = memory_ai.extract_memory_metadata("my friend is nice")

        self.assertEqual(made["emotion"], "neutral")
        self.assertNotIn("school", classic["topics"])
        self.assertNotIn("is", friend["entities"]["people"])
        self.assertEqual(friend["entities"]["objects"], [])

    def test_objects_skip_adjectives_and_verbs(self):
        metadata = memory_ai.extract_memory_metadata("I bought a new red car")
        self.assertEqual(metadata["entities"]["objects"], ["car"])

    def test_metadata_keyword_is_not_double_counted(self):
        timestamp = "2026-01-01T00:00:00+00:00"
        base = {
            "entities": {
                "people": [],
                "objects": [],
                "places": [],
                "subjects": [],
            },
            "topics": [],
            "emotion": "neutral",
            "importance": 3,
        }

        def score(keywords):
            metadata = dict(base, keywords=keywords)
            memory = mm.MemoryRecord(
                id=1,
                user_id="1",
                raw_memory="User made a cake.",
                metadata=metadata,
                timestamp=timestamp,
            )
            return mm._score_memory(
                memory,
                "cake",
                {"cake"},
                set(),
                set(),
                {"cake"},
            )

        self.assertAlmostEqual(score(["cake"]), score([]))

    def test_unicode_tokens(self):
        tokens = memory_ai.tokenize_text("Café señor")
        self.assertIn("café", tokens)
        self.assertIn("señor", tokens)


if __name__ == "__main__":
    unittest.main()
