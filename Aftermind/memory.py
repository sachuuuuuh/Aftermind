"""Compatibility wrapper for the SQLite-based memory system.

New code should import directly from ``memory_manager``.
"""

from memory_manager import (
    clear_memories,
    delete_memory,
    format_memories_for_prompt,
    get_all_memories,
    init_memory_system,
    memory_count,
    save_memory,
    search_memories_for_user,
)


def load_all_memories(user_ids=None):
    memories = get_all_memories(user_ids=user_ids)
    return [memory.raw_memory for memory in memories]
