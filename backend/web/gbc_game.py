"""A loaded Game Boy Color game (Gold and Silver): its maps as worlds, with their doors, what's on
them (wild Pokémon, trainers, items, people) and the Pokédex. The map works without the rest."""
from __future__ import annotations

from collections import Counter
from pathlib import Path

import numpy as np

from gbc.dex import GbcDex
from gbc.events import GbcEvents, read_roamers
from gbc.maps import ANIM_FRAMES, Renderer, World, build_worlds, name_maps, read_events, read_maps
from gbc.rom import GbcRom
from gbc.things import GbcThings
from web.config import MAX_ZOOM, MIN_ZOOM, TILE
from web.game import Game
from web.images import LRU, png_bytes


# The GBA games' map types, which the page goes by: town, route, underground, indoor. Caves and
# dungeons (environments 4 and 7) are underground only with a cave's tileset: Sprout Tower and the
# lighthouse are dungeons too, Ilex Forest is one outdoors.
GBA_MAP_TYPE = {1: 1, 2: 3, 3: 8, 4: 4, 5: 8, 6: 8, 7: 4}
CAVE_TILESETS = {0x15, 0x17, 0x19, 0x1A, 0x1B}  # cave, Ruins of Alph, underground, Ice Path, dark cave
OUTDOOR_TILESETS = {0x01, 0x02, 0x03, 0x16, 0x1C}  # Johto, Johto (modern), Kanto, park, forest


def map_type(m) -> int:
    if m.environment in (4, 7):
        return 4 if m.tileset in CAVE_TILESETS else 3 if m.tileset in OUTDOOR_TILESETS else 8
    return GBA_MAP_TYPE.get(m.environment, 0)


