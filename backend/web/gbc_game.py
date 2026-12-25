"""A loaded Game Boy Color game (Gold and Silver): its maps as worlds, with their doors. Wild
Pokémon, trainers and the rest come later; the map works without them."""
from __future__ import annotations

from pathlib import Path

import numpy as np

from gbc.maps import Renderer, World, build_worlds, name_maps, read_events, read_maps
from gbc.rom import GbcRom
from web.config import MAX_ZOOM, MIN_ZOOM, TILE
from web.game import Game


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
        self._events: dict[str, dict] = {}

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
                         "weatherAreas": {}, "spawns": [], "mapType": m.environment, "weather": 0, "warps": warps})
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
