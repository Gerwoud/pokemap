"""Maps of Red, Blue and Yellow: headers, connections, warps, signs, people, and drawing them.

A map header is the tileset, height and width in blocks, the blocks, text and script pointers,
which connections it has, then 11 bytes per connection (north, south, west, east) and the object
data: border block, warps, signs and people. A block is 4×4 tiles (32 px); a step is 2×2 tiles.
Formats follow pret's pokered (macros/scripts/maps.asm)."""
from __future__ import annotations

from collections import deque
from dataclasses import dataclass, field

import numpy as np

from gb1.map_names import CONSTANTS, MAP_NAMES, YELLOW_EXTRA
from gb1.rom import Gb1Rom

NORTH, SOUTH, WEST, EAST = 8, 4, 2, 1  # connection bits, in the order the connections follow
LAST_MAP = 0xFF  # a warp back to the map you came from (always the outdoor one here)
TRAINER, ITEM = 0x40, 0x80  # flags on a person's text id
CEMETERY, CAVERN = 15, 17  # tilesets with their own colours
# Palette numbers (constants/palette_constants.asm)
PAL_ROUTE, PAL_GRAYMON, PAL_CAVE = 0x00, 0x19, 0x23
TILESET_SIZE = 12
GFX_TILES = 128
# UpdateMovingBgTiles: every 20 frames (21 with flowers) the water tile turns one pixel, 8 steps a
# round (right while the counter's bit 2 is clear, left while set); the flower tile follows the
# counter's low bits. Frame k of the cycle is the state after k steps.
WATER_TILE, FLOWER_TILE = 0x14, 0x03
ANIM_NONE, ANIM_WATER, ANIM_WATER_FLOWER = 0, 1, 2
ANIM_FRAMES = 8
WATER_SHIFT = [0, 1, 2, 3, 2, 1, 0, -1]
FLOWER_OF_FRAME = [0, 0, 1, 2, 0, 0, 1, 2]  # counter & 3: below 2 -> FlowerTile1, 2 -> 2, 3 -> 3


@dataclass
class Connection:
    direction: int
    map: int
    offset: int  # in steps: x for north/south, y for west/east, of the other map relative to this one


@dataclass
class MapInfo:
    id: int
    name: str
    tileset: int
    blocks_w: int
    blocks_h: int
    blocks: bytes
    border: int
    connections: list[Connection] = field(default_factory=list)
    warps: list[dict] = field(default_factory=list)
    signs: list[dict] = field(default_factory=list)
    people: list[dict] = field(default_factory=list)
    texts: int = 0  # file offset of the text pointers
    bank: int = 0
    script: int = 0  # file offsets of its script, header and object data
    header: int = 0
    objects: int = 0

    @property
    def key(self) -> str:
        return str(self.id)

    @property
    def width(self) -> int:  # in steps
        return self.blocks_w * 2

    @property
    def height(self) -> int:
        return self.blocks_h * 2

    @property
    def outdoor(self) -> bool:
        return self.id < CONSTANTS["FIRST_INDOOR_MAP"]


@dataclass
class Placed:
    map: MapInfo
    x: int  # in steps
    y: int


@dataclass
class World:
    id: str
    name: str
    kind: str
    placed: list[Placed]
    width: int
    height: int


def map_names(rom: Gb1Rom) -> dict[int, str]:
    names = dict(MAP_NAMES)
    if rom.game == "Yellow":
        names.update(YELLOW_EXTRA)
    return names


