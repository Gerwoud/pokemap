"""A loaded Game Boy Advance game: its maps as worlds and everything found on them."""
from __future__ import annotations

from pathlib import Path

import numpy as np

from common.spawns import place_spawns
from gba.data.battle import BattleData
from gba.data.battle_art import BattleArt
from gba.data.summary_art import SummaryArt
from gba.data.dex import Dex
from gba.data.encounters import Encounters
from gba.data.events import MapEvents
from gba.data.secret_bases import SecretBases
from gba.data.items import Items
from gba.data.npcs import Npcs
from gba.data.trainers import Trainers
from gba.maps.anim import STEP_MS, TileAnims
from gba.maps.buildings import name_worlds
from gba.maps.terrain import terrain_rgba, tile_info
from gba.maps.dive import dive_spots, find_mirage, mirage_parts
from gba.maps.doors import Doors
from gba.maps.places import find_fly_spots, find_roamer_routes, roamer_notes
from gba.maps.render import Renderer, World, build_worlds, read_warps, render_world
from gba.maps.sprites import FieldEffects, ObjectSprites
from gba.maps.weather import weather_areas
from gba.rom import Rom
from gba.scripts import ScriptWalker
from web.config import ANIMATE, MAX_ZOOM, MIN_ZOOM, TILE
from web.game import Later, Game, NotFound
from web.images import LRU, png_bytes


