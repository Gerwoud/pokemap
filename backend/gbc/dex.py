"""The Pokédex of Gold and Silver: base stats, types, evolutions, learnsets, TMs and HMs, egg
moves, the dex entries and the front pictures with their colours.

It gives the page the same shape as the GBA games' Pokédex (gba/data/dex.py). What Gen 2 doesn't
have stays empty: no abilities, no EV yields (it has stat experience instead)."""
from __future__ import annotations

import numpy as np

from common.gameboy import decode_tiles
from common.images import outside as _outside
from common.moves import category
from common.names import nice_name
from gbc.rom import CHARS, GbcRom
from gbc.text import description_at


COUNT = 251
NUM_MOVES = 251
BASE_SIZE = 32
MOVE_SIZE = 7
NUM_TMS, NUM_HMS = 50, 7
UNOWN = 201
STAT_NAMES = ["HP", "Atk", "Def", "SpA", "SpD", "Spe"]
GROWTH = ["Medium Fast", "Slightly Fast", "Slightly Slow", "Medium Slow", "Fast", "Slow"]
EGG_GROUPS = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
              "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"]
EVOLVE_LEVEL, EVOLVE_ITEM, EVOLVE_TRADE, EVOLVE_HAPPINESS, EVOLVE_STAT = 1, 2, 3, 4, 5
NEXT_LINE, END = 0x4E, 0x50


def _rgb(v: int) -> tuple[int, int, int]:
    r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
    return (r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)


