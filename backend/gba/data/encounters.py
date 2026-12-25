"""Wild encounter tables, species names and Pokémon menu icons from FRLG ROMs.

Like the map tables, everything is located by scanning for its structure.
"""
from __future__ import annotations

import random
import re
import struct

import numpy as np

from gba.rom import ROM_BASE, MapInfo, Rom, decode_text, encode_text, runs

ENC_NONE, ENC_LAND, ENC_WATER = 0, 1, 2

NAME_LEN = 11  # POKEMON_NAME_LENGTH + terminator
MAX_SPECIES = 411  # last valid species id in Gen 3 (Chimecho)

# Encounter slot probabilities (percent), per encounter method.
LAND_RATES = [20, 20, 10, 10, 10, 10, 5, 5, 4, 4, 1, 1]
WATER_RATES = [60, 30, 5, 4, 1]
ROCK_RATES = [60, 30, 5, 4, 1]
FISH_RODS = [  # (method, first slot, rates)
    ("old_rod", 0, [70, 30]),
    ("good_rod", 2, [60, 20, 20]),
    ("super_rod", 5, [40, 40, 15, 4, 1]),
]
LAND_LABELS = {4: "Cave", 5: "Seaweed", 8: "Inside"}  # by map type; anywhere else it's grass
METHOD_LABELS = {"land": "Grass", "water": "Surfing", "rock_smash": "Rock Smash",
                 "old_rod": "Old Rod", "good_rod": "Good Rod", "super_rod": "Super Rod"}


def _pretty(name: str) -> str:
    return name.title().replace("'D", "'d").replace("'S", "'s")


