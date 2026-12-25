"""A loaded first-generation game (Red, Blue, Yellow): its maps as worlds, with their doors. The
map comes first; what's on it follows."""
from __future__ import annotations

from pathlib import Path

import numpy as np

from gb1.maps import LAST_MAP, Renderer, World, build_worlds, read_maps
from gb1.rom import Gb1Rom
from web.config import MAX_ZOOM, MIN_ZOOM, TILE
from web.game import Game

# The GBA games' map types, which the page goes by: town, route, underground, indoor
TOWN, ROUTE, UNDERGROUND, INDOOR = 1, 3, 4, 8
CAVE_TILESETS = {17}  # Cavern


class Gb1Game(Game):
    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.rom = Gb1Rom(str(path))
        self.maps = read_maps(self.rom)
        self.worlds = build_worlds(self.maps)
        self.world_by_id = {w.id: w for w in self.worlds}
        self.world_of_map: dict[str, tuple[World, int, int]] = {}
        for w in self.worlds:
            for p in w.placed:
                self.world_of_map[p.map.key] = (w, p.x, p.y)
        self.drawing = Renderer(self.rom, self.maps)  # not `renderer`: that name means the GBA one to the routes
        self.outside = self.drawing.outside

    @property
    def name(self) -> str:
        return self.rom.game

    def summary(self, counterpart: str | None) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title, "code": self.rom.code,
                "version": self.rom.version, "mapCount": len(self.maps), "game": self.name,
                "counterpart": counterpart, "gb": True,
                "worlds": [{"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def map_type(self, m) -> int:
        if m.outdoor:
            return TOWN if m.id < 11 else ROUTE
        return UNDERGROUND if m.tileset in CAVE_TILESETS else INDOOR

    def warp_dest(self, m, wp: dict):
        """(map, warp number) a warp leads to. A warp to the last map goes to the place outside, at
        the door its warp number says (gates have one each side). An elevator's door goes where its
        script sends it: shown as the lowest floor with a door to it."""
        if m.name.endswith("Elevator"):
            floors = [(f, i) for f in self.maps.values() for i, w in enumerate(f.warps) if w["dest"] == m.id]
            if floors:
                return min(floors, key=lambda fi: fi[0].id)
        if wp["dest"] != LAST_MAP and not self._returns(m, wp):
            return None, 0  # a leftover on a tile you can't reach: where it lands leads somewhere else
        if wp["dest"] == LAST_MAP:
            k = wp["warpId"]
            # the outdoor map whose door number k leads in on this side (a gate has one each side)
            into = [o for o in self.maps.values() if o.outdoor and k < len(o.warps) and o.warps[k]["dest"] == m.id]
            near = [o for o in into if o.warps[k]["warpId"] < len(m.warps)
                    and abs(m.warps[o.warps[k]["warpId"]]["x"] - wp["x"]) + abs(m.warps[o.warps[k]["warpId"]]["y"] - wp["y"]) <= 1]
            out = (near or into or [self.outside.get(m.key)])[0]
            if out is None or k >= len(out.warps):
                return None, 0  # never used (Silph Co. 11F's "inaccessible" one)
            return out, k
        return self.maps.get(str(wp["dest"])), wp["warpId"]

    def _returns(self, m, wp: dict) -> bool:
        """Whether the warp you land on leads back to this map (elevators aside: they go anywhere)."""
        dm = self.maps.get(str(wp["dest"]))
        if dm is None or dm.name.endswith("Elevator") or m.name.endswith("Elevator"):
            return True
        if wp["warpId"] >= len(dm.warps):
            return False
        back = dm.warps[wp["warpId"]]
        return back["dest"] in (LAST_MAP, m.id)

    def world_detail(self, w: World) -> dict:
        maps = []
        for p in w.placed:
            m = p.map
            warps = []
            for wp in m.warps:
                dm, warp_id = self.warp_dest(m, wp)
                if dm is None:
                    continue  # a warp that never fires
                entry = {"x": p.x + wp["x"], "y": p.y + wp["y"], "destMap": dm.key}
                dest = self.world_of_map.get(dm.key) if dm else None
                if dest:
                    dw, dx, dy = dest
                    if 0 <= warp_id < len(dm.warps):
                        tx, ty = dm.warps[warp_id]["x"], dm.warps[warp_id]["y"]
                    else:
                        tx, ty = dm.width // 2, dm.height // 2
                    name = dm.name if len(dw.placed) > 1 else dw.name
                    if m.name.endswith("Elevator"):
                        name = f"{name} (or the floor you pick)"
                    entry.update(destWorld=dw.id, destName=name, destX=dx + tx, destY=dy + ty)
                warps.append(entry)
            maps.append({"key": m.key, "name": m.name, "x": p.x, "y": p.y, "w": m.width, "h": m.height,
                         "weatherAreas": {}, "spawns": [], "mapType": self.map_type(m), "weather": 0, "warps": warps})
        return {"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
                "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": 0, "maps": maps, "escape": self.escape(w)}

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        m = self.maps[key]
        return np.zeros((m.height, m.width, 4), dtype=np.uint8)

    # ----- the way outside -----
    def is_outside(self, w) -> bool:
        return w is self.worlds[0] or (w.kind == "overworld" and len(w.placed) > 1)

    def _links(self) -> list[tuple]:
        out = []
        for key, (w, px, py) in self.world_of_map.items():
            m = self.maps[key]
            for wp in m.warps:
                dm, warp_id = self.warp_dest(m, wp)
                dest = self.world_of_map.get(dm.key) if dm else None
                if dest is None or dest[0] is w:
                    continue
                tx, ty = (dm.warps[warp_id]["x"], dm.warps[warp_id]["y"]) if warp_id < len(dm.warps) else (0, 0)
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
