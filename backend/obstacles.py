"""What the HM obstacles on the map need: the HM, and the gym badge that lets you use it.

Cut trees, Strength boulders and Rock Smash rocks are object events whose script checks a
badge flag and then `checkpartymove` for the field move. Badges are found from the gym
leaders' after-battle scripts (eight consecutive flags, each set by a different trainer), and
HM numbers from the TM/HM move table, which is found by the field moves those scripts check.
"""
from __future__ import annotations

from collections import deque

import numpy as np

from rom import ROM_BASE, MapInfo, Rom
from scripts import ScriptWalker

OBJECT_SIZE = 24
NUM_TMS, NUM_HMS = 50, 8
WATERFALL_HM = 7  # HM07 in every Gen 3 game
MB_WATERFALL = 0x13
MAX_MOVE = 354
# What each field move clears, for the tooltip title.
OBSTACLE_NAMES = {15: "Small tree", 70: "Boulder", 249: "Cracked rock"}


def map_objects(rom: Rom, m: MapInfo) -> list[int]:
    """Offsets of a map's object events."""
    d = rom.data
    ev = rom.ptr(m.header_offset + 4)
    objs = rom.ptr(ev + 4) if ev is not None else None
    if objs is None or d[ev] >= 128:
        return []
    return [objs + i * OBJECT_SIZE for i in range(d[ev])]


class Badges:
    """flag -> {"badge": n, "leader": trainer id}, for the eight gym badges."""

    def __init__(self, rom: Rom, walker: ScriptWalker, checked: set[int]):
        """`checked`: flags the obstacle scripts check. Leaders set more than one run of eight
        flags (the badge, the TM gift...); the badges are the run those scripts look at."""
        set_by: dict[int, int] = {}
        for m in rom.maps.values():
            for o in map_objects(rom, m):
                script = rom.ptr(o + 16)
                if script is None:
                    continue
                for f in walker.walk(script):
                    if f["kind"] == "trainer" and f.get("after"):
                        for g in walker.walk(f["after"]):
                            if g["kind"] == "setflag":
                                set_by.setdefault(g["flag"], f["trainer"])
        self.by_flag: dict[int, dict] = {}
        best = 0
        for base in sorted(set_by):
            run = [set_by.get(base + i) for i in range(8)]
            hits = len(checked & set(range(base, base + 8)))
            if None not in run and len(set(run)) == 8 and hits > best:
                best = hits
                self.by_flag = {base + i: {"badge": i + 1, "leader": t} for i, t in enumerate(run)}


def find_hm_moves(rom: Rom, field_moves: set[int]) -> list[int]:
    """The eight HM moves, from the TM/HM move table (50 TM moves then 8 HM moves, u16)."""
    if not field_moves:
        return []
    arr = np.frombuffer(rom.data, dtype="<u2", count=rom.size // 2)
    first = min(field_moves)
    for i in np.flatnonzero(arr == first):
        for start in range(max(0, i - NUM_HMS + 1), i + 1):
            hms = arr[start:start + NUM_HMS]
            tms = arr[start - NUM_TMS:start]
            if len(hms) < NUM_HMS or len(tms) < NUM_TMS or not field_moves <= set(hms.tolist()):
                continue
            table = arr[start - NUM_TMS:start + NUM_HMS]
            if table.min() >= 1 and table.max() <= MAX_MOVE and len(set(table.tolist())) == NUM_TMS + NUM_HMS:
                return hms.tolist()
    return []


def waterfalls(behaviors: np.ndarray) -> list[list[int]]:
    """One spot per waterfall: the bottom-centre tile of each connected patch of waterfall tiles."""
    h, w = behaviors.shape
    todo = behaviors == MB_WATERFALL
    out = []
    for y0, x0 in zip(*np.nonzero(todo)):
        if not todo[y0, x0]:
            continue
        patch, queue = [], deque([(y0, x0)])
        todo[y0, x0] = False
        while queue:
            y, x = queue.popleft()
            patch.append((y, x))
            for ny, nx in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
                if 0 <= ny < h and 0 <= nx < w and todo[ny, nx]:
                    todo[ny, nx] = False
                    queue.append((ny, nx))
        bottom = max(y for y, _ in patch)
        xs = sorted(x for y, x in patch if y == bottom)
        out.append([int(xs[len(xs) // 2]), int(bottom)])
    return out


def _attributes(rom: Rom, ts_off: int) -> int | None:
    """Pointer to a tileset's u32 metatile attributes (FRLG: +0x14; +0x10 is a code callback)."""
    for o in (20, 16):
        v = rom.u32(ts_off + o)
        if rom.is_ptr(v) and not v & 1:
            return v - ROM_BASE
    return None


def tile_behaviors(rom: Rom, m: MapInfo) -> np.ndarray:
    """(h, w) array of each tile's metatile behavior."""
    beh = np.zeros(1024, dtype=np.uint16)
    for ts, first, count in ((m.primary, 0, 640), (m.secondary, 640, 384)):
        a = _attributes(rom, ts)
        if a is None:
            continue
        count = min(count, (rom.size - a) // 4)
        beh[first:first + count] = np.frombuffer(rom.data, dtype="<u4", count=count, offset=a) & 0x1FF
    blocks = np.frombuffer(rom.data, dtype="<u2", count=m.width * m.height,
                           offset=m.blocks_ptr).reshape(m.height, m.width)
    return beh[blocks & 0x3FF]
