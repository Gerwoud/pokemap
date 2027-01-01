"""Ruby, Sapphire and Emerald's secret bases: the spots where Secret Power opens one, the 24 rooms they lead to, and
every decoration in the game, for the base editor.

Tables are found by structure: the decorations by their first two entries (both "SMALL DESK"),
the rooms by the computer positions of the entrance table. Formats follow pret's pokeemerald
(src/decoration.c, src/secret_base.c); everything is read from the ROM."""
from __future__ import annotations

import re
import struct

import numpy as np

from gba.rom import Rom, decode_text, encode_text

BG_EVENT_SECRET_BASE = 8
BG_SIZE = 12
DECOR_SIZE = 32
MAX_DECORATIONS = 16  # a base holds 16
NUM_METATILES_PRIMARY = 512
KINDS = ["Red cave", "Brown cave", "Blue cave", "Yellow cave", "Tree", "Shrub"]
PERMISSIONS = ["floor", "floor-pass", "floor-behind", "wall", "sprite"]
SHAPES = [(1, 1), (2, 1), (3, 1), (4, 2), (2, 2), (1, 2), (1, 3), (2, 4), (3, 3), (3, 2)]
CATEGORIES = ["Desk", "Chair", "Plant", "Ornament", "Mat", "Poster", "Doll", "Cushion"]
# The rooms' computer positions, in entrance-table order (red cave 1-4, brown, blue, yellow, tree,
# shrub): they find the table, whose rows are (map number, warp, computer x, computer y).
COMPUTERS = [(1, 3), (5, 9), (1, 3), (7, 13), (2, 3), (9, 2), (13, 4), (1, 2), (1, 3), (1, 2), (3, 15), (3, 14),
             (9, 3), (8, 7), (3, 6), (5, 9), (2, 3), (5, 6), (15, 3), (4, 10), (3, 3), (1, 2), (7, 8), (9, 6)]
# Metatile behaviours the placing rules look at (include/constants/metatile_behaviors.h)
MB_NORMAL, MB_SECRET_BASE_PC, MB_TRAINER_SPOT, MB_HOLDS_SMALL, MB_NORTH_WALL = 0x00, 0xB0, 0xB3, 0xB5, 0xB7
MB_HOLE, MB_HOLDS_LARGE = 0xC2, 0xC3


def _title(s: str) -> str:
    """"POKéMON DESK" -> "Pokémon Desk"."""
    return " ".join(w.capitalize() for w in s.split(" "))


