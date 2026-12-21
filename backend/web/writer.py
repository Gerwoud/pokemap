"""The story's writer: turns the facts of one chapter into prose with a language model on Ollama.

Off unless POKEMAP_WRITER_MODEL names a model (for example qwen3:14b). POKEMAP_WRITER_URL says where
Ollama listens (default http://127.0.0.1:11434; from Docker, http://host.docker.internal:11434).
The model only sees the facts the page sends; the instructions and the style come from here.
"""
from __future__ import annotations

import json
import os
import threading
import urllib.request

URL = os.environ.get("POKEMAP_WRITER_URL", "http://127.0.0.1:11434").rstrip("/")
MODEL = os.environ.get("POKEMAP_WRITER_MODEL", "").strip()
MAX_FACTS = 16_000  # bytes of facts per chapter
_one_at_a_time = threading.Lock()  # one graphics card: chapters wait their turn

STYLE = """West of Viridian, something came out of the grass already angry. It joined anyway.

Then the forest. Caterpie, Weedle, Caterpie again. You had one wish on your list, and you weren't leaving without it.

One in twenty. That's how rare a Pikachu is in Viridian Forest. Stubbornness counts as a skill."""

INSTRUCTIONS = """You write one chapter of a Pokémon story book about the reader's own playthrough, in the second person ("you").

Voice: specific, wry, warm. Mostly full sentences of normal length, with a short one now and then for punch.
Here is the voice, from another chapter of the same book (different facts):
---
{style}
---

Rules:
- Use ONLY the facts below. Never invent Pokémon, moves, items, badges, places, levels, numbers or events.
- You may describe the scene and how it feels.
- Never quote or repeat what the trainer says (trainerSaysBefore / trainerSaysAfter): the book shows those
  lines in the game's own text box. They only tell you the trainer's mood.
- Don't retell every turn. The battle list is what happened; tell it like a friend recounting the fight:
  the start in a sentence, the two or three moments that matter, and how it ended.
- "closeness" and "winChance" are for you, not for the reader: don't print those numbers; let them set
  how tense the chapter is (a close win is a nail-biter, an easy one isn't).
- lastStanding says who was still up at the end and with how much HP; a very low HP is worth a line.
- If something was caught or evolved, give it a moment of its own before the battle.
- Avoid stock phrases ("newfound respect", "a force to be reckoned with", "little did you know").
- 150 to 220 words in 3 to 5 paragraphs of 2 to 4 sentences; at most one paragraph may be a single short line.
  Plain text, paragraphs separated by a blank line. No title, no lists, no markdown.

Facts of this chapter (JSON):
{facts}"""


def available() -> dict:
    """Which model writes, if any, and whether Ollama answers."""
    if not MODEL:
        return {"model": None}
    try:
        with urllib.request.urlopen(f"{URL}/api/version", timeout=2) as r:
            r.read()
        return {"model": MODEL}
    except OSError:
        return {"model": None, "error": "Ollama does not answer"}


def write(facts: dict) -> dict:
    """{text} for one chapter, or {error}."""
    if not MODEL:
        return {"error": "no writer"}
    raw = json.dumps(facts, ensure_ascii=False, indent=1)
    if len(raw.encode()) > MAX_FACTS:
        return {"error": "too many facts"}
    body = {"model": MODEL, "prompt": INSTRUCTIONS.format(style=STYLE, facts=raw), "stream": False,
            "think": False, "options": {"temperature": 0.8, "num_ctx": 8192, "num_predict": 600}}
    req = urllib.request.Request(f"{URL}/api/generate", json.dumps(body).encode(), {"Content-Type": "application/json"})
    with _one_at_a_time:
        try:
            with urllib.request.urlopen(req, timeout=300) as r:
                reply = json.load(r)
        except OSError as e:
            return {"error": f"the writer failed: {e}"}
    text = (reply.get("response") or "").strip()
    return {"text": text, "model": MODEL} if text else {"error": "the writer wrote nothing"}
