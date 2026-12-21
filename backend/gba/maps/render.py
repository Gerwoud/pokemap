"""Rendering of Gen 3 maps into images, and stitching connected maps into worlds."""
from __future__ import annotations

import struct
from collections import OrderedDict, deque
from dataclasses import dataclass

import numpy as np

from gba.rom import DIR_EAST, DIR_NORTH, DIR_SOUTH, DIR_WEST, MapInfo, Rom, lz77_decompress

NUM_TILES_TOTAL = 1024
NUM_METATILES_TOTAL = 1024
STEP_CACHE_SIZE = 48


class Renderer:
    def __init__(self, rom: Rom):
        self.rom = rom
        self._tiles_cache: dict[int, np.ndarray] = {}
        self._metatile_cache: dict[tuple, np.ndarray] = {}
        self._map_cache: dict[str, np.ndarray] = {}
        self._entries_cache: dict[tuple[int, int], np.ndarray] = {}
        self._anim_cache: dict[tuple[int, int], list] = {}
        self._step_cache: OrderedDict[tuple, np.ndarray] = OrderedDict()  # animated metatile sets
        self.anims = None  # TileAnims, set by the server when tile animations are available

    # ---------- primitives ----------
    def _palettes(self, ptr: int, first: int, count: int) -> np.ndarray:
        raw = np.frombuffer(self.rom.data, dtype="<u2", count=16 * (first + count), offset=ptr)
        raw = raw[16 * first:].reshape(count, 16).astype(np.uint32)
        rgb = np.stack([(raw & 0x1F), (raw >> 5) & 0x1F, (raw >> 10) & 0x1F], axis=-1)
        return ((rgb * 255 + 15) // 31).astype(np.uint8)

    def _tiles(self, ts_off: int, max_tiles: int) -> np.ndarray:
        """Return (max_tiles, 8, 8) array of 4bpp colour indices."""
        cached = self._tiles_cache.get(ts_off)
        if cached is not None:
            return cached
        ts = self.rom.tileset(ts_off)
        if ts.is_compressed:
            raw = lz77_decompress(self.rom.data, ts.tiles_ptr)
        else:
            raw = self.rom.data[ts.tiles_ptr: ts.tiles_ptr + max_tiles * 32]
        raw = raw[: max_tiles * 32]
        b = np.frombuffer(raw, dtype=np.uint8)
        pix = np.empty(b.size * 2, dtype=np.uint8)
        pix[0::2] = b & 0x0F  # low nibble is the left pixel
        pix[1::2] = b >> 4
        n = pix.size // 64
        tiles = np.zeros((max_tiles, 8, 8), dtype=np.uint8)
        tiles[:n] = pix[: n * 64].reshape(n, 8, 8)
        self._tiles_cache[ts_off] = tiles
        return tiles

    def map_palettes(self, primary: int, secondary: int) -> np.ndarray:
        """(16, 16, 3) BG palettes as loaded in VRAM: the first ones from the primary tileset
        (7 in FRLG, 6 in RSE), the rest up to 12 from the secondary."""
        p_ts, s_ts = self.rom.tileset(primary), self.rom.tileset(secondary)
        n_p, n_t = self.rom.pals_primary, self.rom.pals_total
        pals = np.zeros((16, 16, 3), dtype=np.uint8)
        pals[:n_p] = self._palettes(p_ts.palettes_ptr, 0, n_p)
        pals[n_p:n_t] = self._palettes(s_ts.palettes_ptr, n_p, n_t - n_p)
        return pals

    def _entries(self, primary: int, secondary: int) -> np.ndarray:
        """(1024, 8) metatile entries: tile index, flips and palette of each 8x8 quarter."""
        key = (primary, secondary)
        if key in self._entries_cache:
            return self._entries_cache[key]
        rom = self.rom
        p_ts, s_ts = rom.tileset(primary), rom.tileset(secondary)

        def entries(ptr: int, count: int) -> np.ndarray:
            count = min(count, (rom.size - ptr) // 16)
            out = np.zeros((count, 8), dtype=np.uint16)
            out[:] = np.frombuffer(rom.data, dtype="<u2", count=count * 8, offset=ptr).reshape(count, 8)
            return out

        e = np.zeros((NUM_METATILES_TOTAL, 8), dtype=np.uint16)
        n_p = rom.metatiles_primary
        pe = entries(p_ts.metatiles_ptr, n_p)
        se = entries(s_ts.metatiles_ptr, NUM_METATILES_TOTAL - n_p)
        e[: len(pe)] = pe
        e[n_p: n_p + len(se)] = se
        self._entries_cache[key] = e
        return e

    def anim_masks(self, primary: int, secondary: int) -> list:
        """[(TileAnim, bool mask over the 1024 metatiles that show its tiles)] for a tileset pair."""
        key = (primary, secondary)
        if key not in self._anim_cache:
            out = []
            if self.anims is not None:
                tile_idx = self._entries(primary, secondary) & 0x3FF
                for a in self.anims.for_pair(primary, secondary):
                    used = ((tile_idx >= a.dest) & (tile_idx < a.dest + a.count)).any(axis=1)
                    if used.any():
                        out.append((a, used))
            self._anim_cache[key] = out
        return self._anim_cache[key]

    def metatiles(self, primary: int, secondary: int, step: int | None = None) -> np.ndarray:
        """Return (1024, 16, 16, 3) RGB images of every metatile for a tileset pair, optionally
        with animated tiles at animation step `step`."""
        anims = self.anim_masks(primary, secondary) if step is not None else []
        key = (primary, secondary, step if anims else None)
        cache = self._step_cache if anims else self._metatile_cache
        cached = cache.get(key)
        if cached is not None:
            if anims:
                cache.move_to_end(key)
            return cached

        tiles = np.concatenate([
            self._tiles(primary, self.rom.tiles_primary),
            self._tiles(secondary, NUM_TILES_TOTAL - self.rom.tiles_primary),
        ])
        if anims:
            tiles = tiles.copy()
            for a, _mask in anims:
                n = min(a.count, NUM_TILES_TOTAL - a.dest)
                tiles[a.dest:a.dest + n] = self.anims.tiles_for_step(a, step)[:n]
        pals = self.map_palettes(primary, secondary)
        e = self._entries(primary, secondary)

        tile_idx = e & 0x3FF
        hflip = (e >> 10) & 1
        vflip = (e >> 11) & 1
        pal_idx = e >> 12

        t = tiles[tile_idx]  # (1024, 8, 8, 8)
        t = np.where(hflip[..., None, None].astype(bool), t[..., :, ::-1], t)
        t = np.where(vflip[..., None, None].astype(bool), t[..., ::-1, :], t)
        colors = pals[pal_idx[..., None, None], t]  # (1024, 8, 8, 8, 3)
        opaque = t != 0

        # Start with the backdrop colour (palette 0, colour 0), then bottom and top layers.
        out = np.empty((NUM_METATILES_TOTAL, 16, 16, 3), dtype=np.uint8)
        out[:] = pals[0, 0]
        for layer in range(2):
            for q in range(4):
                k = layer * 4 + q
                ys, xs = (q // 2) * 8, (q % 2) * 8
                region = out[:, ys:ys + 8, xs:xs + 8]
                np.copyto(region, colors[:, k], where=opaque[:, k][..., None])
        cache[key] = out
        if anims and len(cache) > STEP_CACHE_SIZE:  # ~0.8 MB each
            cache.popitem(last=False)
        return out

    def render_map(self, m: MapInfo) -> np.ndarray:
        """Return (h*16, w*16, 3) RGB image of a single map."""
        cached = self._map_cache.get(m.key)
        if cached is not None:
            return cached
        mt = self.metatiles(m.primary, m.secondary)
        blocks = np.frombuffer(self.rom.data, dtype="<u2", count=m.width * m.height,
                               offset=m.blocks_ptr).reshape(m.height, m.width)
        img = mt[blocks & 0x3FF]  # (h, w, 16, 16, 3)
        img = img.transpose(0, 2, 1, 3, 4).reshape(m.height * 16, m.width * 16, 3)
        self._map_cache[m.key] = img
        return img


# ---------- worlds (connected maps stitched together) ----------
@dataclass
class Placed:
    map: MapInfo
    x: int  # in metatiles
    y: int


@dataclass
class World:
    id: str
    name: str
    kind: str  # "overworld" or "interior"
    placed: list[Placed]
    width: int  # in metatiles
    height: int

    def map_at(self, mx: int, my: int) -> Placed | None:
        for p in self.placed:
            if p.x <= mx < p.x + p.map.width and p.y <= my < p.y + p.map.height:
                return p
        return None


def build_worlds(rom: Rom) -> list[World]:
    maps = {k: m for k, m in rom.maps.items() if m.width > 1 and m.height > 1}
    seen: set[str] = set()
    worlds: list[World] = []

    def neighbours(m: MapInfo):
        for c in m.connections:
            k = f"{c.group}.{c.num}"
            if k in maps and c.direction in (DIR_SOUTH, DIR_NORTH, DIR_WEST, DIR_EAST):
                yield c, maps[k]

    # Order roots so that the region's home town comes first: Pallet Town (Kanto) in FireRed and
    # LeafGreen, Littleroot Town (Hoenn) in Ruby, Sapphire and Emerald.
    home_name, region = ("Pallet Town", "Kanto") if rom.frlg else ("Littleroot Town", "Hoenn")
    home = next((k for k, m in sorted(maps.items(), key=lambda kv: tuple(map(int, kv[0].split("."))))
                 if m.name == home_name and m.map_type in (1, 2)), None)
    order = sorted(maps, key=lambda k: (k != home, tuple(map(int, k.split(".")))))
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
            for c, b in neighbours(a):
                if b.key in pos:
                    continue
                if c.direction == DIR_SOUTH:
                    bx, by = ax + c.offset, ay + a.height
                elif c.direction == DIR_NORTH:
                    bx, by = ax + c.offset, ay - b.height
                elif c.direction == DIR_WEST:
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
        connected = len(placed) > 1 or root.map_type in (1, 2, 3)  # town / city / route
        if root_key == home:
            name = region
        elif connected:
            towns = [p.map for p in placed if p.map.map_type in (1, 2)]
            name = (towns[0] if towns else root).name + " area"
        else:
            name = root.name
        worlds.append(World(root_key, name, "overworld" if connected else "interior",
                            placed, width, height))

    # Number interiors that share a name (e.g. multiple Mt. Moon floors).
    counts: dict[str, int] = {}
    for w in worlds:
        counts[w.name] = counts.get(w.name, 0) + 1
    idx: dict[str, int] = {}
    for w in worlds:
        if counts[w.name] > 1:
            idx[w.name] = idx.get(w.name, 0) + 1
            w.name = f"{w.name} ({idx[w.name]})"
    return worlds


def render_world(renderer: Renderer, world: World) -> np.ndarray:
    """Return (H, W, 4) RGBA image of a world; empty space is transparent."""
    img = np.zeros((world.height * 16, world.width * 16, 4), dtype=np.uint8)
    # Draw smaller maps last so they win any overlap with large neighbours.
    for p in sorted(world.placed, key=lambda p: -(p.map.width * p.map.height)):
        m = renderer.render_map(p.map)
        y0, x0 = p.y * 16, p.x * 16
        img[y0:y0 + m.shape[0], x0:x0 + m.shape[1], :3] = m
        img[y0:y0 + m.shape[0], x0:x0 + m.shape[1], 3] = 255
    return img


def read_warps(rom: Rom, m: MapInfo) -> list[dict]:
    """Warp events (doors, stairs, cave entrances) of a map."""
    ev = rom.ptr(m.header_offset + 4)
    if ev is None:
        return []
    warp_count = rom.u8(ev + 1)
    wp = rom.ptr(ev + 8)
    if wp is None or warp_count > 64:
        return []
    out = []
    for i in range(warp_count):
        x, y, _elev, warp_id, num, group = struct.unpack_from("<hhBBBB", rom.data, wp + i * 8)
        out.append({"x": x, "y": y, "warpId": warp_id, "dest": f"{group}.{num}"})
    return out