class GbcDex:
    stats = True  # the routes check for it: the Pokédex has its stats
    move_names_base = 0

    def __init__(self, rom: GbcRom, species_names: dict[int, str], item_names: dict[int, str], move_names: list[str]):
        self.rom, self.species_names, self.item_names, self.move_names = rom, species_names, item_names, move_names
        self.move_count = len(move_names) + 1
        d = rom.data
        self.base = rom.at("BaseData")
        bank, tn = rom.layout["TypeNames"][0], rom.at("TypeNames")
        self.type_names = [nice_name(rom.text(rom.ptr(bank, tn + 2 * t), 12)) for t in range(28)]
        o = rom.at("TMHMMoves")
        self.tmhm_moves = list(d[o:o + NUM_TMS + NUM_HMS])
        o = rom.at("NewPokedexOrder")
        self.johto = {d[o + i]: i + 1 for i in range(COUNT)}
        self._evos = {sp: self._read_evos_attacks(sp) for sp in range(1, COUNT + 1)}
        self._pre: dict[int, dict] = {}
        for sp in range(1, COUNT + 1):
            for e in self._evo_list(sp):
                self._pre.setdefault(e["species"], {"species": sp, "name": self._name(sp), "how": e["how"]})
        self._detail: dict[int, dict] = {}
        self._pics: dict[tuple, np.ndarray | None] = {}

    # ----- lookups -----
    def _name(self, sp: int) -> str:
        return self.species_names.get(sp, f"#{sp}")

    def _b(self, sp: int) -> int:
        return self.base + (sp - 1) * BASE_SIZE

    def type_name(self, t: int) -> str:
        return self.type_names[t] if t < len(self.type_names) else "???"

    def _types(self, sp: int) -> list[str]:
        t1, t2 = self.rom.data[self._b(sp) + 7:self._b(sp) + 9]
        return [self.type_name(t1)] + ([self.type_name(t2)] if t2 != t1 else [])

    def move_name(self, mv: int) -> str:
        return self.move_names[mv - 1] if 1 <= mv <= len(self.move_names) else ("" if mv == 0 else f"Move {mv}")

    def move(self, mv: int) -> dict:
        o = self.rom.at("Moves") + (mv - 1) * MOVE_SIZE
        _anim, _effect, power, mtype, acc, pp, _chance = self.rom.data[o:o + MOVE_SIZE]
        return {"id": mv, "name": self.move_name(mv), "type": self.type_name(mtype), "power": power,
                "accuracy": round(acc * 100 / 255), "pp": pp}

    def move_detail(self, mv: int) -> dict | None:
        """A move for its own window: what it does (MoveDescriptions) and its effect's chance."""
        if not 1 <= mv <= NUM_MOVES:
            return None
        out = self.move(mv)
        out["category"] = category(out["type"], out["power"])
        chance = self.rom.data[self.rom.at("Moves") + (mv - 1) * MOVE_SIZE + 6]
        if chance:
            out["chance"] = round(chance * 100 / 255)
        if "MoveDescriptions" in self.rom.layout:
            t = self.rom.at("MoveDescriptions")
            out["description"] = description_at(self.rom, self.rom.ptr(self.rom.layout["MoveDescriptions"][0], t + 2 * (mv - 1)))
        return out

    def valid(self, sp: int) -> bool:
        return 1 <= sp <= COUNT

    def _egg_groups(self, sp: int) -> list[str]:
        g = self.rom.data[self._b(sp) + 23]
        return [EGG_GROUPS[x] for x in dict.fromkeys((g >> 4, g & 15)) if 0 < x < len(EGG_GROUPS)]

    # ----- evolutions and moves -----
    def _read_evos_attacks(self, sp: int) -> tuple[list, list]:
        """(method, parameter, stat condition, target) for each evolution; (level, move) learnset."""
        rom, d = self.rom, self.rom.data
        o = rom.ptr(rom.layout["EvosAttacksPointers"][0], rom.at("EvosAttacksPointers") + 2 * (sp - 1))
        evos = []
        while d[o]:
            if d[o] == EVOLVE_STAT:
                evos.append((d[o], d[o + 1], d[o + 2], d[o + 3]))
                o += 4
            else:
                evos.append((d[o], d[o + 1], 0, d[o + 2]))
                o += 3
        o += 1
        moves = []
        while d[o]:
            moves.append((d[o], d[o + 1]))
            o += 2
        return evos, moves

    def _evo_text(self, method: int, param: int, stat: int) -> str:
        item = self.item_names.get(param, f"Item {param}")
        if method == EVOLVE_LEVEL:
            return f"Level {param}"
        if method == EVOLVE_ITEM:
            return f"Use {item}"
        if method == EVOLVE_TRADE:
            return "Trade" if param == 0xFF else f"Trade holding {item}"
        if method == EVOLVE_HAPPINESS:
            return {2: "High friendship (day)", 3: "High friendship (night)"}.get(param, "High friendship")
        if method == EVOLVE_STAT:
            return f"Level {param}, " + {1: "Atk > Def", 2: "Atk < Def", 3: "Atk = Def"}.get(stat, "")
        return f"Method {method} ({param})"

    def _evo_list(self, sp: int) -> list[dict]:
        return [{"species": t, "name": self._name(t), "how": self._evo_text(m, p, s)}
                for m, p, s, t in self._evos.get(sp, ([], []))[0]]

    def evolves_at(self, sp: int) -> dict[int, int]:
        """What it becomes by levelling up alone: {species: level}."""
        return {t: p for m, p, s, t in self._evos.get(sp, ([], []))[0] if m in (EVOLVE_LEVEL, EVOLVE_STAT)}

    def evolves_by(self, sp: int) -> dict[int, int]:
        """What it becomes with a stone: {species: item}."""
        return {t: p for m, p, s, t in self._evos.get(sp, ([], []))[0] if m == EVOLVE_ITEM}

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

    def _tmhm(self, sp: int) -> list[dict]:
        bits = self.rom.data[self._b(sp) + 24:self._b(sp) + 32]
        out = []
        for k, mv in enumerate(self.tmhm_moves):
            if bits[k // 8] >> (k % 8) & 1:
                label = f"TM{k + 1:02d}" if k < NUM_TMS else f"HM{k - NUM_TMS + 1:02d}"
                out.append({"tm": label, **self.move(mv)})
        return out

    def _egg_moves(self, sp: int) -> list[dict]:
        rom, d = self.rom, self.rom.data
        o = rom.ptr(rom.layout["EggMovePointers"][0], rom.at("EggMovePointers") + 2 * (sp - 1))
        out = []
        while d[o] != 0xFF and len(out) < 20:
            out.append(self.move(d[o]))
            o += 1
        return out

    # ----- held items -----
    def held_items(self, sp: int) -> list[dict]:
        """One wild Pokémon in four holds something: the first item, or 8% of the time the second
        (23% and 2% in all)."""
        if not self.valid(sp):
            return []
        i1, i2 = self.rom.data[self._b(sp) + 11:self._b(sp) + 13]
        name = lambda i: self.item_names.get(i, f"Item {i}")
        if i1 and i1 == i2:
            return [{"name": name(i1), "chance": 25}]
        return [{"name": name(i), "chance": c} for i, c in ((i1, 23), (i2, 2)) if i]

    # ----- output -----
    def index(self) -> list[dict]:
        """Compact list for search and the dex list."""
        d = self.rom.data
        out = []
        for sp in range(1, COUNT + 1):
            o = self._b(sp)
            out.append({"species": sp, "no": sp, "reg": self.johto.get(sp), "name": self._name(sp),
                        "types": self._types(sp), "growth": d[o + 22], "hp": d[o + 1], "catchRate": d[o + 9],
                        "abilities": [], "eggGroups": self._egg_groups(sp), "gen": 2})
        return out

    def detail(self, sp: int) -> dict | None:
        if not self.valid(sp):
            return None
        if sp in self._detail:
            return self._detail[sp]
        d = self.rom.data
        o = self._b(sp)
        hp, atk, df, spe, spa, spd = d[o + 1:o + 7]
        gender, steps, growth = d[o + 13], d[o + 15], d[o + 22]
        out = {
            "species": sp, "no": sp, "name": self._name(sp), "gen": 2,
            "types": self._types(sp),
            "stats": dict(zip(STAT_NAMES, [hp, atk, df, spa, spd, spe])),
            "abilities": [], "catchRate": d[o + 9], "expYield": d[o + 10], "evYield": {},
            "items": self.held_items(sp),
            "gender": ("Genderless" if gender == 255 else "Male only" if gender == 0
                       else "Female only" if gender == 254 else f"{(gender + 1) * 100 / 256:g}% female"),
            "eggCycles": steps, "friendship": 70,
            "growth": GROWTH[growth] if growth < len(GROWTH) else str(growth),
            "eggGroups": self._egg_groups(sp),
            "evolutions": self._evo_list(sp), "preEvolution": self._pre.get(sp),
            "learnset": [{"level": lv, **self.move(mv)} for lv, mv in self._evos[sp][1]],
            "tmhm": self._tmhm(sp),
        }
        out["chain"] = self._chain(sp)
        out["eggMoves"] = self._egg_moves(out["chain"][0][0]["species"])  # they belong to the base form
        out.update(self._entry(sp))
        self._detail[sp] = out
        return out

    def _entry(self, sp: int) -> dict:
        """Category, height and weight (feet and inches, and pounds, in the game; metres and
        kilograms here) and the entry's two pages."""
        rom, d = self.rom, self.rom.data
        bank = rom.dex_entry_bank(sp)
        o = rom.ptr(bank, rom.at("PokedexDataPointerTable") + 2 * (sp - 1))
        end = d.index(END, o)
        category = nice_name(rom.text(o, end - o + 1))
        height, weight = rom.u16(end + 1), rom.u16(end + 3)
        o = end + 5
        pages = []
        for _ in range(2):
            end = d.index(END, o)
            text = "".join("\n" if b == NEXT_LINE else CHARS.get(b, "") for b in d[o:end])
            pages.append(text.replace("-\n", "").replace("\n", " "))  # a word broken over two lines
            o = end + 1
        feet, inches = divmod(height, 100)
        return {"category": category, "height": round((feet * 12 + inches) * 0.0254, 1),
                "weight": round(weight / 10 * 0.45359237, 1),
                "description": " ".join(_join_pages(pages).split()).replace("POKéMON", "Pokémon")}

    # ----- pictures -----
    def pic_rgba(self, sp: int, shiny: bool = False) -> np.ndarray | None:
        key = (sp, shiny)
        if key not in self._pics:
            try:
                self._pics[key] = self._pic(sp, shiny)
            except (IndexError, ValueError):
                self._pics[key] = None
        return self._pics[key]

    def _pic(self, sp: int, shiny: bool) -> np.ndarray | None:
        """56×56: the front picture in the bottom middle, as the game pads it (Unown as A)."""
        if not self.valid(sp):
            return None
        rom, d = self.rom, self.rom.data
        e = rom.at("UnownPicPointers") if sp == UNOWN else rom.at("PokemonPicPointers") + 6 * (sp - 1)
        bank = rom.pic_bank(d[e])
        size = d[self._b(sp) + 17]
        w, h = size >> 4, size & 15
        tiles = decode_tiles(rom.lz(rom.offset(bank, rom.u16(e + 1)))[:w * h * 16])
        img = np.zeros((56, 56), dtype=np.uint8)
        left, top = (8 - w) // 2, 7 - h
        for i in range(min(w * h, len(tiles))):  # tiles go down the columns
            x, y = left + i // h, top + i % h
            img[y * 8:y * 8 + 8, x * 8:x * 8 + 8] = tiles[i]
        p = rom.at("PokemonPalettes") + sp * 8 + (4 if shiny else 0)
        pal = np.array([(248, 248, 248, 255), (*_rgb(rom.u16(p)), 255), (*_rgb(rom.u16(p + 2)), 255),
                        (16, 16, 24, 255)], dtype=np.uint8)
        out = pal[img]
        out[_outside(img == 0), 3] = 0  # white is the background only where it reaches the edge
        return out


def _join_pages(pages: list[str]) -> str:
    """The entry's two pages as one text; a word can be broken over the page turn too."""
    first = pages[0].rstrip()
    rest = " ".join(pages[1:]).lstrip()
    if first.endswith("-") and rest[:1].islower():
        return first[:-1] + rest
    return first + " " + rest