def read_maps(rom: Gb1Rom) -> dict[str, MapInfo]:
    d = rom.data
    names = map_names(rom)
    ptrs, banks = rom.at("MapHeaderPointers"), rom.at("MapHeaderBanks")
    maps: dict[str, MapInfo] = {}
    for i in range(rom.layout["maps"]):
        if i not in names or names[i].endswith(" Copy"):
            continue  # unused numbers point at another map's header; the "copies" are leftovers never used
        bank = d[banks + i]
        h = rom.offset(bank, rom.u16(ptrs + 2 * i))
        tileset, bh, bw = d[h], d[h + 1], d[h + 2]
        blocks = rom.offset(bank, rom.u16(h + 3))
        texts = rom.offset(bank, rom.u16(h + 5))
        flags = d[h + 9]
        conns, o = [], h + 10
        for bit in (NORTH, SOUTH, WEST, EAST):
            if flags & bit:
                y, x = rom.s8(o + 7), rom.s8(o + 8)
                # stored as the window position: -2 × the offset in blocks, i.e. -offset in steps
                conns.append(Connection(bit, d[o], -x if bit in (NORTH, SOUTH) else -y))
                o += 11
        m = MapInfo(i, names[i], tileset, bw, bh, bytes(d[blocks:blocks + bw * bh]), 0, conns, texts=texts, bank=bank,
                    script=rom.offset(bank, rom.u16(h + 7)), header=h, objects=rom.offset(bank, rom.u16(o)))
        _read_objects(rom, m, m.objects)
        maps[m.key] = m
    return maps


def _read_objects(rom: Gb1Rom, m: MapInfo, o: int):
    d = rom.data
    m.border = d[o]
    o += 1
    for _ in range(d[o]):
        y, x, warp, dest = d[o + 1:o + 5]
        m.warps.append({"x": x, "y": y, "warpId": warp, "dest": dest})
        o += 4
    o += 1
    for _ in range(d[o]):
        y, x, text = d[o + 1:o + 4]
        m.signs.append({"x": x, "y": y, "text": text})
        o += 3
    n, o = d[o + 1], o + 2
    for _ in range(n):  # sprite, y + 4, x + 4, movement, range or facing, text id (| trainer or item)
        sprite, y, x, movement, facing, text = d[o:o + 6]
        p = {"sprite": sprite, "x": x - 4, "y": y - 4, "movement": movement, "facing": facing, "text": text & 0x3F}
        o += 6
        if text & TRAINER:
            p.update(kind="trainer", trainerClass=d[o], trainerId=d[o + 1])
            o += 2
        elif text & ITEM:
            # item 0 isn't one: Blue's House has two people left like that
            p.update(kind="item" if d[o] else "person", item=d[o])
            o += 1
        else:
            p["kind"] = "person"
        m.people.append(p)


def outside_of(maps: dict[str, MapInfo]) -> dict[str, MapInfo]:
    """The outdoor map each map is in (wLastMap): found by walking warps in from every outdoor map.
    Outdoor maps are their own."""
    out = {k: m for k, m in maps.items() if m.outdoor}
    queue = deque(out.values())
    seen = set(out)
    while queue:
        a = queue.popleft()
        for w in a.warps:
            b = maps.get(str(w["dest"]))
            if b is not None and b.key not in seen:
                seen.add(b.key)
                out[b.key] = out[a.key]
                queue.append(b)
    return out


def palette_of(m: MapInfo, outside: MapInfo | None) -> int:
    """The Super Game Boy palette the game picks for a map (SetPal_Overworld): a town's own, the
    route one, the cave one, Pokémon Tower's grey, or else the one of the place outside."""
    c = CONSTANTS
    if m.tileset == CEMETERY:
        return PAL_GRAYMON
    if m.tileset == CAVERN:
        return PAL_CAVE
    i = m.id
    if i >= c["FIRST_INDOOR_MAP"]:
        if c["CERULEAN_CAVE_2F"] <= i <= c["CERULEAN_CAVE_1F"] or i == c["BRUNOS_ROOM"]:
            return PAL_CAVE
        if i == c["LORELEIS_ROOM"]:
            return 1
        if i in (c["TRADE_CENTER"], c["COLOSSEUM"]):
            return PAL_GRAYMON
        i = outside.id if outside is not None else c["FIRST_ROUTE_MAP"]
    return i + 1 if i < c["NUM_CITY_MAPS"] else PAL_ROUTE


