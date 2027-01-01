"""The battle screen's own graphics from a Gen 3 ROM: backgrounds, health boxes, HP bars, status
labels, the text box, back sprites and the game's fonts, for the simulator's battle replay.

Everything is found by its shape in the ROM; frontend/js/sim/screen.js puts it together.
"""
from __future__ import annotations

import struct

import numpy as np

from gba.maps.sprites import bgr555, decode_sprite
from gba.rom import ROM_BASE, Rom, decode_text, lz77_decompress

TAG_BOX_ME, TAG_PAIR_ME, TAG_BOX_FOE, TAG_BAR = 0xD6FF, 0xD700, 0xD701, 0xD704  # the engine's own sprite tags
BG_ENTRY = 20            # tiles, tilemap, intro tiles, intro tilemap, palette
PIC_ENTRIES = 440        # Pokémon picture tables, forms included
BAR_TILES = {"label": 1, "green": 3, "yellow": 47, "red": 56, "status": 21}
STATUS_COLORS = {"psn": (24, 12, 24), "par": (23, 23, 3), "slp": (20, 20, 17), "frz": (17, 22, 28), "brn": (28, 14, 10)}
LETTERS = range(0xBB, 0xEF)  # A-Z, a-z
# Ruby and Sapphire's text engine: a table of 14 fonts {u32 type, pointer, u16 size, u16 lower half},
# recognised by its types and sizes. Behind the braille font come the tables to look letters up in.
RS_FONTS = [(0, 16), (1, 8), (2, 8), (4, 64), (1, 32), (2, 32), (3, 8), (0, 16), (1, 8), (2, 8), (0, 64), (1, 32), (2, 32), (3, 8)]
RS_BRAILLE, RS_NORMAL, RS_SMALL = 6, 10, 11  # places in that table
RS_MAP = 0x700  # from the braille font: which tiles each letter of the small font uses
RS_SMALL_WIDTHS, RS_WIDTHS = RS_MAP + 0x3CA, RS_MAP + 0x5A4
FONT_COLORS = {"font": ((248, 248, 248), (104, 112, 128)), "smallfont": ((64, 64, 64), (216, 208, 176)),
               "darkfont": ((80, 80, 88), (216, 216, 208))}  # darkfont: the normal font as menus write it

# Rows of the background table.
GRASS, WATER, MOUNTAIN, CAVE, BUILDING, PLAIN = 0, 4, 6, 7, 8, 9
UNDERWATER = 3
FRLG_LEADER, FRLG_CHAMPION = 12, 19
FRLG_SCENES = {1: 11, 2: 14, 3: 13, 4: 15, 5: 16, 6: 17, 7: 18, 8: 19}  # map header's battle scene


