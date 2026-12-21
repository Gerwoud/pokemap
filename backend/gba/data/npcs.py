"""Regular people on maps and what they say, plus signs (and other things you can read).

People are object events that aren't trainers, item balls or special Pokémon/shops. Each gets
its dialogue (every text box its script can show), how it moves (wandering people get the
tiles they can walk on) and whether a story flag can hide it.
"""
from __future__ import annotations

import struct
from collections import deque

import numpy as np

from gba.rom import MapInfo, Rom
from gba.data.obstacles import OBSTACLE_NAMES, WATERFALL_HM, Badges, find_hm_moves, tile_behaviors, waterfalls
from gba.data.events import RSE_POKEMON_GET
from gba.scripts import ScriptWalker
from gba.data.trades import find_trades
from gba.text import decode_dialogue, tidy, version_name
from gba.data.trainers import FACING

OBJECT_SIZE, BG_SIZE = 24, 12
MAX_TEXTS = 4
LOOK_AROUND = 1
# Wandering movement types and the directions they step in.
WANDER = {2: [(0, 1), (0, -1), (-1, 0), (1, 0)], 3: [(0, 1), (0, -1)], 4: [(0, 1), (0, -1)],
          5: [(-1, 0), (1, 0)], 6: [(-1, 0), (1, 0)]}
SKIP_KINDS = {"trainer", "wild", "gift", "egg", "mart"}


def texts_of(rom: Rom, found: list[dict], limit: int = MAX_TEXTS, strvars: dict[int, str] | None = None) -> list[str]:
    out = []
    for f in found:
        if f["kind"] != "text":
            continue
        t = decode_dialogue(rom.data, f["ptr"], version=version_name(rom.code), strvars=strvars)
        if t:
            t = tidy(t)
            if t and t not in out:
                out.append(t)
        if len(out) >= limit:
            break
    return out


