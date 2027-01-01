"""Trainers standing on maps: who they are, their party, where they look and how far.

A trainer is an object event whose script (possibly after some checks and jumps) runs
`trainerbattle`, which names an entry in gTrainers. Tables are found by structure.
"""
from __future__ import annotations

import struct

import numpy as np

from common.names import unjoin
from gba.rom import ROM_BASE, MapInfo, Rom, decode_text, encode_text, lz77_decompress
from gba.scripts import ScriptWalker
from gba.maps.sprites import bgr555, decode_sprite
from gba.text import decode_dialogue, tidy, version_name

TRAINER_SIZE = 40
CLASS_NAME_LEN = 13
MOVE_NAME_LEN = 13
# (class name, the next one, its class id): FireRed/LeafGreen, Emerald, then Ruby/Sapphire
CLASS_ANCHORS = [("YOUNGSTER", "BUG CATCHER", 57), ("HIKER", "TEAM AQUA", 2), ("AROMA LADY", "RUIN MANIAC", 5)]
OP_TRAINERBATTLE = 0x5C

REMATCH_SIZE = 16
# The rival picks the starter strong against yours: their starter's family -> your choice.
STARTER_COUNTERS = {(4, 5, 6): "Bulbasaur", (7, 8, 9): "Charmander", (1, 2, 3): "Squirtle",
                    # Hoenn's have their own numbering inside the game
                    (277, 278, 279): "Mudkip", (280, 281, 282): "Treecko", (283, 284, 285): "Torchic"}

# Movement type -> directions the trainer looks in (they spot you along these lines).
_ALL = ["down", "up", "left", "right"]
FACING = {
    1: _ALL, 2: _ALL, 3: ["up", "down"], 4: ["down", "up"], 5: ["left", "right"], 6: ["right", "left"],
    7: ["up"], 8: ["down"], 9: ["left"], 10: ["right"],
    13: ["down", "up"], 14: ["left", "right"], 15: ["up", "left"], 16: ["up", "right"],
    17: ["down", "left"], 18: ["down", "right"], 19: ["down", "up", "left"],
    20: ["down", "up", "right"], 21: ["up", "left", "right"], 22: ["down", "left", "right"],
    23: _ALL, 24: _ALL,
}


def _pretty(name: str) -> str:
    out = name.title().replace("'S", "'s")
    for word in ("Pkmn", "Lt.", "Ii"):
        out = out.replace(word, word.upper() if word != "Lt." else "Lt.")
    return out


RIVAL_PLACEHOLDER = "TERRY"  # FireRed and LeafGreen: the rival's name in the trainer table, never shown

