"""Items lying on the ground (item balls) and hidden items, with names, descriptions,
bag icons and the overworld item-ball sprite, from FRLG ROMs.

Tables are located by scanning for their structure, like everything else.
"""
from __future__ import annotations

import re
import struct
from collections import Counter

import numpy as np

from rom import ROM_BASE, MapInfo, Rom, decode_text, encode_text, lz77_decompress

ITEM_SIZE = 44
MOVE_NAME_LEN = 13
BG_EVENT_HIDDEN_ITEM = 7
# finditem script: setorcopyvar VAR_0x8000, item; setorcopyvar VAR_0x8001, amount; callstd STD_FIND_ITEM
_FINDITEM = re.compile(rb"\x1a\x00\x80(..)\x1a\x01\x80(..)\x09\x01", re.S)
# First three TMs in every Gen 3 game: Focus Punch, Dragon Claw, Water Pulse.
_TM_SIGNATURE = struct.pack("<HHH", 264, 337, 352)


# Hidden items store their flag as an offset from this (FRLG's FLAG_HIDDEN_ITEMS_START).
FLAG_HIDDEN_ITEMS_START = 0x3E8


def _pretty(name: str) -> str:
    if re.fullmatch(r"(TM|HM)\d\d", name):
        return name
    out = name.title().replace("'S", "'s").replace("Pp", "PP").replace("Hp", "HP").replace("Tm ", "TM ")
    return re.sub(r"\bX\b", "X", out)


