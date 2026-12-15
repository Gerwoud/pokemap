"""Trainers standing on maps: who they are, their party, where they look and how far.

A trainer is an object event whose script (possibly after some checks and jumps) runs
`trainerbattle`, which names an entry in gTrainers. Tables are found by structure.
"""
from __future__ import annotations

import struct

import numpy as np

from rom import ROM_BASE, MapInfo, Rom, decode_text, encode_text, lz77_decompress
from sprites import bgr555, decode_sprite

TRAINER_SIZE = 40
CLASS_NAME_LEN = 13
MOVE_NAME_LEN = 13
CLASS_YOUNGSTER = 57  # FRLG trainer class id; anchors the class-name table
OP_TRAINERBATTLE = 0x5C

# Script opcodes we can step over while looking for trainerbattle: opcode -> total length.
_SIMPLE_OPS = {
    0x00: 1, 0x01: 1, 0x27: 1, 0x6A: 1, 0x5A: 1, 0x6B: 1, 0x6C: 1, 0x68: 1, 0x66: 1, 0x6D: 1,
    0x09: 2, 0x65: 2, 0x7D: 2, 0x25: 3, 0x28: 3, 0x29: 3, 0x2A: 3, 0x2B: 3, 0x2F: 3, 0x31: 3,
    0x51: 3, 0x53: 3, 0x55: 3, 0x63: 3, 0x96: 3, 0xA1: 3, 0x5B: 4, 0x16: 5, 0x17: 5, 0x18: 5,
    0x19: 5, 0x1A: 5, 0x1D: 5, 0x1E: 5, 0x21: 5, 0x23: 5, 0x26: 5, 0x0F: 6, 0x4F: 7,
}
OP_END, OP_RETURN, OP_CALL, OP_GOTO, OP_GOTO_IF, OP_CALL_IF = 0x02, 0x03, 0x04, 0x05, 0x06, 0x07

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
        rom, d, words = self.rom, self.rom.data, self.rom._words
        best = (0, None)
        i = 9
        while i < len(words):
            # party pointer sits at +36, party size at +32
            if rom.is_ptr(words[i]) and 1 <= d[i * 4 - 4] <= 6:
                start = i * 4 - 36
                n = 0
                while self._entry_ok(start + n * TRAINER_SIZE):
                    n += 1
                if n > best[0]:
                    best = (n, start)
                if n >= 300:
                    break
                i += max(1, n * TRAINER_SIZE // 4)
                continue
            i += 1
        n, start = best
        if start is None or n < 100:
            return None, 0
        return start - TRAINER_SIZE, n + 1

    def _find_class_names(self) -> dict[int, str]:
        d = self.rom.data
        needle = encode_text("YOUNGSTER")
        p = d.find(needle)
        while p != -1:
            if decode_text(d, p + CLASS_NAME_LEN, CLASS_NAME_LEN) == "BUG CATCHER":
                base = p - CLASS_YOUNGSTER * CLASS_NAME_LEN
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
        rom, d, words = self.rom, self.rom.data, self.rom._words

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

        pics = pals = None
        for i in range(len(words) - 3):
            if not rom.is_ptr(words[i]):
                continue
            if pics is None and words[i + 1] == 0x800 and words[i + 3] == 0x10800:
                if 50 <= run_length(i * 4, True) < 300:
                    pics = i * 4
            if pals is None and words[i + 1] == 0 and words[i + 3] == 1:
                if 50 <= run_length(i * 4, False) < 300:
                    pals = i * 4
            if pics is not None and pals is not None:
                break
        return pics, pals

    # ---------- scripts ----------
    def _battle_in_script(self, pc: int, depth: int = 0, seen: set | None = None) -> tuple[int, int] | None:
        """Step through a script, following goto/call branches, until trainerbattle."""
        rom, d = self.rom, self.rom.data
        seen = set() if seen is None else seen
        for _ in range(60):
            if pc in seen or not 0 <= pc < rom.size:
                return None
            seen.add(pc)
            op = d[pc]
            if op == OP_TRAINERBATTLE:
                kind, tid = d[pc + 1], rom.u16(pc + 2)
                return (tid, kind) if kind <= 9 and 0 < tid < self.count else None
            if op in (OP_END, OP_RETURN):
                return None
            if op == OP_GOTO:
                target = rom.ptr(pc + 1)
                if target is None:
                    return None
                pc = target
                continue
            if op in (OP_CALL, OP_GOTO_IF, OP_CALL_IF):
                arg = pc + 1 if op == OP_CALL else pc + 2
                target = rom.ptr(arg)
                if target is not None and depth < 4:
                    found = self._battle_in_script(target, depth + 1, seen)
                    if found:
                        return found
                pc = arg + 4
                continue
            if op in _SIMPLE_OPS:
                pc += _SIMPLE_OPS[op]
                continue
            return None
        return None

    # ---------- trainer data ----------
    def _move_name(self, move: int) -> str:
        if not move or self.move_names_base is None:
            return ""
        n = decode_text(self.rom.data, self.move_names_base + move * MOVE_NAME_LEN, MOVE_NAME_LEN)
        return n.title() if n else f"Move {move}"

    def trainer(self, tid: int) -> dict:
        rom, d = self.rom, self.rom.data
        o = self.table + tid * TRAINER_SIZE
        flags, cls, _music, pic = d[o], d[o + 1], d[o + 2], d[o + 3]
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
        return {"trainerId": tid, "class": cls_name, "name": _pretty(name) if name else cls_name,
                "pic": pic, "double": bool(d[o + 24]), "items": items, "party": party}

    def _map_trainers(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        objs = rom.ptr(ev + 4) if ev is not None else None
        if objs is None or d[ev] >= 128:
            return []
        out = []
        for i in range(d[ev]):
            o = objs + i * 24
            script = rom.ptr(o + 16)
            if script is None:
                continue
            found = self._battle_in_script(script)
            if not found:
                continue
            tid, _kind = found
            x, y = struct.unpack_from("<hh", d, o + 4)
            movement, trainer_type, sight = d[o + 9], rom.u16(o + 12), rom.u16(o + 14)
            looks = FACING.get(movement, ["down"])
            out.append({**self.trainer(tid), "x": x, "y": y, "gfx": d[o + 1], "facing": looks[0],
                        "looks": looks, "sight": sight if trainer_type else 0})
        return out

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
