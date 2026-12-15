"""Fly destinations: the heal location table, found by structure.

Each entry is 8 bytes {s8 map group, s8 map number, s16 x, s16 y, pad}: the spot outside a
Pokémon Center you fly to. The table is the longest run of entries on distinct maps with
positions inside them; the first entry is a town. It ends at the first indoor map (the table
after it lists the Pokémon Center interiors).
"""
from __future__ import annotations

import struct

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
