"""Gold, Silver and Crystal's moving map tiles: each tileset's animation script, run the way the
game runs it (_AnimateTileset), giving the tiles after each round."""
from __future__ import annotations

from gbc.rom import GbcRom


# The tilesets' animations (_AnimateTileset): each frame runs one step of the tileset's script; a
# round of the script is one tick, and everything repeats every 8 ticks. The water palette's
# color 0 takes its colours 0, 1, 2, 1 in turn (even ticks only).
ANIM_FRAMES = 8
FRAME_MS = 1000 / 59.7275  # a Game Boy frame
PAL_WATER = 3
VTILES2, TILE_BYTES, GFX_TILES = 0x9000, 16, 0x80
WATER_PAL_COLOR = {0: 0, 2: 1, 4: 2, 6: 1}  # by the tick's bits 1-2
PILLAR_OFFSETS = 8




class TileAnim:
    """A tileset's animation script, run as the game runs it: (parameter, routine) pairs, one a
    frame, until DoneTileAnimation starts it over. The routines are known by their addresses;
    `frame_gfx` gives the tiles after each of the 8 rounds."""

    def __init__(self, rom: GbcRom, script: int):
        self.rom = rom
        self.bank = rom.layout["TileAnimBank"]
        kinds = rom.layout["TileAnims"]
        self.ops: list[tuple[str, int]] = []
        o = rom.offset(self.bank, script)
        while len(self.ops) < 64:
            arg, fn = rom.u16(o), rom.u16(o + 2)
            self.ops.append((kinds.get(fn, "wait"), arg))
            o += 4
            if kinds.get(fn) == "done":
                break
        self.steps = len(self.ops)  # frames a round
        names = {k for k, _ in self.ops}
        self.water_pal = [None] * ANIM_FRAMES if "water_palette" in names else None
        self.tiles: set[int] = set()
        self._frames: dict[bytes, list[bytes]] = {}
        self.moves = bool(names - {"wait", "done", "tick", "tick8", "cave_palette"})
        if self.moves:  # which tiles it touches (and the water palette's colour each round)
            self._run(bytes(GFX_TILES * TILE_BYTES), record=True)

    def _tile(self, addr: int) -> int | None:
        return (addr - VTILES2) // TILE_BYTES if VTILES2 <= addr < VTILES2 + GFX_TILES * TILE_BYTES else None

    def _src(self, addr: int, offset: int = 0) -> bytes:
        o = self.rom.offset(self.bank, addr) + offset
        return self.rom.data[o:o + TILE_BYTES]

    def frame_gfx(self, gfx: bytes, frame: int) -> bytes:
        if gfx not in self._frames:
            self._frames[gfx] = self._run(gfx)
        return self._frames[gfx][frame % ANIM_FRAMES]

    def _run(self, gfx: bytes, record: bool = False) -> list[bytes]:
        rom, d = self.rom, self.rom.data
        vram = bytearray(gfx)
        buf = bytearray(TILE_BYTES)
        timer, pal, out = 0, 0, []

        def put(addr, data):
            t = self._tile(addr)
            if t is None:
                buf[:] = data
            else:
                vram[t * TILE_BYTES:(t + 1) * TILE_BYTES] = data
                if record:
                    self.tiles.add(t)

        def get(addr):
            t = self._tile(addr)
            return bytes(buf) if t is None else bytes(vram[t * TILE_BYTES:(t + 1) * TILE_BYTES])

        for _round in range(ANIM_FRAMES):
            for kind, arg in self.ops:
                if kind == "tick8":
                    timer = (timer + 1) & 7
                elif kind == "tick":
                    timer = (timer + 1) & 0xFF
                elif kind == "scroll_right_left":
                    timer = (timer + 1) & 7
                    left = timer & 4
                    put(arg, bytes(((b << 1 | b >> 7) if left else (b >> 1 | b << 7)) & 0xFF for b in get(arg)))
                elif kind == "scroll_down":
                    t = get(arg)
                    put(arg, t[-2:] + t[:-2])
                elif kind == "read_buffer":
                    buf[:] = get(arg)
                elif kind == "write_buffer":
                    put(arg, bytes(buf))
                elif kind == "water":
                    put(arg, self._src(rom.layout["WaterTileFrames"][1], (timer & 6) * 8))
                elif kind == "flower":  # the Game Boy Color's flowers
                    put(VTILES2 + 3 * TILE_BYTES, self._src(rom.layout["FlowerTileFrames"][1], ((timer & 2) + 1) * 16))
                elif kind == "lava1":
                    a = (((timer & 6) >> 1) + 2) & 3
                    put(VTILES2 + 0x5B * TILE_BYTES, self._src(rom.layout["LavaBubbleTileFrames"][1], a * 16))
                elif kind == "lava2":
                    put(VTILES2 + 0x38 * TILE_BYTES, self._src(rom.layout["LavaBubbleTileFrames"][1], (timer & 6) * 8))
                elif kind in ("pillar", "whirlpool"):
                    o = rom.offset(self.bank, arg)
                    dest, src = rom.u16(o), rom.u16(o + 2)
                    if kind == "pillar":
                        off = d[rom.at("TowerPillarTileFrameOffsets") + (timer & 7)]
                    else:
                        off = (timer & 3) * 16
                    put(dest, self._src(src, off))
                elif kind == "fountain":  # National Park's fountain: 8 frames by pointer
                    o = rom.at("FountainTileFramePointers") + 2 * (timer & 7)
                    put(arg, self._src(rom.u16(o)))
                elif kind in ("tree_left", "tree_right"):  # Ilex Forest's trees: still unless Celebi stirs it
                    src = rom.layout["ForestTreeLeftFrames" if kind == "tree_left" else "ForestTreeRightFrames"][1]
                    put(VTILES2 + (0x0C if kind == "tree_left" else 0x0F) * TILE_BYTES, self._src(src))
                elif kind == "water_palette" and not timer & 1:
                    pal = WATER_PAL_COLOR[timer & 6]
            out.append(bytes(vram))
            if record and self.water_pal is not None:
                self.water_pal[_round] = pal
        return out