def _bgr555(raw: bytes) -> np.ndarray:
    v = np.frombuffer(raw, dtype="<u2").astype(np.uint32)
    rgb = np.stack([v & 0x1F, (v >> 5) & 0x1F, (v >> 10) & 0x1F], -1)
    return ((rgb * 255 + 15) // 31).astype(np.uint8)


def _sprite(raw: bytes, pal: np.ndarray, w: int, h: int) -> np.ndarray:
    """Decode a 4bpp sprite with row-major 8x8 tiles into RGBA (colour 0 transparent)."""
    b = np.frombuffer(raw[: w * h // 2], dtype=np.uint8)
    pix = np.empty(b.size * 2, dtype=np.uint8)
    pix[0::2], pix[1::2] = b & 0xF, b >> 4
    img = pix.reshape(h // 8, w // 8, 8, 8).transpose(0, 2, 1, 3).reshape(h, w)
    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[..., :3] = pal[img]
    rgba[..., 3] = np.where(img == 0, 0, 255)
    return rgba


class Items:
    def __init__(self, rom: Rom):
        self.rom = rom
        self.items = self._load_items()
        self.move_names_base: int | None = None
        self.tm_moves = self._load_tm_moves()
        self.icon_table = self._find_icon_table()
        self.ball_gfx_id: int | None = None
        self.by_map: dict[str, list[dict]] = {}
        for m in rom.maps.values():
            found = self._map_items(m)
            if found:
                self.by_map[m.key] = found

    # ---------- tables ----------
    def _load_items(self) -> dict[int, dict]:
        d = self.rom.data
        needle = encode_text("MASTER BALL")
        p = d.find(needle)
        while p != -1 and self.rom.u16(p + 14) != 1:
            p = d.find(needle, p + 1)
        if p == -1:
            return {}
        base = p - ITEM_SIZE
        items = {}
        # Unused slots don't carry their own id; the table ends after a run of mismatches.
        misses = 0
        for i in range(1, 512):
            o = base + i * ITEM_SIZE
            if o + ITEM_SIZE > len(d) or self.rom.u16(o + 14) != i:
                misses += 1
                if misses >= 48:  # Gen 3 has a run of 28 unused slots (226-253)
                    break
                continue
            misses = 0
            name = (decode_text(d, o, 14, lenient=True) or "").strip() or f"Item {i}"
            if i == 273 and name == "CASE":  # the TM Case name starts with a special TM glyph
                name = "TM CASE"
            dp = self.rom.ptr(o + 20)
            desc = (decode_text(d, dp, 200, lenient=True) if dp is not None else None) or ""
            items[i] = {"name": _pretty(name), "desc": " ".join(desc.split()),
                        "price": self.rom.u16(o + 16), "pocket": d[o + 26]}
        return items

    def _load_tm_moves(self) -> list[str]:
        d = self.rom.data
        tm = d.find(_TM_SIGNATURE)
        mv = d.find(encode_text("POUND"))
        while mv != -1 and decode_text(d, mv + MOVE_NAME_LEN, MOVE_NAME_LEN) != "KARATE CHOP":
            mv = d.find(encode_text("POUND"), mv + 1)
        if tm == -1 or mv == -1:
            return []
        names_base = mv - MOVE_NAME_LEN
        self.move_names_base = names_base
        out = []
        for k in range(58):  # 50 TMs + 8 HMs
            move = self.rom.u16(tm + k * 2)
            n = decode_text(d, names_base + move * MOVE_NAME_LEN, MOVE_NAME_LEN) or "?"
            out.append(n.title())
        return out

    def _icon_run_ok(self, off: int, n: int = 40) -> bool:
        """A real icon table has dozens of {LZ77 pic, LZ77 palette} pairs in a row."""
        rom = self.rom
        for k in range(n):
            pic, pal = rom.ptr(off + k * 8), rom.ptr(off + k * 8 + 4)
            if pic is None or pal is None or rom.data[pic] != 0x10 or rom.data[pal:pal + 4] != b"\x10\x20\x00\x00":
                return False
        return True

    def _find_icon_table(self) -> int | None:
        """Bag icons: {LZ77 24x24 pic, LZ77 palette} pointer pairs, item 0 first."""
        rom, words = self.rom, self.rom._words
        for i in range(len(words) - 1):
            a, b = words[i], words[i + 1]
            if rom.is_ptr(a) and rom.is_ptr(b):
                pa, pb = a - ROM_BASE, b - ROM_BASE
                if rom.data[pa:pa + 4] == b"\x10\x20\x01\x00" and rom.data[pb:pb + 4] == b"\x10\x20\x00\x00" \
                        and self._icon_run_ok(i * 4):
                    return i * 4  # item 0 (the '?' icon) is the first entry
        return None

    # ---------- map events ----------
    def _item_entry(self, item: int, qty: int, hidden: bool) -> dict:
        info = self.items.get(item, {"name": f"Item {item}", "desc": "", "pocket": 0})
        name = info["name"]
        if name.startswith(("TM", "HM")) and self.tm_moves:
            n = int(name[2:]) - 1 + (50 if name.startswith("HM") else 0)
            if 0 <= n < len(self.tm_moves):
                name = f"{name} {self.tm_moves[n]}"
        return {"item": item, "name": name, "qty": qty, "hidden": hidden, "desc": info["desc"]}

    def _map_items(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        if ev is None:
            return []
        out = []
        n_obj, n_bg = d[ev], d[ev + 3]
        objs, bgs = rom.ptr(ev + 4), rom.ptr(ev + 16)
        ball_gfx = Counter()
        if objs is not None and n_obj < 128:
            for i in range(n_obj):
                o = objs + i * 24
                script = rom.ptr(o + 16)
                if script is None:
                    continue
                mt = _FINDITEM.match(d, script)
                if not mt:
                    continue
                item, qty = struct.unpack("<H", mt[1])[0], struct.unpack("<H", mt[2])[0]
                if item not in self.items:
                    continue
                x, y = struct.unpack_from("<hh", d, o + 4)
                ball_gfx[d[o + 1]] += 1
                # The object's flag is set once you've picked the item up (save files use it).
                out.append({**self._item_entry(item, qty, False), "x": x, "y": y, "flag": rom.u16(o + 20)})
        if bgs is not None and n_bg < 128:
            for i in range(n_bg):
                o = bgs + i * 12
                x, y, _elev, kind = struct.unpack_from("<hhBB", d, o)
                if kind != BG_EVENT_HIDDEN_ITEM:
                    continue
                item = rom.u16(o + 8)
                if rom.frlg:  # u8 hidden item id (flags from 0x3E8) and u8 quantity
                    qty, flag = (d[o + 11] & 0x7F) or 1, FLAG_HIDDEN_ITEMS_START + d[o + 10]
                else:  # RSE: the full u16 flag, always one item
                    qty, flag = 1, rom.u16(o + 10)
                if item in self.items:
                    out.append({**self._item_entry(item, qty, True), "x": x, "y": y, "flag": flag})
        if ball_gfx and self.ball_gfx_id is None:
            self.ball_gfx_id = ball_gfx.most_common(1)[0][0]
        return out

    # ---------- graphics ----------
    def icon_rgba(self, item: int) -> np.ndarray | None:
        if self.icon_table is None or item not in self.items:
            return None
        pic, pal = self.rom.ptr(self.icon_table + item * 8), self.rom.ptr(self.icon_table + item * 8 + 4)
        if pic is None or pal is None:
            return None
        try:
            return _sprite(lz77_decompress(self.rom.data, pic), _bgr555(lz77_decompress(self.rom.data, pal)), 24, 24)
        except (ValueError, IndexError):
            return None
