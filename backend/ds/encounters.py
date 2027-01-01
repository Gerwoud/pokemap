"""Wild encounters, species names and menu icons from the DS games (Platinum, HeartGold,
SoulSilver, Black, White).

Gives the same JSON as the GBA reader in gba/data/encounters.py, so the frontend draws the tables and
the Pokémon on the map the same way.
"""
from __future__ import annotations
import re
import struct

import numpy as np

from common.names import title_name as _pretty
from common.spawns import place_spawns
from ds.maps import CHUNK, Gen4
from ds.text4 import decode_msgs
from ds.text5 import decode_msgs5

GRASS_RATES = [20, 20, 10, 10, 10, 10, 5, 5, 4, 4, 1, 1]
SURF_RATES = [60, 30, 5, 4, 1]
ROD_RATES = [40, 40, 15, 4, 1]
ROCK_RATES = [90, 10]
PT_SURF_RATES = [60, 30, 5, 4, 1]
PT_OLD_ROD_RATES = [60, 30, 5, 4, 1]
PT_ROD_RATES = [40, 40, 15, 4, 1]

# Black/White: rates of the tables in a file, in order, with the number of slots
BW_TABLES = [("land", "Grass", GRASS_RATES), ("dark", "Dark grass", GRASS_RATES), ("shaking", "", GRASS_RATES),
             ("water", "Surfing", SURF_RATES), ("ripple", "Surfing · rippling water", SURF_RATES),
             ("super_rod", "Super Rod", ROD_RATES), ("fish_ripple", "Super Rod · rippling water", ROD_RATES)]
BW_NOTES = {"dark": "Two wild Pokémon can appear at once here",
            "ripple": "Only on the rippling spot that sometimes appears on the water",
            "fish_ripple": "Only when you fish in the rippling spot that sometimes appears on the water"}
BW_SEASON_SIZE = 232
SEASONS = ("spring", "summer", "autumn", "winter")
FORM_SHIFT = 11  # species words: number in the low 11 bits, form above
FORMS = {(550, 0): "Basculin (red stripe)", (550, 1): "Basculin (blue stripe)"}
SEASON_FORMS = {585, 586}  # Deerling and Sawsbuck: the form is just the season's coat
# Black/White tile flags and the behaviours of dark grass (plain, tall reeds, in Route 10)
BW_BLOCKED, BW_WATER, BW_WILD, BW_GRASS = 0x01, 0x02, 0x04, 0x20
DARK_GRASS = [6, 9, 34]

# Tile behaviours (low byte of a tile's permission word)
TALL_GRASS = {0x02, 0x03}
WATER = {0x10, 0x11, 0x12, 0x15, 0x16, 0x17, 0x19}
CAVE_FLOOR = 0x08
BLOCKED = 0x8000

# Per game: encounter archive, species name text (archive, file), icon archive
# Both versions carry both encounter archives: a/0/3/7 is HeartGold's, a/1/3/6 SoulSilver's.
_HGSS = {"species": ("a/0/2/7", 237), "icons": "a/0/2/0", "layout": "hgss"}
PROFILES = {"IPKE": {**_HGSS, "wild": "a/0/3/7"}, "IPGE": {**_HGSS, "wild": "a/1/3/6"},
            "CPUE": {"species": ("msgdata/pl_msg.narc", 412), "icons": "poketool/icongra/pl_poke_icon.narc",
                     "wild": "fielddata/encountdata/pl_enc_data.narc", "layout": "pt"}}
PROFILES["IRBO"] = PROFILES["IRAO"] = {"species": ("a/0/0/2", 70), "icons": "a/0/0/7", "wild": "a/1/2/6", "layout": "bw"}

ICON_FIRST = 7  # icon archive: palette and animation files come first
ICON_PAL_PATTERN = bytes([0, 1, 1, 1, 0, 0, 0, 0, 2, 2])  # palettes of #0 (none), Bulbasaur, ...
ICON_PAL_PATTERN5 = bytes(b * 0x11 for b in ICON_PAL_PATTERN)  # Black/White: one for each gender


def _species_name(raw: str) -> str:
    return _pretty(raw) if raw and raw.strip("-") else ""


