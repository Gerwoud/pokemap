"""Writes what the simulations need from each GBA ROM in ../roms to research/data/<rom id>/:
the same JSON the page loads, so a study sees exactly what the app sees.

Run:  python research/export.py [part of a ROM's id, e.g. emerald]
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "backend"))

from web.library import Library  # noqa: E402
from web.routes import answer  # noqa: E402

PARTS = ["battle", "encounters", "items", "trainers", "events", "npcs"]


def main():
    only = sys.argv[1].lower() if len(sys.argv) > 1 else ""
    library = Library()
    summaries = {r["id"]: r for r in library.to_json()["roms"]}
    for rid, game in library.games.items():
        if only and only not in rid:
            continue
        if game.battle is None:
            print(f"skipped {rid}: no battle data (only the GBA games have it)")
            continue
        out = HERE / "data" / rid
        out.mkdir(parents=True, exist_ok=True)
        (out / "rom.json").write_text(json.dumps(summaries[rid]))
        for part in PARTS:
            (out / f"{part}.json").write_text(json.dumps(answer(game, {}, part)))
        print(f"wrote {out.relative_to(HERE.parent)}")


if __name__ == "__main__":
    main()
