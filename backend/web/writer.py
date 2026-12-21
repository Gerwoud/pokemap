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
The page shows a picture next to each part of the chapter, so each part must be about exactly its own moment.

Voice: specific, wry, warm. Mostly full sentences of normal length, with a short one now and then for punch.
Here is the voice, from another chapter of the same book (different facts):
---
{style}
---

Write these parts (JSON keys):
- "road": 1 or 2 sentences: the way to this place (newPlaces, badges). If there is nothing new, just the arrival.
- "catches": one entry for each Pokémon in "caught", in that order: 2 or 3 sentences about finding it,
  where and how (its picture shows the place and the wild battle), and its reason in your own words.
  Empty list if none.
- "trainer": 2 or 3 sentences: any evolution in "evolved", then facing the trainer at this place (its picture
  shows the trainer waiting). Their team is opponentTeam (yourTeam is the reader's own); its strongest.
- "start": 1 or 2 sentences about battleStart (its picture: the trainer asking to battle).
- "turn": 2 or 3 sentences about turningPoint, the moment the picture shows. What led to it may come in a word.
- "end": 2 or 3 sentences about how it ended: ending and lastStanding (a very low HP is worth a line).

Rules:
- Use ONLY the facts below. Never invent Pokémon, moves, items, badges, places, levels, numbers or events.
- The battle lines are the game's own messages: retell them in your words, never copy them, never write turn numbers.
- You may describe the scene and how it feels.
- Never quote or repeat what the trainer says (trainerSaysBefore / trainerSaysAfter): the book shows those
  lines in the game's own text box. They only tell you the trainer's mood.
- "closeness" and "winChance" are for you, not for the reader: don't print those numbers; let them set how
  tense the chapter is (a close win is a nail-biter, an easy one isn't).
- Avoid stock phrases ("newfound respect", "a force to be reckoned with", "little did you know").
- Plain sentences, no markdown.

Facts of this chapter (JSON):
{facts}"""

SCHEMA = {"type": "object", "required": ["road", "catches", "trainer", "start", "turn", "end"],
          "properties": {"road": {"type": "string"}, "catches": {"type": "array", "items": {"type": "string"}},
                         "trainer": {"type": "string"}, "start": {"type": "string"}, "turn": {"type": "string"},
                         "end": {"type": "string"}}}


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
    """{parts}: the chapter in parts, one for each picture; or {error}."""
    if not MODEL:
        return {"error": "no writer"}
    raw = json.dumps(facts, ensure_ascii=False, indent=1)
    if len(raw.encode()) > MAX_FACTS:
        return {"error": "too many facts"}
    body = {"model": MODEL, "prompt": INSTRUCTIONS.format(style=STYLE, facts=raw), "stream": False, "format": SCHEMA,
            "think": False, "options": {"temperature": 0.8, "num_ctx": 8192, "num_predict": 900}}
    req = urllib.request.Request(f"{URL}/api/generate", json.dumps(body).encode(), {"Content-Type": "application/json"})
    with _one_at_a_time:
        try:
            with urllib.request.urlopen(req, timeout=300) as r:
                reply = json.load(r)
        except OSError as e:
            return {"error": f"the writer failed: {e}"}
    try:
        parts = json.loads(reply.get("response") or "")
    except ValueError:
        return {"error": "the writer didn't keep to the form"}
    if not isinstance(parts, dict) or not all(isinstance(parts.get(k), str) for k in ("road", "trainer", "start", "turn", "end")):
        return {"error": "the writer didn't keep to the form"}
    return {"parts": parts, "model": MODEL}
