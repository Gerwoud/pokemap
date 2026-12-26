"""What blocks the way in Gold, Silver and Crystal until you have the right HM (or Rock Smash), and
the badge that lets you use it out of battle: trees Cut clears, boulders Strength pushes, cracked
rocks Rock Smash breaks, whirlpools and waterfalls.

Trees, whirlpools and waterfalls are in a step's collision (COLL_CUT_TREE, COLL_WHIRLPOOL,
COLL_WATERFALL); boulders and rocks are people that move like one (SPRITEMOVEDATA_STRENGTH_BOULDER,
SPRITEMOVEDATA_SMASHABLE_ROCK). A whirlpool or a waterfall takes several steps: it gets one marker,
on its top step. The badges are the ones each field move checks (engine/events/overworld.asm);
Rock Smash is a TM and needs none."""
from __future__ import annotations

import numpy as np

from gbc.maps import MapInfo
from gbc.wild import COLL_CUT_TREE, COLL_WATERFALL, COLL_WHIRLPOOL, SMASHABLE_ROCK


STRENGTH_BOULDER = 0x19  # a person's movement: a boulder Strength pushes
NUM_TMS = 50
CUT, FLY, SURF, STRENGTH, FLASH, WHIRLPOOL, WATERFALL = 1, 2, 3, 4, 5, 6, 7  # HM numbers
ROCK_SMASH_TM = 8
HM_BADGE = {CUT: 2, FLY: 5, SURF: 4, STRENGTH: 3, FLASH: 1, WHIRLPOOL: 7, WATERFALL: 8}  # Hive, Storm, Fog, Plain, Zephyr, Glacier, Rising
# the gym leader's trainer class for each badge: Falkner, Bugsy, Whitney, Morty, Chuck, Jasmine, Pryce, Clair
LEADER_CLASS = {1: 1, 2: 3, 3: 2, 4: 4, 5: 7, 6: 6, 7: 5, 8: 8}


class Obstacles:
    """Trees, boulders, rocks, whirlpools and waterfalls, as `obstacles` beside each map's people."""

    def _item_named(self, prefix: str) -> int:
        return next((i for i, n in self.item_names.items() if n.startswith(prefix)), 0)

    def _needs(self, hm: int = 0, tm: int = 0) -> dict:
        k = NUM_TMS + hm - 1 if hm else tm - 1
        move = self.tmhm_moves[k]
        out = {"hm": hm, "hmItem": self._item_named(f"HM{hm:02d}" if hm else f"TM{tm:02d}"), "move": move,
               "moveName": self.move_names[move - 1] if 0 < move <= len(self.move_names) else ""}
        if hm in HM_BADGE:
            cls = LEADER_CLASS[HM_BADGE[hm]]
            out.update(badge=HM_BADGE[hm], leader=self._trainer_party(cls, 1)["name"])  # the class is "Leader"; the name is theirs
        return out

    def _obstacles(self):
        o = self.rom.at("TMHMMoves")
        self.tmhm_moves = list(self.rom.data[o:o + NUM_TMS + 7])
        for key, m in self.maps.items():
            found = self._in_collision(m)
            people = self.npcs_by_map.get(key)
            moving = {(p["x"], p["y"]): p["movement"] for p in self.events[key]["people"]}
            if people:  # boulders and rocks stand among the people; they're obstacles, not someone to talk to
                kind = lambda n: moving.get((n["x"], n["y"]))
                for n in people["npcs"]:
                    if kind(n) == STRENGTH_BOULDER:
                        found.append({"x": n["x"], "y": n["y"], "name": "Boulder", "gfx": n["gfx"], "hidden": False,
                                      **self._needs(hm=STRENGTH)})
                    elif kind(n) == SMASHABLE_ROCK:
                        found.append({"x": n["x"], "y": n["y"], "name": "Cracked rock", "gfx": n["gfx"], "hidden": False,
                                      **self._needs(tm=ROCK_SMASH_TM)})
                people["npcs"] = [n for n in people["npcs"] if kind(n) not in (STRENGTH_BOULDER, SMASHABLE_ROCK)]
            if found:
                self.npcs_by_map.setdefault(key, {"npcs": [], "signs": [], "obstacles": []})["obstacles"] += found

    def _in_collision(self, m: MapInfo) -> list[dict]:
        coll, _ = self.grid(m)
        out = [{"x": int(x), "y": int(y), "name": "Small tree", "gfx": None, "hidden": False, **self._needs(hm=CUT)}
               for y, x in zip(*np.nonzero(coll == COLL_CUT_TREE))]
        for value, name, hm in ((COLL_WHIRLPOOL, "Whirlpool", WHIRLPOOL), (COLL_WATERFALL, "Waterfall", WATERFALL)):
            for x, y in _tops(coll == value):
                out.append({"x": x, "y": y, "name": name, "gfx": None, "hidden": False, **self._needs(hm=hm)})
        return out


def _tops(mask: np.ndarray) -> list[tuple[int, int]]:
    """The top step (leftmost of its row) of each group of touching steps."""
    seen = np.zeros_like(mask)
    out = []
    for y, x in zip(*np.nonzero(mask)):
        if seen[y, x]:
            continue
        out.append((int(x), int(y)))
        todo = [(y, x)]
        while todo:
            cy, cx = todo.pop()
            if 0 <= cy < mask.shape[0] and 0 <= cx < mask.shape[1] and mask[cy, cx] and not seen[cy, cx]:
                seen[cy, cx] = True
                todo += [(cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)]
    return out
