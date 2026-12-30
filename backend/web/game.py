"""What every loaded game can do, whichever console it's from: map tiles at any zoom, and the
way back outside. gba_game.py and ds_game.py fill in how each reads and draws its maps."""
from __future__ import annotations

import io
import threading
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image

from web.config import GAMES, MIN_ZOOM, REGIONS, TILE
from web.images import LRU, png_bytes


UNAVAILABLE = "not available for this game"


class Later:
    """A part of a game read the first time it's asked for, not at start: the map opens without
    it (the team simulator's data, the roaming Pokémon). `make(game)` reads it, through
    game._read, so a failure leaves None like any other part."""

    def __init__(self, what: str, make):
        self.what, self.make = what, make

    def __set_name__(self, owner, name):
        self.name = name

    def __get__(self, game, owner=None):
        if game is None:
            return self
        with game.lock:  # the server's threads may ask at once
            if self.name not in game.__dict__:
                game.__dict__[self.name] = game._read(self.what, lambda: self.make(game))
        return game.__dict__[self.name]


class NotFound(Exception):
    """The ROM has nothing for this request; the message goes to the browser."""


_EMPTY = np.zeros((0, 0, 4), np.uint8)  # in the pixel cache: a tile with nothing on it

class Game:
    """A parsed ROM with its worlds and a tile pyramid cache. Subclasses set `rom` and `worlds`,
    and leave None for the kinds of data they can't read."""

    renderer = doors = field_effects = None
    encounters = items = trainers = events = dex = battle = battle_art = summary_art = npcs = sprites = None
    secret_bases = None  # Emerald
    fly: list = []  # where Fly lands (replaced, never changed in place)
    roamers: dict = {"routes": [], "who": {}, "level": 0}

    def __init__(self, rid: str, path: Path):
        self.id = rid
        self.path = path
        self.tiles = LRU(20000)  # (world, z, x, y) -> png bytes | None (empty)
        self.pngs: dict[tuple, bytes | None] = {}  # sprites, icons and overlays
        self.lock = threading.RLock()  # the tile caches and the renderers' caches are shared
        self._building: dict[tuple, threading.Lock] = {}  # tile key -> lock while it's being built
        # Pixels of the tiles built last, so a zoomed-out tile builds from its children's pixels
        # without making (and reading back) a PNG of each: only the tiles the page asks for become
        # PNGs. 64 MB at most.
        self._fresh = LRU(256)
        self._escapes: dict | None = None

    # ----- for the subclasses -----
    def world_detail(self, w) -> dict:
        """A world's maps, with their positions, doors and wild Pokémon."""
        raise NotImplementedError

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        """The tiles of a map where a kind of encounter happens, as an image in one color."""
        raise NotImplementedError

    # ----- what the routes ask for -----
    # The defaults serve the GBA and DS games, whose readers are objects with one shared design
    # (`encounters.to_json()`, `trainers.by_map`, `sprites.render()`...). The Game Boy games
    # override these and answer from their own readers.
    def _need(self, part):
        if part is None:
            raise NotFound(UNAVAILABLE)
        return part

    def encounters_json(self) -> dict:
        return self.encounters.to_json() if self.encounters else {"maps": {}, "species": {}}

    def mon_icon(self, species: int, frames: int) -> np.ndarray | None:
        """A Pokémon's menu icon; with frames=2, both frames side by side."""
        return self._need(self.encounters).icon_rgba(species, frames)

    def trainers_json(self) -> dict:
        return {"maps": self.trainers.by_map if self.trainers else {}}

    def trainer_pic(self, pic: int) -> np.ndarray | None:
        return self._need(self.trainers).pic_rgba(pic)

    def npcs_json(self) -> dict:
        badges = []
        if self.npcs and self.npcs.badges:
            for flag, b in sorted(self.npcs.badges.by_flag.items()):
                leader = self.trainers.trainer(b["leader"])["name"] if self.trainers else ""
                badges.append({"flag": flag, "badge": b["badge"], "leader": leader})
        return {"maps": self.npcs.by_map if self.npcs else {}, "badges": badges, "fly": self.fly or [], "roamers": self.roamers or Game.roamers}

    def npc_sprite(self, gfx: int, facing: str) -> np.ndarray | None:
        return self._need(self.sprites).render(gfx, facing)

    def npc_sheet(self, gfx: int) -> np.ndarray | None:
        """A walking sheet: rows down, up, left, right; columns standing and two steps."""
        self._need(self.field_effects)
        return self.sprites.sheet(gfx)

    def arrow_sheet(self) -> np.ndarray | None:
        """The exit arrow's frames."""
        return self._need(self.field_effects).arrow_sheet()

    def door_sheet(self, key: str, x: int, y: int) -> np.ndarray | None:
        """A door's closed and three opening frames, side by side."""
        doors = self._need(self.doors)
        return doors.sheet(self.map_or_404(key), x, y)

    def events_json(self) -> dict:
        return {"maps": self.events.by_map if self.events else {}}

    def item_names(self) -> dict[int, str]:
        return {i: v["name"] for i, v in self.items.items.items()} if self.items else {}

    def items_json(self) -> dict:
        rope = next((i for i, name in self.item_names().items() if name == "Escape Rope"), None)
        return {"maps": self.items.by_map if self.items else {}, "rope": rope}

    def item_icon(self, item: int) -> np.ndarray | None:
        return self._need(self.items).icon_rgba(item)

    def item_ball(self) -> np.ndarray | None:
        """The sprite of an item lying on the ground."""
        gfx = self._need(self.items).ball_gfx_id
        return None if gfx is None else self.sprites.render(gfx)

    # ----- what only some games have: NotFound unless the subclass draws it -----
    def save_layout(self) -> dict:
        """Where a save file keeps things, for reading one in the browser (the GBA games' layouts
        are in the page itself)."""
        raise NotFound("not available for this game")

    def world_png(self, w) -> np.ndarray:
        """The whole world as one picture."""
        raise NotFound("no picture of the whole world for this game")

    def terrain_rgba(self, key: str) -> np.ndarray | None:
        """A map's terrain overlay: walls, water, grass and ledges, a pixel a step."""
        raise NotFound("no terrain for this game")

    def tile_info(self, key: str) -> dict:
        """What each step of a map is like to walk on, for the tile inspector."""
        raise NotFound("no terrain for this game")

    def _native_tile(self, w, tx: int, ty: int) -> np.ndarray | None:
        """256×256 pixels of a world at full size."""
        raise NotImplementedError

    def is_outside(self, w) -> bool:
        raise NotImplementedError

    def _nodes(self, w) -> list:
        """What the search for a way out steps through: worlds, or single rooms in DS games."""
        raise NotImplementedError

    def _world_of_node(self, node):
        raise NotImplementedError

    def _outside_nodes(self) -> set:
        raise NotImplementedError

    def _links(self) -> list[tuple]:
        """Every warp between two worlds: (from node, x, y, to node, x, y), see _nodes."""
        raise NotImplementedError

    # ----- shared -----
    @property
    def name(self) -> str:
        return GAMES.get(self.rom.code[:3], self.rom.title)

    @property
    def region(self) -> str:
        return REGIONS.get(self.rom.code[:3], "")

    def has_mirage(self) -> bool:
        return False

    def features(self) -> dict:
        """What the page turns on for this game, sent with its summary: the region its Pokédex is
        named after, and the parts only some games have."""
        out = {"region": self.region, "secretBases": self.secret_bases is not None, "mirage": self.has_mirage(),
               "battle": self.has_battle(), "worldPicture": type(self).world_png is not Game.world_png}
        if self.player_sprites():
            out["player"] = self.player_sprites()
        return out

    def has_battle(self) -> bool:
        """Whether the team simulator works here (without reading its data just to say so)."""
        return self.battle is not None

    def player_sprites(self) -> list[int] | None:
        """The player's overworld sprites (the boy's, then the girl's where there is one), for
        standing them where a save file was saved; None where the page can't draw them."""
        return None

    def png(self, key: tuple, make, missing: str) -> bytes:
        """An image made once and kept: make() returns its pixels, or None if there is none."""
        if key not in self.pngs:
            arr = make()
            self.pngs[key] = None if arr is None else png_bytes(arr)
        if self.pngs[key] is None:
            raise NotFound(missing)
        return self.pngs[key]

    def prewarm(self):
        """Work to do in the background right after starting."""
        self.warm_overview()

    def anim_tile_png(self, w, z: int, x: int, y: int) -> bytes | None:
        """A tile as a vertical strip of animation frames; here always one."""
        return self.tile_png(w, z, x, y)

    # ----- the way outside -----
    def escape(self, w) -> dict | None:
        """Where an Escape Rope brings you from a world: {world, name, x, y}, or None outside.
        That's the end of the shortest way out through its exits; failing that, the shortest way
        in from outside, then the town it's named after, then the whole main map (no x and y)."""
        if self.is_outside(w):
            return None
        if self._escapes is None:
            self._escapes = self._find_escapes()
        at = next((self._escapes[n] for n in self._nodes(w) if n in self._escapes), None)
        if at is None:
            town = next(((o, p) for o in self.worlds if self.is_outside(o)
                         for p in o.placed if p.map.name == w.placed[0].map.name), None)
            if town is None:
                return {"world": self.worlds[0].id, "name": self.worlds[0].name}
            o, p = town
            return {"world": o.id, "name": p.map.name, "x": p.x + p.map.width // 2, "y": p.y + p.map.height // 2}
        node, x, y = at
        there = self._world_of_node(node)
        place = next((p.map.name for p in there.placed
                      if p.x <= x < p.x + p.map.width and p.y <= y < p.y + p.map.height), there.name)
        return {"world": there.id, "name": place, "x": x, "y": y}

    def _find_escapes(self) -> dict:
        links, found = self._links(), {}
        outside = self._outside_nodes()
        out_of, into = {}, {}
        for a, ax, ay, b, bx, by in links:
            out_of.setdefault(b, []).append((a, (b, bx, by)))  # a's exit arrives in b
            into.setdefault(a, []).append((b, (a, ax, ay)))    # b is entered from a
        for step in (out_of, into):
            # Breadth first from outside, so every world gets its shortest way.
            queue = deque((node, None) for node in sorted(outside))
            seen = set(outside)
            while queue:
                node, spot = queue.popleft()
                for nxt, here in step.get(node, []):
                    if nxt not in seen:
                        seen.add(nxt)
                        found.setdefault(nxt, spot or here)
                        queue.append((nxt, spot or here))
        return found

    # ----- tiles -----
    def tile_array(self, w, z: int, x: int, y: int) -> np.ndarray | None:
        span = TILE * 2.0 ** -z  # world pixels covered by this tile
        top = self.top(w)  # tall things may reach above the world's first row
        if x < 0 or (y + 1) * span <= -top or x * span >= w.width * 16 or y * span >= w.height * 16:
            return None
        if z == 0:
            with self.lock:  # the renderers' caches are shared
                return self._native_tile(w, x, y)
        if z > 0:
            f = 2 ** z
            base = self.tile_array(w, 0, x // f, y // f)
            if base is None:
                return None
            s = TILE // f
            crop = base[(y % f) * s:(y % f + 1) * s, (x % f) * s:(x % f + 1) * s]
            return crop.repeat(f, axis=0).repeat(f, axis=1)
        # z < 0: build from four children, downsampled 2x (box filter)
        canvas = np.zeros((TILE * 2, TILE * 2, 4), dtype=np.uint8)
        any_ = False
        for dy in range(2):
            for dx in range(2):
                child = self._pixels(w, z + 1, x * 2 + dx, y * 2 + dy)
                if child is not None:
                    canvas[dy * TILE:(dy + 1) * TILE, dx * TILE:(dx + 1) * TILE] = child
                    any_ = True
        if not any_:
            return None
        # Each 2×2 block's average, its colours weighted by how opaque they are (so a map's
        # edge doesn't darken toward the empty sea): premultiplied, in Pillow's C code.
        return np.asarray(Image.fromarray(canvas, "RGBA").convert("RGBa").reduce(2).convert("RGBA"))

    def top(self, w) -> int:
        """Pixels above a world's first row that its tiles cover (the DS games' tall things)."""
        return 0

    def warm_overview(self):
        """Build every zoomed-out tile of the main region (and with them every level below),
        so the first look at a game, zoomed out to fit, doesn't wait for them."""
        w = self.worlds[0]
        span = TILE * 2 ** -MIN_ZOOM
        for ty in range(-1 if self.top(w) else 0, -(-w.height * 16 // span)):
            for tx in range(-(-w.width * 16 // span)):
                self.tile_png(w, MIN_ZOOM, tx, ty)

    def _pixels(self, w, z: int, x: int, y: int) -> np.ndarray | None:
        """A tile's pixels, for the tile above it: kept ones, its PNG read back if the page already
        asked for it, or built now (and kept, but not made into a PNG)."""
        key = (w.id, z, x, y)
        with self.lock:
            arr = self._fresh.get(key)
            png = self.tiles.get(key) if arr is None and key in self.tiles else None
            if arr is None and key in self.tiles and png is None:
                return None  # known to be empty
        if arr is not None:
            return None if arr is _EMPTY else arr
        if png is not None:
            return np.asarray(Image.open(io.BytesIO(png)).convert("RGBA"))
        arr = self.tile_array(w, z, x, y)
        with self.lock:
            self._fresh.put(key, _EMPTY if arr is None else arr)
        return arr

    def tile_png(self, w, z: int, x: int, y: int) -> bytes | None:
        """Each tile is built once, under its own lock: a zoomed-out tile waits only for the
        tiles beneath it, so the browser's tiles don't queue behind the overview being warmed.
        A tile only ever waits for tiles of a closer zoom, so two can't wait for each other.
        self.lock is never held while waiting for a tile's lock."""
        key = (w.id, z, x, y)
        with self.lock:
            if key in self.tiles:
                return self.tiles.get(key)
            building = self._building.setdefault(key, threading.Lock())
        with building:
            with self.lock:
                if key in self.tiles:  # built by another thread while this one waited
                    return self.tiles.get(key)
            arr = self.tile_array(w, z, x, y)
            png = None if arr is None else png_bytes(arr)
            with self.lock:
                self.tiles.put(key, png)
                self._fresh.put(key, _EMPTY if arr is None else arr)
                self._building.pop(key, None)
            return png
