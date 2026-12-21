"""Weather that covers only part of a map (Emerald: ash on Route 113, the Route 111 desert
sandstorm, rain on Routes 119 and 120).

The map header has one weather for the whole map; these change as you walk, through trigger
tiles (coord events). A weather trigger has no script and the weather in its variable field;
others run a script that does `setweather`. The weather you walk into stays until the next
trigger, so each weather's area is a flood fill from its trigger tiles over walkable ground
that stops at the other triggers.
"""
from __future__ import annotations

import struct
from collections import deque

import numpy as np

from gba.rom import MapInfo, Rom
from gba.scripts import ScriptWalker

COORD_SIZE = 16
# COORD_EVENT_WEATHER_* -> WEATHER_* (the trigger values are their own list)
COORD_WEATHER = {1: 1, 2: 2, 3: 3, 4: 4, 5: 5, 6: 6, 7: 9, 8: 7, 9: 8, 10: 11, 20: 3, 21: 2}
CLEAR = {0, 1, 2}  # none, sunny with clouds, sunny: nothing to draw


def weather_areas(rom: Rom, walker: ScriptWalker, m: MapInfo) -> dict[int, list[list[int]]]:
    """{weather: [[x, y, run length], ...]} row runs of the tiles each weather covers."""
    d = rom.data
    ev = rom.ptr(m.header_offset + 4)
    coords = rom.ptr(ev + 12) if ev is not None else None
    if coords is None or d[ev + 2] >= 128:
        return {}
    triggers: dict[tuple[int, int], int] = {}
    for i in range(d[ev + 2]):
        o = coords + i * COORD_SIZE
        x, y = struct.unpack_from("<hh", d, o)
        var, script = rom.u16(o + 6), rom.ptr(o + 12)
        if not (0 <= x < m.width and 0 <= y < m.height):
            continue
        if script is None and var in COORD_WEATHER:
            triggers[(x, y)] = COORD_WEATHER[var]
        elif script is not None:
            w = next((f["weather"] for f in walker.walk(script) if f["kind"] == "weather"), None)
            if w is not None:
                triggers[(x, y)] = w
    if not triggers or all(w in CLEAR for w in triggers.values()):
        return {}
    blocks = np.frombuffer(d, dtype="<u2", count=m.width * m.height, offset=m.blocks_ptr).reshape(m.height, m.width)
    walkable = ((blocks >> 10) & 3) == 0
    out: dict[int, list[list[int]]] = {}
    for w in set(triggers.values()) - CLEAR:
        mask = np.zeros((m.height, m.width), dtype=bool)
        todo = deque(xy for xy, tw in triggers.items() if tw == w)
        for x, y in todo:
            mask[y, x] = True
        while todo:
            x, y = todo.popleft()
            for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if (0 <= nx < m.width and 0 <= ny < m.height and not mask[ny, nx]
                        and walkable[ny, nx] and (nx, ny) not in triggers):
                    mask[ny, nx] = True
                    todo.append((nx, ny))
        # Fill in the trees and rocks inside the area, so it reads as one region.
        mask = _close(mask, walkable)
        runs = []
        for y in range(m.height):
            row = mask[y]
            x = 0
            while x < m.width:
                if row[x]:
                    start = x
                    while x < m.width and row[x]:
                        x += 1
                    runs.append([start, y, x - start])
                else:
                    x += 1
        if runs:
            out[w] = runs
    return out


def _close(mask: np.ndarray, walkable: np.ndarray) -> np.ndarray:
    """Add unwalkable tiles that are mostly surrounded by the area (two passes)."""
    for _ in range(2):
        p = np.pad(mask, 1)
        around = p[:-2, 1:-1].astype(int) + p[2:, 1:-1] + p[1:-1, :-2] + p[1:-1, 2:]
        mask = mask | (~walkable & (around >= 2))
    return mask