class GbaGame(Game):
    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.rom = Rom(str(path))
        self.renderer = Renderer(self.rom)
        self.renderer.anims = TileAnims(self.rom) if ANIMATE else None
        self.doors = Doors(self.rom, self.renderer)
        self.worlds = build_worlds(self.rom)
        self.encounters = self._read("Encounter", lambda: Encounters(self.rom))
        found = find_mirage(self.rom) if self.encounters else None
        for meth in (self.encounters.by_map.get(found[0].key, {}).get("methods", []) if found else []):
            if meth["method"] == "land":  # Route 130's grass is only there on Mirage Island
                meth["label"] = "Mirage Island grass"
        self.items = self._read("Item", lambda: Items(self.rom))
        self.sprites = ObjectSprites(self.rom)
        self.field_effects = FieldEffects(self.rom, self.sprites)
        species = self.encounters.species_names if self.encounters else {}
        items = self.items.items if self.items else {}
        item_names = {k: v["name"] for k, v in items.items()}
        move_base = self.items.move_names_base if self.items else None
        self.trainers = self._read("Trainer", lambda: Trainers(self.rom, species, item_names, move_base))
        self.events = self._read("Event", lambda: MapEvents(self.rom, species, items))
        if self.rom.emerald:
            self.secret_bases = self._read("Secret base", lambda: SecretBases(self.rom, self.renderer))
        self.dex = self._read("Pokédex", lambda: self._read_dex(species, item_names, move_base))
        self._species, self._items = species, items  # for the parts read later (below)
        self.npcs = self._read("NPC", lambda: Npcs(
            self.rom, self.items.ball_gfx_id if self.items else None,
            move_name=self.dex.move_name if self.dex else None,
            trainer_name=(lambda t: self.trainers.trainer(t)["name"]) if self.trainers else None,
            item_names=item_names, species_names=species))
        self.world_by_id = {w.id: w for w in self.worlds}
        self.world_of_map: dict[str, tuple[World, int, int]] = {}
        for w in self.worlds:
            for p in w.placed:
                self.world_of_map[p.map.key] = (w, p.x, p.y)
        self._join_copies()
        self._read("Building name", lambda: name_worlds(self.rom, self.worlds, self.world_of_map, self.npcs,
                                                        self.events, self.trainers))
        self.anim_tiles = LRU(3000)  # (world, z, x, y) -> png strip of animation frames

    def _join_copies(self):
        """A town the game keeps twice (FireRed's Saffron City: the routes join a copy, the
        buildings' doors lead out to the real one, with a wider border) is one place: the lone
        copy's doors land on the joined one, where its blocks match, and it isn't listed alone."""
        grid = lambda m: (np.frombuffer(self.rom.data, "<u2", m.width * m.height, m.blocks_ptr) & 0x3FF
                          ).reshape(m.height, m.width)
        self.copies: dict[str, tuple[str, int, int]] = {}  # copy -> (the placed map, where it sits in the copy)
        joined = [p for w in self.worlds if len(w.placed) > 1 for p in w.placed]
        for w in [w for w in self.worlds if len(w.placed) == 1 and w.kind == "overworld"]:
            m = w.placed[0].map
            big = grid(m)
            for p in joined:
                t = p.map
                if t.name != m.name or t.width > m.width or t.height > m.height:
                    continue
                small = grid(t)
                at = next(((x, y) for y in range(m.height - t.height + 1) for x in range(m.width - t.width + 1)
                           if (big[y:y + t.height, x:x + t.width] == small).all()), None)
                if at:
                    tw, tx, ty = self.world_of_map[t.key]
                    self.world_of_map[m.key] = (tw, tx - at[0], ty - at[1])
                    self.copies[m.key] = (t.key, *at)
                    self.worlds.remove(w)
                    del self.world_by_id[w.id]
                    break

    # Read when first asked for: the map opens without them.
    battle = Later("Battle", lambda g: BattleData(g.rom, g.dex, g.trainers, g._species, g._items))
    battle_art = Later("Battle screen", lambda g: BattleArt(g.rom, g.dex, g.trainers))
    summary_art = Later("Summary screen", lambda g: SummaryArt(g.rom))
    fly = Later("Fly", lambda g: find_fly_spots(g.rom) or [])
    roamers = Later("Roamer", lambda g: g._read_roamers(g._species))

    def has_battle(self) -> bool:
        return self.rom.frlg or self.rom.emerald  # its data is read when the simulator first opens

    def _read(self, what: str, read):
        """What read() returns, or None: the map keeps working without one kind of data."""
        try:
            return read()
        except Exception as e:
            print(f"{what} data unavailable for {self.path.name}: {e}")
            return None

    def _read_dex(self, species: dict, item_names: dict, move_base: int | None) -> Dex:
        dex = Dex(self.rom, species, item_names, move_base)
        if dex.stats is None:
            raise ValueError("base stats table not found")
        return dex

    def _read_roamers(self, species: dict) -> dict:
        routes = find_roamer_routes(self.rom)
        notes, level = roamer_notes(self.rom, species)
        return {"routes": routes, "who": notes if routes else {}, "level": level}

    def npcs_json(self) -> dict:
        out = super().npcs_json()
        if not self.copies:
            return out
        maps = dict(out["maps"])
        for src, (dst, ax, ay) in self.copies.items():  # a copy's people and signs, onto the placed map
            if src not in maps:
                continue
            t = self.rom.maps[dst]
            inside = lambda e: 0 <= e["x"] - ax < t.width and 0 <= e["y"] - ay < t.height
            mine = dict(maps.get(dst) or {})
            for kind, things in maps.pop(src).items():
                if isinstance(things, list):
                    mine[kind] = (mine.get(kind) or []) + [{**e, "x": e["x"] - ax, "y": e["y"] - ay}
                                                           for e in things if "x" in e and inside(e)]
            maps[dst] = mine
        return {**out, "maps": maps}

    def summary(self, counterpart: str | None) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title,
                "code": self.rom.code, "version": self.rom.version, "mapCount": len(self.rom.maps),
                "game": self.name, "counterpart": counterpart, **self.features(),
                "worlds": [{"id": w.id, "name": w.name, "base": getattr(w, "base", None), "kind": w.kind,
                            "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def _warps(self, m, px: int, py: int) -> list[dict]:
        """A map's doors and exits, placed at (px, py) in its world."""
        warps = []
        all_warps = read_warps(self.rom, m)
        dead = self.doors.dead_warps(m, all_warps)
        for i, wp in enumerate(all_warps):
            if i in dead:  # leftover warp beside a real exit; it never fires in-game
                continue
            dest = self.world_of_map.get(wp["dest"])
            entry = {"x": px + wp["x"], "y": py + wp["y"], "destMap": wp["dest"]}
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
        return warps

    def world_detail(self, w: World) -> dict:
        maps = []
        for p in w.placed:
            warps = []
            # its own doors, and a copy's (FireRed's Saffron City keeps them on the other copy)
            for m, ox, oy in [(p.map, 0, 0)] + [(self.rom.maps[src], -ax, -ay) for src, (dst, ax, ay)
                                                 in self.copies.items() if dst == p.map.key]:
                warps += self._warps(m, p.x + ox, p.y + oy)
            m = p.map
            dives = []
            for sp in dive_spots(self.rom, m):  # Dive down to the seafloor, or come up from it
                dest = self.world_of_map.get(sp["dest"])
                if dest:
                    dw, dx, dy = dest
                    dives.append({"x": p.x + sp["x"], "y": p.y + sp["y"], "kind": sp["kind"], "destWorld": dw.id,
                                  "destName": self.rom.maps[sp["dest"]].name if len(dw.placed) > 1 else dw.name,
                                  "destX": dx + sp.get("destX", sp["x"]), "destY": dy + sp.get("destY", sp["y"])})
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
                         "spawns": spawns, "dives": dives,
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

    def _nodes(self, w) -> list:
        return [w.id]

    def _world_of_node(self, node):
        return self.world_by_id[node]

    def _outside_nodes(self) -> set:
        return {w.id for w in self.worlds if self.is_outside(w)}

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
        if not anims:  # outside self.lock: tile_png may wait for another thread's tile
            png = self.tile_png(w, z, x, y)
            with self.lock:
                self.anim_tiles.put(key, png)
            return png
        with self.lock:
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

    def player_sprites(self) -> list[int] | None:
        if self.sprites is None:
            return None
        if self.rom.frlg:
            return [0, 7]  # OBJ_EVENT_GFX_RED_NORMAL, OBJ_EVENT_GFX_GREEN_NORMAL
        if self.rom.emerald:
            return [0, 89]  # OBJ_EVENT_GFX_BRENDAN_NORMAL, OBJ_EVENT_GFX_MAY_NORMAL
        return None  # Ruby and Sapphire number theirs differently, and aren't tested

    # ----- overlays -----
    def has_mirage(self) -> bool:
        if not hasattr(self, "_has_mirage"):
            self._has_mirage = find_mirage(self.rom) is not None
        return self._has_mirage

    def mirage(self) -> dict | None:
        """Mirage Island, for the easter egg: where its overlay goes and its Wynaut."""
        found = find_mirage(self.rom)
        if found is None:
            return None
        m, ptr = found
        (x0, y0, x1, y1), _img, grass = mirage_parts(self.rom, self.renderer, m, ptr)
        out = {"map": m.key, "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0, "spawns": []}
        e = self.encounters.by_map.get(m.key) if self.encounters else None
        if e and grass:
            land = {"methods": [x for x in e["methods"] if x["method"] == "land"]}
            out["spawns"] = place_spawns(m.key, land, grass, [], [])
        return out

    def mirage_png(self) -> np.ndarray | None:
        found = find_mirage(self.rom)
        return mirage_parts(self.rom, self.renderer, *found)[1] if found else None

    def world_png(self, w) -> np.ndarray:
        return render_world(self.renderer, w)

    def _terrain_of(self, key: str):
        m = self.map_or_404(key)
        enc = self.encounters.map_grids(m)[0] if self.encounters else np.zeros((m.height, m.width), dtype=np.uint8)
        return m, enc

    def terrain_rgba(self, key: str) -> np.ndarray | None:
        m, enc = self._terrain_of(key)
        return terrain_rgba(self.rom, m, enc)

    def tile_info(self, key: str) -> dict:
        return tile_info(self.rom, *self._terrain_of(key))

    def map_or_404(self, key: str):
        m = self.rom.maps.get(key)
        if m is None:
            raise NotFound("unknown map")
        return m

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        """One pixel per tile. Rock Smash marks the rocks."""
        m = self.map_or_404(key)
        if group == "rock_smash":
            mask = np.zeros((m.height, m.width), dtype=bool)
            for ob in (self.npcs.by_map.get(m.key, {}).get("obstacles", []) if self.npcs else []):
                if ob.get("move") == 249 and 0 <= ob["y"] < m.height and 0 <= ob["x"] < m.width:
                    mask[ob["y"], ob["x"]] = True
        else:
            mask = self.encounters.tile_mask(m, group)
        if mask is None:
            raise NotFound("unknown group")
        arr = np.zeros((m.height, m.width, 4), dtype=np.uint8)
        arr[mask] = (*rgb, 255)
        return arr