class Npcs:
    """People, signs and HM obstacles per map. The name lookups are optional and only make the
    obstacle tooltips nicer (move, gym leader and HM item names)."""

    def __init__(self, rom: Rom, ball_gfx: int | None, move_name=None, trainer_name=None,
                 item_names: dict[int, str] | None = None, species_names: dict[int, str] | None = None):
        self.rom = rom
        self.walker = ScriptWalker(rom)
        self.starter_flag = RSE_POKEMON_GET.get(rom.code[:3])  # Birch's bag is drawn by the events layer
        self.ball_gfx = ball_gfx
        self.move_name = move_name or (lambda mv: f"Move {mv}")
        self.trainer_name = trainer_name or (lambda t: "")
        self.item_names = item_names or {}
        self.item_by_name = {v[:4] if v.startswith("HM") else v: k for k, v in self.item_names.items()}
        self.obstacle_gfx: dict[int, tuple[int, int | None]] = {}  # gfx -> (field move, badge flag)
        self.badges: Badges | None = None
        self.trades = find_trades(rom, species_names or {}, self.item_names)
        self._trade_candidates: list[tuple[dict, list[dict]]] = []  # (npc, script results)
        per_map = {m.key: (m, *self._people(m)) for m in rom.maps.values()}
        self._link_trades()
        self.badges = Badges(rom, self.walker, {f for _, f in self.obstacle_gfx.values() if f is not None})
        self.hm_moves = find_hm_moves(rom, {mv for mv, _ in self.obstacle_gfx.values()})
        self.by_map: dict[str, dict] = {}
        for key, (m, people, obstacles, unscripted) in per_map.items():
            for n in unscripted:  # a tree or boulder without its own script still needs the HM
                if n["gfx"] in self.obstacle_gfx:
                    obstacles.append(self._obstacle(n, *self.obstacle_gfx[n["gfx"]]))
                else:
                    people.append(n)
            obstacles = [o if "move" not in o or "hm" in o else self._describe(o) for o in obstacles]
            obstacles += self._waterfalls(m)
            signs = self._signs(m)
            if people or signs or obstacles:
                self.by_map[key] = {"npcs": people, "signs": signs, "obstacles": obstacles}

    # ---------- trades ----------
    def _link_trades(self):
        """The trade an NPC does is the value they put in one special variable before the trade
        specials. That variable is the one whose values, over all people, are exactly the
        trade indexes, each set by one person."""
        n = len(self.trades)
        by_var: dict[int, list[tuple[int, dict, list[dict]]]] = {}
        for npc, found in self._trade_candidates:
            # A trader names the Pokémon in their text through STR_VAR_1/2 (0xFD 0x02/0x03).
            # Emerald sets the same variable for many other things too.
            if not any(f["kind"] == "text" and self._has_strvar(f["ptr"]) for f in found):
                continue
            for f in found:
                if f["kind"] == "setvar" and f["value"] < n:
                    by_var.setdefault(f["var"], []).append((f["value"], npc, found))
        for var, uses in by_var.items():
            # Trade scripts copy the index into VAR_0x8004 for the species lookup special.
            uses = [u for u in uses if any(f["kind"] == "copyvar" and f["from"] == var for f in u[2])] or uses
            if sorted(v for v, _, _ in uses) != list(range(n)):
                continue
            for idx, npc, found in uses:
                t = self.trades[idx]
                npc["trade"] = t
                # The game puts the wanted Pokémon in STR_VAR_1 and the offered one in STR_VAR_2.
                npc["texts"] = texts_of(self.rom, found, strvars={2: t["requestName"].upper(), 3: t["name"].upper()})
            break
        self._trade_candidates = []

    def _gives(self, found: list[dict]) -> list[dict]:
        """Items a script hands over, with the coins or money they cost (prizes, vending machines)."""
        out = []
        for f in found:
            if f["kind"] == "giveitem":
                g = {"item": f["item"], "name": self.item_names.get(f["item"], f"Item {f['item']}"), "qty": f["qty"]}
                g.update({k: f[k] for k in ("coins", "price") if k in f})
                out.append(g)
        return out

    def _has_strvar(self, ptr: int | None) -> bool:
        if ptr is None:
            return False
        end = self.rom.data.find(b"\xff", ptr, ptr + 1000)
        text = self.rom.data[ptr:end if end != -1 else ptr + 1000]
        return b"\xfd\x02" in text or b"\xfd\x03" in text

    # ---------- HM obstacles ----------
    @staticmethod
    def _obstacle(n: dict, move: int, flag: int | None) -> dict:
        return {"x": n["x"], "y": n["y"], "gfx": n["gfx"], "hidden": n["hidden"], "move": move, "flag": flag}

    def _hm(self, move: int) -> dict:
        out = {"moveName": self.move_name(move)}
        if move in self.hm_moves:
            n = self.hm_moves.index(move) + 1
            out["hm"] = n
            item = self.item_by_name.get(f"HM{n:02d}")
            if item is not None:
                out["hmItem"] = item
        return out

    def _describe(self, o: dict) -> dict:
        flag = o.pop("flag")
        o.update(self._hm(o["move"]), name=OBSTACLE_NAMES.get(o["move"], o.get("moveName", "")))
        badge = self.badges.by_flag.get(flag) if self.badges and flag is not None else None
        if badge:
            o.update(badge=badge["badge"], leader=self.trainer_name(badge["leader"]))
        return o

    def _waterfalls(self, m: MapInfo) -> list[dict]:
        if len(self.hm_moves) < WATERFALL_HM:
            return []
        spots = waterfalls(tile_behaviors(self.rom, m))
        move = self.hm_moves[WATERFALL_HM - 1]
        return [{"x": x, "y": y, "gfx": None, "hidden": False, "move": move, "name": "Waterfall", **self._hm(move)}
                for x, y in spots]

    def _walkable(self, m: MapInfo) -> np.ndarray:
        blocks = np.frombuffer(self.rom.data, dtype="<u2", count=m.width * m.height,
                               offset=m.blocks_ptr).reshape(m.height, m.width)
        return ((blocks >> 10) & 3) == 0

    def _people(self, m: MapInfo) -> tuple[list[dict], list[dict], list[dict]]:
        """(people, HM obstacles, people without a script: maybe obstacles, decided later)."""
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        objs = rom.ptr(ev + 4) if ev is not None else None
        if objs is None or d[ev] >= 128:
            return [], [], []
        raw = [objs + i * OBJECT_SIZE for i in range(d[ev])]
        occupied = {struct.unpack_from("<hh", d, o + 4) for o in raw}
        walkable = None
        out, obstacles, unscripted = [], [], []
        for o in raw:
            gfx = d[o + 1]
            script = rom.ptr(o + 16)
            found = self.walker.walk(script) if script is not None else []
            starter_bag = self.starter_flag is not None and any(
                f["kind"] == "setflag" and f["flag"] == self.starter_flag for f in found)
            if any(f["kind"] in SKIP_KINDS for f in found) or gfx == self.ball_gfx or starter_bag:
                continue  # drawn by the trainer, item or special-Pokémon layers
            x, y = struct.unpack_from("<hh", d, o + 4)
            if not (0 <= x < m.width and 0 <= y < m.height):
                continue  # a copy of a neighbouring map's person, seen across the border
            movement, rng = d[o + 9], rom.u16(o + 10)
            looks = FACING.get(movement, ["down"])
            npc = {"x": x, "y": y, "gfx": gfx, "facing": looks[0], "texts": texts_of(rom, found),
                   "hidden": rom.u16(o + 20) != 0}
            if npc["hidden"]:
                npc["flag"] = rom.u16(o + 20)  # while it's set, this person isn't there
            gives = self._gives(found)
            if gives:
                npc["gives"] = gives
            field = next((f["move"] for f in found if f["kind"] == "fieldmove"), None)
            if field is not None:
                # The badge is the flag checked before the party is: the first checkflag.
                flag = next((f["flag"] for f in found if f["kind"] == "checkflag"), None)
                self.obstacle_gfx.setdefault(gfx, (field, flag))
                obstacles.append(self._obstacle(npc, field, flag))
                continue
            if script is None:
                unscripted.append(npc)
                continue
            if self.trades and any(f["kind"] == "setvar" and f["value"] < len(self.trades) for f in found):
                self._trade_candidates.append((npc, found))
            if movement in WANDER:
                if walkable is None:
                    walkable = self._walkable(m)
                tiles = self._wander_tiles(m, walkable, occupied - {(x, y)}, x, y,
                                           rng & 0xF, (rng >> 4) & 0xF, WANDER[movement])
                if len(tiles) > 1:
                    npc.update(move="wander", tiles=tiles)
            elif movement == LOOK_AROUND or len(looks) > 1:
                npc.update(move="look", looks=looks)
            out.append(npc)
        return out, obstacles, unscripted

    @staticmethod
    def _wander_tiles(m: MapInfo, walkable: np.ndarray, occupied: set, x: int, y: int,
                      rx: int, ry: int, steps: list[tuple[int, int]]) -> list[list[int]]:
        """Tiles reachable within the movement range, without crossing walls or other objects."""
        seen, todo = {(x, y)}, deque([(x, y)])
        while todo:
            cx, cy = todo.popleft()
            for dx, dy in steps:
                nx, ny = cx + dx, cy + dy
                if (nx, ny) in seen or abs(nx - x) > rx or abs(ny - y) > ry:
                    continue
                if not (0 <= nx < m.width and 0 <= ny < m.height) or not walkable[ny, nx] or (nx, ny) in occupied:
                    continue
                seen.add((nx, ny))
                todo.append((nx, ny))
        return [[tx, ty] for tx, ty in sorted(seen)]

    def _signs(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        bgs = rom.ptr(ev + 16) if ev is not None else None
        if bgs is None or d[ev + 3] >= 128:
            return []
        out = []
        for i in range(d[ev + 3]):
            o = bgs + i * BG_SIZE
            if d[o + 5] > 4:  # 5-7 are hidden items and secret bases
                continue
            script = rom.ptr(o + 8)
            if script is None:
                continue
            found = self.walker.walk(script)
            texts = texts_of(rom, found, 2)
            if texts:
                x, y = struct.unpack_from("<hh", d, o)
                sign = {"x": x, "y": y, "texts": texts}
                gives = self._gives(found)
                if gives:
                    sign["gives"] = gives  # a vending machine
                out.append(sign)
        return out
