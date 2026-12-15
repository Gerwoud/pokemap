"""Regular people on maps and what they say, plus signs (and other things you can read).

People are object events that aren't trainers, item balls or special Pokémon/shops. Each gets
its dialogue (every text box its script can show), how it moves (wandering people get the
tiles they can walk on) and whether a story flag can hide it.
"""
from __future__ import annotations

import struct
from collections import deque

import numpy as np

from rom import MapInfo, Rom
from scripts import ScriptWalker
from text import decode_dialogue, tidy, version_name
from trainers import FACING

OBJECT_SIZE, BG_SIZE = 24, 12
MAX_TEXTS = 4
LOOK_AROUND = 1
# Wandering movement types and the directions they step in.
WANDER = {2: [(0, 1), (0, -1), (-1, 0), (1, 0)], 3: [(0, 1), (0, -1)], 4: [(0, 1), (0, -1)],
          5: [(-1, 0), (1, 0)], 6: [(-1, 0), (1, 0)]}
SKIP_KINDS = {"trainer", "wild", "gift", "egg", "mart"}


def texts_of(rom: Rom, found: list[dict], limit: int = MAX_TEXTS) -> list[str]:
    out = []
    for f in found:
        if f["kind"] != "text":
            continue
        t = decode_dialogue(rom.data, f["ptr"], version=version_name(rom.code))
        if t:
            t = tidy(t)
            if t and t not in out:
                out.append(t)
        if len(out) >= limit:
            break
    return out


class Npcs:
    def __init__(self, rom: Rom, ball_gfx: int | None):
        self.rom = rom
        self.walker = ScriptWalker(rom)
        self.ball_gfx = ball_gfx
        self.by_map: dict[str, dict] = {}
        for m in rom.maps.values():
            people, signs = self._people(m), self._signs(m)
            if people or signs:
                self.by_map[m.key] = {"npcs": people, "signs": signs}

    def _walkable(self, m: MapInfo) -> np.ndarray:
        blocks = np.frombuffer(self.rom.data, dtype="<u2", count=m.width * m.height,
                               offset=m.blocks_ptr).reshape(m.height, m.width)
        return ((blocks >> 10) & 3) == 0

    def _people(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        objs = rom.ptr(ev + 4) if ev is not None else None
        if objs is None or d[ev] >= 128:
            return []
        raw = [objs + i * OBJECT_SIZE for i in range(d[ev])]
        occupied = {struct.unpack_from("<hh", d, o + 4) for o in raw}
        walkable = None
        out = []
        for o in raw:
            gfx = d[o + 1]
            script = rom.ptr(o + 16)
            found = self.walker.walk(script) if script is not None else []
            if any(f["kind"] in SKIP_KINDS for f in found) or gfx == self.ball_gfx:
                continue  # drawn by the trainer, item or special-Pokémon layers
            x, y = struct.unpack_from("<hh", d, o + 4)
            if not (0 <= x < m.width and 0 <= y < m.height):
                continue  # a copy of a neighbouring map's person, seen across the border
            movement, rng = d[o + 9], rom.u16(o + 10)
            looks = FACING.get(movement, ["down"])
            npc = {"x": x, "y": y, "gfx": gfx, "facing": looks[0], "texts": texts_of(rom, found),
                   "hidden": rom.u16(o + 20) != 0}
            if movement in WANDER:
                if walkable is None:
                    walkable = self._walkable(m)
                tiles = self._wander_tiles(m, walkable, occupied - {(x, y)}, x, y,
                                           rng & 0xF, (rng >> 4) & 0xF, WANDER[movement])
                if len(tiles) > 1:
                    npc.update(move="wander", tiles=tiles)
            elif movement == LOOK_AROUND or len(looks) > 1:
                npc.update(move="look", looks=looks)
            out.append(npc)
        return out

    @staticmethod
    def _wander_tiles(m: MapInfo, walkable: np.ndarray, occupied: set, x: int, y: int,
                      rx: int, ry: int, steps: list[tuple[int, int]]) -> list[list[int]]:
        """Tiles reachable within the movement range, without crossing walls or other objects."""
        seen, todo = {(x, y)}, deque([(x, y)])
        while todo:
            cx, cy = todo.popleft()
            for dx, dy in steps:
                nx, ny = cx + dx, cy + dy
                if (nx, ny) in seen or abs(nx - x) > rx or abs(ny - y) > ry:
                    continue
                if not (0 <= nx < m.width and 0 <= ny < m.height) or not walkable[ny, nx] or (nx, ny) in occupied:
                    continue
                seen.add((nx, ny))
                todo.append((nx, ny))
        return [[tx, ty] for tx, ty in sorted(seen)]

    def _signs(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        bgs = rom.ptr(ev + 16) if ev is not None else None
        if bgs is None or d[ev + 3] >= 128:
            return []
        out = []
        for i in range(d[ev + 3]):
            o = bgs + i * BG_SIZE
            if d[o + 5] > 4:  # 5-7 are hidden items and secret bases
                continue
            script = rom.ptr(o + 8)
            if script is None:
                continue
            texts = texts_of(rom, self.walker.walk(script), 2)
            if texts:
                x, y = struct.unpack_from("<hh", d, o)
                out.append({"x": x, "y": y, "texts": texts})
        return out
