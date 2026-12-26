"""The terrain overlay and tile inspector for Red, Blue and Yellow: walls, water and grass, and the
ledges you can jump down.

Whether a step can be walked on, and whether it's grass or water, comes from the step's tiles (see
wild.py). Ledges are LedgeTiles: (the way you face, the tile you stand on, the ledge tile in front,
the button), read outdoors only; a step whose bottom-left tile is a ledge tile is a ledge."""
from __future__ import annotations

import numpy as np

from common.terrain import paint
from gb1.maps import MapInfo


OVERWORLD = 0  # tileset: the only one HandleLedges looks at
FACING = {0x0: "down", 0x4: "up", 0x8: "left", 0xC: "right"}  # SPRITE_FACING_*


class Terrain:
    """`terrain_rgba(m)` and `tile_info(m)` for the page's Walls & ledges layer."""

    def _ledge_tiles(self) -> dict[int, str]:
        if not hasattr(self, "_ledges"):
            d, o, self._ledges = self.rom.data, self.rom.at("LedgeTiles"), {}
            while d[o] != 0xFF:
                self._ledges[d[o + 2]] = FACING.get(d[o], "down")
                o += 4
        return self._ledges

    def _ledges_of(self, m: MapInfo) -> list[tuple[int, int, str]]:
        if m.tileset != OVERWORLD:
            return []
        bottom_left = self._tiles(m)[1::2, 0::2]
        return [(int(y), int(x), way) for tile, way in self._ledge_tiles().items()
                for y, x in zip(*np.nonzero(bottom_left == tile))]

    def terrain_rgba(self, m: MapInfo) -> np.ndarray:
        walk, grass, water = self.grid(m)
        ledges = self._ledges_of(m)
        blocked = ~walk & ~water
        for y, x, _ in ledges:
            blocked[y, x] = False
        return paint(blocked, water, grass, ledges)

    def tile_info(self, m: MapInfo) -> dict:
        walk, grass, water = self.grid(m)
        tile = self._tiles(m)[1::2, 0::2]
        ledge = {(y, x): way for y, x, way in self._ledges_of(m)}
        blocks = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w).repeat(2, 0).repeat(2, 1)
        names = {int(t): f"tile ${int(t):02X}" for t in np.unique(tile)}
        behavior = tile.astype(int)
        for (y, x), way in ledge.items():  # a ledge: its own name
            behavior[y, x] = 0x100 + list(FACING.values()).index(way)
            names[int(behavior[y, x])] = f"ledge (jump {way})"
        return {"w": m.width, "h": m.height, "metatile": blocks.flatten().tolist(),
                "collision": (~walk & ~water).astype(int).flatten().tolist(),
                "elevation": [0] * (m.width * m.height), "behavior": behavior.flatten().tolist(),
                "encounter": np.where(water, 2, np.where(grass, 1, 0)).flatten().tolist(),
                "behaviorNames": names}
