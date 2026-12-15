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

ENTRY = 8
OUTDOOR_TYPES = {1, 2, 3}  # town, city, route


def find_fly_spots(rom: Rom) -> list[dict]:
    d = bytes(rom.data)
    keys = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        keys[(g, n)] = (k, m)
    best: list[dict] = []
    for o in range(0, len(d) - ENTRY * 8, 2):
        first = keys.get((d[o], d[o + 1]))
        if first is None or first[1].map_type not in OUTDOOR_TYPES:
            continue
        run, seen = [], set()
        while True:
            p = o + ENTRY * len(run)
            hit = keys.get((d[p], d[p + 1]))
            if hit is None or hit[0] in seen or hit[1].map_type not in OUTDOOR_TYPES:
                break
            x, y = struct.unpack_from("<hh", d, p + 2)
            if not (0 <= x < hit[1].width and 0 <= y < hit[1].height):
                break
            seen.add(hit[0])
            run.append({"map": hit[0], "name": hit[1].name, "x": x, "y": y})
        if len(run) > len(best):
            best = run
    return best if len(best) >= 5 else []


ROAMER_ROW = 7  # a route, then the routes next to it, padded with 0xFF
# Which legendary roams is decided in code by your starter (FireRed/LeafGreen):
# roamer species -> the starter species that picks it.
ROAMER_FOR_STARTER = {243: 7, 244: 1, 245: 4}  # Raikou: Squirtle, Entei: Bulbasaur, Suicune: Charmander


def find_roamer_routes(rom: Rom) -> list[str]:
    """Map keys of the routes a roaming legendary moves between (the first column of the
    roamer location table: rows of a route and its neighbours, ending with a row of 0xFF)."""
    d = bytes(rom.data)
    routes: dict[tuple[int, int], str] = {}
    for k, m in rom.maps.items():
        g, n = (int(p) for p in k.split("."))
        if m.map_type == 3:  # route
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
        cand = np.flatnonzero(window[:-1] & is_route[:len(window) - 1] & is_route[1:len(window)])
        for o in cand.tolist():
            n = 0
            while row_ok(d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)], group):
                n += 1
            if n > len(best) and d[o + ROAMER_ROW * n:o + ROAMER_ROW * (n + 1)] == b"\xff" * ROAMER_ROW:
                best = [routes[(group, d[o + ROAMER_ROW * i])] for i in range(n)]
    return best if len(best) >= 5 else []
