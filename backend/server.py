"""PokéMap backend: reads ROMs from ../roms and serves map tiles + metadata.

Run:  python backend/server.py   then open http://localhost:8000
"""
from __future__ import annotations

import io
import json
import mimetypes
import os
import re
import socket
import sys
import threading
import traceback
from collections import OrderedDict, deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlparse

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from render import Renderer, World, build_worlds, read_warps, render_world  # noqa: E402
from buildings import name_worlds  # noqa: E402
from anim import STEP_MS, TileAnims  # noqa: E402
from doors import Doors  # noqa: E402
from rom import Rom  # noqa: E402
from encounters import Encounters  # noqa: E402
from items import Items  # noqa: E402
from sprites import FieldEffects, ObjectSprites  # noqa: E402
from trainers import Trainers  # noqa: E402
from dex import Dex  # noqa: E402
from events import MapEvents  # noqa: E402
from npcs import Npcs  # noqa: E402
from places import find_fly_spots, find_roamer_routes, roamer_notes  # noqa: E402
from scripts import ScriptWalker  # noqa: E402
from weather import weather_areas  # noqa: E402
from terrain import terrain_rgba, tile_info  # noqa: E402
from nds import NdsRom  # noqa: E402
from gen4 import CHUNK, open_maps, prerender  # noqa: E402
from ds_encounters import open_encounters  # noqa: E402
import ds_people  # noqa: E402
from ds_people import open_people  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ROM_DIR = Path(os.environ.get("POKEMAP_ROM_DIR", ROOT / "roms"))
FRONTEND_DIR = ROOT / "frontend"
CACHE_DIR = Path(os.environ.get("POKEMAP_CACHE_DIR", ROOT / "cache"))
TILE = 256
GAMES = {"BPR": "FireRed", "BPG": "LeafGreen", "BPE": "Emerald", "AXV": "Ruby", "AXP": "Sapphire",
         "CPU": "Platinum", "IPK": "HeartGold", "IPG": "SoulSilver", "IRB": "Black", "IRA": "White"}
PRERENDER = threading.Lock()  # one DS game at a time: each pool holds its own copy of the maps
COUNTERPART = {"BPR": "BPG", "BPG": "BPR", "AXV": "AXP", "AXP": "AXV", "IPK": "IPG", "IPG": "IPK",
               "IRB": "IRA", "IRA": "IRB"}
MIN_ZOOM, MAX_ZOOM = -6, 3

_EMPTY_PNG: bytes
_buf = io.BytesIO()
Image.new("RGBA", (1, 1), (0, 0, 0, 0)).save(_buf, "PNG")
_EMPTY_PNG = _buf.getvalue()


def png_bytes(arr: np.ndarray) -> bytes:
    buf = io.BytesIO()
    Image.fromarray(arr).save(buf, "PNG", compress_level=3)
    return buf.getvalue()


class LRU(OrderedDict):
    def __init__(self, cap: int):
        super().__init__()
        self.cap = cap

    def get(self, k, default=None):
        if k in self:
            self.move_to_end(k)
            return self[k]
        return default

    def put(self, k, v):
        self[k] = v
        self.move_to_end(k)
        while len(self) > self.cap:
            self.popitem(last=False)


