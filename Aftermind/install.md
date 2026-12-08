# Installation Guide - Aftermind

This guide sets up the canonical SQLite-based Aftermind bot in `Aftermind/`.

## Requirements

- Python 3.10 or newer
- A Discord bot token
- Ollama installed locally
- A local Ollama model such as `qwen2.5:3b`

## 1. Clone the repository

```bash
git clone https://github.com/yourusername/aftermind.git
cd aftermind
```

## 2. Install dependencies

```bash
pip install -r Aftermind/requirements.txt
```

## 3. Configure the bot

Create `.env` in the project root (or copy `.env.example`) and fill it in:

```text
DISCORD_TOKEN=your_discord_bot_token
DISCORD_OWNER_ID=123456789012345678
BOT_NAME=Aftermind
OLLAMA_MODEL=qwen2.5:3b
OLLAMA_URL=http://localhost:11434/api/generate
```

`.env` is git-ignored. Do not put the token in `config.py` and do not commit it.
If a token was ever shared or committed, rotate it in the Discord Developer Portal.

## 4. Prepare Ollama

Install Ollama from [ollama.com](https://ollama.com).

Then pull or run your model:

```bash
ollama run qwen2.5:3b
```

Make sure Ollama is available at:

```text
http://localhost:11434
```

## 5. Run the bot

```bash
cd Aftermind
python bot.py
```

If you previously stored memories in `.txt` files inside a `memories/` folder, Aftermind migrates them into `memory.db` on first start. It checks both `Aftermind/memories/` and the project-root `memories/` folder, then records the migration in the database.

## Legacy copies

The root `bot.py`, `Final/`, and the backup folders are archived versions. Use `Aftermind/bot.py` unless you specifically need the old text-file launcher.
