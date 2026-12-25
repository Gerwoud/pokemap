"""Gold and Silver's maps: headers, blocks, connections and events, laid out into worlds and drawn
with their tilesets and day palettes.

Units: a block is 32×32 pixels (4×4 tiles of 8×8); positions (warps, people, world layout) are in
steps of 16×16 pixels, two per block, like the GBA games' metatiles. So a map of W×H blocks is
2W×2H in the world."""
from __future__ import annotations

from collections import deque
from dataclasses import dataclass, field

import numpy as np

from gbc.rom import GbcRom

TOWN, ROUTE, INDOOR, CAVE, ENV5, GATE, DUNGEON = range(1, 8)
PALETTE_AUTO, PALETTE_DAY, PALETTE_NITE, PALETTE_MORN, PALETTE_DARK = range(5)
NORTH, SOUTH, WEST, EAST = 8, 4, 2, 1  # the connection bits, in the order the connections follow
ROOF_TILESETS = {1, 2}  # Johto and Johto (modern): each town group has its own roof tiles
ROOF_FIRST_TILE, ROOF_TILES = 0x0A, 9
PAL_ROOF = 6
# What an indoor map is, by its tileset (a name for it after the town's)
KIND = {4: "house", 5: "Player's house", 6: "Pokémon Center", 7: "gate", 8: "port", 9: "lab", 10: "",
        11: "Poké Mart", 12: "mansion", 13: "Game Corner", 14: "", 15: "house", 16: "station", 17: "",
        18: "", 19: "Player's room", 20: "", 21: "", 22: "", 23: "", 24: "", 25: "", 26: "", 27: "", 28: ""}


def nice(name: str) -> str:
    """"NEW BARK TOWN" -> "New Bark Town", "MT.MORTAR" -> "Mt. Mortar"."""
    words = []
    for w in name.replace(".", ". ").split():
        words.append(w if w in ("S.S.",) else w[:1].upper() + w[1:].lower())
    words = [w.lower() if i and w.lower() in ("of", "the") else w for i, w in enumerate(words)]
    return " ".join(words).replace("Pkmn", "Pokémon").replace("S. S. ", "S.S. ")


@dataclass
class Connection:
    direction: int
    group: int
    num: int
    offset: int  # in steps: x for north/south, y for west/east, of the other map relative to this one


@dataclass
class MapInfo:
    key: str
    group: int
    num: int
    tileset: int
    environment: int
    location: int
    palette: int
    fish_group: int
    border: int
    blocks_w: int
    blocks_h: int
    blocks: bytes
    scripts_bank: int
    events: int  # file offset of the events
    connections: list[Connection] = field(default_factory=list)
    name: str = ""
    scripts: int = 0  # file offset of the map's scripts: scene scripts, then callbacks

    @property
    def width(self) -> int:  # in steps
        return self.blocks_w * 2

    @property
    def height(self) -> int:
        return self.blocks_h * 2

    @property
    def outdoor(self) -> bool:
        return self.environment in (TOWN, ROUTE)


@dataclass
class Placed:
    map: MapInfo
    x: int  # in steps
    y: int


@dataclass
class World:
    id: str
    name: str
    kind: str  # "overworld" or "interior"
    placed: list[Placed]
    width: int  # in steps
    height: int