class DsEncounters:
    def __init__(self, maps: Gen4):
        pf = PROFILES.get(maps.rom.code)
        if pf is None:
            raise ValueError(f"no encounter data for {maps.rom.code} yet")
        self.maps, self.rom, self.profile = maps, maps.rom, pf
        arc, idx = pf["species"]
        self.gen5 = pf["layout"] == "bw"
        raw = self.rom.narc(arc)[idx]
        if self.gen5:
            self.species_names = dict(list(enumerate(decode_msgs5(raw)))[1:650])
        else:
            self.species_names = {sp: n for sp, r in enumerate(decode_msgs(raw)) if (n := _species_name(r))}
        self._load_icons()
        self.by_map: dict[str, dict] = {}
        self._masks: dict[str, dict] = {}
        self.chunk_img = None  # (world, cx, cy) -> RGBA of a rendered grid cell, set by the server
        self._load_wild()

    # ---------- icons ----------
    def _load_icons(self):
        self.icons = self.rom.narc(self.profile["icons"])
        pal = self.icons[0]  # NCLR: TTLP section at 0x10, colours from +0x18
        raw = np.frombuffer(pal, dtype="<u2", offset=0x28, count=(len(pal) - 0x28) // 2).astype(np.uint32)
        rgb = np.stack([raw & 0x1F, (raw >> 5) & 0x1F, (raw >> 10) & 0x1F], -1)
        self.icon_colors = ((rgb * 255 + 15) // 31).astype(np.uint8)
        a9 = self.rom.arm9()
        at = a9.find(ICON_PAL_PATTERN5 if self.gen5 else ICON_PAL_PATTERN)
        n = (len(self.icons) - ICON_FIRST) // (2 if self.gen5 else 1)
        self.icon_pal = bytes(b & 0xF for b in a9[at:at + n]) if at >= 0 else bytes(n)

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """Menu icon as RGBA: 32x32 for one frame, 32x64 (two stacked frames) for frames=2."""
        i = ICON_FIRST + species * (2 if self.gen5 else 1)  # Black/White: male, female (often empty)
        if not 0 < species < len(self.icon_pal) or i >= len(self.icons):
            return None
        d = self.icons[i]  # NCGR: RAHC section at 0x10, pixels from +0x20
        if d[:4] != b"RGCN":
            return None
        tiled = struct.unpack_from("<I", d, 0x10 + 0x14)[0] == 0
        b = np.frombuffer(d, dtype=np.uint8, offset=0x30, count=1024)
        pix = np.empty(2048, dtype=np.uint8)
        pix[0::2], pix[1::2] = b & 0xF, b >> 4
        img = pix.reshape(8, 4, 8, 8).transpose(0, 2, 1, 3).reshape(64, 32) if tiled else pix.reshape(64, 32)
        img = img[:32 * frames]
        pal = self.icon_colors[self.icon_pal[species] * 16:self.icon_pal[species] * 16 + 16]
        rgba = np.zeros((*img.shape, 4), dtype=np.uint8)
        rgba[..., :3] = pal[img]
        rgba[..., 3] = np.where(img == 0, 0, 255)
        return rgba

    # ---------- tables ----------
    def _name(self, sp: int) -> str:
        form, sp = sp >> FORM_SHIFT, sp & (1 << FORM_SHIFT) - 1
        if self.gen5 and (sp, form) in FORMS:
            return FORMS[sp, form]
        return self.species_names.get(sp, f"#{sp}")

    def _merge(self, slots: list[tuple[int, int, int]], rates: list[int]) -> list[dict]:
        """(min, max, species) per slot -> one entry per species with its summed chance."""
        merged: dict[int, dict] = {}
        for (lo, hi, sp), pct in zip(slots, rates):
            if not sp:
                continue
            e = merged.setdefault(sp, {"species": sp & (1 << FORM_SHIFT) - 1, "name": self._name(sp), "min": lo, "max": hi,
                                       "chance": 0, "slots": []})
            e["min"], e["max"] = min(e["min"], lo), max(e["max"], hi)
            e["chance"] += pct
            e["slots"].append([min(lo, hi), max(lo, hi), pct])
        return sorted(merged.values(), key=lambda e: (-e["chance"], e["species"]))

    @staticmethod
    def _add(methods, method, label, rate, mons, note=None):
        if mons:
            m = {"method": method, "label": label, "rate": rate, "mons": mons}
            if note:
                m["note"] = note
            methods.append(m)

    def _grass(self, methods, rate, levels, morning, day, night):
        """Grass tables, one per time of day where they differ."""
        grass = lambda sps: self._merge([(lv, lv, sp) for lv, sp in zip(levels, sps)], GRASS_RATES)
        if morning == day == night:
            self._add(methods, "land", "Grass", rate, grass(day))
        elif morning == day:
            self._add(methods, "land", "Grass · morning & day", rate, grass(day))
            self._add(methods, "land", "Grass · night", rate, grass(night))
        elif day == night:
            self._add(methods, "land", "Grass · day & night", rate, grass(day))
            self._add(methods, "land", "Grass · morning", rate, grass(morning))
        else:
            self._add(methods, "land", "Grass · day", rate, grass(day))
            self._add(methods, "land", "Grass · morning", rate, grass(morning))
            self._add(methods, "land", "Grass · night", rate, grass(night))

    def _swap(self, methods, rate, levels, base, label, slots, species, note):
        """Species that take over some grass slots (radio, swarm, Poké Radar, a GBA game in
        the DS slot), with those slots' odds and levels. Skipped when nothing changes."""
        if not any(species) or all(sp == base[i] for i, sp in zip(slots, species)):
            return
        self._add(methods, "land", label, rate,
                  self._merge([(levels[i], levels[i], sp) for i, sp in zip(slots, species)],
                              [GRASS_RATES[i] for i in slots]), note)

    def _hgss(self, d: bytes) -> list[dict]:
        rates = d[:6]
        levels = d[8:20]
        morning, day, night = (struct.unpack_from("<12H", d, o) for o in (20, 44, 68))
        radio = struct.unpack_from("<4H", d, 92)  # Hoenn Sound x2, Sinnoh Sound x2
        methods = []
        if rates[0]:
            self._grass(methods, rates[0], levels, morning, day, night)
            note = "Replaces two 10% grass slots while the radio plays it"
            self._swap(methods, rates[0], levels, day, "Hoenn Sound (radio)", (2, 3), radio[:2], note)
            self._swap(methods, rates[0], levels, day, "Sinnoh Sound (radio)", (2, 3), radio[2:], note)
        o = 100
        for method, label, slot_rates, ri in (("water", "Surfing", SURF_RATES, 1), ("rock_smash", "Rock Smash", ROCK_RATES, 2),
                                              ("old_rod", "Old Rod", ROD_RATES, 3), ("good_rod", "Good Rod", ROD_RATES, 4),
                                              ("super_rod", "Super Rod", ROD_RATES, 5)):
            slots = [struct.unpack_from("<BBH", d, o + 4 * k) for k in range(len(slot_rates))]
            o += 4 * len(slot_rates)
            if rates[ri]:
                self._add(methods, method, label, rates[ri], self._merge(slots, slot_rates))
        return methods

    def _pt(self, d: bytes) -> list[dict]:
        """Diamond/Pearl/Platinum layout: grass rate and 12 (level, species) u32 pairs, then
        u32 species that take over slots: swarm (0, 1), day and night (2, 3), Poké Radar
        (4, 5, 10, 11), and a GBA game in the DS's slot 2 (8, 9). Then surf, an unused table
        and the three rods: u32 rate and 5 slots of (max, min, pad, u32 species)."""
        rate = struct.unpack_from("<I", d, 0)[0]
        pairs = [struct.unpack_from("<II", d, 4 + 8 * k) for k in range(12)]
        levels = [lv for lv, _ in pairs]
        base = tuple(sp for _, sp in pairs)
        swarm, day2, night2 = (struct.unpack_from("<2I", d, o) for o in (100, 108, 116))
        radar = struct.unpack_from("<4I", d, 124)
        gba = [struct.unpack_from("<2I", d, 164 + 8 * k) for k in range(5)]
        methods = []
        if rate:
            with_pair = lambda pair: base[:2] + tuple(pair) + base[4:]
            self._grass(methods, rate, levels, base, with_pair(day2), with_pair(night2))
            self._swap(methods, rate, levels, base, "Swarm", (0, 1), swarm,
                       "Replaces the two 20% grass slots on the day the news reports a swarm here")
            self._swap(methods, rate, levels, base, "Poké Radar", (4, 5, 10, 11), radar,
                       "Replaces four grass slots while you use the Poké Radar")
            for game, pair in zip(("Ruby", "Sapphire", "Emerald", "FireRed", "LeafGreen"), gba):
                self._swap(methods, rate, levels, base, f"With {game} inserted", (8, 9), pair,
                           f"Replaces two 4% grass slots while Pokémon {game} is in the DS's GBA slot")
        o = 204
        for method, label, slot_rates in (("water", "Surfing", PT_SURF_RATES), (None, "", PT_SURF_RATES),
                                          ("old_rod", "Old Rod", PT_OLD_ROD_RATES), ("good_rod", "Good Rod", PT_ROD_RATES),
                                          ("super_rod", "Super Rod", PT_ROD_RATES)):
            r = struct.unpack_from("<I", d, o)[0]
            slots = []
            for k in range(5):
                hi, lo, _, sp = struct.unpack_from("<BBHI", d, o + 4 + 8 * k)
                slots.append((lo, hi, sp))
            o += 44
            if method and r:
                self._add(methods, method, label, r, self._merge(slots, slot_rates))
        return methods

    def _bw(self, d: bytes, bridge: bool, cave: bool) -> list[dict]:
        """Black/White layout: 8 rate bytes, then the slots (u16 species and form, u8 min, u8 max)
        of the seven BW_TABLES. Areas that change with the seasons have four of these in a row."""
        tables: dict[str, list] = {}  # method -> [(seasons, rate, mons)]
        n = len(d) // BW_SEASON_SIZE
        for s in range(n):
            o = s * BW_SEASON_SIZE
            rates = d[o:o + 7]
            o += 8
            for rate, (method, _label, slot_rates) in zip(rates, BW_TABLES):
                slots = []
                for k in range(len(slot_rates)):
                    sp, lo, hi = struct.unpack_from("<HBB", d, o + 4 * k)
                    base = sp & (1 << FORM_SHIFT) - 1
                    slots.append((lo, hi, base if base in SEASON_FORMS else sp))
                o += 4 * len(slot_rates)
                mons = self._merge(slots, slot_rates) if rate else []
                same = next((t for t in tables.setdefault(method, []) if t[1:] == (rate, mons)), None)
                if same:
                    same[0].append(s)
                else:
                    tables[method].append(([s], rate, mons))
        methods = []
        for method, label, _rates in BW_TABLES:
            note = BW_NOTES.get(method)
            if method == "land" and cave:
                label = "Cave"
            if method == "shaking":
                label, note = (("Flying shadows", "Only in the shadows that sometimes pass over the bridge; they can also drop a feather")
                               if bridge else
                               ("Dust clouds", "Only in the dust clouds that sometimes appear in caves; they can also hold an item")
                               if cave else ("Rustling grass", "Only in the patch of grass that sometimes rustles"))
            for seasons, rate, mons in tables[method]:
                when = "" if len(seasons) == n else " · " + ", ".join(SEASONS[s] for s in seasons[:-1]) + (" & " if seasons[1:] else "") + SEASONS[seasons[-1]]
                self._add(methods, method, label + when, rate, mons, note)
        return methods

    def _load_bw(self, arc, wid: int, world, placed) -> list[dict]:
        d = arc[wid]
        flags = [layer[..., 3] for _x, _y, cid in self.maps.map_cells(world, placed) for layer in self.maps.collision(cid)]
        wild = [f[(f & (BW_WILD | BW_WATER | BW_BLOCKED)) == BW_WILD] for f in flags]
        wild = np.concatenate(wild) if wild else np.zeros(0, dtype=np.uint16)
        # Cave floors have encounters everywhere but aren't grass.
        cave = len(wild) > 0 and (wild & 0x80 > 0).mean() > 0.5
        return self._bw(d, not d[0] and not d[1], cave)

    def _load_wild(self):
        arc = self.rom.narc(self.profile["wild"])
        placed = {p.map.header: (w, p) for w in self.maps.worlds for p in w.placed}
        for hid, h in enumerate(self.maps.headers):
            wid, at = h["wild"], placed.get(hid)
            if at is None or wid in (0xFF, 0xFFFF) or wid >= len(arc) or at[1].map.key in self.by_map:
                continue
            methods = self._methods(arc, wid, *at)
            if methods:
                self.by_map[at[1].map.key] = {"methods": methods}
        self._add_deeper(arc)

    def _methods(self, arc, wid: int, world, placed) -> list[dict]:
        if self.gen5:
            return self._load_bw(arc, wid, world, placed)
        methods = self._pt(arc[wid]) if self.profile["layout"] == "pt" else self._hgss(arc[wid])
        ground = self._ground(world, placed)
        for m in methods:
            if m["method"] == "land" and m["label"].startswith("Grass"):
                m["label"] = m["label"].replace("Grass", ground, 1)
        return methods

    def _add_deeper(self, arc):
        """Rooms that look the same share one map here. Most have the same Pokémon too (Relic
        Castle), but in Turnback Cave they get stronger the deeper you go: list those as well."""
        for w in self.maps.worlds:
            first = self.by_map.get(w.placed[0].map.key) if len(w.placed) == 1 and w.id != "w0" else None
            if not first:
                continue
            level = lambda methods: max(m["max"] for x in methods if x["method"] == "land" for m in x["mons"])
            tables = [first["methods"]]
            for hid, h in enumerate(self.maps.headers):
                if h["matrix"] == w.matrix.id and self.maps.world_of_header(hid) == w.id and h["wild"] not in (0xFF, 0xFFFF) and h["wild"] < len(arc):
                    methods = self._methods(arc, h["wild"], w, w.placed[0])
                    if any(x["method"] == "land" for x in methods) and level(methods) > max(map(level, tables)) + 2:
                        tables.append(methods)
            for k, methods in enumerate(tables[1:], 1):
                where = "deepest rooms" if k == len(tables) - 1 and k > 1 else "deeper rooms"
                first["methods"] = first["methods"] + [{**x, "label": f"{x['label']} · {where}"} for x in methods
                                                       if x["method"] == "land" and not re.match("Poké Radar|With ", x["label"])]

    def _ground(self, world, placed) -> str:
        """What you walk through to meet Pokémon: "Grass", or the floor of a "Cave" or "Inside"."""
        seen = set()
        for _cx, _cy, cid in self.maps.map_cells(world, placed):
            perm = self.maps.perm(cid)
            seen.update(np.unique(perm[(perm & BLOCKED) == 0] & 0xFF).tolist())
        # Forests and towers can use the cave floor's behaviour: their names tell them apart.
        name = placed.map.name
        if seen & set(TALL_GRASS) or world is self.maps.worlds[0] or re.search(r"Forest|Woods|Safari", name):
            return "Grass"
        return "Cave" if CAVE_FLOOR in seen and not re.search(r"Tower|Mansion|Chateau", name) else "Inside"

    def to_json(self) -> dict:
        used = sorted({m["species"] for e in self.by_map.values() for meth in e["methods"] for m in meth["mons"]})
        return {"maps": self.by_map, "species": {sp: self._name(sp) for sp in used}}

    # ---------- Pokémon drawn on the map ----------
    def masks(self, world, placed) -> dict[str, np.ndarray]:
        """(h, w) bool arrays of where each kind of encounter happens on a placed map:
        land (tall grass, or open floor in caves), dark (Black/White's dark grass), shaking
        (both), water, and fishing (water by the shore)."""
        key = placed.map.key
        if key not in self._masks and self.gen5:
            self._masks[key] = self._masks_bw(world, placed)
        if key not in self._masks:
            h, w = placed.map.height, placed.map.width
            perm = np.full((h, w), BLOCKED, dtype=np.uint16)
            for cx, cy, cid in self.maps.map_cells(world, placed):
                x0, y0 = cx * CHUNK - placed.x, cy * CHUNK - placed.y
                perm[y0:y0 + CHUNK, x0:x0 + CHUNK] = self.maps.perm(cid)
            walkable = (perm & BLOCKED) == 0
            beh = perm & 0xFF
            water = np.isin(beh, list(WATER)) & walkable
            land = np.isin(beh, list(TALL_GRASS)) & walkable
            if not land.any():  # caves: their floor, else any open ground that is drawn
                land = walkable & (beh == CAVE_FLOOR)
            if not land.any():
                land = walkable & ~water & (beh == 0) & self._drawn(world, placed)
            self._masks[key] = {"land": land, "water": water, "fishing": self._shore(water, walkable & ~water)}
        return self._masks[key]

    @staticmethod
    def _shore(water: np.ndarray, ground: np.ndarray) -> np.ndarray:
        """Water tiles next to walkable ground, or all water when there are none."""
        g = np.pad(ground, 1, constant_values=False)
        shore = water & (g[:-2, 1:-1] | g[2:, 1:-1] | g[1:-1, :-2] | g[1:-1, 2:])
        return shore if shore.any() else water

    def _masks_bw(self, world, placed) -> dict[str, np.ndarray]:
        """Black/White flag the tiles with encounters. Bridges put a second layer over a tile."""
        shape = placed.map.height, placed.map.width
        land, dark, water, ground = (np.zeros(shape, dtype=bool) for _ in range(4))
        for cx, cy, cid in self.maps.map_cells(world, placed):
            y0, x0 = cy * CHUNK - placed.y, cx * CHUNK - placed.x
            at = np.s_[y0:y0 + CHUNK, x0:x0 + CHUNK]
            for layer in self.maps.collision(cid):
                beh, flags = layer[..., 2], layer[..., 3]
                free, wet = flags & BW_BLOCKED == 0, flags & BW_WATER > 0
                wild = free & (flags & BW_WILD > 0)
                is_dark = np.isin(beh, DARK_GRASS)
                land[at] |= wild & ~wet & ~is_dark
                dark[at] |= wild & ~wet & is_dark
                water[at] |= wild & wet
                ground[at] |= free & ~wet
        return {"land": land, "dark": dark, "shaking": land | dark, "water": water,
                "fishing": self._shore(water, ground)}

    def _drawn(self, world, placed) -> np.ndarray:
        """(h, w) bool: tiles with map graphics under their middle. Cave chunks mark the empty
        space around the cave as open floor too."""
        h, w = placed.map.height, placed.map.width
        out = np.zeros((h, w), dtype=bool)
        if self.chunk_img is None:
            return ~out
        for cx, cy, _cid in self.maps.map_cells(world, placed):
            img = self.chunk_img(world, cx, cy)
            if img is None:
                continue
            x0, y0 = cx * CHUNK - placed.x, cy * CHUNK - placed.y
            mid = img[8::16, 8::16]  # one pixel per tile
            out[y0:y0 + CHUNK, x0:x0 + CHUNK] = (mid[..., 3] > 0) & (mid[..., :3].max(-1) > 40)
        return out

    def spawns(self, world, placed) -> list[dict]:
        """Spawns for one placed map, in the map's own tile coordinates."""
        e = self.by_map.get(placed.map.key)
        if not e:
            return []
        mk = self.masks(world, placed)
        cells = lambda mask: [(int(x), int(y)) for y, x in zip(*np.nonzero(mask))]
        return place_spawns(placed.map.key, e, cells(mk["land"]), cells(mk["water"]),
                                       cells(mk["fishing"]), cells(mk["dark"]) if "dark" in mk else [])


def open_encounters(maps: Gen4) -> DsEncounters | None:
    if maps.rom.code not in PROFILES:
        return None
    try:
        return DsEncounters(maps)
    except Exception as ex:  # keep the map viewer working without encounter data
        print(f"Encounter data unavailable for {maps.rom.code}: {ex}")
        return None
