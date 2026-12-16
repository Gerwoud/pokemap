"""Fly destinations: the heal location table, found by structure.

Each entry is 8 bytes {s8 map group, s8 map number, s16 x, s16 y, pad}: the spot outside a
Pokémon Center you fly to. The table is the longest run of entries on distinct maps with
positions inside them; the first entry is a town. It ends at the first indoor map (the table
after it lists the Pokémon Center interiors).
"""
from __future__ import annotations

import struct

import numpy as np

from rom import Rom

ENTRIES = (8, 6)  # FRLG pads entries to 8 bytes, RSE packs them in 6
OUTDOOR_TYPES = {1, 2, 3}  # town, city, route


def find_fly_spots(rom: Rom) -> list[dict]:
    best: list[dict] = []
    for size in ENTRIES:
        found = _fly_spots(rom, size)
        if len(found) > len(best):
            best = found
    return best


def _fly_spots(rom: Rom, ENTRY: int) -> list[dict]:
    d = bytes(rom.data)
    keys = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        keys[(g, n)] = (k, m)
    # Prefilter: an outdoor map's group and number, and another one at the next entry.
    # The position must be inside the map, and the second entry must be a different spot.
    outdoor = np.zeros((256, 256), dtype=bool)
    width = np.zeros((256, 256), dtype=np.int32)
    height = np.zeros((256, 256), dtype=np.int32)
    for (g, n), (_k, m) in keys.items():
        if m.map_type in OUTDOOR_TYPES and g < 256 and n < 256:
            outdoor[g, n] = True
            width[g, n], height[g, n] = m.width, m.height
    arr = np.frombuffer(d, dtype=np.uint8)
    n_ok = len(arr) - ENTRY * 8
    starts = np.arange(0, n_ok, 2)
    g0, n0 = arr[starts], arr[starts + 1]
    x0 = arr[starts + 2].astype(np.int32) | (arr[starts + 3].astype(np.int32) << 8)
    y0 = arr[starts + 4].astype(np.int32) | (arr[starts + 5].astype(np.int32) << 8)
    same = np.ones(len(starts), dtype=bool)
    for k in range(6):
        same &= arr[starts + k] == arr[starts + ENTRY + k]
    hit = (outdoor[g0, n0] & (x0 < width[g0, n0]) & (y0 < height[g0, n0])
           & outdoor[arr[starts + ENTRY], arr[starts + ENTRY + 1]] & ~same)
    best: list[dict] = []
    for o in starts[hit].tolist():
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
    best: list[str] = []
    for width in ROAMER_ROWS:
        found = _roamer_routes(rom, width)
        if len(found) > len(best):
            best = found
    return best


def _roamer_routes(rom: Rom, ROAMER_ROW: int) -> list[str]:
    """Map keys of the routes a roaming legendary moves between (the first column of the
    roamer location table: rows of a route and its neighbours, ending with a row of 0xFF)."""
    d = bytes(rom.data)
    routes: dict[tuple[int, int], str] = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        if m.map_type in (3, 6):  # route, or ocean route (RSE)
            routes[(g, n)] = k
    groups = {g for g, _ in routes}

    def row_ok(row: bytes, group: int) -> bool:
        vals = [b for b in row if b != 0xFF]
        k = len(vals)
        return (k >= 2 and all((group, b) in routes for b in vals) and len(set(vals)) == k
                and all(b == 0xFF for b in row[k:]))

    arr = np.frombuffer(d, dtype=np.uint8)
    best: list[str] = []
    for group in groups:
        nums = np.array(sorted(n for g, n in routes if g == group), dtype=np.uint8)
        is_route = np.isin(arr, nums)
        ok = is_route | (arr == 0xFF)
        # Rows start with two routes and hold only routes or padding.
        window = np.convolve(ok.astype(np.int8), np.ones(ROAMER_ROW, dtype=np.int8), "valid") == ROAMER_ROW
        # ... and so does the row after it.
        two = window[:-ROAMER_ROW] & window[ROAMER_ROW:]
        # A row's first two routes differ, and so do the first routes of two rows.
        n = len(two)
        cand = np.flatnonzero(two & is_route[:n] & is_route[1:n + 1] & is_route[ROAMER_ROW:n + ROAMER_ROW]
                              & (arr[:n] != arr[1:n + 1]) & (arr[:n] != arr[ROAMER_ROW:n + ROAMER_ROW]))
        for o in cand.tolist():
            n = 0
            while row_ok(d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)], group):
                n += 1
            if n > len(best) and d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)] == b"\xff" * ROAMER_ROW:
                best = [routes[(group, d[o + ROAMER_ROW * i])] for i in range(n)]
    return best if len(best) >= 5 else []
