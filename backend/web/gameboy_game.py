"""What the Game Boy games (Red, Blue, Yellow; Gold, Silver, Crystal) share as loaded games: one
reader for what's on the maps (`things`), worlds of maps placed side by side, animated tiles
drawn by the generation's Renderer (`drawing`), and the way out by warps between worlds.

gb1_game.py and gbc_game.py fill in reading the ROM, where warps lead and what kind each map is.
Both generations' readers answer to the same names: `to_json()`, `spawns(m)`, `tile_mask(m, group)`,
`icon_rgba()`, `pic_rgba()`, `sprite_rgba()`, `sprite_sheet()`, `trainers_by_map`, `npcs_by_map`,
`items_by_map`, `item_names` and `ball_sprite`."""
from __future__ import annotations

from pathlib import Path

import numpy as np

from web.config import TILE
from web.game import UNAVAILABLE, Game, NotFound
from web.images import LRU, png_bytes


ANIM_FRAMES = 8  # both generations' tile animations repeat every 8 steps


class GameBoyGame(Game):
    console = ""  # "gb" or "gbc": the flag the page reads in /api/roms
    region = ""

    def __init__(self, rid: str, path: Path):
        super().__init__(rid, path)
        self.things = None  # the reader of what's on the maps; None if it failed (the map still works)
        self.anim_tiles = LRU(3000)  # (world, z, x, y) -> png strip of animation frames
        self.world_of_map: dict[str, tuple] = {}  # map key -> (world, x, y)

    def _place(self):
        """Index where every map sits, once `worlds` is set."""
        self.world_by_id = {w.id: w for w in self.worlds}
        for w in self.worlds:
            for p in w.placed:
                self.world_of_map[p.map.key] = (w, p.x, p.y)

    def player_sprites(self) -> list[int] | None:
        # SPRITE_RED, SPRITE_CHRIS (1); Crystal adds SPRITE_KRIS
        return [1, 0x60] if self.rom.layout.get("Crystal") else [1]

    @property
    def name(self) -> str:
        return self.rom.game

    def summary(self, counterpart: str | None) -> dict:
        return {"id": self.id, "file": self.path.name, "title": self.rom.title, "code": self.rom.code,
                "version": self.rom.version, "mapCount": len(self.maps), "game": self.name,
                "counterpart": counterpart, self.console: True, **self.features(),
                "worlds": [{"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
                            "maps": [{"key": p.map.key, "name": p.map.name} for p in w.placed]}
                           for w in self.worlds]}

    def _spawns(self, m, p) -> list[dict]:
        """The wild Pokémon drawn on map m, placed at p in its world."""
        if not self.things:
            return []
        return [{**sp, "x": p.x + sp["x"], "y": p.y + sp["y"], "map": m.key} for sp in self.things.spawns(m)]

    def encounter_mask(self, key: str, group: str, rgb: bytes) -> np.ndarray:
        """One pixel a step, where that kind of encounter happens."""
        m = self.maps[key]
        arr = np.zeros((m.height, m.width, 4), dtype=np.uint8)
        mask = self.things.tile_mask(m, group) if self.things else None
        if mask is not None:
            arr[mask] = (*rgb, 255)
        return arr

    # ----- what the routes ask for, from the reader -----
    def _t(self):
        if self.things is None:
            raise NotFound(UNAVAILABLE)
        return self.things

    def encounters_json(self) -> dict:
        return self.things.to_json() if self.things else {"maps": {}, "species": {}}

    def mon_icon(self, species: int, frames: int) -> np.ndarray | None:
        return self._t().icon_rgba(species, frames)

    def trainers_json(self) -> dict:
        return {"maps": self.things.trainers_by_map if self.things else {}}

    def trainer_pic(self, pic: int) -> np.ndarray | None:
        return self._t().pic_rgba(pic)

    def npcs_json(self) -> dict:
        return {"maps": self.things.npcs_by_map if self.things else {}, "badges": [], "fly": self.fly,
                "roamers": self.roamers}

    def npc_sprite(self, gfx: int, facing: str) -> np.ndarray | None:
        return self._t().sprite_rgba(gfx, facing)

    def npc_sheet(self, gfx: int) -> np.ndarray | None:
        return self._t().sprite_sheet(gfx)

    def arrow_sheet(self) -> np.ndarray | None:
        raise NotFound(UNAVAILABLE)  # the Game Boy games draw no exit arrows

    def door_sheet(self, key: str, x: int, y: int) -> np.ndarray | None:
        raise NotFound(UNAVAILABLE)  # nor opening doors

    def events_json(self) -> dict:
        return {"maps": self._events_by_map()}

    def _events_by_map(self) -> dict:
        """Special Pokémon and gifts by map."""
        return {}

    def item_names(self) -> dict[int, str]:
        return dict(self.things.item_names) if self.things else {}

    def items_json(self) -> dict:
        rope = next((i for i, name in self.item_names().items() if name == "Escape Rope"), None)
        return {"maps": self.things.items_by_map if self.things else {}, "rope": rope}

    def item_icon(self, item: int) -> np.ndarray | None:
        return self.item_ball()  # no item icons on the Game Boy: the ball stands in

    def item_ball(self) -> np.ndarray | None:
        t = self._t()
        return None if t.ball_sprite is None else t.sprite_rgba(t.ball_sprite)

    def save_layout(self) -> dict:
        return self._t().save_layout()

    def terrain_rgba(self, key: str) -> np.ndarray | None:
        return self._t().terrain_rgba(self._map(key))

    def tile_info(self, key: str) -> dict:
        return self._t().tile_info(self._map(key))

    def _map(self, key: str):
        if key not in self.maps:
            raise NotFound("unknown map")
        return self.maps[key]

    # ----- the way outside -----
    def is_outside(self, w) -> bool:
        return w is self.worlds[0] or (w.kind == "overworld" and len(w.placed) > 1)

    def _nodes(self, w) -> list:
        return [w.id]

    def _world_of_node(self, node):
        return self.world_by_id[node]

    def _outside_nodes(self) -> set:
        return {w.id for w in self.worlds if self.is_outside(w)}

    # ----- tiles -----
    def _native_tile(self, w, tx: int, ty: int) -> np.ndarray | None:
        return self.drawing.world_tile(w, tx, ty, TILE)

    def anim_tile_png(self, w, z: int, x: int, y: int) -> bytes | None:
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
