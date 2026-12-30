"""A loaded DS game: the map is drawn from 3D models. Wild Pokémon, trainers and items are read
for the games ds/encounters.py and ds/people.py know."""
from __future__ import annotations

import threading
import traceback
from pathlib import Path

import numpy as np

from ds.encounters import open_encounters
from ds.maps import CHUNK, open_maps, prerender
from ds.nds import NdsRom
from ds.people import PROFILES, open_people
from web.config import CACHE_DIR, MAX_ZOOM, MIN_ZOOM, TILE
from web.game import Game, NotFound
from web.images import LRU

PRERENDER = threading.Lock()  # one game at a time: each pool holds its own copy of the maps


# The tile animation's pace: the GBA games' (a step every 16 frames at 60 a second), until the DS
# games' own animations are read
ANIM_STEP_MS = 16 * 1000 // 60

class DsGame(Game):
    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.rom = NdsRom(str(path))
        self.maps4 = open_maps(self.rom)
        self.worlds = self.maps4.worlds
        self.world_by_id = {w.id: w for w in self.worlds}
        self.encounters = open_encounters(self.maps4)
        if self.encounters:
            self.encounters.chunk_img = self._chunk_img
        self.chunks = LRU(48)  # (world, cx, cy) -> RGBA of one grid cell
        self.cache_dir = str(CACHE_DIR / rid)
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
    events = property(lambda self: self.people and self.people.events)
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

    def summary(self, counterpart: str | None) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title,
                "code": self.rom.code, "version": self.rom.version, "mapCount": len(self.maps4.headers),
                "game": self.name, "counterpart": counterpart, "ds": True, "people": self.rom.code in PROFILES,
                **self.features(),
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
                "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": ANIM_STEP_MS, "maps": maps,
                "escape": self.escape(w), "top": self.top(w)}

    def top(self, w) -> int:
        return self.maps4.top(w)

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
        of every header that uses its matrix, its own first; there each warp names its header
        (h<id>), since one Pokémon Center room is every town's, with each town's way out."""
        g = self.maps4
        hids = [p.map.header]
        if len(w.placed) == 1:
            mid = g.headers[p.map.header]["matrix"]
            hids += [h for h, hd in enumerate(g.headers) if hd["matrix"] == mid and h != p.map.header]
        out, seen = [], set()
        for hid in hids:
            for wp in g.warps(hid):
                x, y = wp["x"], wp["y"]
                if (hid, x, y) in seen or not (p.x <= x < p.x + p.map.width and p.y <= y < p.y + p.map.height):
                    continue
                seen.add((hid, x, y))
                entry = {"x": x, "y": y, "destMap": f"h{wp['dest']}", "lift": g.lift(w, x, y)}
                if len(hids) > 1:
                    entry["header"] = f"h{hid}"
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

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        """4 pixels per tile, so each tile can move up with the height of its ground."""
        found = self.placed_map(key)
        if found is None or group not in ("land", "dark", "shaking", "water", "fishing", "rock_smash"):
            raise NotFound("unknown map or group")
        world, placed = found
        masks = self.encounters.masks(world, placed)
        mask = masks.get(group, np.zeros_like(masks["land"]))  # rocks aren't read yet
        arr = np.zeros((mask.shape[0] * 4, mask.shape[1] * 4, 4), dtype=np.uint8)
        for y, x in np.argwhere(mask).tolist():
            lift = self.maps4.lift(world, placed.x + x, placed.y + y, group in ("water", "fishing"))
            top = round((y - lift) * 4)
            arr[max(top, 0):max(top + 4, 0), x * 4:x * 4 + 4] = (*rgb, 255)
        return arr