def read_maps(rom: GbcRom) -> dict[str, MapInfo]:
    t = rom.at("MapGroupPointers")
    bank = rom.layout["MapGroupPointers"][0]
    starts = [rom.u16(t + 2 * g) for g in range(26)]
    counts = [(starts[g + 1] - starts[g]) // 9 for g in range(25)] + [rom.layout.get("last_group_maps", 11)]
    lm = rom.at("Landmarks")
    lm_bank = rom.layout["Landmarks"][0]
    maps: dict[str, MapInfo] = {}
    for g in range(26):
        for n in range(counts[g]):
            h = rom.offset(bank, starts[g] + 9 * n)
            d = rom.data
            attr = rom.offset(d[h], rom.u16(h + 3))
            blocks_w, blocks_h = d[attr + 2], d[attr + 1]
            blocks = rom.far(attr + 3)
            scripts_bank = d[attr + 6]
            events = rom.offset(scripts_bank, rom.u16(attr + 9))
            flags = d[attr + 11]
            conns, o = [], attr + 12
            for bit in (NORTH, SOUTH, WEST, EAST):
                if flags & bit:
                    y, x = rom.s8(o + 8), rom.s8(o + 9)
                    # the stored window position is -2 × the offset in blocks
                    offset = -x if bit in (NORTH, SOUTH) else -y
                    conns.append(Connection(bit, d[o], d[o + 1], offset))
                    o += 12
            location = d[h + 5]
            m = MapInfo(f"{g + 1}.{n + 1}", g + 1, n + 1, d[h + 1], d[h + 2], location, d[h + 7] & 0x0F, d[h + 8],
                        d[attr], blocks_w, blocks_h, bytes(d[blocks:blocks + blocks_w * blocks_h]), scripts_bank, events, conns)
            m.name = nice(rom.text(rom.offset(lm_bank, rom.u16(lm + 4 * location + 2)))) if location else ""
            m.scripts = rom.offset(scripts_bank, rom.u16(attr + 7))
            maps[m.key] = m
    return maps


SPRITE_VARS = 0xF0  # sprites from here on are variables the scripts set (variablesprite)
# From here on, sprites a new game hasn't set: the Pokémon you left at the Day Care (0xE0, 0xE1) and
# your room's decorations (0xF0-0xF3). They only stand there once you've left or put one there.
FIRST_UNSET_SPRITE = 0xE0


VARIABLESPRITE, SETEVENT = 0x6C, 0x33  # script commands: variablesprite index, sprite; setevent flag


def _new_game(rom: GbcRom) -> tuple[dict[int, int], set[int]]:
    """What InitializeEventsScript, which a new game runs, sets: {sprite: the sprite it starts as}
    (Sudowoodo, the rival at Olivine, the Rocket in Azalea, Fuchsia Gym's trainers disguised as
    Janine) and the event flags (people hidden until the story shows them)."""
    if getattr(rom, "_new_game", None) is None:
        from gbc.events import ARGS, ENDS  # events imports this module
        d, sprites, flags = rom.data, {}, set()
        if "InitializeEventsScript" in rom.layout:
            o = rom.at("InitializeEventsScript")
            for _ in range(400):
                op = d[o]
                if op == VARIABLESPRITE:
                    sprites[SPRITE_VARS + d[o + 1]] = d[o + 2]
                elif op == SETEVENT:
                    flags.add(rom.u16(o + 1))
                if op in ENDS or op >= len(ARGS):
                    break
                o += 1 + ARGS[op]
        rom._new_game = (sprites, flags)
    return rom._new_game


def variable_sprites(rom: GbcRom) -> dict[int, int]:
    return _new_game(rom)[0]


def hidden_at_start(rom: GbcRom) -> set[int]:
    return _new_game(rom)[1]


def read_events(rom: GbcRom, m: MapInfo) -> dict:
    """Warps, scripted spots, signs and people of a map, positions in steps."""
    d, o = rom.data, m.events + 2  # two filler bytes
    warps = []
    for _ in range(d[o]):
        y, x, dest, g, n = d[o + 1:o + 6]
        warps.append({"x": x, "y": y, "dest": f"{g}.{n}", "warpId": dest - 1})
        o += 5
    o += 1
    coords = []
    for _ in range(d[o]):
        scene, y, x = d[o + 1:o + 4]
        coords.append({"x": x, "y": y, "scene": scene, "script": rom.u16(o + 5)})
        o += 8
    o += 1
    signs = []
    for _ in range(d[o]):
        y, x, kind = d[o + 1:o + 4]
        signs.append({"x": x, "y": y, "kind": kind, "script": rom.offset(m.scripts_bank, rom.u16(o + 4))})
        o += 5
    o += 1
    people = []
    for _ in range(d[o]):
        e = d[o + 1:o + 14]
        var = {"var": e[0]} if e[0] in variable_sprites(rom) else {}  # the sprite is a variable: which
        people.append({**var, "sprite": variable_sprites(rom).get(e[0], e[0]), "y": e[1] - 4, "x": e[2] - 4, "movement": e[3], "radius": (e[4] & 0x0F, e[4] >> 4),
                       "hours": (rom.s8(o + 6), rom.s8(o + 7)), "palette": e[7] >> 4, "type": e[7] & 0x0F, "sight": e[8],
                       "script": rom.offset(m.scripts_bank, rom.u16(o + 10)), "flag": rom.u16(o + 12)})
        o += 13
    return {"warps": warps, "coords": coords, "signs": signs, "people": people}


def name_maps(rom: GbcRom, maps: dict[str, MapInfo]):
    """Outdoor maps keep their place's name; indoor ones get the kind of building after it
    ("Violet City Poké Mart", "Violet City building"), caves keep the cave's name. A number tells
    apart several with one name ("Union Cave (2)"); a town's own outdoor map keeps the plain name.
    Where the map list is known (Gold and Silver), each map gets its own name instead."""
    for m in maps.values():
        if m.outdoor and m.tileset == 8:  # the harbours of Olivine and Vermilion
            m.name = f"{m.name} port"
        if m.outdoor or m.environment in (CAVE, DUNGEON):
            continue
        kind = KIND.get(m.tileset, "") or "building"
        m.name = f"{m.name} {kind}".strip() if kind.lower() not in m.name.lower() else m.name
    seen: dict[str, list[MapInfo]] = {}
    for m in maps.values():
        seen.setdefault(m.name or f"Map {m.key}", []).append(m)
    for name, same in seen.items():
        outside = [m for m in same if m.outdoor]
        if len(outside) > 1:  # a town and its harbour: the town keeps the name
            outside = [m for m in outside if m.environment == TOWN] or outside
        rest = [m for m in same if not (len(outside) == 1 and m is outside[0])]
        if len(outside) == 1:
            outside[0].name = name
        owned = len(outside) == 1
        for i, m in enumerate(rest):
            m.name = name if len(rest) == 1 and not owned else f"{name} ({i + 1 + owned})"
    if rom.layout.get("MapNames") == "pokegold":  # Gold and Silver's maps have names: floors, gates, houses
        from gbc.map_names import MAP_NAMES
        for key, m in maps.items():
            m.name = MAP_NAMES.get(key, m.name)


def build_worlds(maps: dict[str, MapInfo]) -> list[World]:
    """Outdoor maps joined by their connections into one world each; every other map is a world
    of its own. New Bark Town's world (Johto) comes first."""
    seen: set[str] = set()
    worlds: list[World] = []
    home = next((m.key for m in maps.values() if m.name == "New Bark Town" and m.outdoor), None)
    order = sorted(maps, key=lambda k: (k != home, not maps[k].outdoor, tuple(map(int, k.split(".")))))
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
                b = maps.get(f"{c.group}.{c.num}")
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
        outdoor = root.outdoor
        if root_key == home:
            name = "Johto"
        elif outdoor and len(placed) > 1:
            towns = [p.map for p in placed if p.map.environment == TOWN]
            name = "Kanto" if any(t.name == "Pallet Town" for t in towns) else (towns[0] if towns else root).name + " area"
        else:
            name = root.name
        worlds.append(World(root_key, name, "overworld" if outdoor else "interior", placed, width, height))
    return worlds


def _rgb(c: int) -> tuple[int, int, int]:
    r, g, b = c & 31, (c >> 5) & 31, (c >> 10) & 31
    return ((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2))


class Renderer:
    """Draws maps block by block. A block's pixels depend on the tileset, the palettes (the map's
    environment and time of day) and, for Johto towns, the map group's roof."""

    def __init__(self, rom: GbcRom):
        self.rom = rom
        self._tiles: dict[tuple, np.ndarray] = {}   # (tileset, roof) -> tile pixels (n, 8, 8) of color 0-3
        self._blocks: dict[tuple, np.ndarray] = {}  # (tileset, group, environment, palette) -> (n, 32, 32, 3)
        self._maps: dict[str, np.ndarray] = {}

    def _tileset(self, ts: int) -> tuple[int, int, int]:
        o = self.rom.at("Tilesets") + 15 * ts
        return self.rom.far(o), self.rom.far(o + 3), self.rom.offset(self.rom.layout["PalMapBank"], self.rom.u16(o + 13))

    def _roof(self, ts: int, group: int) -> int:
        if ts not in ROOF_TILESETS:
            return -1
        r = self.rom.data[self.rom.at("MapGroupRoofs") + group]
        return -1 if r == 0xFF else r

    def tiles(self, ts: int, group: int) -> np.ndarray:
        roof = self._roof(ts, group)
        key = (ts, roof)
        if key not in self._tiles:
            gfx = bytearray(self.rom.lz(self._tileset(ts)[0]))
            gfx = gfx.ljust(0x80 * 16, b"\0")[:0x80 * 16]
            if roof >= 0:
                src = self.rom.at("Roofs") + roof * ROOF_TILES * 16
                gfx[ROOF_FIRST_TILE * 16:(ROOF_FIRST_TILE + ROOF_TILES) * 16] = self.rom.data[src:src + ROOF_TILES * 16]
            raw = np.frombuffer(bytes(gfx), dtype=np.uint8).reshape(-1, 8, 2)
            bits = np.arange(7, -1, -1)
            lo = (raw[:, :, 0:1] >> bits) & 1
            hi = (raw[:, :, 1:2] >> bits) & 1
            self._tiles[key] = (lo | (hi << 1)).astype(np.uint8)  # (n, 8, 8)
        return self._tiles[key]

    def palettes(self, environment: int, palette: int, group: int) -> np.ndarray:
        """The 8 background palettes (8, 4, 3) as the game sets them for this map in the daytime."""
        rom = self.rom
        # Caves that need Flash are black until you use it; drawn as with Flash, in the night colours
        time = {PALETTE_AUTO: 1, PALETTE_DAY: 1, PALETTE_NITE: 2, PALETTE_MORN: 0, PALETTE_DARK: 2}.get(palette, 1)
        ptrs = rom.at("EnvironmentColorsPointers")
        bank = rom.layout["EnvironmentColorsPointers"][0]
        row = rom.offset(bank, rom.u16(ptrs + 2 * environment)) + 8 * time
        base = rom.at("TilesetBGPalette")
        pals = np.zeros((8, 4, 3), dtype=np.uint8)
        for p in range(8):
            idx = rom.data[row + p]
            for c in range(4):
                pals[p, c] = _rgb(rom.u16(base + idx * 8 + c * 2))
        if environment in (TOWN, ROUTE):  # the roof's two middle colors are the map group's
            roof = rom.at("RoofPals") + group * 8 + (4 if time >= 2 else 0)
            for c in range(2):
                pals[PAL_ROOF, c + 1] = _rgb(rom.u16(roof + c * 2))
        return pals

    def blocks(self, m: MapInfo) -> np.ndarray:
        key = (m.tileset, m.group, m.environment, m.palette)
        if key not in self._blocks:
            rom = self.rom
            _, meta, palmap = self._tileset(m.tileset)
            tiles = self.tiles(m.tileset, m.group)
            pals = self.palettes(m.environment, m.palette, m.group)
            group_pal = rom.data[rom.at("MapGroupPalettes") + m.group - 1]
            n = 256
            ids = np.frombuffer(rom.data[meta:meta + n * 16], dtype=np.uint8).reshape(n, 4, 4)
            out = np.zeros((n, 32, 32, 3), dtype=np.uint8)
            tile_pal = np.zeros(256, dtype=np.uint8)
            for t in range(256):
                b = rom.data[palmap + t // 2]
                v = (b >> 4 if t & 1 else b) & 0x0F
                tile_pal[t] = (group_pal if v & 0x08 else v) & 0x07
            for ty in range(4):
                for tx in range(4):
                    t = ids[:, ty, tx]
                    px = tiles[t % len(tiles)]                       # (n, 8, 8) color indices
                    out[:, ty * 8:ty * 8 + 8, tx * 8:tx * 8 + 8] = pals[tile_pal[t][:, None, None], px]
            self._blocks[key] = out
        return self._blocks[key]

    def map_image(self, m: MapInfo) -> np.ndarray:
        """The whole map, (H*32, W*32, 4) RGBA."""
        if m.key not in self._maps:
            blocks = self.blocks(m)
            ids = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w)
            img = blocks[ids]  # (h, w, 32, 32, 3)
            img = img.transpose(0, 2, 1, 3, 4).reshape(m.blocks_h * 32, m.blocks_w * 32, 3)
            self._maps[m.key] = np.dstack([img, np.full(img.shape[:2], 255, np.uint8)])
        return self._maps[m.key]

    def world_tile(self, w: World, tx: int, ty: int, size: int = 256) -> np.ndarray | None:
        """size×size pixels of a world at (tx, ty) in tiles of that size."""
        x0, y0 = tx * size, ty * size
        out = np.zeros((size, size, 4), dtype=np.uint8)
        any_ = False
        for p in w.placed:
            px, py = p.x * 16, p.y * 16
            pw, ph = p.map.width * 16, p.map.height * 16
            ix0, iy0 = max(x0, px), max(y0, py)
            ix1, iy1 = min(x0 + size, px + pw), min(y0 + size, py + ph)
            if ix0 >= ix1 or iy0 >= iy1:
                continue
            img = self.map_image(p.map)
            out[iy0 - y0:iy1 - y0, ix0 - x0:ix1 - x0] = img[iy0 - py:iy1 - py, ix0 - px:ix1 - px]
            any_ = True
        return out if any_ else None