def build_worlds(maps: dict[str, MapInfo]) -> list[World]:
    """Outdoor maps joined by their connections into one world (Kanto); every other map is a world
    of its own."""
    seen: set[str] = set()
    worlds: list[World] = []
    order = sorted(maps, key=lambda k: (not maps[k].outdoor, maps[k].id))
    for root_key in order:
        if root_key in seen:
            continue
        root = maps[root_key]
        pos = {root_key: (0, 0)}
        queue = deque([root])
        seen.add(root_key)
        while queue:
            a = queue.popleft()
            ax, ay = pos[a.key]
            for c in a.connections:
                b = maps.get(str(c.map))
                if b is None or b.key in pos:
                    continue
                if c.direction == SOUTH:
                    bx, by = ax + c.offset, ay + a.height
                elif c.direction == NORTH:
                    bx, by = ax + c.offset, ay - b.height
                elif c.direction == WEST:
                    bx, by = ax - b.width, ay + c.offset
                else:
                    bx, by = ax + a.width, ay + c.offset
                pos[b.key] = (bx, by)
                seen.add(b.key)
                queue.append(b)
        minx = min(x for x, _ in pos.values())
        miny = min(y for _, y in pos.values())
        placed = [Placed(maps[k], x - minx, y - miny) for k, (x, y) in pos.items()]
        width = max(p.x + p.map.width for p in placed)
        height = max(p.y + p.map.height for p in placed)
        if root.outdoor and len(placed) > 1:
            name = "Kanto" if any(p.map.name == "Pallet Town" for p in placed) else root.name + " area"
        else:
            name = root.name
        worlds.append(World(root_key, name, "overworld" if root.outdoor else "interior", placed, width, height))
    return worlds


def _rgb(c: int) -> tuple[int, int, int]:
    r, g, b = c & 31, (c >> 5) & 31, (c >> 10) & 31
    return ((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2))


