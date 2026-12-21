"""Fly destinations: the heal location table, found by structure.

Each entry is 8 bytes {s8 map group, s8 map number, s16 x, s16 y, pad}: the spot outside a
Pokémon Center you fly to. The table is the longest run of entries on distinct maps with
positions inside them; the first entry is a town. It ends at the first indoor map (the table
after it lists the Pokémon Center interiors).
"""
from __future__ import annotations

import struct

import numpy as np

from gba.rom import Rom

ENTRIES = (8, 6)  # FRLG pads entries to 8 bytes, RSE packs them in 6
OUTDOOR_TYPES = {1, 2, 3}  # town, city, route


def find_fly_spots(rom: Rom) -> list[dict]:
    keys = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        keys[(g, n)] = (k, m)
    # Prefilter: an outdoor map's group and number, and another one at the next entry.
    # The position must be inside the map, and the second entry must be a different spot.
    # Entries are 2-byte aligned, so group and number are looked up as one u16 (number high).
    outdoor = np.zeros(65536, dtype=bool)
    width = np.zeros(65536, dtype=np.int32)
    height = np.zeros(65536, dtype=np.int32)
    for (g, n), (_k, m) in keys.items():
        if m.map_type in OUTDOOR_TYPES and g < 256 and n < 256:
            outdoor[g | n << 8] = True
            width[g | n << 8], height[g | n << 8] = m.width, m.height
    town = outdoor[np.frombuffer(rom.data, dtype="<u2", count=rom.size // 2)]
    best: list[dict] = []
    for size in ENTRIES:
        found = _fly_spots(rom, size, keys, town, width, height)
        if len(found) > len(best):
            best = found
    return best


def _fly_spots(rom: Rom, ENTRY: int, keys: dict, town: np.ndarray, width: np.ndarray, height: np.ndarray) -> list[dict]:
    d = rom.data
    arr = np.frombuffer(d, dtype="<u2", count=len(d) // 2)
    step = ENTRY // 2
    differs = arr[:-step] != arr[step:]
    at = np.flatnonzero(town[:-step - 2] & town[step:-2] & (differs[:-2] | differs[1:-1] | differs[2:]))
    at = at[at * 2 < len(d) - ENTRY * 8]
    for k in (2, 3, 4):  # at least 5 entries (see the return below)
        at = at[town[at + step * k]]
    key = arr[at]
    hit = (arr[at + 1] < width[key]) & (arr[at + 2] < height[key])
    best: list[dict] = []
    for o in (at[hit] * 2).tolist():
        run, seen = [], set()
        while True:
            p = o + ENTRY * len(run)
            hit = keys.get((d[p], d[p + 1]))
            if hit is None or hit[1].map_type not in OUTDOOR_TYPES:
                break
            # A map only repeats right after itself, as a pair, and rarely (Emerald: outside
            # Brendan's and May's houses, Ever Grande City and its Pokémon League).
            if hit[0] in seen:
                repeats = sum(1 for a, b in zip(run, run[1:]) if a["map"] == b["map"])
                if run[-1]["map"] != hit[0] or repeats >= 2 or (len(run) > 1 and run[-2]["map"] == hit[0]):
                    break
            x, y = struct.unpack_from("<hh", d, p + 2)
            if not (0 <= x < hit[1].width and 0 <= y < hit[1].height):
                break
            if run and run[-1]["map"] == hit[0] and (run[-1]["x"], run[-1]["y"]) == (x, y):
                break
            seen.add(hit[0])
            run.append({"map": hit[0], "name": hit[1].name, "x": x, "y": y})
        if len(run) > len(best):
            best = run
    return best if len(best) >= 5 else []


ROAMER_ROWS = (7, 6)  # a route, then the routes next to it, padded with 0xFF (FRLG 7, RSE 6)
# Which legendary roams is decided in code, so it's listed here per game.
# FireRed/LeafGreen: your starter picks it (Raikou: Squirtle, Entei: Bulbasaur, Suicune: Charmander).
ROAMER_FOR_STARTER = {243: 7, 244: 1, 245: 4}
LATIAS, LATIOS = 407, 408  # internal species numbers


def roamer_notes(rom: Rom, species_names: dict[int, str]) -> tuple[dict[int, str], int]:
    """({roaming species: when it's the one that roams}, its level) for this game."""
    code = rom.code[:3]
    if rom.frlg:
        return {sp: f"if you picked {species_names.get(st, '#' + str(st))}" for sp, st in ROAMER_FOR_STARTER.items()}, 50
    if code == "BPE":  # Emerald: the colour you tell your mom you saw on TV
        return {LATIAS: "if you told your mom the Pokémon on TV was red",
                LATIOS: "if you told your mom the Pokémon on TV was blue"}, 40
    return ({LATIOS: "in Ruby"} if code == "AXV" else {LATIAS: "in Sapphire"}), 40


def find_roamer_routes(rom: Rom) -> list[str]:
    """Map keys of the routes a roaming legendary moves between (the first column of the
    roamer location table: rows of a route and its neighbours, ending with a row of 0xFF)."""
    routes: dict[tuple[int, int], str] = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        if m.map_type in (3, 6):  # route, or ocean route (RSE)
            routes[(g, n)] = k
    # Per map group: which byte values are routes, and which bytes of the ROM hold one, with a
    # different one right after it.
    arr = np.frombuffer(rom.data, dtype=np.uint8)
    starts = {}
    for group in {g for g, _ in routes}:
        route = np.zeros(256, dtype=bool)
        route[[n for g, n in routes if g == group]] = True
        is_route = route[arr]
        starts[group] = route, np.flatnonzero(is_route[:-1] & is_route[1:] & (arr[:-1] != arr[1:]))
    best: list[str] = []
    for width in ROAMER_ROWS:
        found = _roamer_routes(rom, width, routes, starts)
        if len(found) > len(best):
            best = found
    return best


def _roamer_routes(rom: Rom, ROAMER_ROW: int, routes: dict[tuple[int, int], str], starts: dict) -> list[str]:
    d = rom.data

    def row_ok(row: bytes, group: int) -> bool:
        vals = [b for b in row if b != 0xFF]
        k = len(vals)
        return (k >= 2 and all((group, b) in routes for b in vals) and len(set(vals)) == k
                and all(b == 0xFF for b in row[k:]))

    arr = np.frombuffer(d, dtype=np.uint8)
    best: list[str] = []
    for group, (route, cand) in starts.items():
        # Rows start with two different routes, and the next row with another one.
        cand = cand[cand <= len(arr) - ROAMER_ROW * 2]
        after = arr[cand + ROAMER_ROW]
        cand = cand[route[after] & (after != arr[cand])]
        # Both rows hold only routes or padding.
        pad = route.copy()
        pad[0xFF] = True
        for k in range(ROAMER_ROW * 2):
            cand = cand[pad[arr[cand + k]]]
        for o in cand.tolist():
            n = 0
            while row_ok(d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)], group):
                n += 1
            if n > len(best) and d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)] == b"\xff" * ROAMER_ROW:
                best = [routes[(group, d[o + ROAMER_ROW * i])] for i in range(n)]
    return best if len(best) >= 5 else []