class Trainers:
    def __init__(self, rom: Rom, species_names: dict[int, str], item_names: dict[int, str],
                 move_names_base: int | None):
        self.rom = rom
        self.species_names = species_names
        self.item_names = item_names
        self.move_names_base = move_names_base
        self.table, self.count = self._find_trainers()
        self.class_names = self._find_class_names()
        self.pic_table, self.pic_pals = self._find_pics()
        self._pics: dict[int, np.ndarray | None] = {}
        self.walker = ScriptWalker(rom)
        self.rematches = self._find_rematches() if self.table is not None else {}
        self.by_map: dict[str, list[dict]] = {}
        if self.table is not None:
            for m in rom.maps.values():
                found = self._map_trainers(m)
                if found:
                    self.by_map[m.key] = found

    # ---------- tables ----------
    def _entry_ok(self, o: int) -> bool:
        rom, d = self.rom, self.rom.data
        if o < 0 or o + TRAINER_SIZE > rom.size or d[o] > 3:
            return False
        size, party = d[o + 32], rom.ptr(o + 36)
        return 1 <= size <= 6 and party is not None and decode_text(d, o + 4, 12, lenient=True) is not None

    def _find_trainers(self) -> tuple[int | None, int]:
        """gTrainers: the longest run of valid 40-byte entries. Entry 0 is an empty dummy."""
        words = self.rom.words
        best = (0, None)
        # Party flags (0-3) at +0, party size (1-6) at +32 and the party pointer at +36.
        size = words[8:-1] & 0xFF
        cand = np.flatnonzero(self.rom.ptrs[9:] & (size >= 1) & (size <= 6) & (words[:-9] & 0xFF <= 3)) * 4
        skip_to = 0
        for start in cand.tolist():
            if start < skip_to:
                continue
            n = 0
            while self._entry_ok(start + n * TRAINER_SIZE):
                n += 1
            if n > best[0]:
                best = (n, start)
            if n >= 300:
                break
            skip_to = start + n * TRAINER_SIZE
        n, start = best
        if start is None or n < 100:
            return None, 0
        return start - TRAINER_SIZE, n + 1

    def _find_class_names(self) -> dict[int, str]:
        """The class-name table, found by two names that follow each other in it."""
        d = self.rom.data
        for first, second, number in CLASS_ANCHORS:
            needle = encode_text(first)
            p = d.find(needle)
            while p != -1:
                if decode_text(d, p + CLASS_NAME_LEN, CLASS_NAME_LEN) == second:
                    base = p - number * CLASS_NAME_LEN
                    out = {}
                    for k in range(0, 120):
                        n = decode_text(d, base + k * CLASS_NAME_LEN, CLASS_NAME_LEN, lenient=True)
                        if n is None:
                            break
                        out[k] = _pretty(n.strip())
                    return out
                p = d.find(needle, p + 1)
        return {}

    def _find_pics(self) -> tuple[int | None, int | None]:
        """Trainer front pics {ptr, u16 0x800, u16 index} and palettes {ptr, u16 index, pad}.

        Pokémon front pics and palettes use the same layouts, so collect every table that
        counts 0, 1, 2, ... and take the trainer-sized ones (Pokémon tables have 400+ entries).
        """
        rom, d, words = self.rom, self.rom.data, self.rom.words

        def run_length(o: int, pic: bool) -> int:
            n = 0
            while o + n * 8 + 8 <= rom.size:
                ptr, size, tag = struct.unpack_from("<IHH", d, o + n * 8)
                if not rom.is_ptr(ptr) or d[ptr - ROM_BASE] != 0x10:
                    break
                # A few trainer pics are stored with two frames (0x1000 bytes); we use the first.
                if (pic and (size not in (0x800, 0x1000) or tag != n)) or (not pic and (size, tag) != (n, 0)):
                    break
                n += 1
            return n

        def first_table(size0: int, size1: int, pic: bool) -> int | None:
            cand = np.flatnonzero(rom.ptrs[:-3] & (words[1:-2] == size0) & (words[3:] == size1)) * 4
            return next((o for o in cand.tolist() if 50 <= run_length(o, pic) < 300), None)

        return first_table(0x800, 0x10800, True), first_table(0, 1, False)

    # ---------- rematches ----------
    def _find_rematches(self) -> dict[tuple[str, int], list[int]]:
        """VS Seeker table: {u16 trainer ids[6], u16 map group, u16 map num}. The first id is the
        trainer met normally, the others the teams of later rematches (0xFFFF: tier skipped,
        0: no more tiers). Found as the longest run of such entries."""
        rom, d = self.rom, self.rom.data

        def entry(o: int):
            if o + REMATCH_SIZE > rom.size:
                return None
            v = struct.unpack_from("<8H", d, o)
            ids, key = v[:6], f"{v[6]}.{v[7]}"
            if key not in rom.maps or not 0 < ids[0] < self.count:
                return None
            if not all(i in (0, 0xFFFF) or 0 < i < self.count for i in ids):
                return None
            return key, ids

        # Cheap first pass over every word-aligned offset: plausible first id and map numbers.
        h = np.frombuffer(d, dtype="<u2", count=(rom.size - REMATCH_SIZE) // 2)
        first, group, num = h[0:-8:2], h[6:-2:2], h[7:-1:2]
        cand = np.nonzero((first > 0) & (first < self.count) & (group < 64) & (num < 256))[0] * 4
        best: tuple[int, int] = (0, 0)
        skip_to = 0
        for o in cand.tolist():
            if o < skip_to or entry(o) is None:
                continue
            n = 0
            while entry(o + n * REMATCH_SIZE):
                n += 1
            if n > best[1]:
                best = (o, n)
            skip_to = o + n * REMATCH_SIZE
        out: dict[tuple[str, int], list[int]] = {}
        if best[1] < 50:
            return out
        for k in range(best[1]):
            key, ids = entry(best[0] + k * REMATCH_SIZE)
            later = []
            for i in ids[1:]:
                if i == 0:
                    break
                if i != 0xFFFF and i != ids[0] and i not in later:
                    later.append(i)
            if later:
                out[(key, ids[0])] = later
        return out

    # ---------- trainer data ----------
    def _move_name(self, move: int) -> str:
        if not move or self.move_names_base is None:
            return ""
        n = decode_text(self.rom.data, self.move_names_base + move * MOVE_NAME_LEN, MOVE_NAME_LEN)
        return unjoin(n.title()) if n else f"Move {move}"

    def trainer(self, tid: int) -> dict:
        rom, d = self.rom, self.rom.data
        o = self.table + tid * TRAINER_SIZE
        flags, cls, pic = d[o], d[o + 1], d[o + 3]  # o + 2: the music
        name = (decode_text(d, o + 4, 12, lenient=True) or "").strip()
        size, party_ptr = d[o + 32], rom.ptr(o + 36)
        custom_moves, held_item = bool(flags & 1), bool(flags & 2)
        stride = 16 if custom_moves else 8
        party = []
        for k in range(size):
            p = party_ptr + k * stride
            _iv, level, species = struct.unpack_from("<HHH", d, p)
            mon = {"species": species, "name": self.species_names.get(species, f"#{species}"),
                   "level": level & 0xFF}
            if held_item:
                item = rom.u16(p + 6)
                if item:
                    mon["item"] = self.item_names.get(item, f"Item {item}")
            if custom_moves:
                moves = struct.unpack_from("<4H", d, p + (8 if held_item else 6))
                mon["moves"] = [self._move_name(mv) for mv in moves if mv]
            party.append(mon)
        items = [self.item_names.get(i, f"Item {i}") for i in struct.unpack_from("<4H", d, o + 16) if i]
        cls_name = self.class_names.get(cls, "")
        if name.upper() == RIVAL_PLACEHOLDER and self.rom.frlg:  # the game prints the name you gave him
            name = ""
        return {"trainerId": tid, "class": cls_name, "name": _pretty(name) if name else cls_name,
                "pic": pic, "double": bool(d[o + 24]), "items": items, "party": party}

    def _battle_text(self, ptr: int | None) -> str:
        t = decode_dialogue(self.rom.data, ptr, version=version_name(self.rom.code)) if ptr is not None else None
        return tidy(t) if t else ""

    def _battles(self, found: list[dict], map_key: str) -> dict | None:
        """One trainer entry from everything a script can battle: the first team, plus the
        alternatives (the rival's team per starter, Elite Four rematch teams)."""
        battles = [f for f in found if f["kind"] == "trainer" and 0 < f["trainer"] < self.count]
        if not battles:
            return None
        teams = []
        for f in sorted(battles, key=lambda f: f["trainer"]):
            t = self.trainer(f["trainer"])
            t["intro"], t["defeat"] = self._battle_text(f.get("intro")), self._battle_text(f.get("defeat"))
            later = self.rematches.get((map_key, f["trainer"]), [])
            if later:
                t["rematches"] = [self.trainer(i) for i in later]
            teams.append(t)
        entry = dict(teams[0])
        gives = self._gives(found + [g for f in battles if f.get("after") for g in self.walker.walk(f["after"])])
        if gives:
            entry["gives"] = gives
        if len(teams) > 1:
            names = list(dict.fromkeys(t["name"] for t in teams))
            if len(names) > 1:  # Emerald's rival is whichever of Brendan and May you aren't
                entry["name"] = " or ".join(names)
            labels = self._variant_labels(teams)
            entry["variants"] = [{**t, "label": lab} for t, lab in zip(teams, labels)]
        return entry

    def _gives(self, found: list[dict]) -> list[dict]:
        """Items handed over (a gym leader's TM): {"item", "name", "qty"}."""
        out = []
        for f in found:
            if f["kind"] == "giveitem" and not any(g["item"] == f["item"] for g in out):
                out.append({"item": f["item"], "name": self.item_names.get(f["item"], f"Item {f['item']}"), "qty": f["qty"]})
        return out

    @staticmethod
    def _variant_labels(teams: list[dict]) -> list[str]:
        """'If you chose X' when the teams differ by starter (the rival always picks the starter
        strong against yours), otherwise first battle and rematches in trainer-table order."""
        labels = []
        for t in teams:
            mine = None
            for mon in t["party"]:
                for fam, choice in STARTER_COUNTERS.items():
                    if mon["species"] in fam:
                        mine = choice
            labels.append(f"If you chose {mine}" if mine else None)
        if len({t["name"] for t in teams}) > 1:  # Emerald's rival is whoever you aren't
            labels = [label and f"{t['name']}, {label[0].lower()}{label[1:]}" for t, label in zip(teams, labels)]
        if all(labels) and len(set(labels)) == len(labels):
            return labels
        order = sorted(range(len(teams)), key=lambda i: teams[i]["trainerId"])
        names = {i: ("First battle" if k == 0 else "Rematch" if len(teams) == 2 else f"Rematch {k}")
                 for k, i in enumerate(order)}
        return [names[i] for i in range(len(teams))]

    @staticmethod
    def _merge(first: dict, later: dict):
        def teams(e: dict) -> list[dict]:
            return e.get("variants") or [{**{k: v for k, v in e.items() if k != "variants"}, "label": ""}]
        n = first.get("battles", 1) + 1
        old = teams(first) if "battles" in first else [
            {**t, "label": f"1st battle{' · ' + t['label'] if t['label'] else ''}"} for t in teams(first)]
        nth = {2: "2nd", 3: "3rd"}.get(n, f"{n}th")
        first["variants"] = old + [{**t, "label": f"{nth} battle{' · ' + t['label'] if t['label'] else ''}"}
                                   for t in teams(later)]
        first["battles"] = n

    def _map_trainers(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        if ev is None:
            return []
        objs = rom.ptr(ev + 4)
        n_objs = d[ev] if objs is not None and d[ev] < 128 else 0
        local_ids = {d[objs + i * 24]: objs + i * 24 for i in range(n_objs)}
        out = []
        walkable = None
        for i in range(n_objs):
            o = objs + i * 24
            script = rom.ptr(o + 16)
            if script is None:
                continue
            entry = self._battles(self.walker.walk(script), m.key)
            if not entry:
                continue
            x, y = struct.unpack_from("<hh", d, o + 4)
            if not (0 <= x < m.width and 0 <= y < m.height):
                continue  # a neighbouring map's trainer, copied across the border
            movement, trainer_type, sight = d[o + 9], rom.u16(o + 12), rom.u16(o + 14)
            looks = FACING.get(movement, ["down"])
            sight = sight if trainer_type else 0
            t = {**entry, "x": x, "y": y, "gfx": d[o + 1], "facing": looks[0], "looks": looks, "sight": sight}
            if sight:
                if walkable is None:
                    walkable = ((np.frombuffer(d, dtype="<u2", count=m.width * m.height, offset=m.blocks_ptr)
                                 .reshape(m.height, m.width) >> 10) & 3) == 0
                t["reach"] = {look: self._reach(walkable, x, y, look, sight) for look in looks}
            out.append(t)
        # Battles that start when you step on a tile (the rival, some Rockets): one marker per
        # battle, on the person the script brings in, or else on the first trigger tile.
        coords = rom.ptr(ev + 12)
        seen = {tuple(sorted({t["trainerId"]} | {v["trainerId"] for v in t.get("variants", [])})) for t in out}
        for i in range(d[ev + 2] if coords is not None and d[ev + 2] < 128 else 0):
            o = coords + i * 16
            script = rom.ptr(o + 12)
            if script is None:
                continue
            found = self.walker.walk(script)
            entry = self._battles(found, m.key)
            if not entry:
                continue
            sig = tuple(sorted({entry["trainerId"]} | {v["trainerId"] for v in entry.get("variants", [])}))
            if sig in seen:
                continue
            seen.add(sig)
            actor = next((local_ids[f["id"]] for f in found if f["kind"] in ("addobject", "move")
                          and f["id"] in local_ids), None)
            tx, ty = struct.unpack_from("<hh", d, o)
            if actor is not None:
                x, y = struct.unpack_from("<hh", d, actor + 4)
                gfx, facing = d[actor + 1], FACING.get(d[actor + 9], ["down"])[0]
            else:
                x, y, gfx, facing = tx, ty, None, "down"
            same = next((t for t in out if t.get("trigger") and (t["x"], t["y"]) == (x, y)), None)
            if same:  # a later battle in the same spot (the rival on Route 22): one marker, both battles
                self._merge(same, entry)
                continue
            out.append({**entry, "x": x, "y": y, "gfx": gfx, "facing": facing, "looks": [facing],
                        "sight": 0, "trigger": [tx, ty]})
        return out

    @staticmethod
    def _reach(walkable: np.ndarray, x: int, y: int, look: str, sight: int) -> int:
        """How many tiles a trainer really sees in one direction: the game checks every tile
        between you and them, so a wall, tree or ledge in the way cuts the line short."""
        dx, dy = {"down": (0, 1), "up": (0, -1), "left": (-1, 0), "right": (1, 0)}[look]
        h, w = walkable.shape
        for k in range(1, sight + 1):
            nx, ny = x + dx * k, y + dy * k
            if not (0 <= nx < w and 0 <= ny < h):
                return sight  # the line continues into the next map; we don't follow it there
            if not walkable[ny, nx]:
                return k - 1
        return sight

    # ---------- graphics ----------
    def pic_rgba(self, pic: int) -> np.ndarray | None:
        if pic in self._pics:
            return self._pics[pic]
        img = None
        if self.pic_table is not None and self.pic_pals is not None and 0 <= pic < 256:
            rom = self.rom
            gp, pp = rom.ptr(self.pic_table + pic * 8), rom.ptr(self.pic_pals + pic * 8)
            if gp is not None and pp is not None:
                try:
                    img = decode_sprite(lz77_decompress(rom.data, gp),
                                        bgr555(lz77_decompress(rom.data, pp)), 64, 64)
                except (ValueError, IndexError):
                    img = None
        self._pics[pic] = img
        return img
