"""The Pokédex of Red, Blue and Yellow: base stats, types, evolutions, learnsets, TMs and HMs, the
dex entries and the front pictures.

It gives the page the same shape as the other games' Pokédex. What Gen 1 doesn't have stays empty:
no abilities, held items, genders, eggs or shinies, and one Special stat instead of two. Most of
the tables are numbered by the games' own species order (index numbers), the base stats by
Pokédex number; Red and Blue keep Mew's apart."""
from __future__ import annotations

import numpy as np

from common.moves import category
from common.names import nice_name, unjoin
from gb1.text import chars, text_at
from gb1.things import Gb1Things


COUNT = 151
BASE_SIZE = 28
MOVE_SIZE = 6
NUM_TMS, NUM_HMS = 50, 5
NUM_MOVES = 165
NUM_TYPES = 0x1B
STAT_NAMES = ["HP", "Atk", "Def", "Spe", "Spc"]  # the order the game stores them
GROWTH = ["Medium Fast", "Slightly Fast", "Slightly Slow", "Medium Slow", "Fast", "Slow"]
EVOLVE_LEVEL, EVOLVE_ITEM, EVOLVE_TRADE = 1, 2, 3


class Gb1Dex:
    stats = True  # the routes check for it: the Pokédex has its stats
    move_names_base = 0

    def __init__(self, rom, things: Gb1Things):
        self.rom, self.t = rom, things
        self.species_names, self.item_names = things.species_names, things.item_names
        d = rom.data
        self.move_names = [unjoin(nice_name(n)) for n in _names(rom, rom.at("MoveNames"), NUM_MOVES)]
        self.move_count = NUM_MOVES + 1
        bank, tn = rom.layout["TypeNames"][0], rom.at("TypeNames")
        self.type_names = [nice_name(chars(rom, rom.ptr(bank, tn + 2 * t), 12)) for t in range(NUM_TYPES)]
        o = rom.at("TechnicalMachines")
        self.tmhm_moves = list(d[o:o + NUM_TMS + NUM_HMS])
        self._evos = {sp: self._read_evos_moves(sp) for sp in range(1, COUNT + 1)}
        self._pre: dict[int, dict] = {}
        for sp in range(1, COUNT + 1):
            for e in self._evo_list(sp):
                self._pre.setdefault(e["species"], {"species": sp, "name": self._name(sp), "how": e["how"]})
        self._detail: dict[int, dict] = {}

    # ----- lookups -----
    def _name(self, sp: int) -> str:
        return self.species_names.get(sp, f"#{sp}")

    def _b(self, sp: int) -> int:
        if sp == 151 and "MewBaseStats" in self.rom.layout:
            return self.rom.at("MewBaseStats")
        return self.rom.at("BaseStats") + (sp - 1) * BASE_SIZE

    def type_name(self, t: int) -> str:
        return self.type_names[t] if t < len(self.type_names) else "???"

    def _types(self, sp: int) -> list[str]:
        t1, t2 = self.rom.data[self._b(sp) + 6:self._b(sp) + 8]
        return [self.type_name(t1)] + ([self.type_name(t2)] if t2 != t1 else [])

    def move_name(self, mv: int) -> str:
        return self.move_names[mv - 1] if 1 <= mv <= len(self.move_names) else ("" if mv == 0 else f"Move {mv}")

    def move(self, mv: int) -> dict:
        o = self.rom.at("Moves") + (mv - 1) * MOVE_SIZE
        _anim, _effect, power, mtype, acc, pp = self.rom.data[o:o + MOVE_SIZE]
        return {"id": mv, "name": self.move_name(mv), "type": self.type_name(mtype), "power": power,
                "accuracy": round(acc * 100 / 255), "pp": pp}

    def move_detail(self, mv: int) -> dict | None:
        """A move for its own window: no descriptions in Red, Blue and Yellow."""
        if not 1 <= mv <= NUM_MOVES:
            return None
        out = self.move(mv)
        out["category"] = category(out["type"], out["power"])
        return out

    def valid(self, sp: int) -> bool:
        return 1 <= sp <= COUNT and self.rom.data[self._b(sp)] == sp

    # ----- evolutions and moves -----
    def _read_evos_moves(self, sp: int) -> tuple[list, list]:
        """(method, parameter, target dex number) for each evolution; (level, move) learnset."""
        rom, d = self.rom, self.rom.data
        internal = self.t.internal_of[sp]
        o = rom.ptr(rom.layout["EvosMovesPointerTable"][0], rom.at("EvosMovesPointerTable") + 2 * (internal - 1))
        evos = []
        while d[o]:
            if d[o] == EVOLVE_ITEM:  # item, minimum level (1), species
                evos.append((d[o], d[o + 1], self.t.dex_of.get(d[o + 3], 0)))
                o += 4
            elif d[o] == EVOLVE_LEVEL:
                evos.append((d[o], d[o + 1], self.t.dex_of.get(d[o + 2], 0)))
                o += 3
            else:  # trade: minimum level (1), species
                evos.append((d[o], 0, self.t.dex_of.get(d[o + 2], 0)))
                o += 3
        o += 1
        moves = []
        while d[o]:
            moves.append((d[o], d[o + 1]))
            o += 2
        return evos, moves

    def _evo_text(self, method: int, param: int) -> str:
        if method == EVOLVE_LEVEL:
            return f"Level {param}"
        if method == EVOLVE_ITEM:
            return f"Use {self.item_names.get(param, f'Item {param}')}"
        return "Trade"

    def _evo_list(self, sp: int) -> list[dict]:
        return [{"species": t, "name": self._name(t), "how": self._evo_text(m, p)}
                for m, p, t in self._evos.get(sp, ([], []))[0] if t]

    def evolves_at(self, sp: int) -> dict[int, int]:
        return {t: p for m, p, t in self._evos.get(sp, ([], []))[0] if m == EVOLVE_LEVEL}

    def evolves_by(self, sp: int) -> dict[int, int]:
        return {t: p for m, p, t in self._evos.get(sp, ([], []))[0] if m == EVOLVE_ITEM}

    def _chain(self, sp: int) -> list[list[dict]]:
        root = sp
        while root in self._pre:
            root = self._pre[root]["species"]
        stages = [[{"species": root, "name": self._name(root), "how": ""}]]
        while len(stages) < 4:
            nxt = [e for mon in stages[-1] for e in self._evo_list(mon["species"])]
            if not nxt:
                break
            stages.append(nxt)
        return stages

    def _learnset(self, sp: int) -> list[dict]:
        """The moves it knows at level 1 (in the base stats), then the level-up ones."""
        o = self._b(sp)
        first = [{"level": 1, **self.move(mv)} for mv in self.rom.data[o + 15:o + 19] if mv]
        return first + [{"level": lv, **self.move(mv)} for lv, mv in self._evos[sp][1]]

    def _tmhm(self, sp: int) -> list[dict]:
        bits = self.rom.data[self._b(sp) + 20:self._b(sp) + 27]
        out = []
        for k, mv in enumerate(self.tmhm_moves):
            if bits[k // 8] >> (k % 8) & 1:
                label = f"TM{k + 1:02d}" if k < NUM_TMS else f"HM{k - NUM_TMS + 1:02d}"
                out.append({"tm": label, **self.move(mv)})
        return out

    def held_items(self, sp: int) -> list[dict]:
        return []  # wild Pokémon hold nothing in Gen 1

    # ----- output -----
    def index(self) -> list[dict]:
        d = self.rom.data
        out = []
        for sp in range(1, COUNT + 1):
            if not self.valid(sp):
                continue
            o = self._b(sp)
            out.append({"species": sp, "no": sp, "name": self._name(sp), "types": self._types(sp),
                        "growth": d[o + 19], "hp": d[o + 1], "catchRate": d[o + 8],
                        "abilities": [], "eggGroups": [], "gen": 1})
        return out

    def detail(self, sp: int) -> dict | None:
        if not self.valid(sp):
            return None
        if sp in self._detail:
            return self._detail[sp]
        d = self.rom.data
        o = self._b(sp)
        hp, atk, df, spe, spc = d[o + 1:o + 6]
        growth = d[o + 19]
        out = {
            "species": sp, "no": sp, "name": self._name(sp), "gen": 1,
            "types": self._types(sp),
            "stats": {"HP": hp, "Atk": atk, "Def": df, "Spc": spc, "Spe": spe},
            "abilities": [], "catchRate": d[o + 8], "expYield": d[o + 9], "evYield": {},
            "items": [], "gender": "", "eggCycles": 0, "friendship": 0,
            "growth": GROWTH[growth] if growth < len(GROWTH) else str(growth),
            "eggGroups": [], "evolutions": self._evo_list(sp), "preEvolution": self._pre.get(sp),
            "learnset": self._learnset(sp), "tmhm": self._tmhm(sp), "eggMoves": [],
        }
        out["chain"] = self._chain(sp)
        out.update(self._entry(sp))
        self._detail[sp] = out
        return out

    def _entry(self, sp: int) -> dict:
        """Category, height in feet and inches and weight in tenths of a pound (metres and
        kilograms here), then the entry's text (text_far)."""
        rom, d = self.rom, self.rom.data
        internal = self.t.internal_of[sp]
        bank = rom.layout["PokedexEntryPointers"][0]
        o = rom.ptr(bank, rom.at("PokedexEntryPointers") + 2 * (internal - 1))
        end = d.index(0x50, o)
        category = nice_name(chars(rom, o, end - o + 1))
        feet, inches, weight = d[end + 1], d[end + 2], rom.u16(end + 3)
        text = text_at(rom, end + 5).replace("\n", " ")
        return {"category": category, "height": round((feet * 12 + inches) * 0.0254, 1),
                "weight": round(weight / 10 * 0.45359237, 1),
                "description": " ".join(text.split()).replace("POKéMON", "Pokémon")}

    # ----- pictures -----
    def pic_rgba(self, sp: int, shiny: bool = False) -> np.ndarray | None:
        return self.t.mon_pic(sp)  # no shinies before Gold and Silver


def _names(rom, at: int, count: int) -> list[str]:
    out, o = [], at
    for _ in range(count):
        end = rom.data.index(0x50, o)
        out.append(chars(rom, o, end - o + 1))
        o = end + 1
    return out
