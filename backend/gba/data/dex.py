"""Pokédex data: base stats, types, abilities, evolutions, learnsets, dex entries, front pics.

Every table is found by structure, anchored on facts about Bulbasaur (species 1) or on
the first few names, so nothing depends on fixed offsets.
"""
from __future__ import annotations

import re
import struct

import numpy as np

from common.moves import category
from common.names import unjoin
from gba.rom import ROM_BASE, Rom, decode_text, encode_text, lz77_decompress
from gba.maps.sprites import bgr555, decode_sprite

STATS_SIZE = 28
EVO_SIZE = 40  # 5 evolutions of {u16 method, u16 param, u16 target, u16 pad}
DEX_ENTRY_SIZE = 36
MOVE_SIZE = 12
MOVES_COUNT = 355  # move 0 (none) to Psycho Boost
TYPE_NAME_LEN = 7
ABILITY_NAME_LEN = 13
NATIONAL_DEX_MAX = 386
NUM_TMS, NUM_HMS = 50, 8
MEW = 151  # learns every TM and HM: its compatibility entry has all 58 bits set
EGG_SPECIES_BASE = 20000  # egg move lists: 20000 + species, then the moves; 0xFFFF ends
MAX_MOVE = 354
SHINY_TAG = 500  # shiny palette tags are species + 500
GEN3_HM_MOVES = [15, 19, 57, 70, 148, 249, 127, 291]  # Cut, Fly, Surf, Strength, Flash, Rock Smash, Waterfall, Dive

# Bulbasaur: 45 HP, 49 Atk, 49 Def, 45 Spe, 65 SpA, 65 SpD, Grass/Poison.
BULBASAUR_STATS = bytes([45, 49, 49, 45, 65, 65, 12, 3])
# Bulbasaur's learnset starts Tackle (1), Growl (4), Leech Seed (7), Vine Whip (10).
BULBASAUR_MOVES = struct.pack("<4H", 1 << 9 | 33, 4 << 9 | 45, 7 << 9 | 73, 10 << 9 | 22)
# Pound: power 40, Normal, 100% accuracy, 35 PP; Karate Chop: power 50, Fighting, 100%, 25 PP.
POUND = bytes([0, 40, 0, 100, 35, 0, 0, 0])
KARATE_CHOP = bytes([43, 50, 1, 100, 25, 0, 0, 0])

STAT_NAMES = ["HP", "Atk", "Def", "SpA", "SpD", "Spe"]
GROWTH = ["Medium Fast", "Erratic", "Fluctuating", "Medium Slow", "Fast", "Slow"]
EGG_GROUPS = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
              "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"]
TYPE_PRETTY = {"FIGHT": "Fighting", "ELECTR": "Electric", "PSYCHC": "Psychic"}


def _title(s: str) -> str:
    return " ".join(w.capitalize() for w in s.split(" "))


