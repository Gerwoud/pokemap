"""The games found in the ROM folder."""
from __future__ import annotations

import re
from pathlib import Path

from web.config import COUNTERPART, ROM_DIR
from web.ds_game import DsGame
from web.engine import RustEngine
from web.game import Game
from web.gba_game import GbaGame
from web.gbc_game import GbcGame
from web.gb1_game import Gb1Game
from gb1.rom import known as is_gen1

KINDS = {".gba": GbaGame, ".nds": DsGame, ".gbc": GbcGame, ".gb": GbcGame}


class Library:
    """The games in the ROM folder. With the Rust engine, it reads every game it can (Red to Emerald
    and the DS games) and the Python readers the rest; without it, Python reads them all."""

    def __init__(self, engine: RustEngine | None = None):
        self.games: dict[str, Game] = {}  # those the Python readers read
        self.engine = engine
        self.rust: dict[str, Path] = {}  # those the engine reads, and their files
        self.order: list[str] = []  # every game, in file order
        self.errors: list[dict] = []
        self._rust_roms: dict[str, dict] | None = None
        self._fallback: dict[str, Game] = {}
        for path in sorted(p for p in ROM_DIR.iterdir() if p.suffix.lower() in KINDS):
            rid = re.sub(r"[^a-z0-9]+", "-", path.stem.lower()).strip("-")
            if rid in self.games or rid in self.rust:
                continue
            if engine is not None and engine.add(path):
                self.rust[rid] = path
                self.order.append(rid)
                print(f"Loaded {path.name} (Rust engine)")
                continue
            try:
                game = self._python_game(rid, path)
            except Exception as e:  # unsupported or corrupt ROM
                self.errors.append({"file": path.name, "error": str(e)})
                print(f"Skipped {path.name}: {e}")
                continue
            self.games[rid] = game
            self.order.append(rid)
            print(f"Loaded {path.name}: {len(game.worlds)} worlds")

    @classmethod
    def of(cls, games: dict[str, Game]) -> Library:
        """A library of games already read (the comparison scripts in pokemap-rs/tests)."""
        lib = cls.__new__(cls)
        lib.games, lib.engine, lib.rust, lib.order, lib.errors = dict(games), None, {}, list(games), []
        lib._rust_roms, lib._fallback = None, {}
        return lib

    @staticmethod
    def _python_game(rid: str, path: Path) -> Game:
        kind = KINDS[path.suffix.lower()]
        if path.suffix.lower() == ".gb" and is_gen1(path):  # Red, Blue, Yellow
            kind = Gb1Game
        return kind(rid, path)

    def fallback(self, rid: str) -> Game:
        """The Python reader for a game the engine reads, for a request it doesn't answer (501)."""
        if rid not in self._fallback:
            self._fallback[rid] = self._python_game(rid, self.rust[rid])
        return self._fallback[rid]

    def counterpart(self, game: Game) -> str | None:
        """The other version of the same game and language (FireRed <-> LeafGreen), if loaded."""
        other = COUNTERPART.get(game.rom.code[:3])
        for g in self.games.values():
            if other and g.rom.code[:3] == other and g.rom.code[3:] == game.rom.code[3:]:
                return g.id
        return None

    def to_json(self) -> dict:
        if self.rust and self._rust_roms is None:
            self._rust_roms = self.engine.summaries()
        roms = []
        for rid in self.order:
            if rid in self.rust:
                if rid in self._rust_roms:
                    roms.append(self._rust_roms[rid])
            else:
                roms.append(self.games[rid].summary(self.counterpart(self.games[rid])))
        return {"roms": roms, "errors": self.errors}
