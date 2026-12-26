"""What blocks the way in Red, Blue and Yellow until you have the right HM, and the badge that lets
you use it out of battle: trees Cut clears and boulders Strength pushes.

A cut tree is a map tile, not a person: UsedCut (engine/overworld/cut.asm) cuts when the tile in
front of you is $3D outdoors or $50 in a gym, and the tile in front of you is a step's bottom-left
one. A boulder Strength can push is a person whose movement byte is BOULDER_MOVEMENT_BYTE_2; the
sprite alone doesn't say (Yellow numbers its sprites differently). The badges are the ones the
field-move menu checks (engine/menus/start_sub_menus.asm)."""
from __future__ import annotations

import numpy as np

from gb1.maps import MapInfo


OVERWORLD, GYM = 0, 7  # tilesets
CUT_TREE_TILE = {OVERWORLD: 0x3D, GYM: 0x50}
BOULDER_MOVEMENT_BYTE_2 = 0x10  # in the byte after a person's movement: Strength can push it
HM01_ITEM = 0xC4  # the HMs' item numbers follow on
CUT, FLY, SURF, STRENGTH, FLASH = 1, 2, 3, 4, 5  # HM numbers
HM_BADGE = {CUT: 2, FLY: 3, SURF: 5, STRENGTH: 4, FLASH: 1}  # Cascade, Thunder, Soul, Rainbow, Boulder
# the gym leader's trainer class for each badge: Brock, Misty, Lt. Surge, Erika, Koga, Sabrina, Blaine, Giovanni
LEADER_CLASS = {1: 0x22, 2: 0x23, 3: 0x24, 4: 0x25, 5: 0x26, 6: 0x28, 7: 0x27, 8: 0x1D}


class Obstacles:
    """Cut trees and Strength boulders, as `obstacles` beside each map's people."""

    def _hm(self, hm: int) -> dict:
        move = self.hm_moves[hm - 1]
        badge = HM_BADGE[hm]
        cls = LEADER_CLASS[badge]
        return {"hm": hm, "hmItem": HM01_ITEM + hm - 1, "move": move,
                "moveName": self.move_names[move - 1] if 0 < move <= len(self.move_names) else "",
                "badge": badge, "leader": self.class_names[cls - 1] if 0 < cls <= len(self.class_names) else ""}

    def _obstacles(self):
        for key, m in self.maps.items():
            found = self._cut_trees(m)
            people = self.npcs_by_map.get(key)
            if people:  # boulders stand among the people; they're obstacles, not someone to talk to
                pushable = lambda n: "obj" in n and m.people[n["obj"]]["facing"] == BOULDER_MOVEMENT_BYTE_2
                boulders = [n for n in people["npcs"] if pushable(n)]
                people["npcs"] = [n for n in people["npcs"] if not pushable(n)]
                found += [{"x": n["x"], "y": n["y"], "name": "Boulder", "gfx": n["gfx"], "hidden": False,
                           **self._hm(STRENGTH)} for n in boulders]
            if found:
                self.npcs_by_map.setdefault(key, {"npcs": [], "signs": [], "obstacles": []})["obstacles"] += found

    def _cut_trees(self, m: MapInfo) -> list[dict]:
        tile = CUT_TREE_TILE.get(m.tileset)
        if tile is None:
            return []
        bottom_left = self._tiles(m)[1::2, 0::2]
        return [{"x": int(x), "y": int(y), "name": "Small tree", "gfx": None, "hidden": False, **self._hm(CUT)}
                for y, x in zip(*np.nonzero(bottom_left == tile))]