def _tiles(raw: bytes) -> np.ndarray:
    """4bpp tiles as (n, 8, 8) colour numbers."""
    b = np.frombuffer(raw[:len(raw) // 32 * 32], dtype=np.uint8)
    return np.stack([b & 15, b >> 4], -1).reshape(-1, 8, 8)


def _tiles2(raw: bytes) -> np.ndarray:
    """2bpp font tiles: each row is a halfword with the leftmost pixel on top."""
    rows = np.frombuffer(raw, dtype="<u2")
    return np.stack([rows >> s & 3 for s in range(14, -1, -2)], -1).reshape(-1, 8, 8)


class BattleArt:
    def __init__(self, rom: Rom, dex, trainers):
        self.rom, self.dex, self.trainers = rom, dex, trainers
        self.d = bytes(rom.data)
        self.backgrounds, self.count = self._find_backgrounds()
        self.box_me = self._tagged(0x1000, TAG_BOX_ME)
        self.box_foe = self._tagged(0x1000, TAG_BOX_FOE)
        # Double battles have lower boxes of their own; your two are half the height and don't show HP in numbers.
        self.pair_me, self.pair_foe = self._tagged(0x800, TAG_PAIR_ME), self._tagged(0x800, TAG_BOX_FOE)
        self.box_pal = self._tagged(TAG_BOX_ME, 0)
        self.bar_pal = self._tagged(TAG_BAR, 0)
        self.textbox = self._find_textbox()
        self.fonts = self._find_fonts()
        self.backs = self._find_backs()

    # ---------- finding things ----------
    def _lz(self, ptr: int) -> int | None:
        """Unpacked size if a word points at compressed data."""
        o = ptr - ROM_BASE
        if o % 4 or not 0 <= o < len(self.d) - 4 or self.d[o] != 0x10:
            return None
        return int.from_bytes(self.d[o + 1:o + 4], "little")

    def _find_backgrounds(self) -> tuple[int, int]:
        words = self.rom.words
        sizes = lambda i: [self._lz(int(w)) for w in words[i:i + 5]]
        ok = lambda s: s[0] and s[1] == 0x1000 and s[2] and s[3] and s[4] == 0x60
        p = self.rom.ptrs
        for i in np.flatnonzero(p[:-4] & p[1:-3] & p[2:-2] & p[3:-1] & p[4:]).tolist():
            if ok(sizes(i)):
                n = 1
                while ok(sizes(i + n * 5)):
                    n += 1
                if n >= 10:
                    return i * 4, n
        raise ValueError("no battle backgrounds")

    def _tagged(self, a: int, b: int) -> int:
        """Data of the sprite table entry {pointer, u16 a, u16 b}."""
        want, at = struct.pack("<HH", a, b), 0
        while (at := self.d.find(want, at + 1)) >= 0:
            if at % 4 == 0 and self.rom.is_ptr(self.rom.u32(at - 4)):
                return self.rom.u32(at - 4) - ROM_BASE
        raise ValueError("no health boxes")

    def _find_textbox(self) -> tuple[int, int, int]:
        """(tiles, tilemap, palette), named side by side in the code that loads them."""
        words = self.rom.words
        for i in np.flatnonzero(self.rom.ptrs).tolist():
            if i >= 2 and self._lz(int(words[i])) == 0x40 and self._lz(int(words[i - 1])) == 0x1000 \
                    and self._lz(int(words[i - 2])) == 0x2000:
                return tuple(int(words[k]) - ROM_BASE for k in (i - 2, i - 1, i))
        # Ruby and Sapphire don't pack the tilemap. In the ROM: tiles, palette, tilemap, right behind each other.
        at = np.unique(words[self.rom.ptrs & (words % 4 == 0)]).tolist()
        for k, tiles in enumerate(at):
            if self._lz(tiles) != 0x2000:
                continue
            for j in range(k + 1, len(at) - 1):
                pal, tilemap = at[j], at[j + 1]
                if pal - tiles > 0x1000:
                    break
                used = np.frombuffer(self.d, "<u2", 0x800, tilemap - ROM_BASE) & 1023 if self._lz(pal) == 0x40 and tilemap - pal <= 0x48 else None
                if used is not None and used.max() < 0x2000 // 32 and len(set(used.tolist())) > 8:
                    return tiles - ROM_BASE, tilemap - ROM_BASE, pal - ROM_BASE
        raise ValueError("no battle text box")

    def _rs_fonts(self) -> dict | None:
        d, end = self.d, len(self.d) - len(RS_FONTS) * 12
        # the first two fonts narrow it down quickly
        w = self.rom.words
        first = np.flatnonzero((w[:-5] == 0) & (w[2:-3] & 0xFFFF == 16) & (w[3:-2] == 1) & (w[5:] & 0xFFFF == 8)) * 4
        for o in first[first < end].tolist():
            if all(struct.unpack_from("<I4xH", d, o + k * 12) == f for k, f in enumerate(RS_FONTS)):
                braille, normal, small = (self.rom.u32(o + k * 12 + 4) - ROM_BASE for k in (RS_BRAILLE, RS_NORMAL, RS_SMALL))
                lower = [d[braille + RS_MAP + g * 2 + 1] for g in range(247)] + [0] * 9
                wide = lambda w: bytes(x if x <= 8 else 8 for x in w)
                return {"font": {"at": normal, "size": "normal", "widths": wide(d[braille + RS_WIDTHS:braille + RS_WIDTHS + 254] + b"\0\0")},
                        "smallfont": {"at": small, "size": "small", "map": braille + RS_MAP,
                                      "widths": wide(d[braille + RS_SMALL_WIDTHS + t] for t in lower)}}
        return None

    def _find_fonts(self) -> dict:
        """512 letters of 8x16 or 16x16 pixels, then a table with the width of each."""
        if rs := self._rs_fonts():
            return rs
        d, arr = self.d, np.frombuffer(self.d, dtype=np.uint8)
        words = self.rom.words[self.rom.ptrs]
        found = []
        for size in (0x20, 0x40):
            at = np.unique(words[words % 4 == 0]).astype(np.int64) - ROM_BASE
            at = at[(at >= 0) & (at < len(d) - 512 * size - 512)]
            space = arr[at[:, None] + np.arange(size)]
            at = at[((space ^ (space >> 1)) & 0x55 == 0).all(1)]  # the first letter is a space: no ink (1) or shadow (2)
            widths = arr[at[:, None] + 512 * size + np.array(LETTERS)]
            at = at[((widths >= 3) & (widths <= 8)).all(1)]
            for o in at.tolist():
                shapes = {d[o + g * size:o + (g + 1) * size] for g in LETTERS}
                if len(shapes) < 50:
                    continue
                w = d[o + 512 * size:o + 512 * size + 256]
                a = self._letter(o, size, LETTERS[0])
                tall = int((a == 1).any(1).sum())
                found.append({"at": o, "size": size, "widths": w, "tall": tall, "wide": sum(w[g] for g in LETTERS)})
        big = [f for f in found if f["size"] == 0x40]
        if not big:
            raise ValueError("no fonts")
        normal = max(big, key=lambda f: (f["tall"], f["wide"]))
        small = min(found, key=lambda f: (f["size"], f["wide"]))
        return {"font": normal, "smallfont": small}

    def _letter(self, at: int, size: int, g: int) -> np.ndarray:
        t = _tiles2(self.d[at + g * size:at + (g + 1) * size])
        out = np.zeros((16, 16), dtype=np.uint8)
        if size == 0x20:
            out[:, :8] = np.concatenate([t[0], t[1]])
        else:
            out[:] = np.block([[t[0], t[1]], [t[2], t[3]]])
        return out

    def _letter_of(self, f: dict, g: int) -> np.ndarray:
        """One letter as 16x16 of 0 nothing, 1 ink, 2 shadow."""
        if f["size"] not in ("normal", "small"):
            return self._letter(f["at"], f["size"], g)
        # Ruby and Sapphire: two tiles on top of each other, with 15 for ink and 14 for its shadow
        out = np.zeros((16, 16), dtype=np.uint8)
        if f["size"] == "normal":
            at = [f["at"] + g * 64, f["at"] + g * 64 + 32] if g < 254 else []
        else:
            at = [f["at"] + self.d[f["map"] + g * 2 + k] * 32 for k in (0, 1)] if g < 247 else []
        for k, o in enumerate(at):
            t = _tiles(self.d[o:o + 32])[0]
            out[k * 8:k * 8 + 8, :8] = np.where(t == 15, 1, np.where(t == 14, 2, 0))
        # The small letters stand on the floor of their cell; in the other games they're 4 px higher.
        return np.roll(out, -4, 0) if f["size"] == "small" else out

    def _find_backs(self) -> int:
        """The back pictures: the table shaped like the front pictures' that follows them."""
        words, first = self.rom.words, self.dex.pics // 4
        for i in range(first + PIC_ENTRIES * 2, first + PIC_ENTRIES * 2 + 0x2000):
            if words[i + 1] == 0x800 and words[i + 3] == 0x10800 and self._lz(int(words[i])) and \
                    all(words[i + k * 2 + 1] == 0x800 + (k << 16) for k in range(PIC_ENTRIES)):
                return i * 4
        raise ValueError("no back pictures")

    # ---------- pictures ----------
    def _tilemap(self, tilemap: bytes, tiles: np.ndarray, pal: np.ndarray, first_pal: int) -> np.ndarray:
        """The left 256x256 of a background."""
        e = np.frombuffer(tilemap[:0x800], dtype="<u2")
        img = np.where((e & 1023) < len(tiles), 1, 0)[:, None, None] * tiles[np.minimum(e & 1023, len(tiles) - 1)]
        img = np.where((e & 0x400)[:, None, None] != 0, img[:, :, ::-1], img)
        img = np.where((e & 0x800)[:, None, None] != 0, img[:, ::-1], img)
        bank = np.maximum((e >> 12).astype(int) - first_pal, 0)[:, None, None] * 16
        color = np.where(img == 0, 0, np.minimum(img + bank, len(pal) - 1))
        return pal[color].reshape(32, 32, 8, 8, 3).transpose(0, 2, 1, 3, 4).reshape(256, 256, 3)

    def background(self, n: int) -> np.ndarray | None:
        if not 0 <= n < self.count:
            return None
        tiles, tilemap, _, _, pal = (lz77_decompress(self.rom.data, self.rom.ptr(self.backgrounds + n * BG_ENTRY + k * 4))
                                     for k in range(5))
        return self._tilemap(tilemap, _tiles(tiles), bgr555(pal), 2)[:112, :240]

    def box(self, mine: bool, pair: bool = False) -> np.ndarray:
        """A health box: two sprites side by side, 64 px wide each. pair: the one of a double battle."""
        h = 64 if mine and not pair else 32
        at = (self.pair_me if mine else self.pair_foe) if pair else self.box_me if mine else self.box_foe
        raw = lz77_decompress(self.rom.data, at)
        pal, half = bgr555(self.d[self.box_pal:self.box_pal + 32]), 64 * h // 2
        return np.concatenate([decode_sprite(raw[k * half:(k + 1) * half], pal, 64, h) for k in (0, 1)], 1)

    def text_box(self) -> np.ndarray:
        tiles, tilemap, pal = (lz77_decompress(self.rom.data, o) if self.d[o] == 0x10 else self.d[o:o + 0x1000] for o in self.textbox)
        return self._tilemap(tilemap, _tiles(tiles), bgr555(pal), 0)[112:160, :240]

    def bars(self) -> np.ndarray:
        """Rows of 8 px: the HP label, the bar from empty to full (9 pieces) in green, yellow and
        red, then the five status labels in the order of STATUS_COLORS."""
        start = self.bar_pal + 32  # the pieces follow the bar's palette
        tiles, pal = _tiles(self.d[start:start + 72 * 32]), bgr555(self.d[self.bar_pal:self.bar_pal + 32])
        out = np.zeros((9 * 8, 9 * 8, 4), dtype=np.uint8)

        def put(row, first, n, colors):
            img = np.concatenate(list(tiles[first:first + n]), 1)
            out[row * 8:row * 8 + 8, :n * 8, :3] = colors[img]
            out[row * 8:row * 8 + 8, :n * 8, 3] = np.where(img == 0, 0, 255)

        put(0, BAR_TILES["label"], 2, pal)
        for row, name in enumerate(("green", "yellow", "red"), 1):
            put(row, BAR_TILES[name], 9, pal)
        for k, rgb in enumerate(STATUS_COLORS.values()):
            first = BAR_TILES["status"] + k * 3
            colors = pal.copy()  # the game fills in the label's colour as it's needed
            colors[np.bincount(tiles[first + 1].ravel(), minlength=16)[1:].argmax() + 1] = [c * 255 // 31 for c in rgb]
            put(4 + k, first, 3, colors)
        return out

    def font(self, name: str) -> np.ndarray:
        """256 letters in cells of 16x16, 16 to a row."""
        f, (ink, shadow) = self.fonts["font" if name == "darkfont" else name], FONT_COLORS[name]
        cells = np.stack([self._letter_of(f, g) for g in range(256)])
        img = cells.reshape(16, 16, 16, 16).transpose(0, 2, 1, 3).reshape(256, 256)
        out = np.zeros((256, 256, 4), dtype=np.uint8)
        out[img == 1], out[img == 2] = (*ink, 255), (*shadow, 255)
        return out

    def back(self, species: int) -> np.ndarray | None:
        if not self.dex.valid(species):
            return None
        rom = self.rom
        return decode_sprite(lz77_decompress(rom.data, rom.ptr(self.backs + species * 8))[:0x800],
                             bgr555(lz77_decompress(rom.data, rom.ptr(self.dex.pals + species * 8))), 64, 64)

    # ---------- where a battle takes place ----------
    def scene(self, trainer_id: int, key: str | None) -> int:
        """The background: leaders and the League have their own in FireRed and LeafGreen."""
        about = self.trainers.trainer(trainer_id)
        frlg, cls = self.count > 10, about["class"]
        if frlg and cls == "Leader":
            return FRLG_LEADER
        if frlg and cls == "Champion":
            return FRLG_CHAMPION
        m = self.rom.maps.get(key)
        if m is None:
            return BUILDING if cls in ("Leader", "Elite Four", "Champion") else PLAIN
        special = self.rom.data[m.header_offset + 27]
        if special:
            return FRLG_SCENES.get(special, BUILDING) if frlg else BUILDING
        if cls.startswith(("Swimmer", "Tuber")) and m.map_type in (1, 2, 3, 6):
            return WATER
        return {4: CAVE, 5: UNDERWATER, 6: WATER, 8: BUILDING}.get(m.map_type, PLAIN)

    def to_json(self) -> dict:
        """What the screen needs besides pictures: letter widths, how high each Pokémon stands
        (front, back) and each trainer's background."""
        d, table = self.d, self.dex.pics
        front, back = table - PIC_ENTRIES * 4, self.backs - PIC_ENTRIES * 4  # {size, y offset} before each table
        where = {t["trainerId"]: key for key, ts in self.trainers.by_map.items() for t in ts}
        for key, ts in self.trainers.by_map.items():
            for t in ts:
                for other in (*t.get("variants", []), *t.get("rematches", [])):
                    where.setdefault(other.get("trainerId"), key)
        letters = {}
        for g in range(256):
            c = " " if g == 0 else decode_text(bytes([g, 0xFF]), 0, 2)
            if c and len(c) == 1:
                letters.setdefault(c, g)
        letters["'"] = 0xB4  # 0xB3 is the opening quote
        return {"letters": letters, "widths": {n: list(f["widths"]) for n, f in self.fonts.items()},
                "y": {sp: [d[front + sp * 4 + 1], d[back + sp * 4 + 1]] for sp in range(1, self.dex.count) if self.dex.valid(sp)},
                "scenes": {t: self.scene(t, where.get(t)) for t in range(1, self.trainers.count)
                           if self.trainers._entry_ok(self.trainers.table + t * 40)}}
