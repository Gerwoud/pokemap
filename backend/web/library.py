"""The games found in the ROM folder."""
from __future__ import annotations

import re

from web.config import COUNTERPART, ROM_DIR
from web.ds_game import DsGame
from web.game import Game
from web.gba_game import GbaGame
from web.gbc_game import GbcGame
from web.gb1_game import Gb1Game
from gb1.rom import known as is_gen1

KINDS = {".gba": GbaGame, ".nds": DsGame, ".gbc": GbcGame, ".gb": GbcGame}


class Library:
    def __init__(self):
        self.games: dict[str, Game] = {}
        self.errors: list[dict] = []
        for path in sorted(p for p in ROM_DIR.iterdir() if p.suffix.lower() in KINDS):
            rid = re.sub(r"[^a-z0-9]+", "-", path.stem.lower()).strip("-")
            if rid in self.games:
                continue
            try:
                kind = KINDS[path.suffix.lower()]
                if path.suffix.lower() == ".gb" and is_gen1(path):  # Red, Blue, Yellow
                    kind = Gb1Game
                game = kind(rid, path)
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
