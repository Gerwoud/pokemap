"""Terrain overlay and tile inspector data: what each tile of a map is like to walk on.

Collision and elevation come from the map's block data (bits 10-11 and 12-15), the
encounter type and behavior from the metatile attributes. Ledges are the jump behaviors
0x38-0x3B (east, west, north, south), checked against Route 1 where every ledge faces south.
"""
from __future__ import annotations

import numpy as np

from gba.data.obstacles import tile_behaviors
from gba.rom import MapInfo, Rom

PX = 8  # overlay pixels per tile, enough for a ledge arrow
LEDGES = {0x38: "right", 0x39: "left", 0x3A: "up", 0x3B: "down"}
ENC_LAND, ENC_WATER = 1, 2
COLORS = {  # RGBA
    "blocked": (220, 60, 60, 95),
    "water": (60, 150, 255, 120),
    "grass": (90, 220, 90, 110),
    "ledge": (255, 210, 60, 200),
}
BEHAVIOR_NAMES = {0x00: "normal", 0x02: "tall grass", 0x13: "waterfall",
                  **{b: f"ledge (jump {d})" for b, d in LEDGES.items()}}


def map_blocks(rom: Rom, m: MapInfo) -> np.ndarray:
    return np.frombuffer(rom.data, dtype="<u2", count=m.width * m.height,
                         offset=m.blocks_ptr).reshape(m.height, m.width)


def _arrow(direction: str) -> np.ndarray:
    """PX x PX bool mask of a small triangle pointing in `direction`."""
    a = np.zeros((PX, PX), dtype=bool)
    for i in range(PX // 2):  # rows of a downward triangle, widest at the top
        a[2 + i, 1 + i:PX - 1 - i] = True
    return {"down": a, "up": a[::-1], "right": a.T, "left": a.T[:, ::-1]}[direction]


def terrain_rgba(rom: Rom, m: MapInfo, enc_grid: np.ndarray) -> np.ndarray:
    blocks = map_blocks(rom, m)
    beh = tile_behaviors(rom, m)
    blocked = ((blocks >> 10) & 3) != 0
    h, w = blocks.shape
    out = np.zeros((h, w, 4), dtype=np.uint8)
    out[blocked] = COLORS["blocked"]
    out[(enc_grid == ENC_WATER) & ~blocked] = COLORS["water"]
    out[(enc_grid == ENC_LAND) & ~blocked & (beh == 0x02)] = COLORS["grass"]
    big = out.repeat(PX, axis=0).repeat(PX, axis=1)
    for b, direction in LEDGES.items():
        mask = _arrow(direction)
        for y, x in zip(*np.nonzero(beh == b)):
            tile = big[y * PX:(y + 1) * PX, x * PX:(x + 1) * PX]
            tile[:] = (0, 0, 0, 0)
            tile[mask] = COLORS["ledge"]
    return big


def tile_info(rom: Rom, m: MapInfo, enc_grid: np.ndarray) -> dict:
    blocks = map_blocks(rom, m)
    beh = tile_behaviors(rom, m)
    names = {int(b): BEHAVIOR_NAMES.get(int(b), f"behavior {int(b):#04x}") for b in np.unique(beh)}
    return {"w": m.width, "h": m.height,
            "metatile": (blocks & 0x3FF).flatten().tolist(),
            "collision": ((blocks >> 10) & 3).flatten().tolist(),
            "elevation": (blocks >> 12).flatten().tolist(),
            "behavior": beh.flatten().tolist(),
            "encounter": enc_grid.flatten().tolist(),
            "behaviorNames": names}
