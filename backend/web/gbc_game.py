"""A loaded Game Boy Color game (Gold, Silver and Crystal): its maps as worlds, with their doors, what's on
them (wild Pokémon, trainers, items, people) and the Pokédex. The map works without the rest."""
from __future__ import annotations

from collections import Counter
from pathlib import Path

from gbc.dex import GbcDex
from gbc.events import GbcEvents, read_roamers
from gbc.maps import Renderer, World, build_worlds, name_maps, read_events, read_maps
from gbc.rom import GbcRom
from gbc.things import GbcThings
from gbc.wild import COLL_WATER
from web.config import MAX_ZOOM, MIN_ZOOM, TILE
from web.gameboy_game import GameBoyGame


# The GBA games' map types, which the page goes by: town, route, underground, indoor. Caves and
# dungeons (environments 4 and 7) are underground only with a cave's tileset (the layout's
# CaveTilesets): Sprout Tower and the lighthouse are dungeons too, Ilex Forest is one outdoors.
GBA_MAP_TYPE = {1: 1, 2: 3, 3: 8, 4: 4, 5: 8, 6: 8, 7: 4}


def map_type(rom, m) -> int:
    if m.environment in (4, 7):
        return 4 if m.tileset in rom.layout["CaveTilesets"] else 3 if m.tileset in rom.layout["OutdoorTilesets"] else 8
    return GBA_MAP_TYPE.get(m.environment, 0)


class GbcGame(GameBoyGame):
    console = "gbc"
    region = "Johto"

    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.rom = GbcRom(str(path))
        self.maps = read_maps(self.rom)
        name_maps(self.rom, self.maps)
        self.worlds = build_worlds(self.maps)
        self._place()
        self.drawing = Renderer(self.rom)
        self._events: dict[str, dict] = {}
        try:  # the map works without them
            t = GbcThings(self.rom, self.maps, self.drawing)
            self.things = t
            self.dex = GbcDex(self.rom, t.species_names, t.item_names, t.move_names)
            self.events = GbcEvents(self.rom, self.maps, t.species_names, t.item_names, t.trainer_label)
            self.roamers = read_roamers(self.rom, self.maps, t.species_names)
            t.add_swarms(self.events.swarm_calls())
            t.add_script_trainers(self.events.script_trainers)
            t.pick_variable_sprites(self.events.sprite_sets, self.events.by_map)
            self._weekday_people(t)
            for key, found in self.events.by_map.items():  # standing on water: you have to Surf there
                coll, _ = t.grid(self.maps[key])
                for e in found:
                    if not e.get("trigger") and 0 <= e["y"] < coll.shape[0] and 0 <= e["x"] < coll.shape[1] \
                            and coll[e["y"], e["x"]] == COLL_WATER:
                        e["when"] = "Needs Surf" + (f" · {e['when']}" if e.get("when") else "")
            for key, found in self.events.by_map.items():  # drawn by the special-Pokémon layer, not twice
                people = t.npcs_by_map.get(key)
                if people:
                    spots = {(e["x"], e["y"]) for e in found if not e.get("trigger")}
                    people["npcs"] = [n for n in people["npcs"] if (n["x"], n["y"]) not in spots]
        except Exception as e:
            print(f"Map contents unavailable for {path.name}: {e}")

    def _events_by_map(self) -> dict:
        return self.events.by_map if self.events else {}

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


    def events_of(self, key: str) -> dict:
        if key not in self._events:
            self._events[key] = read_events(self.rom, self.maps[key])
        return self._events[key]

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
                         "weatherAreas": {}, "spawns": self._spawns(m, p), "mapType": map_type(self.rom, m), "weather": 0, "warps": warps})
        return {"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
                "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": self._anim_step_ms(w), "maps": maps,
                "escape": self.escape(w)}

    def _anim_step_ms(self, w: World) -> float:
        """A round of the tileset's animation script: one step a frame. Where a world mixes
        tilesets, the one most of its maps use."""
        moving = Counter(p.map.tileset for p in w.placed if self.drawing.anim(p.map.tileset))
        return round(self.drawing.step_ms(moving.most_common(1)[0][0])) if moving else 0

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