def decode_tiles(gfx: bytes) -> np.ndarray:
    raw = np.frombuffer(bytes(gfx[:len(gfx) // 16 * 16]), dtype=np.uint8).reshape(-1, 8, 2)
    bits = np.arange(7, -1, -1)
    return (((raw[:, :, 0:1] >> bits) & 1) | (((raw[:, :, 1:2] >> bits) & 1) << 1)).astype(np.uint8)


class Renderer:
    """Draws maps block by block in the map's colours: Super Game Boy ones for Red and Blue, Game Boy
    Color ones for Yellow."""

    def __init__(self, rom: Gb1Rom, maps: dict[str, MapInfo]):
        self.rom, self.maps = rom, maps
        self.outside = outside_of(maps)
        self._blocks: dict[tuple, np.ndarray] = {}
        self._maps: dict[str, np.ndarray] = {}

    def tileset(self, t: int) -> tuple[int, int, int, int]:
        """(blocks, gfx, collision) file offsets and the grass tile of tileset t."""
        rom, d = self.rom, self.rom.data
        o = rom.at("Tilesets") + TILESET_SIZE * t
        bank = d[o]
        return rom.offset(bank, rom.u16(o + 1)), rom.offset(bank, rom.u16(o + 3)), rom.offset(bank, rom.u16(o + 5)), d[o + 10]

    def palette(self, m: MapInfo) -> np.ndarray:
        p = palette_of(m, self.outside.get(m.key))
        # Yellow on a Game Boy Color has its own, brighter colours for the same palette numbers;
        # Red and Blue only have the Super Game Boy's
        table = "CGBBasePalettes" if "CGBBasePalettes" in self.rom.layout else "SuperPalettes"
        o = self.rom.at(table) + 8 * p
        return np.array([_rgb(self.rom.u16(o + 2 * k)) for k in range(4)], dtype=np.uint8)

    def anim(self, t: int) -> int:
        """The tileset's animation: none, water, or water and flowers."""
        return self.rom.data[self.rom.at("Tilesets") + TILESET_SIZE * t + 11]

    def _frame(self, m: MapInfo, step: int) -> int:
        return step % ANIM_FRAMES if self.anim(m.tileset) else 0

    def _block_tiles(self, t: int, n: int) -> np.ndarray:
        blk = self.tileset(t)[0]
        return np.frombuffer(self.rom.data[blk:blk + 16 * n], dtype=np.uint8).reshape(n, 4, 4)

    def _block_count(self, m: MapInfo) -> int:
        n = max(max(mm.blocks, default=0) for mm in self.maps.values() if mm.tileset == m.tileset) + 1
        return max(n, m.border + 1)

    def blocks(self, m: MapInfo, step: int = 0) -> np.ndarray:
        """Every block of the map's tileset in its colours: (n, 32, 32, 3); at a step of the water
        and flower animation."""
        pal = self.palette(m)
        frame = self._frame(m, step)
        key = (m.tileset, pal.tobytes(), frame)
        if key not in self._blocks:
            d = self.rom.data
            _blk, gfx, _coll, _grass = self.tileset(m.tileset)
            tiles = decode_tiles(d[gfx:gfx + GFX_TILES * 16])
            if frame:
                tiles = tiles.copy()
                tiles[WATER_TILE] = np.roll(tiles[WATER_TILE], WATER_SHIFT[frame], axis=1)
            if self.anim(m.tileset) == ANIM_WATER_FLOWER:
                o = self.rom.at("FlowerTile1") + 16 * FLOWER_OF_FRAME[frame]
                tiles = tiles.copy()
                tiles[FLOWER_TILE] = decode_tiles(d[o:o + 16])[0]
            n = self._block_count(m)
            ids = np.minimum(self._block_tiles(m.tileset, n), len(tiles) - 1)
            img = tiles[ids].transpose(0, 1, 3, 2, 4).reshape(n, 32, 32)
            self._blocks[key] = pal[img]
        return self._blocks[key]

    def animated_blocks(self, m: MapInfo) -> np.ndarray:
        """Which of the tileset's blocks change as it animates (bool by block id)."""
        kind = self.anim(m.tileset)
        n = self._block_count(m)
        if not kind:
            return np.zeros(n, dtype=bool)
        ids = self._block_tiles(m.tileset, n).reshape(n, 16)
        out = (ids == WATER_TILE).any(axis=1)
        if kind == ANIM_WATER_FLOWER:
            out |= (ids == FLOWER_TILE).any(axis=1)
        return out

    def map_image(self, m: MapInfo, step: int = 0) -> np.ndarray:
        key = (m.key, self._frame(m, step))
        if key not in self._maps:
            b = self.blocks(m, step)
            ids = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w)
            self._maps[key] = b[ids].transpose(0, 2, 1, 3, 4).reshape(m.blocks_h * 32, m.blocks_w * 32, 3)
        return self._maps[key]

    def animates(self, w: World, tx: int, ty: int, size: int) -> bool:
        """Whether anything in this piece of the world moves."""
        x0, y0 = tx * size, ty * size
        for p in w.placed:
            m = p.map
            if not self.anim(m.tileset):
                continue
            px, py = p.x * 16, p.y * 16
            ax, ay = max(x0, px), max(y0, py)
            bx, by = min(x0 + size, px + m.width * 16), min(y0 + size, py + m.height * 16)
            if ax >= bx or ay >= by:
                continue
            ids = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w)
            cells = ids[(ay - py) // 32:(by - py + 31) // 32, (ax - px) // 32:(bx - px + 31) // 32]
            moving = self.animated_blocks(m)
            if moving[np.minimum(cells, len(moving) - 1)].any():
                return True
        return False

    def world_tile(self, w: World, tx: int, ty: int, size: int, step: int = 0) -> np.ndarray | None:
        """A size×size px piece of the world at tile (tx, ty) of that size; None where it's empty."""
        x0, y0 = tx * size, ty * size
        out, hit = None, False
        for p in w.placed:
            px, py = p.x * 16, p.y * 16
            img_w, img_h = p.map.width * 16, p.map.height * 16
            ax, ay = max(x0, px), max(y0, py)
            bx, by = min(x0 + size, px + img_w), min(y0 + size, py + img_h)
            if ax >= bx or ay >= by:
                continue
            if out is None:
                out = np.zeros((size, size, 4), dtype=np.uint8)
            img = self.map_image(p.map, step)
            out[ay - y0:by - y0, ax - x0:bx - x0, :3] = img[ay - py:by - py, ax - px:bx - px]
            out[ay - y0:by - y0, ax - x0:bx - x0, 3] = 255
            hit = True
        return out if hit else None