class GbcGame(Game):
    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.rom = GbcRom(str(path))
        self.maps = read_maps(self.rom)
        name_maps(self.rom, self.maps)
        self.worlds = build_worlds(self.maps)
        self.world_by_id = {w.id: w for w in self.worlds}
        self.world_of_map: dict[str, tuple[World, int, int]] = {}
        for w in self.worlds:
            for p in w.placed:
                self.world_of_map[p.map.key] = (w, p.x, p.y)
        self.drawing = Renderer(self.rom)  # not `renderer`: that name means the GBA one to the routes
        self.anim_tiles = LRU(3000)  # (world, z, x, y) -> png strip of animation frames
        self._events: dict[str, dict] = {}
        self.things = None
        try:  # the map works without them
            t = GbcThings(self.rom, self.maps, self.drawing)
            self.encounters, self.trainers, self.items = _Encounters(t), _Trainers(t), _Items(t)
            self.npcs, self.sprites = _Npcs(t), _Sprites(t)
            self.field_effects = self.sprites  # the walking sheets
            self.things = t
            self.dex = GbcDex(self.rom, t.species_names, t.item_names, t.move_names)
            self.events = GbcEvents(self.rom, self.maps, t.species_names, t.item_names, t.trainer_label)
            self.roamers = read_roamers(self.rom, self.maps, t.species_names)
            t.add_script_trainers(self.events.script_trainers)
            t.pick_variable_sprites(self.events.sprite_sets, self.events.by_map)
            self._weekday_people(t)
            from gbc.things import COLL_WATER
            for key, found in self.events.by_map.items():  # standing on water: you have to Surf there
                coll, _ = t.grid(self.maps[key])
                for e in found:
                    if not e.get("trigger") and 0 <= e["y"] < coll.shape[0] and 0 <= e["x"] < coll.shape[1] \
                            and coll[e["y"], e["x"]] == COLL_WATER:
                        e["when"] = "Needs Surf" + (f" · {e['when']}" if e.get("when") else "")
            self.trainers = _Trainers(t)  # again, with them
            for key, found in self.events.by_map.items():  # drawn by the special-Pokémon layer, not twice
                people = t.npcs_by_map.get(key)
                if people:
                    spots = {(e["x"], e["y"]) for e in found if not e.get("trigger")}
                    people["npcs"] = [n for n in people["npcs"] if (n["x"], n["y"]) not in spots]
        except Exception as e:
            print(f"Map contents unavailable for {path.name}: {e}")

    def _weekday_people(self, t):
        """People only there on some days (the weekday siblings, the Bug-Catching Contest): say when."""
        from gbc.events import days_text
        for key, m in self.maps.items():
            days = self.events.weekdays(m)
            people = t.npcs_by_map.get(key)
            if not days or not people:
                continue
            spots = {}
            for obj, ds in days.items():
                if 2 <= obj < len(self.events_of(key)["people"]) + 2:
                    p = self.events_of(key)["people"][obj - 2]
                    spots[(p["x"], p["y"])] = days_text(ds)
            for n in people["npcs"]:
                if (n["x"], n["y"]) in spots:
                    n["when"] = spots[(n["x"], n["y"])]

    @property
    def name(self) -> str:
        return self.rom.game

    def events_of(self, key: str) -> dict:
        if key not in self._events:
            self._events[key] = read_events(self.rom, self.maps[key])
        return self._events[key]

    def summary(self, counterpart: str | None) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title, "code": self.rom.code,
                "version": self.rom.version, "mapCount": len(self.maps), "game": self.name,
                "counterpart": counterpart, "gbc": True,
                "worlds": [{"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def _arrival(self, key: str, warp_id: int) -> tuple[int, int]:
        """Where a warp into map `key` lands: its warp number warp_id, in that map's steps."""
        dm = self.maps[key]
        there = self.events_of(key)["warps"]
        if 0 <= warp_id < len(there):
            return there[warp_id]["x"], there[warp_id]["y"]
        return dm.width // 2, dm.height // 2

    def world_detail(self, w: World) -> dict:
        maps = []
        for p in w.placed:
            m = p.map
            warps = []
            for wp in self.events_of(m.key)["warps"]:
                entry = {"x": p.x + wp["x"], "y": p.y + wp["y"], "destMap": wp["dest"]}
                dest = self.world_of_map.get(wp["dest"])
                if dest:
                    dw, dx, dy = dest
                    tx, ty = self._arrival(wp["dest"], wp["warpId"])
                    dm = self.maps[wp["dest"]]
                    entry.update(destWorld=dw.id, destName=dm.name if len(dw.placed) > 1 else dw.name,
                                 destX=dx + tx, destY=dy + ty)
                warps.append(entry)
            maps.append({"key": m.key, "name": m.name, "x": p.x, "y": p.y, "w": m.width, "h": m.height,
                         "weatherAreas": {}, "spawns": self._spawns(m, p), "mapType": map_type(m), "weather": 0, "warps": warps})
        return {"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
                "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": self._anim_step_ms(w), "maps": maps,
                "escape": self.escape(w)}

    def _anim_step_ms(self, w: World) -> float:
        """A round of the tileset's animation script: one step a frame. Where a world mixes
        tilesets, the one most of its maps use."""
        moving = Counter(p.map.tileset for p in w.placed if self.drawing.anim(p.map.tileset))
        return round(self.drawing.step_ms(moving.most_common(1)[0][0])) if moving else 0

    def _spawns(self, m, p) -> list[dict]:
        if not self.encounters:
            return []
        return [{**sp, "x": p.x + sp["x"], "y": p.y + sp["y"], "map": m.key} for sp in self.encounters.spawns(m)]

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        """One pixel a step, where that kind of encounter happens."""
        m = self.maps[key]
        arr = np.zeros((m.height, m.width, 4), dtype=np.uint8)
        mask = self.things.tile_mask(m, group) if self.things else None
        if mask is not None:
            arr[mask] = (*rgb, 255)
        return arr

    # ----- the way outside -----
    def is_outside(self, w) -> bool:
        return w is self.worlds[0] or (w.kind == "overworld" and len(w.placed) > 1)

    def _links(self) -> list[tuple]:
        out = []
        for key, (w, px, py) in self.world_of_map.items():
            for wp in self.events_of(key)["warps"]:
                dest = self.world_of_map.get(wp["dest"])
                if dest is None or dest[0] is w:
                    continue
                tx, ty = self._arrival(wp["dest"], wp["warpId"])
                out.append((w.id, px + wp["x"], py + wp["y"], dest[0].id, dest[1] + tx, dest[2] + ty))
        return out

    def _nodes(self, w) -> list:
        return [w.id]

    def _world_of_node(self, node):
        return self.world_by_id[node]

    def _outside_nodes(self) -> set:
        return {w.id for w in self.worlds if self.is_outside(w)}

    # ----- tiles -----
    def _native_tile(self, w: World, tx: int, ty: int) -> np.ndarray | None:
        return self.drawing.world_tile(w, tx, ty, TILE)

    def anim_tile_png(self, w: World, z: int, x: int, y: int) -> bytes | None:
        """A tile as a vertical strip of the animation's frames (one where nothing moves).
        Zoomed-out tiles are still."""
        if z < 0:
            return self.tile_png(w, z, x, y)
        key = (w.id, z, x, y)
        f = 2 ** z
        bx, by = x // f, y // f
        with self.lock:
            if key in self.anim_tiles:
                return self.anim_tiles.get(key)
            moving = self.drawing.animates(w, bx, by, TILE)
        if not moving:  # outside self.lock: tile_png may wait for another thread's tile
            png = self.tile_png(w, z, x, y)
            with self.lock:
                self.anim_tiles.put(key, png)
            return png
        with self.lock:
            frames = []
            for step in range(ANIM_FRAMES):
                base = self.drawing.world_tile(w, bx, by, TILE, step)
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


# ----- what the routes ask of encounters, trainers, items, people and sprites -----
class _Encounters:
    def __init__(self, things):
        self.t = things
        self.species_names = things.species_names

    def to_json(self):
        return self.t.to_json()

    def spawns(self, m):
        return self.t.spawns(m)

    def icon_rgba(self, species, frames=1):
        return self.t.icon_rgba(species, frames)


class _Trainers:
    def __init__(self, things):
        self.t = things
        self.by_map = things.trainers_by_map
        self._by_id = {tr["trainerId"]: tr for lst in self.by_map.values() for tr in lst}

    def pic_rgba(self, pic):
        return self.t.pic_rgba(pic)

    def trainer(self, tid):
        return self._by_id.get(tid, {"name": ""})


class _Items:
    ball_gfx_id = 0x54  # SPRITE_POKE_BALL

    def __init__(self, things):
        self.t = things
        self.by_map = things.items_by_map
        self.items = {i: {"name": n} for i, n in things.item_names.items()}

    def icon_rgba(self, item):  # the Game Boy games have no item icons: the ball stands in
        return self.t.sprite_rgba(self.ball_gfx_id)


class _Npcs:
    badges = None

    def __init__(self, things):
        self.by_map = things.npcs_by_map


class _Sprites:
    def __init__(self, things):
        self.t = things

    def render(self, gfx, facing="down"):
        return self.t.sprite_rgba(gfx, facing)

    def sheet(self, gfx):
        return self.t.sprite_sheet(gfx)