class Encounters:
    def __init__(self, rom: Rom):
        self.rom = rom
        self.species_names = self._load_names()
        self._load_icons()
        self.by_map: dict[str, dict] = {}
        self._load_wild()
        self._add_feebas()

    def _add_feebas(self):
        """Ruby, Sapphire and Emerald give Feebas from code, not a table: on 6 of Route 119's water
        tiles (which ones depends on your game), fishing with any rod, half the time
        (wild_encounter.c: sWildFeebas, CheckFeebas). The levels are read from sWildFeebas, a
        {min, max, species} found by Feebas's number."""
        if self.rom.frlg:
            return
        feebas = next((sp for sp, n in self.species_names.items() if n == "Feebas"), None)
        key = next((m.key for m in self.rom.maps.values() if m.name == "Route 119"), None)
        if feebas is None or key is None or key not in self.by_map:
            return
        d = self.rom.data
        lo = hi = None
        # sWildFeebas, then sRoute119WaterTileData: the river's sections by row, starting {0, 45, 0, 46}
        pat = bytes([feebas & 0xFF, feebas >> 8]) + struct.pack("<4H", 0, 45, 0, 46)
        i = d.find(pat)
        if i >= 2 and 1 <= d[i - 2] <= d[i - 1] <= 100:
            lo, hi = d[i - 2], d[i - 1]
        if lo is None:
            return
        self.by_map[key]["methods"].append({
            "method": "feebas", "label": "Fishing on the Feebas tiles", "rate": 0,
            "note": "6 of Route 119's water tiles, different in every game: fish there with any rod and half the bites are Feebas",
            "mons": [{"species": feebas, "name": "Feebas", "min": lo, "max": hi, "chance": 50}]})

    # ---------- species names ----------
    def _load_names(self) -> dict[int, str]:
        d = self.rom.data
        needle = encode_text("BULBASAUR")[:-1]
        p = d.find(needle)
        while p != -1:
            if decode_text(d, p + NAME_LEN, NAME_LEN) == "IVYSAUR":
                base = p - NAME_LEN
                names = {}
                for sp in range(1, MAX_SPECIES + 1):
                    n = decode_text(d, base + sp * NAME_LEN, NAME_LEN)
                    names[sp] = _pretty(n) if n and n.strip("?") else f"#{sp}"
                return names
            p = d.find(needle, p + 1)
        return {sp: f"#{sp}" for sp in range(1, MAX_SPECIES + 1)}

    # ---------- icons ----------
    def _load_icons(self):
        rom, d = self.rom, self.rom.data
        self.icon_table = None
        self.icon_pal_idx = None
        self.icon_palettes = None
        # Icon palette table: {ptr, tag 0xDAC0+i} entries.
        m = re.search(rb"[\x00-\xff]{3}\x08\xc0\xda..[\x00-\xff]{3}\x08\xc1\xda..[\x00-\xff]{3}\x08\xc2\xda", d)
        if m:
            pals = []
            for k in range(3):
                pp = rom.ptr(m.start() + k * 8)
                raw = np.frombuffer(d, dtype="<u2", count=16, offset=pp).astype(np.uint32)
                rgb = np.stack([raw & 0x1F, (raw >> 5) & 0x1F, (raw >> 10) & 0x1F], -1)
                pals.append(((rgb * 255 + 15) // 31).astype(np.uint8))
            self.icon_palettes = pals
        # Icon table: a long run of pointers directly followed by one palette index (0-2) per entry.
        starts, lengths = runs(rom.ptrs)
        long = lengths >= 400
        for first, run in zip(starts[long].tolist(), lengths[long].tolist()):
            end = (first + run) * 4
            idx = d[end:end + run]
            if all(b < 3 for b in idx):
                self.icon_table, self.icon_pal_idx = first * 4, idx
                break

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """Menu icon as RGBA: 32x32 for one frame, 32x64 (two stacked frames) for frames=2."""
        if self.icon_table is None or self.icon_palettes is None:
            return None
        if not 0 <= species < len(self.icon_pal_idx):
            return None
        ptr = self.rom.ptr(self.icon_table + species * 4)
        if ptr is None:
            return None
        b = np.frombuffer(self.rom.data, dtype=np.uint8, count=512 * frames, offset=ptr)  # 4bpp
        pix = np.empty(1024 * frames, dtype=np.uint8)
        pix[0::2], pix[1::2] = b & 0xF, b >> 4
        h = 32 * frames
        img = pix.reshape(h // 8, 4, 8, 8).transpose(0, 2, 1, 3).reshape(h, 32)
        pal = self.icon_palettes[self.icon_pal_idx[species]]
        rgba = np.zeros((h, 32, 4), dtype=np.uint8)
        rgba[..., :3] = pal[img]
        rgba[..., 3] = np.where(img == 0, 0, 255)
        return rgba

    # ---------- wild encounters ----------
    def _info_ok(self, ptr: int, slots: int) -> bool:
        rom = self.rom
        if not rom.is_ptr(ptr):
            return False
        o = ptr - ROM_BASE
        if o + 8 > rom.size or rom.data[o] > 100:
            return False
        mons = rom.ptr(o + 4)
        if mons is None or mons + slots * 4 > rom.size:
            return False
        for k in range(slots):
            lo, hi, sp = struct.unpack_from("<BBH", rom.data, mons + k * 4)
            if not (1 <= lo <= hi <= 100 and 1 <= sp <= MAX_SPECIES):
                return False
        return True

    def _entry_ok(self, o: int, keys: set) -> bool:
        d = self.rom.data
        if o < 0 or o + 20 > len(d) or (d[o], d[o + 1]) not in keys or d[o + 2] or d[o + 3]:
            return False
        ptrs = struct.unpack_from("<4I", d, o + 4)
        if not any(ptrs):
            return False
        return all(p == 0 or self._info_ok(p, n) for p, n in zip(ptrs, (12, 5, 5, 10)))

    def _find_table(self) -> int | None:
        keys = {(m.group, m.num) for m in self.rom.maps.values()}
        w, ptrs = self.rom.words, self.rom.ptrs
        # {u8 group, u8 num, u16 0}, then four words that are pointers or 0, not all 0.
        blank = ptrs | (w == 0)
        cand = np.flatnonzero((w[:-4] < 0x10000) & blank[1:-3] & blank[2:-2] & blank[3:-1] & blank[4:]
                              & (ptrs[1:-3] | ptrs[2:-2] | ptrs[3:-1] | ptrs[4:]))
        for i in cand.tolist():
            if self._entry_ok(i * 4, keys):
                o = i * 4
                while self._entry_ok(o - 20, keys):  # make sure we're at the start
                    o -= 20
                return o
        return None

    def _slots(self, info_ptr: int, rates: list[int], first: int = 0) -> list[dict]:
        o = info_ptr - ROM_BASE
        mons = self.rom.ptr(o + 4)
        merged: dict[int, dict] = {}
        for k, pct in enumerate(rates):
            lo, hi, sp = struct.unpack_from("<BBH", self.rom.data, mons + (first + k) * 4)
            e = merged.setdefault(sp, {"species": sp, "name": self.species_names.get(sp, f"#{sp}"),
                                       "min": lo, "max": hi, "chance": 0, "slots": []})
            e["min"], e["max"] = min(e["min"], lo), max(e["max"], hi)
            e["chance"] += pct
            e["slots"].append([min(lo, hi), max(lo, hi), pct])  # for the Repel calculator
        return sorted(merged.values(), key=lambda e: (-e["chance"], e["species"]))

    def _load_wild(self):
        table = self._find_table()
        self.table_offset = table
        if table is None:
            return
        d, o = self.rom.data, table
        while d[o] != 0xFF and o + 20 <= len(d):
            key = f"{d[o]}.{d[o + 1]}"
            land, water, rock, fish = struct.unpack_from("<4I", d, o + 4)
            o += 20
            if key in self.by_map:  # some maps have alternate tables; keep the default one
                continue
            methods = []

            def add(method, ptr, rates, first=0):
                label = METHOD_LABELS[method]
                if method == "land" and key in self.rom.maps:
                    label = LAND_LABELS.get(self.rom.maps[key].map_type, label)
                methods.append({"method": method, "label": label,
                                "rate": d[ptr - ROM_BASE], "mons": self._slots(ptr, rates, first)})
            if land:
                add("land", land, LAND_RATES)
            if water:
                add("water", water, WATER_RATES)
            if rock:
                add("rock_smash", rock, ROCK_RATES)
            if fish:
                for method, first, rates in FISH_RODS:
                    add(method, fish, rates, first)
            self.by_map[key] = {"methods": methods}

    def to_json(self) -> dict:
        used = sorted({m["species"] for e in self.by_map.values()
                       for meth in e["methods"] for m in meth["mons"]})
        return {"maps": self.by_map,
                "species": {sp: self.species_names.get(sp, f"#{sp}") for sp in used}}

    # ---------- spawn points (Pokémon drawn on the map) ----------
    def map_grids(self, m: MapInfo) -> tuple[np.ndarray, np.ndarray]:
        """(h, w) arrays: each tile's encounter type (0 none, 1 land, 2 water), and whether
        it is walkable (collision bits 10-11 of the map block are 0)."""
        enc = self.rom.metatile_encounters(m)
        blocks = np.frombuffer(self.rom.data, dtype="<u2", count=m.width * m.height,
                               offset=m.blocks_ptr).reshape(m.height, m.width)
        return enc[blocks & 0x3FF], ((blocks >> 10) & 3) == 0

    def tile_mask(self, m: MapInfo, group: str) -> np.ndarray | None:
        """(h, w) bool array of the tiles where `group` ("land", "water", "fishing") encounters
        can happen: walkable encounter tiles, and for fishing the water next to land."""
        grid, walkable = self.map_grids(m)
        water = (grid == ENC_WATER) & walkable
        if group == "land":
            return (grid == ENC_LAND) & walkable
        if group == "water":
            return water
        if group == "fishing":
            ground = np.pad(walkable & (grid != ENC_WATER), 1, constant_values=False)
            near = ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:]
            shore = water & near
            return shore if shore.any() else water
        return None

    @staticmethod
    def _allocate(mons: list[dict], n: int) -> list[dict]:
        """Split n spawns across species by chance (largest remainder), at least one each."""
        n = max(n, len(mons))
        counts = [1] * len(mons)
        rest = n - len(mons)
        shares = [m["chance"] / 100 * rest for m in mons]
        for i, sh in enumerate(shares):
            counts[i] += int(sh)
        left = n - sum(counts)
        for i in sorted(range(len(mons)), key=lambda i: -(shares[i] % 1))[:left]:
            counts[i] += 1
        return [m for m, c in zip(mons, counts) for _ in range(c)]

    @staticmethod
    def _pick(cells: list[tuple[int, int]], n: int, rng: random.Random) -> list[tuple[int, int]]:
        """Pick up to n cells, spread out: prefer cells at least `gap` tiles from each other."""
        cells = cells[:]
        rng.shuffle(cells)
        for gap in (4, 3, 2, 1):
            chosen: list[tuple[int, int]] = []
            for x, y in cells:
                if all(max(abs(x - cx), abs(y - cy)) >= gap for cx, cy in chosen):
                    chosen.append((x, y))
                    if len(chosen) == n:
                        return chosen
            if len(chosen) >= min(n, len(cells)) or gap == 1:
                return chosen
        return []

    def spawns(self, m: MapInfo) -> list[dict]:
        """Pokémon to draw on a map: land species on grass/cave tiles, water species on water."""
        e = self.by_map.get(m.key)
        if not e:
            return []
        grid, walkable = self.map_grids(m)
        # Cave walls and cliffs often carry the encounter flag too; only use walkable tiles.
        land_mask = (grid == ENC_LAND) & walkable
        water_mask = (grid == ENC_WATER) & walkable
        land = [(int(x), int(y)) for y, x in zip(*np.nonzero(land_mask))]
        water = [(int(x), int(y)) for y, x in zip(*np.nonzero(water_mask))]
        # Fishing spots: water you can face from walkable land (orthogonally adjacent).
        ground = np.pad(walkable & (grid != ENC_WATER), 1, constant_values=False)
        near_ground = ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:]
        shore = [(int(x), int(y)) for y, x in zip(*np.nonzero(water_mask & near_ground))]
        return self.place_spawns(m.key, e, land, water, shore)

    @classmethod
    def place_spawns(cls, key: str, e: dict, land: list, water: list, shore: list, dark: list = ()) -> list[dict]:
        """Spread an area's species over its grass, dark grass (Black/White), water and shore cells,
        by encounter odds."""
        methods: dict[str, dict] = {}
        for meth in e["methods"]:
            methods.setdefault(meth["method"], meth)  # the first table of a kind (daytime grass)
        fishing = [meth for k in ("old_rod", "good_rod", "super_rod") if (meth := methods.get(k))]
        plan = []  # (group, cells, mons, density)
        if "land" in methods:
            plan.append(("land", land, methods["land"], 18))
        if "dark" in methods:
            plan.append(("dark", dark, methods["dark"], 18))
        if "water" in methods:
            plan.append(("water", water, methods["water"], 45))
        if fishing:
            # Merge rods into one list to decide how many of each to draw (each rod counts
            # equally), but keep every rod's real odds for display.
            merged: dict[int, dict] = {}
            for meth in fishing:
                for mon in meth["mons"]:
                    x = merged.setdefault(mon["species"], {**mon, "chance": 0, "rods": []})
                    x["chance"] += mon["chance"] / len(fishing)
                    x["min"], x["max"] = min(x["min"], mon["min"]), max(x["max"], mon["max"])
                    x["rods"].append({"label": meth["label"], "chance": mon["chance"],
                                      "min": mon["min"], "max": mon["max"]})
            mons = sorted(merged.values(), key=lambda x: -x["chance"])
            plan.append(("fishing", shore or water, {"label": "Fishing", "mons": mons}, 120))

        out, taken = [], set()
        for group, cells, meth, density in plan:
            cells = [c for c in cells if c not in taken]
            if not cells:
                continue
            rng = random.Random(f"{key}/{group}")
            n = max(1, min(24, len(cells) // density))
            mons = cls._allocate(meth["mons"], n)
            rng.shuffle(mons)
            for (x, y), mon in zip(cls._pick(cells, len(mons), rng), mons):
                taken.add((x, y))
                spawn = {"x": x, "y": y, "species": mon["species"], "name": mon["name"],
                         "min": mon["min"], "max": mon["max"],
                         "chance": round(mon["chance"], 1), "method": group,
                         "label": meth["label"]}
                if "rods" in mon:
                    spawn["rods"] = mon["rods"]
                out.append(spawn)
        return out
