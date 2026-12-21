"""The games found in the ROM folder."""
from __future__ import annotations

import re

from web.config import COUNTERPART, ROM_DIR
from web.ds_game import DsGame
from web.game import Game
from web.gba_game import GbaGame


class Library:
    def __init__(self):
        self.games: dict[str, Game] = {}
        self.errors: list[dict] = []
        for path in sorted([*ROM_DIR.glob("*.gba"), *ROM_DIR.glob("*.nds")]):
            rid = re.sub(r"[^a-z0-9]+", "-", path.stem.lower()).strip("-")
            if rid in self.games:
                continue
            try:
                game = (DsGame if path.suffix.lower() == ".nds" else GbaGame)(rid, path)
            except Exception as e:  # unsupported or corrupt ROM
                self.errors.append({"file": path.name, "error": str(e)})
                print(f"Skipped {path.name}: {e}")
                continue
            self.games[rid] = game
            print(f"Loaded {path.name}: {len(game.worlds)} worlds")

    def counterpart(self, game: Game) -> str | None:
        """The other version of the same game and language (FireRed <-> LeafGreen), if loaded."""
        other = COUNTERPART.get(game.rom.code[:3])
        for g in self.games.values():
            if other and g.rom.code[:3] == other and g.rom.code[3:] == game.rom.code[3:]:
                return g.id
        return None

    def to_json(self) -> dict:
        return {"roms": [g.summary(self.counterpart(g)) for g in self.games.values()], "errors": self.errors}