class Dex:
    def __init__(self, rom: Rom, species_names: dict[int, str], item_names: dict[int, str],
                 move_names_base: int | None):
        self.rom = rom
        self.species_names = species_names
        self.item_names = item_names
        self.move_names_base = move_names_base
        d = bytes(rom.data)
        self.stats = self._find(d, BULBASAUR_STATS, -STATS_SIZE)
        self.types = self._find_names(d, ["NORMAL", "FIGHT"], TYPE_NAME_LEN)
        self.abilities = self._find_names(d, ["-------", "STENCH", "DRIZZLE"], ABILITY_NAME_LEN)
        self.moves = self._find_moves(d)
        self.learnsets = self._find_learnsets(d)
        self.tmhm_compat = self._find_tmhm_compat(d)
        self.tmhm_moves = self._find_tmhm_moves() if self.tmhm_compat is not None else []
        self.egg_moves = self._find_egg_moves()
        self.evolutions = self._find_evolutions(d)
        self.national = self._find_national(d)
        # Emerald drops the second description pointer FRLG and Ruby/Sapphire have (in RS it's
        # the second page of the text).
        self.entry_size = 32 if rom.emerald else DEX_ENTRY_SIZE
        self.entries = self._find_entries(d)
        self.pics, self.pals, self.shiny_pals = self._find_pic_tables()
        self.count = max(species_names, default=0) + 1
        self._pics: dict[int, np.ndarray | None] = {}
        self._detail: dict[int, dict] = {}
        self._descriptions: int | None | bool = False  # found when a move's window first asks

    # ---------- finding tables ----------
    @staticmethod
    def _find(d: bytes, pattern: bytes, delta: int) -> int | None:
        i = d.find(pattern)
        return None if i < 0 else i + delta

    def _find_names(self, d: bytes, names: list[str], length: int) -> int | None:
        first = encode_text(names[0])
        i = d.find(first)
        while i >= 0:
            if all(decode_text(d, i + k * length, length) == n for k, n in enumerate(names)):
                return i
            i = d.find(first, i + 1)
        return None

    def _find_moves(self, d: bytes) -> int | None:
        i = d.find(POUND)
        while i >= 0:
            if d[i + MOVE_SIZE:i + MOVE_SIZE + 8] == KARATE_CHOP:
                return i - MOVE_SIZE
            i = d.find(POUND, i + 1)
        return None

    def _find_learnsets(self, d: bytes) -> int | None:
        """Pointer table; species 0 and 1 both point at Bulbasaur's list."""
        i = d.find(BULBASAUR_MOVES)
        if i < 0:
            return None
        ptr = struct.pack("<I", i + ROM_BASE)
        j = d.find(ptr + ptr)
        return None if j < 0 else j

    def _find_tmhm_compat(self, d: bytes) -> int | None:
        """u64 bitfield per species (bit n = TM n+1, bits 50-57 the HMs), found by Mew's row."""
        everything = struct.pack("<Q", (1 << (NUM_TMS + NUM_HMS)) - 1)
        i = d.find(everything)
        while i >= 0:
            start = i - MEW * 8
            if start >= 0 and start % 4 == 0:
                rows = np.frombuffer(d, dtype="<u8", count=MEW + 1, offset=start)
                if rows[0] == 0 and (rows >> (NUM_TMS + NUM_HMS) == 0).all() and np.count_nonzero(rows) > MEW * 0.8:
                    return start
            i = d.find(everything, i + 1)
        return None

    def _find_tmhm_moves(self) -> list[int]:
        """The 58 TM/HM moves (u16): 50 distinct valid moves followed by the 8 HM moves."""
        d = bytes(self.rom.data)
        hms = struct.pack("<8H", *GEN3_HM_MOVES)
        i = d.find(hms)
        while i >= 0:
            start = i - NUM_TMS * 2
            if start >= 0 and start % 2 == 0:
                table = list(struct.unpack_from(f"<{NUM_TMS + NUM_HMS}H", d, start))
                if min(table) >= 1 and max(table) <= MAX_MOVE and len(set(table)) == len(table):
                    return table
            i = d.find(hms, i + 1)
        return []

    def _find_egg_moves(self) -> dict[int, list[int]]:
        """species -> egg moves. The list starts with Bulbasaur (20001); the longest valid
        list starting there is the real one."""
        arr = np.frombuffer(self.rom.data, dtype="<u2", count=self.rom.size // 2)
        best: dict[int, list[int]] = {}
        for i in np.flatnonzero(arr == EGG_SPECIES_BASE + 1):
            out: dict[int, list[int]] = {}
            sp = None
            for v in arr[i:i + 4000].tolist():
                if v == 0xFFFF:
                    break
                if v > EGG_SPECIES_BASE:
                    sp = v - EGG_SPECIES_BASE
                    if sp > 500 or sp in out:
                        out = {}
                        break
                    out[sp] = []
                elif 1 <= v <= MAX_MOVE and sp is not None:
                    out[sp].append(v)
                else:
                    out = {}
                    break
            if len(out) > len(best):
                best = out
        return best

    def _find_evolutions(self, d: bytes) -> int | None:
        # Bulbasaur evolves at level 16 (method 4) into Ivysaur (2); entry 0 is empty.
        pat = struct.pack("<4H", 4, 16, 2, 0)
        i = d.find(pat)
        while i >= 0:
            base = i - EVO_SIZE
            if base >= 0 and not any(d[base:base + EVO_SIZE]) and \
                    d[base + 2 * EVO_SIZE:base + 2 * EVO_SIZE + 8] == struct.pack("<4H", 4, 32, 3, 0):
                return base
            i = d.find(pat, i + 1)
        return None

    def _find_national(self, d: bytes) -> int | None:
        """u16 per species (from species 1): national dex number. Treecko (277) is #252."""
        seq = b"".join(struct.pack("<H", k) for k in range(1, 12))
        i = d.find(seq)
        while i >= 0:
            if struct.unpack_from("<H", d, i + 276 * 2)[0] == 252:
                return i
            i = d.find(seq, i + 1)
        return None

    def _find_entries(self, d: bytes) -> int | None:
        """Pokédex entries by national number: category[12], height, weight, description ptr."""
        seed = encode_text("SEED")
        i = d.find(seed)
        while i >= 0:
            h, w = struct.unpack_from("<HH", d, i + 12)
            if (h, w) == (7, 69) and self.rom.is_ptr(struct.unpack_from("<I", d, i + 16)[0]):
                return i - self.entry_size
            i = d.find(seed, i + 1)
        return None

    def _find_pic_tables(self) -> tuple[int | None, int | None, int | None]:
        """Pokémon front pics {ptr, u16 0x800, u16 species}, palettes {ptr, u16 species, pad} and
        shiny palettes {ptr, u16 species + 500, pad}."""
        rom, d, words = self.rom, self.rom.data, self.rom.words

        def run_length(o: int, pic: bool, tag: int = 0) -> int:
            n = 0
            while o + n * 8 + 8 <= rom.size:
                ptr, a, b = struct.unpack_from("<IHH", d, o + n * 8)
                if not rom.is_ptr(ptr) or d[ptr - ROM_BASE] != 0x10:
                    break
                if (pic and (a, b) != (0x800, n)) or (not pic and (a, b) != (n + tag, 0)):
                    break
                n += 1
            return n

        def first_table(size0: int, size1: int, pic: bool, tag: int = 0) -> int | None:
            cand = np.flatnonzero(rom.ptrs[:-3] & (words[1:-2] == size0) & (words[3:] == size1)) * 4
            return next((o for o in cand.tolist() if run_length(o, pic, tag) >= 400), None)

        return (first_table(0x800, 0x10800, True), first_table(0, 1, False),
                first_table(SHINY_TAG, SHINY_TAG + 1, False, SHINY_TAG))

    # ---------- lookups ----------
    def type_name(self, t: int) -> str:
        if self.types is None or t > 17:
            return "???"
        n = decode_text(self.rom.data, self.types + t * TYPE_NAME_LEN, TYPE_NAME_LEN) or "???"
        return TYPE_PRETTY.get(n, n.capitalize())

    def ability_name(self, a: int) -> str:
        if self.abilities is None or not a:
            return ""
        n = decode_text(self.rom.data, self.abilities + a * ABILITY_NAME_LEN, ABILITY_NAME_LEN) or ""
        return unjoin(_title(n.lower()))

    def move_name(self, mv: int) -> str:
        if self.move_names_base is None:
            return f"Move {mv}"
        n = decode_text(self.rom.data, self.move_names_base + mv * 13, 13, lenient=True)
        return unjoin(_title(n.lower())) if n else f"Move {mv}"

    def move(self, mv: int) -> dict:
        out = {"id": mv, "name": self.move_name(mv)}
        if self.moves is not None:
            _eff, power, mtype, acc, pp = self.rom.data[self.moves + mv * MOVE_SIZE:self.moves + mv * MOVE_SIZE + 5]
            out.update(type=self.type_name(mtype), power=power, accuracy=acc, pp=pp)
        return out

    def move_detail(self, mv: int) -> dict | None:
        """A move for its own window: what it does, its effect's chance and its priority."""
        if self.moves is None or not 1 <= mv < MOVES_COUNT:
            return None
        out = self.move(mv)
        out["category"] = category(out["type"], out["power"])
        o = self.moves + mv * MOVE_SIZE
        chance, priority = self.rom.data[o + 5], struct.unpack_from("<b", self.rom.data, o + 7)[0]
        if chance:
            out["chance"] = chance
        if priority:
            out["priority"] = priority
        if self._descriptions is False:
            self._descriptions = self._find_move_descriptions()
        if self._descriptions is not None:
            p = self.rom.ptr(self._descriptions + (mv - 1) * 4)
            text = decode_text(self.rom.data, p, 200, lenient=True) if p is not None else None
            if text:
                out["description"] = self._clean_text(text)
        return out

    def _find_move_descriptions(self) -> int | None:
        """gMoveDescriptionPointers: a pointer for every move but the first to what it does. The
        texts sit one after the other just before the table, so each pointer is a short text past
        the one before, and the last text ends where the table starts."""
        rom, n = self.rom, MOVES_COUNT - 1
        w = rom.words.astype(np.int64)
        step = np.diff(w)
        good = rom.ptrs[:-1] & rom.ptrs[1:] & (step >= 2) & (step <= 120)
        runs = np.concatenate([[0], np.cumsum(good)])
        for i in np.flatnonzero(runs[n - 1:] - runs[:len(runs) - n + 1] == n - 1):
            t, p = int(i) * 4, w[i:i + n] - ROM_BASE
            if p[-1] < t <= p[-1] + 124 and 0xFF in rom.data[p[-1]:t] and all(rom.data[int(q) - 1] == 0xFF for q in p[1:]):
                return t
        return None

    def national_no(self, species: int) -> int:
        if self.national is None or species < 1:
            return species
        return self.rom.u16(self.national + (species - 1) * 2)

    def regional_no(self, species: int) -> int | None:
        """Number in the game's own Pokédex, or None if it isn't in it. FireRed/LeafGreen: Kanto, the
        first 151 national numbers. Ruby/Sapphire/Emerald: Hoenn, from the u16 table (species from 1)
        just before the national one, where 1 to 202 are in the Hoenn dex."""
        if self.rom.frlg:
            n = self.national_no(species)
            return n if n <= 151 else None
        if self.national is None:
            return None
        n = self.rom.u16(self.national - (self.count - 1) * 2 + (species - 1) * 2)
        return n if 1 <= n <= 202 else None

    def valid(self, species: int) -> bool:
        return 1 <= species < self.count and 1 <= self.national_no(species) <= NATIONAL_DEX_MAX

    # ---------- output ----------
    def index(self) -> list[dict]:
        """Compact list for search and the dex list."""
        out = []
        for sp in range(1, self.count):
            if not self.valid(sp):
                continue
            o = self.stats + sp * STATS_SIZE
            t1, t2 = self.rom.data[o + 6], self.rom.data[o + 7]
            types = [self.type_name(t1)] + ([self.type_name(t2)] if t2 != t1 else [])
            egg1, egg2, ab1, ab2 = self.rom.data[o + 20:o + 24]
            out.append({"species": sp, "no": self.national_no(sp), "reg": self.regional_no(sp), "name": self.species_names.get(sp, f"#{sp}"),
                        "types": types, "growth": self.rom.data[o + 19], "hp": self.rom.data[o], "catchRate": self.rom.data[o + 8],
                        "abilities": [a for a in (self.ability_name(ab1), self.ability_name(ab2)) if a],
                        "eggGroups": [EGG_GROUPS[g] for g in dict.fromkeys((egg1, egg2)) if 0 < g < len(EGG_GROUPS)]})
        out.sort(key=lambda e: e["no"])
        return out

    def detail(self, sp: int) -> dict | None:
        if not self.valid(sp) or self.stats is None:
            return None
        if sp in self._detail:
            return self._detail[sp]
        rom, d = self.rom, self.rom.data
        o = self.stats + sp * STATS_SIZE
        hp, atk, df, spe, spa, spd, t1, t2, catch, exp = d[o:o + 10]
        ev = rom.u16(o + 10)
        item1, item2 = rom.u16(o + 12), rom.u16(o + 14)
        gender, egg_cycles, friendship, growth, egg1, egg2, ab1, ab2 = d[o + 16:o + 24]
        evs = {name: (ev >> (k * 2)) & 3 for k, name in enumerate(["HP", "Atk", "Def", "Spe", "SpA", "SpD"])}
        no = self.national_no(sp)
        out = {
            "species": sp, "no": no, "name": self.species_names.get(sp, f"#{sp}"),
            "types": [self.type_name(t1)] + ([self.type_name(t2)] if t2 != t1 else []),
            "stats": dict(zip(STAT_NAMES, [hp, atk, df, spa, spd, spe])),
            "abilities": [a for a in (self.ability_name(ab1), self.ability_name(ab2)) if a],
            "catchRate": catch, "expYield": exp,
            "evYield": {k: v for k, v in evs.items() if v},
            "items": self._held_items(item1, item2),
            "gender": ("Genderless" if gender == 255 else "Male only" if gender == 0
                       else "Female only" if gender == 254 else f"{(gender + 1) * 100 / 256:g}% female"),
            "eggCycles": egg_cycles, "friendship": friendship,
            "growth": GROWTH[growth] if growth < len(GROWTH) else str(growth),
            "eggGroups": [EGG_GROUPS[g] for g in dict.fromkeys((egg1, egg2)) if 0 < g < len(EGG_GROUPS)],
            "evolutions": self._evolutions(sp), "preEvolution": None,
            "learnset": self._learnset(sp),
            "tmhm": self._tmhm(sp),
            "eggMoves": [],
        }
        pre = self._pre_evolution(sp)
        if pre:
            out["preEvolution"] = pre
        out["chain"] = self._chain(sp)
        root = out["chain"][0][0]["species"]  # egg moves belong to the family's base form
        out["eggMoves"] = [self.move(mv) for mv in self.egg_moves.get(root, self.egg_moves.get(sp, []))]
        if self.entries is not None and 1 <= no <= NATIONAL_DEX_MAX:
            e = self.entries + no * self.entry_size
            cat = decode_text(d, e, 12, lenient=True) or ""
            height, weight = struct.unpack_from("<HH", d, e + 12)
            desc_ptr = rom.ptr(e + 16)
            desc = decode_text(d, desc_ptr, 400, lenient=True) if desc_ptr is not None else ""
            page2 = rom.ptr(e + 20) if not rom.frlg and not rom.emerald else None
            if page2 is not None:
                desc = f"{desc or ''}\n{decode_text(d, page2, 400, lenient=True) or ''}"
            out.update(category=_title(cat.lower()), height=height / 10, weight=weight / 10,
                       description=self._clean_text(desc or ""))
        self._detail[sp] = out
        return out

    @staticmethod
    def _clean_text(text: str) -> str:
        """One paragraph: line breaks become spaces, except right after a hyphenated word."""
        text = re.sub(r"(?<=\w)- (?=[a-z])", "-", " ".join(text.split()))
        return text.replace("POKéMON", "Pokémon")

    def held_items(self, sp: int) -> list[dict]:
        """Items a wild one can be holding, with their chance."""
        if not self.valid(sp) or self.stats is None:
            return []
        o = self.stats + sp * STATS_SIZE
        return self._held_items(self.rom.u16(o + 12), self.rom.u16(o + 14))

    def _held_items(self, common: int, rare: int) -> list[dict]:
        """Wild held items: the first slot is 50%, the second 5%; the same item twice is 100%."""
        name = lambda i: self.item_names.get(i, f"Item {i}")
        if common and common == rare:
            return [{"name": name(common), "chance": 100}]
        return [{"name": name(i), "chance": c} for i, c in ((common, 50), (rare, 5)) if i]

    def _evo_list(self, sp: int) -> list[dict]:
        if self.evolutions is None:
            return []
        out = []
        for k in range(5):
            method, param, target, _pad = struct.unpack_from("<4H", self.rom.data, self.evolutions + sp * EVO_SIZE + k * 8)
            if method and target:
                out.append({"species": target, "name": self.species_names.get(target, f"#{target}"),
                            "how": self._evo_text(method, param)})
        return out

    def evolves_at(self, sp: int) -> dict[int, int]:
        """What it becomes by leveling up alone: {species: level}."""
        out = {}
        for k in range(5 if self.evolutions is not None else 0):
            method, param, target, _pad = struct.unpack_from("<4H", self.rom.data, self.evolutions + sp * EVO_SIZE + k * 8)
            if target and method in (4, 8, 9, 10, 11, 12, 13):
                out[target] = param
        return out

    def evolves_by(self, sp: int) -> dict[int, int]:
        """What it becomes with an item (a stone): {species: item}."""
        out = {}
        for k in range(5 if self.evolutions is not None else 0):
            method, param, target, _pad = struct.unpack_from("<4H", self.rom.data, self.evolutions + sp * EVO_SIZE + k * 8)
            if target and method == 7:
                out[target] = param
        return out

    def _evolutions(self, sp: int) -> list[dict]:
        return self._evo_list(sp)

    def _pre_evolution(self, sp: int) -> dict | None:
        if not hasattr(self, "_pre"):
            self._pre: dict[int, dict] = {}
            for s in range(1, self.count):
                for e in self._evo_list(s):
                    self._pre.setdefault(e["species"], {"species": s, "name": self.species_names.get(s, f"#{s}"),
                                                        "how": e["how"]})
        return self._pre.get(sp)

    def _chain(self, sp: int) -> list[list[dict]]:
        """Whole family as stages: [[base], [stage 1...], [stage 2...]], each with how it evolves."""
        root = sp
        seen = {root}  # a changed game can have Pokémon that evolve in a circle
        while (pre := self._pre_evolution(root)) and pre["species"] not in seen:
            root = pre["species"]
            seen.add(root)
        stages = [[{"species": root, "name": self.species_names.get(root, f"#{root}"), "how": ""}]]
        while len(stages) < 4:
            nxt = [e for mon in stages[-1] for e in self._evo_list(mon["species"])]
            if not nxt:
                break
            stages.append(nxt)
        return stages

    def _evo_text(self, method: int, param: int) -> str:
        item = self.item_names.get(param, f"Item {param}")
        return {
            1: "High friendship", 2: "High friendship (day)", 3: "High friendship (night)",
            4: f"Level {param}", 5: "Trade", 6: f"Trade holding {item}", 7: f"Use {item}",
            8: f"Level {param}, Atk > Def", 9: f"Level {param}, Atk = Def", 10: f"Level {param}, Atk < Def",
            11: f"Level {param} (random)", 12: f"Level {param} (random)", 13: f"Level {param}",
            14: f"Level {param}, empty party slot", 15: f"Beauty {param}",
        }.get(method, f"Method {method} ({param})")

    def _learnset(self, sp: int) -> list[dict]:
        if self.learnsets is None:
            return []
        ptr = self.rom.ptr(self.learnsets + sp * 4)
        out = []
        if ptr is None:
            return out
        for k in range(64):
            v = self.rom.u16(ptr + k * 2)
            if v == 0xFFFF:
                break
            out.append({"level": v >> 9, **self.move(v & 0x1FF)})
        return out

    def _tmhm(self, sp: int) -> list[dict]:
        """TMs and HMs this species can learn: {"tm": "TM06" | "HM01", move...}."""
        if self.tmhm_compat is None or not self.tmhm_moves:
            return []
        bits = struct.unpack_from("<Q", self.rom.data, self.tmhm_compat + sp * 8)[0]
        out = []
        for k, mv in enumerate(self.tmhm_moves):
            if bits >> k & 1:
                label = f"TM{k + 1:02d}" if k < NUM_TMS else f"HM{k - NUM_TMS + 1:02d}"
                out.append({"tm": label, **self.move(mv)})
        return out

    def pic_rgba(self, sp: int, shiny: bool = False) -> np.ndarray | None:
        key = (sp, shiny)
        if key in self._pics:
            return self._pics[key]
        img = None
        pals = self.shiny_pals if shiny else self.pals
        if self.pics is not None and pals is not None and self.valid(sp):
            rom = self.rom
            gp, pp = rom.ptr(self.pics + sp * 8), rom.ptr(pals + sp * 8)
            if gp is not None and pp is not None:
                try:
                    img = decode_sprite(lz77_decompress(rom.data, gp)[:0x800],
                                        bgr555(lz77_decompress(rom.data, pp)), 64, 64)
                except (ValueError, IndexError):
                    img = None
        self._pics[key] = img
        return img