class LoadedRom:
    """A parsed ROM with its worlds and a tile pyramid cache."""

    _escapes: dict | None = None

    def __init__(self, rid: str, path: Path):
        self.id = rid
        self.path = path
        self.rom = Rom(str(path))
        self.renderer = Renderer(self.rom)
        self.renderer.anims = TileAnims(self.rom) if os.environ.get("POKEMAP_ANIMATE", "1") != "0" else None
        self.doors = Doors(self.rom, self.renderer)
        self.worlds = build_worlds(self.rom)
        try:
            self.encounters = Encounters(self.rom)
        except Exception as e:  # keep the map viewer working without encounter data
            print(f"Encounter data unavailable for {path.name}: {e}")
            self.encounters = None
        self.icons: dict[tuple[int, int], bytes | None] = {}
        try:
            self.items = Items(self.rom)
        except Exception as e:  # keep the map viewer working without item data
            print(f"Item data unavailable for {path.name}: {e}")
            self.items = None
        self.item_pngs: dict[str, bytes | None] = {}
        self.sprites = ObjectSprites(self.rom)
        self.field_effects = FieldEffects(self.rom, self.sprites)
        species = self.encounters.species_names if self.encounters else {}
        item_names = {k: v["name"] for k, v in self.items.items.items()} if self.items else {}
        move_base = self.items.move_names_base if self.items else None
        try:
            self.trainers = Trainers(self.rom, species, item_names, move_base)
        except Exception as e:  # keep the map viewer working without trainer data
            print(f"Trainer data unavailable for {path.name}: {e}")
            self.trainers = None
        try:
            self.events = MapEvents(self.rom, species, self.items.items if self.items else {})
        except Exception as e:  # keep the map viewer working without static/gift/shop data
            print(f"Event data unavailable for {path.name}: {e}")
            self.events = None
        try:
            self.dex = Dex(self.rom, species, item_names, move_base)
            if self.dex.stats is None:
                raise ValueError("base stats table not found")
        except Exception as e:  # keep the map viewer working without Pokédex data
            print(f"Pokédex data unavailable for {path.name}: {e}")
            self.dex = None
        try:
            self.npcs = Npcs(self.rom, self.items.ball_gfx_id if self.items else None,
                             move_name=self.dex.move_name if self.dex else None,
                             trainer_name=(lambda t: self.trainers.trainer(t)["name"]) if self.trainers else None,
                             item_names=item_names, species_names=species)
        except Exception as e:  # keep the map viewer working without people and signs
            print(f"NPC data unavailable for {path.name}: {e}")
            self.npcs = None
        try:
            self.fly = find_fly_spots(self.rom)
            self.roamer_routes = find_roamer_routes(self.rom)
            notes, level = roamer_notes(self.rom, species)
            self.roamers = {"routes": self.roamer_routes, "who": notes if self.roamer_routes else {}, "level": level}
        except Exception as e:  # keep the map viewer working without fly destinations
            print(f"Fly destinations unavailable for {path.name}: {e}")
            self.fly = []
            self.roamer_routes = []
            self.roamers = {"routes": [], "who": {}, "level": 0}
        self.pngs: dict[tuple, bytes | None] = {}  # misc sprite cache: npc, trainer and Pokémon pics
        self.world_by_id = {w.id: w for w in self.worlds}
        self.world_of_map: dict[str, tuple[World, int, int]] = {}
        for w in self.worlds:
            for p in w.placed:
                self.world_of_map[p.map.key] = (w, p.x, p.y)
        try:
            name_worlds(self.rom, self.worlds, self.world_of_map, self.npcs, self.events, self.trainers)
        except Exception as e:  # keep the plain numbered names
            print(f"Building names unavailable for {path.name}: {e}")
        self.tiles = LRU(20000)  # (world, z, x, y) -> png bytes | None (empty)
        self.anim_tiles = LRU(3000)  # same key -> png strip of animation frames
        self.lock = threading.RLock()  # tile building is recursive and shares caches

    # ----- metadata -----
    def summary(self) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title,
                "code": self.rom.code, "version": self.rom.version, "mapCount": len(self.rom.maps),
                "game": GAMES.get(self.rom.code[:3], self.rom.title),
                "counterpart": APP.counterpart(self) if APP else None,
                "worlds": [{"id": w.id, "name": w.name, "base": getattr(w, "base", None), "kind": w.kind,
                            "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def world_detail(self, w: World) -> dict:
        maps = []
        for p in w.placed:
            m = p.map
            warps = []
            all_warps = read_warps(self.rom, m)
            dead = self.doors.dead_warps(m, all_warps)
            for i, wp in enumerate(all_warps):
                if i in dead:  # leftover warp beside a real exit; it never fires in-game
                    continue
                dest = self.world_of_map.get(wp["dest"])
                entry = {"x": p.x + wp["x"], "y": p.y + wp["y"], "destMap": wp["dest"]}
                door = self.doors.door_at(m, wp["x"], wp["y"])
                if door:  # animated door: height in tiles, and where to fetch its frames
                    entry.update(door=door, doorUrl=f"door/{m.key}/{wp['x']}/{wp['y']}.png")
                arrow = self.doors.arrow_at(m, wp["x"], wp["y"])
                if arrow:
                    entry["arrow"] = arrow
                if dest:
                    dw, dx, dy = dest
                    dm = self.rom.maps[wp["dest"]]
                    dwarps = read_warps(self.rom, dm)
                    if wp["warpId"] < len(dwarps):
                        tx, ty = dwarps[wp["warpId"]]["x"], dwarps[wp["warpId"]]["y"]
                    else:
                        tx, ty = dm.width // 2, dm.height // 2
                    # outside, the town the door leads to says more than "Kanto"
                    entry.update(destWorld=dw.id, destName=dm.name if len(dw.placed) > 1 else dw.name, destX=dx + tx, destY=dy + ty)
                warps.append(entry)
            spawns = []
            if self.encounters:
                for sp in self.encounters.spawns(m):
                    spawns.append({**sp, "x": p.x + sp["x"], "y": p.y + sp["y"], "map": m.key})
            try:
                walker = self.npcs.walker if self.npcs else ScriptWalker(self.rom)
                areas = weather_areas(self.rom, walker, m)
            except Exception:  # weather is decoration
                areas = {}
            maps.append({"key": m.key, "name": m.name, "x": p.x, "y": p.y, "w": m.width,
                         "weatherAreas": areas,
                         "spawns": spawns,
                         "h": m.height, "mapType": m.map_type, "weather": self.rom.data[m.header_offset + 22], "warps": warps,
                         "primaryTileset": f"{m.primary + 0x08000000:#010x}",
                         "secondaryTileset": f"{m.secondary + 0x08000000:#010x}"})
        return {"id": w.id, "name": w.name, "kind": w.kind, "width": w.width,
                "height": w.height, "tile": TILE, "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": STEP_MS,
                "maps": maps, "escape": self.escape(w)}

    # ----- the way outside -----
    def is_outside(self, w) -> bool:
        """The main map, and other map groups with a town on them (the Sevii Islands, Sootopolis)."""
        return w is self.worlds[0] or (w.kind == "overworld" and any(p.map.map_type in (1, 2) for p in w.placed))

    def _links(self) -> list[tuple]:
        """Every warp between two worlds: (from node, x, y, to node, x, y), see _nodes."""
        out = []
        for key, (w, px, py) in self.world_of_map.items():
            m = self.rom.maps[key]
            for wp in read_warps(self.rom, m):
                dest = self.world_of_map.get(wp["dest"])
                if dest is None or dest[0] is w:
                    continue
                dm = self.rom.maps[wp["dest"]]
                there = read_warps(self.rom, dm)
                tx, ty = ((there[wp["warpId"]]["x"], there[wp["warpId"]]["y"]) if wp["warpId"] < len(there)
                          else (dm.width // 2, dm.height // 2))
                out.append((w.id, px + wp["x"], py + wp["y"], dest[0].id, dest[1] + tx, dest[2] + ty))
        return out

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

    def _nodes(self, w) -> list:
        """What the search for a way out steps through: worlds here, single rooms in DS games."""
        return [w.id]

    def _world_of_node(self, node):
        return self.world_by_id[node]

    def _outside_nodes(self) -> set:
        return {w.id for w in self.worlds if self.is_outside(w)}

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
    def _native_tile(self, w: World, tx: int, ty: int) -> np.ndarray | None:
        x0, y0 = tx * TILE, ty * TILE
        out = None
        for p in w.placed:
            px, py = p.x * 16, p.y * 16
            pw, ph = p.map.width * 16, p.map.height * 16
            ix0, iy0 = max(x0, px), max(y0, py)
            ix1, iy1 = min(x0 + TILE, px + pw), min(y0 + TILE, py + ph)
            if ix0 >= ix1 or iy0 >= iy1:
                continue
            if out is None:
                out = np.zeros((TILE, TILE, 4), dtype=np.uint8)
            img = self.renderer.render_map(p.map)
            out[iy0 - y0:iy1 - y0, ix0 - x0:ix1 - x0, :3] = img[iy0 - py:iy1 - py, ix0 - px:ix1 - px]
            out[iy0 - y0:iy1 - y0, ix0 - x0:ix1 - x0, 3] = 255
        return out

    # ----- animated tiles -----
    def _blocks_in_tile(self, w: World, tx: int, ty: int):
        """For each map overlapping native tile (tx, ty): (placed map, metatile ids of the
        overlapping block rectangle, its top-left in tile pixels, the crop inside it)."""
        x0, y0 = tx * TILE, ty * TILE
        for p in w.placed:
            m = p.map
            px, py = p.x * 16, p.y * 16
            ix0, iy0 = max(x0, px), max(y0, py)
            ix1, iy1 = min(x0 + TILE, px + m.width * 16), min(y0 + TILE, py + m.height * 16)
            if ix0 >= ix1 or iy0 >= iy1:
                continue
            bx0, by0 = (ix0 - px) // 16, (iy0 - py) // 16
            bx1, by1 = (ix1 - px + 15) // 16, (iy1 - py + 15) // 16
            blocks = np.frombuffer(self.rom.data, dtype="<u2", count=m.width * m.height,
                                   offset=m.blocks_ptr).reshape(m.height, m.width)[by0:by1, bx0:bx1] & 0x3FF
            crop = (ix0 - px - bx0 * 16, iy0 - py - by0 * 16, ix1 - ix0, iy1 - iy0)
            yield p, blocks, (ix0 - x0, iy0 - y0), crop

    def tile_anims(self, w: World, tx: int, ty: int) -> list:
        found = {}
        for p, blocks, _at, _crop in self._blocks_in_tile(w, tx, ty):
            for a, mask in self.renderer.anim_masks(p.map.primary, p.map.secondary):
                if mask[blocks].any():
                    found[id(a)] = a
        return list(found.values())

    def _native_tile_step(self, w: World, tx: int, ty: int, step: int) -> np.ndarray | None:
        out = None
        for p, blocks, (ox, oy), (cx, cy, cw, ch) in self._blocks_in_tile(w, tx, ty):
            if out is None:
                out = np.zeros((TILE, TILE, 4), dtype=np.uint8)
            mt = self.renderer.metatiles(p.map.primary, p.map.secondary, step)
            bh, bw = blocks.shape
            img = mt[blocks].transpose(0, 2, 1, 3, 4).reshape(bh * 16, bw * 16, 3)
            out[oy:oy + ch, ox:ox + cw, :3] = img[cy:cy + ch, cx:cx + cw]
            out[oy:oy + ch, ox:ox + cw, 3] = 255
        return out

    def anim_tile_png(self, w: World, z: int, x: int, y: int) -> bytes | None:
        """A tile as a vertical strip of animation frames (one frame if nothing animates).
        Zoomed-out tiles are always still."""
        if z < 0:
            return self.tile_png(w, z, x, y)
        key = (w.id, z, x, y)
        with self.lock:
            if key in self.anim_tiles:
                return self.anim_tiles.get(key)
            f = 2 ** z
            bx, by = x // f, y // f
            anims = self.tile_anims(w, bx, by) if self.renderer.anims else []
            if not anims:
                png = self.tile_png(w, z, x, y)
            else:
                n = self.renderer.anims.cycle(anims)
                frames = []
                for step in range(n):
                    base = self._native_tile_step(w, bx, by, step)
                    if base is None:
                        break
                    if z > 0:
                        sz = TILE // f
                        base = base[(y % f) * sz:(y % f + 1) * sz, (x % f) * sz:(x % f + 1) * sz]
                        base = base.repeat(f, axis=0).repeat(f, axis=1)
                    frames.append(base)
                png = png_bytes(np.concatenate(frames)) if frames else None
            self.anim_tiles.put(key, png)
            return png

    def tile_array(self, w: World, z: int, x: int, y: int) -> np.ndarray | None:
        span = TILE * 2.0 ** -z  # world pixels covered by this tile
        if x < 0 or y < 0 or x * span >= w.width * 16 or y * span >= w.height * 16:
            return None
        if z == 0:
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
                child = self.tile_png_array(w, z + 1, x * 2 + dx, y * 2 + dy)
                if child is not None:
                    canvas[dy * TILE:(dy + 1) * TILE, dx * TILE:(dx + 1) * TILE] = child
                    any_ = True
        if not any_:
            return None
        c = canvas.astype(np.uint16).reshape(TILE, 2, TILE, 2, 4)
        rgb_w = c[..., 3:4]
        rgb = (c[..., :3] * rgb_w).sum(axis=(1, 3)) // np.maximum(rgb_w.sum(axis=(1, 3)), 1)
        alpha = c[..., 3].sum(axis=(1, 3)) // 4
        return np.dstack([rgb, alpha]).astype(np.uint8)

    def warm_overview(self):
        """Build every zoomed-out tile of the main region (and with them every level below),
        so the first look at a game, zoomed out to fit, doesn't wait for them."""
        w = self.worlds[0]
        span = TILE * 2 ** -MIN_ZOOM
        for ty in range(-(-w.height * 16 // span)):
            for tx in range(-(-w.width * 16 // span)):
                self.tile_png(w, MIN_ZOOM, tx, ty)

    def tile_png_array(self, w: World, z: int, x: int, y: int) -> np.ndarray | None:
        png = self.tile_png(w, z, x, y)
        if png is None:
            return None
        return np.asarray(Image.open(io.BytesIO(png)).convert("RGBA"))

    def tile_png(self, w: World, z: int, x: int, y: int) -> bytes | None:
        key = (w.id, z, x, y)
        with self.lock:
            if key in self.tiles:
                return self.tiles.get(key)
            arr = self.tile_array(w, z, x, y)
            png = None if arr is None else png_bytes(arr)
            self.tiles.put(key, png)
            return png


class DsLoadedRom(LoadedRom):
    """A DS ROM: the map is drawn from 3D models. Wild Pokémon, trainers and items are read for
    the games ds_encounters.py and ds_people.py know."""

    def __init__(self, rid: str, path: Path):
        self.id = rid
        self.path = path
        self.rom = NdsRom(str(path))
        self.rom.maps = {}
        self.maps4 = open_maps(self.rom)
        self.worlds = self.maps4.worlds
        self.world_by_id = {w.id: w for w in self.worlds}
        self.renderer = self.doors = self.field_effects = None
        self.events = self.dex = self.npcs = None
        self.encounters = open_encounters(self.maps4)
        if self.encounters:
            self.encounters.chunk_img = self._chunk_img
        self.fly, self.roamer_routes = [], []
        self.roamers = {"routes": [], "who": {}, "level": 0}
        self.icons, self.item_pngs, self.pngs = {}, {}, {}
        self.tiles = LRU(20000)
        self.anim_tiles = LRU(10)
        self.chunks = LRU(48)  # (world, cx, cy) -> RGBA of one grid cell
        self.cache_dir = str(CACHE_DIR / rid)
        self.lock = threading.RLock()
        self._people, self._people_lock = None, threading.Lock()

    @property
    def people(self):
        """Trainers, items and sprites, read when first needed: it takes a few seconds per game."""
        with self._people_lock:
            if self._people is None:
                try:
                    self._people = (open_people(self.maps4, self.encounters.species_names if self.encounters else {}),)
                except Exception:  # the map still works without them
                    traceback.print_exc()
                    self._people = (None,)
        return self._people[0]

    trainers = property(lambda self: self.people and self.people.trainers)
    items = property(lambda self: self.people and self.people.items)
    sprites = property(lambda self: self.people and self.people.sprites)

    def prewarm(self):
        """Read the trainers and items, render the overworld's cells in parallel, then build its
        zoomed-out tiles."""
        self.people
        try:
            with PRERENDER:
                n = prerender(str(self.path), self.maps4, self.worlds[0], self.cache_dir)
            if n:
                print(f"Rendered {n} map chunks of {self.path.name}")
        except Exception as e:  # fall back to rendering on demand
            print(f"Pre-rendering failed for {self.path.name}: {e}")
        self.warm_overview()

    def summary(self) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title,
                "code": self.rom.code, "version": self.rom.version, "mapCount": len(self.maps4.headers),
                "game": GAMES.get(self.rom.code[:3], self.rom.title), "counterpart": APP.counterpart(self) if APP else None,
                "ds": True, "people": self.rom.code in ds_people.PROFILES,
                "worlds": [{"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def world_detail(self, w) -> dict:
        maps = []
        for p in w.placed:
            spawns = []
            if self.encounters:
                for sp in self.encounters.spawns(w, p):
                    x, y = p.x + sp["x"], p.y + sp["y"]
                    spawns.append({**sp, "x": x, "y": y, "map": p.map.key,
                                   "lift": self.maps4.lift(w, x, y, sp["method"] in ("water", "fishing"))})
            maps.append({"key": p.map.key, "name": p.map.name, "x": p.x, "y": p.y, "w": p.map.width,
                         "h": p.map.height, "weatherAreas": {}, "spawns": spawns, "mapType": 0,
                         "weather": 0, "warps": self._warps(w, p)})  # DS weather ids differ from the GBA ones
        return {"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
                "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": STEP_MS, "maps": maps,
                "escape": self.escape(w)}

    def is_outside(self, w) -> bool:
        return w is self.worlds[0]

    # Houses and gates in different towns can share one map grid, so the search for a way out
    # goes by map header: by world it could walk in from one town and out into another.
    def _nodes(self, w) -> list:
        first = w.placed[0].map.header  # the room the world is named after, then any other in it
        mid = self.maps4.headers[first]["matrix"]
        return [first] + [h for h, hd in enumerate(self.maps4.headers) if hd["matrix"] == mid]

    def _world_of_node(self, node):
        return self.world_by_id[self.maps4.world_of_header(node)]

    def _outside_nodes(self) -> set:
        return {h for h in range(len(self.maps4.headers)) if self.maps4.world_of_header(h) == "w0"}

    def _links(self) -> list[tuple]:
        g, out = self.maps4, []
        for hid in range(len(g.headers)):
            a = g.world_of_header(hid)
            for wp in g.warps(hid) if a else []:
                b = g.world_of_header(wp["dest"])
                if b is None or wp["dest"] == hid or a == b == "w0":
                    continue
                there, dw = g.warps(wp["dest"]), self.world_by_id[b]
                tx, ty = ((there[wp["anchor"]]["x"], there[wp["anchor"]]["y"]) if wp["anchor"] < len(there)
                          else (dw.width // 2, dw.height // 2))
                out.append((hid, wp["x"], wp["y"], wp["dest"], tx, ty))
        return out

    def _warps(self, w, p) -> list[dict]:
        """Doors, stairs and exits of a placed map, with where each one leads. Warp tiles are
        on the map's matrix, which is also the world's grid. An interior world shows the warps
        of every header that uses its matrix."""
        g = self.maps4
        hids = [p.map.header]
        if len(w.placed) == 1:
            mid = g.headers[p.map.header]["matrix"]
            hids = [h for h, hd in enumerate(g.headers) if hd["matrix"] == mid]
        out, seen = [], set()
        for hid in hids:
            for wp in g.warps(hid):
                x, y = wp["x"], wp["y"]
                if (x, y) in seen or not (p.x <= x < p.x + p.map.width and p.y <= y < p.y + p.map.height):
                    continue
                seen.add((x, y))
                entry = {"x": x, "y": y, "destMap": f"h{wp['dest']}", "lift": g.lift(w, x, y)}
                dw = g.world_of_header(wp["dest"])
                dest_world = self.world_by_id.get(dw) if dw else None
                if dest_world is not None:
                    there = g.warps(wp["dest"])
                    if wp["anchor"] < len(there):
                        tx, ty = there[wp["anchor"]]["x"], there[wp["anchor"]]["y"]
                    else:
                        tx, ty = dest_world.width // 2, dest_world.height // 2
                    # interiors can share a grid with other towns' houses: name the header itself
                    entry.update(destWorld=dest_world.id, destName=g.header_name(wp["dest"]), destX=tx, destY=ty)
                out.append(entry)
        return out

    def placed_map(self, key: str):
        """(world, placed) of a map key, or None."""
        for w in self.worlds:
            for p in w.placed:
                if p.map.key == key:
                    return w, p
        return None

    def _chunk_img(self, w, cx: int, cy: int):
        key = (w.id, cx, cy)
        if key not in self.chunks:
            self.chunks.put(key, self.maps4.cached_chunk(w, cx, cy, self.cache_dir))
        return self.chunks.get(key)

    def _native_tile(self, w, tx: int, ty: int):
        size = CHUNK * 16
        x0, y0 = tx * TILE, ty * TILE
        out = None
        for cy in range(y0 // size, (y0 + TILE - 1) // size + 1):
            for cx in range(x0 // size, (x0 + TILE - 1) // size + 1):
                img = self._chunk_img(w, cx, cy)
                if img is None:
                    continue
                if out is None:
                    out = np.zeros((TILE, TILE, 4), dtype=np.uint8)
                ix0, iy0 = max(x0, cx * size), max(y0, cy * size)
                ix1, iy1 = min(x0 + TILE, (cx + 1) * size), min(y0 + TILE, (cy + 1) * size)
                out[iy0 - y0:iy1 - y0, ix0 - x0:ix1 - x0] = img[iy0 - cy * size:iy1 - cy * size,
                                                                ix0 - cx * size:ix1 - cx * size]
        return out if out is not None and out[..., 3].any() else None

    def tile_anims(self, w, tx: int, ty: int) -> list:
        return []

    def anim_tile_png(self, w, z: int, x: int, y: int):
        return self.tile_png(w, z, x, y)


class App:
    def __init__(self):
        self.roms: dict[str, LoadedRom] = {}
        self.errors: list[dict] = []
        self.lock = threading.Lock()
        self.scan()

    def counterpart(self, lr: LoadedRom) -> str | None:
        """The other version of the same game and language (FireRed <-> LeafGreen), if loaded."""
        other = COUNTERPART.get(lr.rom.code[:3])
        for r in self.roms.values():
            if other and r.rom.code[:3] == other and r.rom.code[3:] == lr.rom.code[3:]:
                return r.id
        return None

    def scan(self):
        self.errors.clear()
        for path in sorted([*ROM_DIR.glob("*.gba"), *ROM_DIR.glob("*.nds")]):
            rid = re.sub(r"[^a-z0-9]+", "-", path.stem.lower()).strip("-")
            if rid in self.roms:
                continue
            try:
                if path.suffix.lower() == ".nds":
                    self.roms[rid] = DsLoadedRom(rid, path)
                    print(f"Loaded {path.name}: {len(self.roms[rid].worlds)} DS worlds")
                    continue
                self.roms[rid] = LoadedRom(rid, path)
                print(f"Loaded {path.name}: {len(self.roms[rid].rom.maps)} maps")
            except Exception as e:  # unsupported or corrupt ROM
                self.errors.append({"file": path.name, "error": str(e)})
                print(f"Skipped {path.name}: {e}")


APP: App | None = None


mimetypes.add_type("font/woff2", ".woff2")  # not known to every Python version


class Handler(BaseHTTPRequestHandler):
    server_version = "PokeMap/1.0"
    protocol_version = "HTTP/1.1"  # keep connections open: a drag asks for dozens of tiles
    disable_nagle_algorithm = True  # don't hold back the body of a reply until its header is confirmed
    timeout = 60  # seconds an unused connection stays open

    def log_message(self, fmt, *args):  # keep the console quiet for tile requests
        if "/tiles/" not in (self.path or ""):
            super().log_message(fmt, *args)

    def send(self, code: int, body: bytes, ctype: str, cache: bool = False):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "public, max-age=86400" if cache else "no-cache")
        self.end_headers()
        self.wfile.write(body)

    def json(self, obj, code: int = 200):
        self.send(code, json.dumps(obj).encode(), "application/json")

    def do_GET(self):
        try:
            self.route(unquote(urlparse(self.path).path))
        except ConnectionError:  # the browser went away or no longer wants this tile
            self.close_connection = True
        except Exception as e:
            traceback.print_exc()
            self.json({"error": str(e)}, 500)

    def route(self, path: str):
        parts = [p for p in path.split("/") if p]
        if not parts or parts[0] != "api":
            return self.static(path)
        if parts[1:] == ["roms"]:
            return self.json({"roms": [r.summary() for r in APP.roms.values()],
                              "errors": APP.errors})
        if len(parts) < 3 or parts[1] not in APP.roms:
            return self.json({"error": "unknown rom"}, 404)
        lr = APP.roms[parts[1]]
        kind = parts[2]
        if kind == "encounters" and len(parts) == 3:
            enc = lr.encounters.to_json() if lr.encounters else {"maps": {}, "species": {}}
            if lr.dex and lr.dex.stats is not None:
                # What wild Pokémon can be holding, for the encounter tooltips.
                held = {}
                for sp in enc["species"]:
                    items = lr.dex.held_items(int(sp))
                    if items:
                        held[sp] = items
                enc = {**enc, "held": held}
            return self.json(enc)
        if kind == "encmask" and len(parts) == 5 and isinstance(lr, DsLoadedRom) and lr.encounters:
            found = lr.placed_map(parts[3])
            group = parts[4].removesuffix(".png")
            if found is None or group not in ("land", "dark", "shaking", "water", "fishing", "rock_smash"):
                return self.json({"error": "unknown map or group"}, 404)
            color = parse_qs(urlparse(self.path).query).get("c", ["f2c94c"])[0][:6]
            key = ("encmask", parts[3], group, color)
            if key not in lr.pngs:
                masks = lr.encounters.masks(*found)
                mask = masks.get(group, np.zeros_like(masks["land"]))  # rocks aren't read yet
                try:
                    rgb = bytes.fromhex(color)
                except ValueError:
                    rgb = bytes.fromhex("f2c94c")
                # 4 pixels per tile, so each tile can move up with the height of its ground.
                world, placed = found
                arr = np.zeros((mask.shape[0] * 4, mask.shape[1] * 4, 4), dtype=np.uint8)
                for y, x in np.argwhere(mask).tolist():
                    lift = lr.maps4.lift(world, placed.x + x, placed.y + y, group in ("water", "fishing"))
                    top = round((y - lift) * 4)
                    arr[max(top, 0):max(top + 4, 0), x * 4:x * 4 + 4] = (*rgb, 255)
                lr.pngs[key] = png_bytes(arr)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind in ("arrow.png", "door", "encmask", "terrain", "tileinfo", "npcsheet") and lr.renderer is None:
            return self.json({"error": "not available for this game yet"}, 404)
        if kind == "arrow.png":
            if ("arrow",) not in lr.pngs:
                arr = lr.field_effects.arrow_sheet()
                lr.pngs[("arrow",)] = None if arr is None else png_bytes(arr)
            if lr.pngs[("arrow",)] is None:
                return self.json({"error": "no arrow sprite"}, 404)
            return self.send(200, lr.pngs[("arrow",)], "image/png", cache=True)
        if kind == "door" and len(parts) == 6:
            # /door/{map}/{x}/{y}.png: closed + 3 opening frames, side by side
            key = ("door", parts[3], int(parts[4]), int(parts[5].removesuffix(".png")))
            m = lr.rom.maps.get(key[1])
            if m is None:
                return self.json({"error": "unknown map"}, 404)
            if key not in lr.pngs:
                arr = lr.doors.sheet(m, key[2], key[3])
                lr.pngs[key] = None if arr is None else png_bytes(arr)
            if lr.pngs[key] is None:
                return self.json({"error": "not a door"}, 404)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind == "encmask" and len(parts) == 5 and lr.encounters:
            # /encmask/{map}/{group}.png?c=rrggbb: one pixel per tile where that kind of
            # encounter happens, for the species heatmap. Rock Smash marks the rocks.
            m = lr.rom.maps.get(parts[3])
            group = parts[4].removesuffix(".png")
            color = parse_qs(urlparse(self.path).query).get("c", ["f2c94c"])[0][:6]
            key = ("encmask", parts[3], group, color)
            if m is None:
                return self.json({"error": "unknown map"}, 404)
            if key not in lr.pngs:
                if group == "rock_smash":
                    mask = np.zeros((m.height, m.width), dtype=bool)
                    for ob in (lr.npcs.by_map.get(m.key, {}).get("obstacles", []) if lr.npcs else []):
                        if ob.get("move") == 249 and 0 <= ob["y"] < m.height and 0 <= ob["x"] < m.width:
                            mask[ob["y"], ob["x"]] = True
                else:
                    mask = lr.encounters.tile_mask(m, group)
                if mask is None:
                    return self.json({"error": "unknown group"}, 404)
                try:
                    rgb = bytes.fromhex(color)
                except ValueError:
                    rgb = bytes.fromhex("f2c94c")
                arr = np.zeros((m.height, m.width, 4), dtype=np.uint8)
                arr[mask] = (*rgb, 255)
                lr.pngs[key] = png_bytes(arr)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind in ("terrain", "tileinfo") and len(parts) == 4:
            # /terrain/{map}.png: walls, water, grass and ledges; /tileinfo/{map}: per-tile data
            key = parts[3].removesuffix(".png")
            m = lr.rom.maps.get(key)
            if m is None:
                return self.json({"error": "unknown map"}, 404)
            enc = lr.encounters.map_grids(m)[0] if lr.encounters else np.zeros((m.height, m.width), dtype=np.uint8)
            if kind == "tileinfo":
                return self.json(tile_info(lr.rom, m, enc))
            ck = ("terrain", key)
            if ck not in lr.pngs:
                lr.pngs[ck] = png_bytes(terrain_rgba(lr.rom, m, enc))
            return self.send(200, lr.pngs[ck], "image/png", cache=True)
        if kind == "npcs" and len(parts) == 3:
            badges = []
            if lr.npcs and lr.npcs.badges:
                for flag, b in sorted(lr.npcs.badges.by_flag.items()):
                    leader = lr.trainers.trainer(b["leader"])["name"] if lr.trainers else ""
                    badges.append({"flag": flag, "badge": b["badge"], "leader": leader})
            return self.json({"maps": lr.npcs.by_map if lr.npcs else {}, "badges": badges, "fly": lr.fly,
                              "roamers": lr.roamers})
        if kind == "npcsheet" and len(parts) == 4:
            key = ("sheet", int(parts[3].removesuffix(".png")))
            if key not in lr.pngs:
                arr = lr.sprites.sheet(key[1])
                lr.pngs[key] = None if arr is None else png_bytes(arr)
            if lr.pngs[key] is None:
                return self.json({"error": "no image"}, 404)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind == "events" and len(parts) == 3:
            return self.json({"maps": lr.events.by_map if lr.events else {}})
        if kind == "dex" and lr.dex:
            if len(parts) == 3:
                moves = [lr.dex.move_name(mv) for mv in range(355)] if lr.dex.move_names_base is not None else []
                items = {i: v["name"] for i, v in lr.items.items.items()} if lr.items else {}
                return self.json({"species": lr.dex.index(), "moves": moves, "items": items})
            if len(parts) == 4 and parts[3].isdigit():
                detail = lr.dex.detail(int(parts[3]))
                return self.json(detail) if detail else self.json({"error": "unknown species"}, 404)
        if kind == "pokepic" and len(parts) == 4 and lr.dex:
            # /pokepic/{species}.png, or {species}-shiny.png with the shiny palette
            name = parts[3].removesuffix(".png")
            shiny = name.endswith("-shiny")
            key = ("poke", int(name.removesuffix("-shiny")), shiny)
            if key not in lr.pngs:
                arr = lr.dex.pic_rgba(key[1], shiny)
                lr.pngs[key] = None if arr is None else png_bytes(arr)
            if lr.pngs[key] is None:
                return self.json({"error": "no image"}, 404)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind == "trainers" and len(parts) == 3:
            return self.json({"maps": lr.trainers.by_map if lr.trainers else {}})
        if kind in ("npc", "trainerpic"):
            # /npc/{gfx}/{facing}.png   /trainerpic/{pic}.png
            if kind == "npc" and len(parts) == 5 and lr.sprites:
                key = ("npc", int(parts[3]), parts[4].removesuffix(".png"))
            elif kind == "trainerpic" and len(parts) == 4 and lr.trainers:
                key = ("pic", int(parts[3].removesuffix(".png")))
            else:
                return self.json({"error": "not found"}, 404)
            if key not in lr.pngs:
                arr = lr.sprites.render(key[1], key[2]) if key[0] == "npc" else lr.trainers.pic_rgba(key[1])
                lr.pngs[key] = None if arr is None else png_bytes(arr)
            if lr.pngs[key] is None:
                return self.json({"error": "no image"}, 404)
            return self.send(200, lr.pngs[key], "image/png", cache=True)
        if kind == "items" and len(parts) == 3:
            rope = next((i for i, it in lr.items.items.items() if it["name"] == "Escape Rope"), None) if lr.items else None
            return self.json({"maps": lr.items.by_map if lr.items else {}, "rope": rope})
        if kind in ("itemball.png", "itemicon") and lr.items:
            name = parts[3] if kind == "itemicon" and len(parts) == 4 else "ball"
            if name not in lr.item_pngs:
                arr = (lr.sprites.render(lr.items.ball_gfx_id) if name == "ball" and lr.items.ball_gfx_id is not None
                       else None if name == "ball" else lr.items.icon_rgba(int(name.removesuffix(".png"))))
                lr.item_pngs[name] = None if arr is None else png_bytes(arr)
            if lr.item_pngs[name] is None:
                return self.json({"error": "no image"}, 404)
            return self.send(200, lr.item_pngs[name], "image/png", cache=True)
        if kind in ("icon", "iconsheet") and len(parts) == 4 and lr.encounters:
            sp = int(parts[3].removesuffix(".png"))
            frames = 2 if kind == "iconsheet" else 1
            if (sp, frames) not in lr.icons:
                arr = lr.encounters.icon_rgba(sp, frames)
                lr.icons[(sp, frames)] = None if arr is None else png_bytes(arr)
            if lr.icons[(sp, frames)] is None:
                return self.json({"error": "no icon"}, 404)
            return self.send(200, lr.icons[(sp, frames)], "image/png", cache=True)
        if kind == "world" and len(parts) == 4:
            wid = parts[3]
            if wid.endswith(".png") and lr.renderer is not None:
                w = lr.world_by_id.get(wid[:-4])
                if not w:
                    return self.json({"error": "unknown world"}, 404)
                return self.send(200, png_bytes(render_world(lr.renderer, w)), "image/png")
            w = lr.world_by_id.get(wid)
            if not w:
                return self.json({"error": "unknown world"}, 404)
            return self.json(lr.world_detail(w))
        if kind == "atiles" and len(parts) == 7:
            w = lr.world_by_id.get(parts[3])
            if not w:
                return self.json({"error": "unknown world"}, 404)
            z, x = int(parts[4]), int(parts[5])
            y = int(parts[6].removesuffix(".png"))
            if not MIN_ZOOM <= z <= MAX_ZOOM:
                return self.json({"error": "zoom out of range"}, 400)
            png = lr.anim_tile_png(w, z, x, y)
            return self.send(200, png or _EMPTY_PNG, "image/png", cache=True)
        if kind == "tiles" and len(parts) == 7:
            w = lr.world_by_id.get(parts[3])
            if not w:
                return self.json({"error": "unknown world"}, 404)
            z, x = int(parts[4]), int(parts[5])
            y = int(parts[6].removesuffix(".png"))
            if not MIN_ZOOM <= z <= MAX_ZOOM:
                return self.json({"error": "zoom out of range"}, 400)
            png = lr.tile_png(w, z, x, y)
            return self.send(200, png or _EMPTY_PNG, "image/png", cache=True)
        return self.json({"error": "not found"}, 404)

    def static(self, path: str):
        rel = path.lstrip("/") or "index.html"
        target = (FRONTEND_DIR / rel).resolve()
        if FRONTEND_DIR.resolve() not in target.parents or not target.is_file():
            return self.send(404, b"not found", "text/plain")
        ctype = mimetypes.guess_type(target.name)[0] or "application/octet-stream"
        self.send(200, target.read_bytes(), ctype, cache=rel.startswith("vendor/"))


class _Server(ThreadingHTTPServer):
    def handle_error(self, request, client_address):
        if not isinstance(sys.exc_info()[1], ConnectionError):  # a browser closing its connection is fine
            super().handle_error(request, client_address)


class _Server6(_Server):
    address_family = socket.AF_INET6


def main():
    global APP
    port = int(sys.argv[1]) if len(sys.argv) > 1 else int(os.environ.get("PORT", 8000))
    # Only this machine by default; Docker sets POKEMAP_HOST=0.0.0.0 to accept connections
    # forwarded into the container.
    host = os.environ.get("POKEMAP_HOST", "127.0.0.1")
    APP = App()
    if not APP.roms:
        print(f"No supported ROMs found in {ROM_DIR}")
    # Pre-build the zoomed-out tile pyramid of each ROM's main world in the background.
    for lr in APP.roms.values():
        target = lr.prewarm if isinstance(lr, DsLoadedRom) else lr.warm_overview
        threading.Thread(target=target, daemon=True).start()
    httpd = _Server((host, port), Handler)
    if host == "127.0.0.1":
        # Browsers try localhost over IPv6 (::1) first; without a listener there, every request
        # waits about 200 ms before falling back to IPv4.
        try:
            httpd6 = _Server6(("::1", port), Handler)
            threading.Thread(target=httpd6.serve_forever, daemon=True).start()
        except OSError:
            pass
    print(f"PokéMap running at http://localhost:{port}")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
