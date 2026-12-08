"""Configuration loaded from environment variables or a local ``.env`` file.

Never hard-code secrets in this file. Put them in ``.env`` in the project root:

    DISCORD_TOKEN=your-token
    DISCORD_OWNER_ID=123456789012345678
    BOT_NAME=Aftermind
    OLLAMA_MODEL=qwen2.5:3b
    OLLAMA_URL=http://localhost:11434/api/generate

``.env`` is git-ignored. Real environment variables take precedence.
"""

import os
from pathlib import Path


def _load_env_file(path: Path) -> None:
    """Load simple KEY=VALUE pairs without requiring python-dotenv."""
    try:
        if not path.is_file():
            return
        for raw_line in path.read_text(encoding="utf-8").splitlines():
            line = raw_line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            key = key.strip()
            value = value.strip().strip('"').strip("'")
            if key:
                os.environ.setdefault(key, value)
    except OSError:
        pass


def _env_int(name: str, default: int = 0) -> int:
    raw = os.getenv(name, "").strip()
    if not raw:
        return default
    try:
        return int(raw)
    except ValueError:
        return default


_HERE = Path(__file__).resolve().parent
_load_env_file(_HERE / ".env")
_load_env_file(_HERE.parent / ".env")

TOKEN = os.getenv("DISCORD_TOKEN", "").strip()
OWNER_ID = _env_int("DISCORD_OWNER_ID", 0)
NAME = os.getenv("BOT_NAME", "Aftermind").strip() or "Aftermind"
OLLAMA_MODEL = os.getenv("OLLAMA_MODEL", "qwen2.5:3b").strip() or "qwen2.5:3b"
OLLAMA_URL = (
    os.getenv("OLLAMA_URL", "http://localhost:11434/api/generate").strip()
    or "http://localhost:11434/api/generate"
)
