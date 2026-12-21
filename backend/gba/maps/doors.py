"""Door opening animations (field_door.c's door graphics table), found by structure."""
from __future__ import annotations

import struct

import numpy as np

from gba.rom import MapInfo, Rom
from gba.maps.render import Renderer

ENTRY_SIZE = 12  # {u16 metatile, u8 sound, u8 size, ptr tiles, ptr palette numbers}
MB_WARP_DOOR = 0x69  # the only behavior the game plays the opening animation for
# Warps that show the blinking warp arrow, with the direction you walk to take them:
# MB_*_ARROW_WARP (exit mats, gangways) and FRLG's sideways stairs (MB_UP/DOWN_RIGHT/LEFT_STAIR_WARP),
# which are entered walking east (right variants) or west (left variants).
ARROW_WARPS = {0x62: "right", 0x63: "left", 0x64: "up", 0x65: "down",
               0x6C: "right", 0x6D: "left", 0x6E: "right", 0x6F: "left"}
FRAMES = 3
WARP_BEHAVIOR_MIN, WARP_BEHAVIOR_MAX = 0x60, 0x6F


class Doors:
    def __init__(self, rom: Rom, renderer: Renderer):
        self.rom = rom
        self.renderer = renderer
        self.by_metatile: dict[int, tuple[int, int, int]] = {}  # metatile -> (size, tiles, palnums)
        table = self._find_table()
        if table is not None:
            o = table
            while self._entry_ok(o):
                mt, _sound, size, tiles, pals = struct.unpack_from("<HBBII", rom.data, o)
                self.by_metatile.setdefault(mt, (size, tiles - 0x08000000, pals - 0x08000000))
                o += ENTRY_SIZE

    def _entry_ok(self, o: int) -> bool:
        rom = self.rom
        if o + ENTRY_SIZE > rom.size:
            return False
        mt, sound, size, tiles, pals = struct.unpack_from("<HBBII", rom.data, o)
        if not (0 < mt < 1024 and sound <= 1 and size <= 1 and rom.is_ptr(tiles) and rom.is_ptr(pals)):
            return False
        p = pals - 0x08000000
        return all(b < 13 for b in rom.data[p:p + 8])

    def _find_table(self) -> int | None:
        w, ptrs = self.rom.words, self.rom.ptrs
        # First word: metatile 1-1023, sound 0-1, size 0-1. Then two pointers. Three entries in a row.
        ok = (w[:-2] & 0xFEFEFC00 == 0) & (w[:-2] & 0x3FF != 0) & ptrs[1:-1] & ptrs[2:]
        for o in (np.flatnonzero(ok[:-6] & ok[3:-3] & ok[6:]) * 4).tolist():
            if self._entry_ok(o) and self._entry_ok(o + ENTRY_SIZE) and self._entry_ok(o + 2 * ENTRY_SIZE):
                n = 3
                while self._entry_ok(o + n * ENTRY_SIZE):
                    n += 1
                if n >= 10:
                    return o
        return None

    def behavior(self, m: MapInfo, block: int) -> int | None:
        """Metatile behavior of a block value's metatile."""
        return int(self.rom.metatile_behaviors(m)[block & 0x3FF])

    def arrow_at(self, m: MapInfo, x: int, y: int) -> str | None:
        """Direction of an arrow warp (exit mats, gangways); the game shows a blinking
        arrow on the next tile in that direction when you stand on it."""
        if not (0 <= x < m.width and 0 <= y < m.height):
            return None
        block = self.rom.u16(m.blocks_ptr + (y * m.width + x) * 2) & 0x3FF
        return ARROW_WARPS.get(self.behavior(m, block))

    def is_warp_tile(self, m: MapInfo, x: int, y: int) -> bool:
        """Whether the tile has a warp behavior (MB 0x60-0x6F: cave entrance, ladder, arrow
        mats, holes, warp pads, doors, escalators, stairs). Walking onto a warp event only
        warps you if its tile is one of these."""
        if not (0 <= x < m.width and 0 <= y < m.height):
            return False
        block = self.rom.u16(m.blocks_ptr + (y * m.width + x) * 2) & 0x3FF
        b = self.behavior(m, block)
        return b is not None and WARP_BEHAVIOR_MIN <= b <= WARP_BEHAVIOR_MAX

    def dead_warps(self, m: MapInfo, warps: list[dict]) -> set[int]:
        """Indices of warp events that can never fire: on a non-warp tile, right next to a
        working warp to the same map. Buildings usually have one either side of the exit mat.
        Lone non-warp-tile warps are kept: those are triggered by scripts (Elite Four doors,
        holes in Dotted Hole, ...)."""
        live = [self.is_warp_tile(m, w["x"], w["y"]) for w in warps]
        dead = set()
        for i, w in enumerate(warps):
            if live[i]:
                continue
            if any(live[j] and o["dest"] == w["dest"] and max(abs(o["x"] - w["x"]), abs(o["y"] - w["y"])) <= 1
                   for j, o in enumerate(warps) if j != i):
                dead.add(i)
        return dead

    def door_at(self, m: MapInfo, x: int, y: int) -> int | None:
        """Height in metatiles (1 or 2) if the tile at (x, y) is an animated door. Tall doors
        also cover the tile above the warp.

        Door graphics are looked up by metatile id like the game does, but secondary
        metatile ids repeat across tilesets, so the tile must also behave as a door."""
        if not (0 <= x < m.width and 0 <= y < m.height):
            return None
        block = self.rom.u16(m.blocks_ptr + (y * m.width + x) * 2) & 0x3FF
        door = self.by_metatile.get(block)
        if door is None or self.behavior(m, block) != MB_WARP_DOOR:
            return None
        return door[0] + 1

    def sheet(self, m: MapInfo, x: int, y: int) -> np.ndarray | None:
        """RGBA strip of 4 frames side by side: closed (from the map), then the 3 opening
        frames. Each frame is 16 wide and 16 or 32 tall (tall doors include the tile above)."""
        rom = self.rom
        h_tiles = self.door_at(m, x, y)
        if h_tiles is None:
            return None
        block = rom.u16(m.blocks_ptr + (y * m.width + x) * 2) & 0x3FF
        _size, tiles_off, pals_off = self.by_metatile[block]
        top = y - (h_tiles - 1)
        h = 16 * h_tiles
        n_tiles = 4 * h_tiles
        pals = self.renderer.map_palettes(m.primary, m.secondary)
        palnums = rom.data[pals_off:pals_off + n_tiles]

        out = np.zeros((h, 16 * (FRAMES + 1), 4), dtype=np.uint8)
        y0 = max(top, 0) * 16
        closed = self.renderer.render_map(m)[y0:(y + 1) * 16, x * 16:(x + 1) * 16]
        out[h - closed.shape[0]:, :16, :3] = closed
        out[h - closed.shape[0]:, :16, 3] = 255
        frame_bytes = n_tiles * 32
        for f in range(FRAMES):
            raw = np.frombuffer(rom.data, dtype=np.uint8, count=frame_bytes, offset=tiles_off + f * frame_bytes)
            pix = np.empty(raw.size * 2, dtype=np.uint8)
            pix[0::2], pix[1::2] = raw & 0xF, raw >> 4
            tiles = pix.reshape(n_tiles, 8, 8)
            frame = out[:, 16 * (f + 1):16 * (f + 2)]
            frame[:] = out[:, :16]  # draw the frame over the closed door
            # Tiles come one metatile at a time (TL, TR, BL, BR), top metatile first.
            for t in range(n_tiles):
                mt, q = t // 4, t % 4
                ty, tx = mt * 16 + (q // 2) * 8, (q % 2) * 8
                col = pals[palnums[t]][tiles[t]]
                opaque = tiles[t] != 0
                frame[ty:ty + 8, tx:tx + 8, :3][opaque] = col[opaque]
        return out
