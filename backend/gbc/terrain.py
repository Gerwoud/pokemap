"""The terrain overlay and tile inspector for Gold, Silver and Crystal: walls, water and grass, and
the ledges you can jump down, all from each step's collision byte (constants/collision_constants.asm:
the ledges are COLL_HOP_*, $A0 to $A7)."""
from __future__ import annotations

import numpy as np

from common.terrain import paint
from gbc.maps import MapInfo
from gbc.wild import (
    COLL_CUT_TREE,
    COLL_HEADBUTT_TREE,
    COLL_LONG_GRASS,
    COLL_TALL_GRASS,
    COLL_WATER,
    COLL_WATERFALL,
    COLL_WHIRLPOOL,
)


HOPS = {0xA0: "right", 0xA1: "left", 0xA2: "up", 0xA3: "down", 0xA4: "down", 0xA5: "down", 0xA6: "up", 0xA7: "up"}
WATER = {COLL_WATER, COLL_WHIRLPOOL, COLL_WATERFALL}
NAMES = {0x00: "floor", 0x07: "wall", COLL_CUT_TREE: "cut tree", COLL_LONG_GRASS: "long grass",
         COLL_HEADBUTT_TREE: "headbutt tree", COLL_TALL_GRASS: "tall grass", COLL_WATER: "water",
         COLL_WHIRLPOOL: "whirlpool", COLL_WATERFALL: "waterfall", **{k: f"ledge (jump {v})" for k, v in HOPS.items()}}


class Terrain:
    """`terrain_rgba(m)` and `tile_info(m)` for the page's Walls & ledges layer."""

    def terrain_rgba(self, m: MapInfo) -> np.ndarray:
        coll, walk = self.grid(m)
        water = np.isin(coll, list(WATER))
        hop = np.isin(coll, list(HOPS))
        grass = np.isin(coll, [COLL_TALL_GRASS, COLL_LONG_GRASS])
        ledges = [(int(y), int(x), HOPS[int(coll[y, x])]) for y, x in zip(*np.nonzero(hop))]
        return paint(~walk & ~water & ~hop, water, grass, ledges)

    def tile_info(self, m: MapInfo) -> dict:
        coll, walk = self.grid(m)
        water = np.isin(coll, list(WATER))
        grass = np.isin(coll, [COLL_TALL_GRASS, COLL_LONG_GRASS])
        blocks = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w).repeat(2, 0).repeat(2, 1)
        return {"w": m.width, "h": m.height, "metatile": blocks.flatten().tolist(),
                "collision": (~walk & ~water & ~np.isin(coll, list(HOPS))).astype(int).flatten().tolist(),
                "elevation": [0] * (m.width * m.height), "behavior": coll.astype(int).flatten().tolist(),
                "encounter": np.where(water, 2, np.where(grass, 1, 0)).flatten().tolist(),
                "behaviorNames": {int(c): NAMES.get(int(c), f"collision ${int(c):02X}") for c in np.unique(coll)}}