class SecretBases:
    def __init__(self, rom: Rom, renderer):
        if rom.frlg:
            raise ValueError("FireRed and LeafGreen have no secret bases")
        self.rom, self.renderer = rom, renderer
        d = rom.data
        self.decor_table = self._find_decorations(d)
        self.entrances = self._find_entrances(d)
        self.group = next((m.group for m in rom.maps.values() if m.name == "Secret Base"), 25)
        self.decorations = self._read_decorations()
        self.by_map = self._spots()

    # ----- finding -----
    @staticmethod
    def _find_decorations(d: bytes) -> int:
        name = encode_text("SMALL DESK")
        for m in re.finditer(re.escape(name), d):
            o = m.start() - 1
            if d[o] == 0 and d[o + DECOR_SIZE] == 1 and d[o + DECOR_SIZE + 1:o + DECOR_SIZE + 1 + len(name)] == name:
                return o
        raise ValueError("no decoration table")

    @staticmethod
    def _find_entrances(d: bytes) -> int:
        pat = b"".join(b".\x00" + bytes(p) for p in COMPUTERS)
        m = re.search(re.escape(pat).replace(b"\\.", b"."), d, re.S)
        if m is None:
            raise ValueError("no secret base entrance table")
        return m.start()

    def _read_decorations(self) -> list[dict]:
        rom, d = self.rom, self.rom.data
        out = []
        for i in range(1, 256):
            o = self.decor_table + DECOR_SIZE * i
            if d[o] != i:
                break
            perm, shape, cat = d[o + 17:o + 20]
            w, h = SHAPES[shape] if shape < len(SHAPES) else (1, 1)
            tiles_at = rom.ptr(o + 28)
            n = 1 if PERMISSIONS[perm] == "sprite" else w * h
            tiles = list(struct.unpack_from(f"<{n}H", d, tiles_at)) if tiles_at is not None else []
            desc_at = rom.ptr(o + 24)
            desc = decode_text(d, desc_at, 200, lenient=True) if desc_at is not None else ""
            out.append({"id": i, "name": _title(decode_text(d, o + 1, 16) or f"Decoration {i}"),
                        "permission": PERMISSIONS[perm] if perm < len(PERMISSIONS) else "floor",
                        "w": w, "h": h, "category": CATEGORIES[cat] if cat < len(CATEGORIES) else "",
                        "price": struct.unpack_from("<H", d, o + 20)[0],
                        "desc": " ".join((desc or "").split()).replace("POKéMON", "Pokémon"),
                        # metatiles of the room's tileset (+512), or a doll's or cushion's sprite
                        "tiles": tiles if PERMISSIONS[perm] != "sprite" else [],
                        "sprite": tiles[0] if PERMISSIONS[perm] == "sprite" and tiles else None})
        return out

    def _spots(self) -> dict[str, list[dict]]:
        """Each map's secret base spots: where, the base's number and which room it is."""
        rom, d = self.rom, self.rom.data
        out: dict[str, list[dict]] = {}
        for m in rom.maps.values():
            ev = rom.ptr(m.header_offset + 4)
            bgs = rom.ptr(ev + 16) if ev is not None else None
            if bgs is None or d[ev + 3] >= 128:
                continue
            for i in range(d[ev + 3]):
                o = bgs + BG_SIZE * i
                if d[o + 5] != BG_EVENT_SECRET_BASE:
                    continue
                x, y = struct.unpack_from("<hh", d, o)
                base = struct.unpack_from("<I", d, o + 8)[0]
                room = base // 10
                if room >= len(COMPUTERS):
                    continue
                out.setdefault(m.key, []).append({"x": x, "y": y, "id": base, "kind": KINDS[room // 4],
                                                  "layout": room % 4 + 1})
        return out

    # ----- one room -----
    def room(self, base: int) -> dict | None:
        room = base // 10
        if room >= len(COMPUTERS):
            return None
        rom, d = self.rom, self.rom.data
        e = self.entrances + 4 * room
        m = rom.maps.get(f"{self.group}.{d[e]}")
        if m is None:
            return None
        blocks = np.frombuffer(d, dtype="<u2", count=m.width * m.height, offset=m.blocks_ptr).reshape(m.height, m.width) & 0x3FF
        beh = rom.metatile_behaviors(m)
        return {"id": base, "map": m.key, "kind": KINDS[room // 4], "layout": room % 4 + 1,
                "width": m.width, "height": m.height, "computer": [d[e + 2], d[e + 3]],
                "blocks": blocks.flatten().tolist(),
                "behaviors": [int(b) for b in beh[:1024]],  # of every metatile of the room's tilesets
                "maxDecorations": MAX_DECORATIONS}

    def room_map(self, base: int):
        r = self.room(base)
        return self.rom.maps[r["map"]] if r else None

    def atlas(self, base: int) -> np.ndarray | None:
        """The room's secondary metatiles (512 on), 32 a row: what decorations are drawn with."""
        m = self.room_map(base)
        if m is None:
            return None
        mt = self.renderer.metatiles(m.primary, m.secondary)[NUM_METATILES_PRIMARY:1024]
        rows = mt.reshape(16, 32, 16, 16, 3).transpose(0, 2, 1, 3, 4).reshape(16 * 16, 32 * 16, 3)
        return np.dstack([rows, np.full(rows.shape[:2], 255, np.uint8)])
