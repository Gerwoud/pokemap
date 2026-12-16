"""Wild encounters, species names and menu icons from the DS games (HeartGold/SoulSilver so far).

Gives the same JSON as the GBA reader in encounters.py, so the frontend draws the tables and
the Pokémon on the map the same way.
"""
from __future__ import annotations
import struct

import numpy as np

from encounters import Encounters, _pretty
from gen4 import CHUNK, Gen4, decode_msgs

GRASS_RATES = [20, 20, 10, 10, 10, 10, 5, 5, 4, 4, 1, 1]
SURF_RATES = [60, 30, 5, 4, 1]
ROD_RATES = [40, 40, 15, 4, 1]
ROCK_RATES = [90, 10]

# Tile behaviours (low byte of a tile's permission word)
TALL_GRASS = {0x02, 0x03}
WATER = {0x10, 0x11, 0x12, 0x15, 0x16, 0x17, 0x19}
CAVE_FLOOR = 0x08
BLOCKED = 0x8000

# Per game: encounter archive, species name text (archive, file), icon archive
# Both versions carry both encounter archives: a/0/3/7 is HeartGold's, a/1/3/6 SoulSilver's.
_HGSS = {"species": ("a/0/2/7", 237), "icons": "a/0/2/0", "layout": "hgss"}
PROFILES = {"IPKE": {**_HGSS, "wild": "a/0/3/7"}, "IPGE": {**_HGSS, "wild": "a/1/3/6"}}

ICON_FIRST = 7  # icon archive: palette and animation files come first
ICON_PAL_PATTERN = bytes([0, 1, 1, 1, 0, 0, 0, 0, 2, 2])  # palettes of #0 (none), Bulbasaur, ...


def _species_name(raw: str) -> str:
    return _pretty(raw) if raw and raw.strip("-") else ""


class DsEncounters:
    def __init__(self, maps: Gen4):
        pf = PROFILES.get(maps.rom.code)
        if pf is None:
            raise ValueError(f"no encounter data for {maps.rom.code} yet")
        self.maps, self.rom, self.profile = maps, maps.rom, pf
        arc, idx = pf["species"]
        raw = decode_msgs(self.rom.narc(arc)[idx])
        self.species_names = {sp: n for sp, r in enumerate(raw) if (n := _species_name(r))}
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
        at = a9.find(ICON_PAL_PATTERN)
        n = len(self.icons) - ICON_FIRST
        self.icon_pal = a9[at:at + n] if at >= 0 else bytes(n)

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """Menu icon as RGBA: 32x32 for one frame, 32x64 (two stacked frames) for frames=2."""
        i = ICON_FIRST + species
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
        return self.species_names.get(sp, f"#{sp}")

    def _merge(self, slots: list[tuple[int, int, int]], rates: list[int]) -> list[dict]:
        """(min, max, species) per slot -> one entry per species with its summed chance."""
        merged: dict[int, dict] = {}
        for (lo, hi, sp), pct in zip(slots, rates):
            if not sp:
                continue
            e = merged.setdefault(sp, {"species": sp, "name": self._name(sp), "min": lo, "max": hi,
                                       "chance": 0, "slots": []})
            e["min"], e["max"] = min(e["min"], lo), max(e["max"], hi)
            e["chance"] += pct
            e["slots"].append([min(lo, hi), max(lo, hi), pct])
        return sorted(merged.values(), key=lambda e: (-e["chance"], e["species"]))

    def _hgss(self, d: bytes) -> list[dict]:
        rates = d[:6]
        levels = d[8:20]
        times = [struct.unpack_from("<12H", d, o) for o in (20, 44, 68)]  # morning, day, night
        radio = struct.unpack_from("<4H", d, 92)  # Hoenn Sound x2, Sinnoh Sound x2
        methods = []

        def add(method, label, rate, mons, note=None):
            if mons:
                m = {"method": method, "label": label, "rate": rate, "mons": mons}
                if note:
                    m["note"] = note
                methods.append(m)

        if rates[0]:
            grass = lambda sps: self._merge([(lv, lv, sp) for lv, sp in zip(levels, sps)], GRASS_RATES)
            morning, day, night = times
            if morning == day == night:
                add("land", "Grass / cave", rates[0], grass(day))
            elif morning == day:
                add("land", "Grass / cave · morning & day", rates[0], grass(day))
                add("land", "Grass / cave · night", rates[0], grass(night))
            else:
                add("land", "Grass / cave · day", rates[0], grass(day))
                add("land", "Grass / cave · morning", rates[0], grass(morning))
                add("land", "Grass / cave · night", rates[0], grass(night))
            # The radio's Hoenn and Sinnoh Sound swap two 10% grass slots for these.
            for label, pair in (("Hoenn Sound (radio)", radio[:2]), ("Sinnoh Sound (radio)", radio[2:])):
                lv = (levels[2], levels[2], levels[3], levels[3])
                add("land", label, rates[0], self._merge([(lv[0], lv[1], pair[0]), (lv[2], lv[3], pair[1])], [10, 10]),
                    "Replaces two 10% grass slots while the radio plays it")
        o = 100
        groups = [("water", "Surfing", SURF_RATES, 1), ("rock_smash", "Rock Smash", ROCK_RATES, 2),
                  ("old_rod", "Old Rod", ROD_RATES, 3), ("good_rod", "Good Rod", ROD_RATES, 4),
                  ("super_rod", "Super Rod", ROD_RATES, 5)]
        for method, label, slot_rates, ri in groups:
            slots = [struct.unpack_from("<BBH", d, o + 4 * k) for k in range(len(slot_rates))]
            o += 4 * len(slot_rates)
            if rates[ri]:
                add(method, label, rates[ri], self._merge(slots, slot_rates))
        return methods

    def _load_wild(self):
        arc = self.rom.narc(self.profile["wild"])
        placed = {p.map.header: p.map.key for w in self.maps.worlds for p in w.placed}
        for hid, h in enumerate(self.maps.headers):
            wid, key = h["wild"], placed.get(hid)
            if key is None or wid == 0xFF or wid >= len(arc) or key in self.by_map:
                continue
            methods = self._hgss(arc[wid])
            if methods:
                self.by_map[key] = {"methods": methods}

    def to_json(self) -> dict:
        used = sorted({m["species"] for e in self.by_map.values() for meth in e["methods"] for m in meth["mons"]})
        return {"maps": self.by_map, "species": {sp: self._name(sp) for sp in used}}

    # ---------- Pokémon drawn on the map ----------
    def masks(self, world, placed) -> dict[str, np.ndarray]:
        """(h, w) bool arrays of where each kind of encounter happens on a placed map:
        land (tall grass, or open floor in caves), water, and fishing (water by the shore)."""
        key = placed.map.key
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
            ground = np.pad(walkable & ~water, 1, constant_values=False)
            near = ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:]
            shore = water & near
            self._masks[key] = {"land": land, "water": water, "fishing": shore if shore.any() else water}
        return self._masks[key]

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
        return Encounters.place_spawns(placed.map.key, e, cells(mk["land"]), cells(mk["water"]),
                                       cells(mk["fishing"]))


def open_encounters(maps: Gen4) -> DsEncounters | None:
    if maps.rom.code not in PROFILES:
        return None
    try:
        return DsEncounters(maps)
    except Exception as ex:  # keep the map viewer working without encounter data
        print(f"Encounter data unavailable for {maps.rom.code}: {ex}")
        return None
