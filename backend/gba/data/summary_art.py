"""The Pokémon summary screen's own graphics from FireRed and LeafGreen: the striped background
with its header bar, the panels of the info and moves pages, and the type icons from the menus.

Everything is found by its shape in the ROM; frontend/js/sim/summary.js puts it together.
"""
from __future__ import annotations

import numpy as np

from gba.maps.sprites import bgr555
from gba.rom import ROM_BASE, Rom, lz77_decompress
from gba.data.battle_art import _tiles

# The type icons in the menus: {width, height, first tile, 0} for "?" and then each type, more after.
ICON_FIRST = bytes((12, 12, 0, 0, 32, 12, 32, 0))
ICON_TYPES = 18  # "?", then the 17 types and ??? in the game's own order


def _lz_end(d: bytes, off: int) -> int | None:
    """Where compressed data that starts at off ends, padded to 4 bytes like the linker does."""
    if d[off] != 0x10:
        return None
    size, src, n = int.from_bytes(d[off + 1:off + 4], "little"), off + 4, 0
    try:
        while n < size:
            flags = d[src]
            src += 1
            for bit in range(8):
                if n >= size:
                    break
                if flags & (0x80 >> bit):
                    n += (d[src] >> 4) + 3
                    src += 2
                else:
                    n += 1
                    src += 1
    except IndexError:
        return None
    return (src + 3) & ~3


class SummaryArt:
    def __init__(self, rom: Rom):
        self.rom, self.d = rom, bytes(rom.data)
        self._find_pages()
        self._find_icons()

    def _lz_size(self, off: int) -> int | None:
        d = self.d
        return int.from_bytes(d[off + 1:off + 4], "little") if 0 <= off < len(d) - 4 and d[off] == 0x10 else None

    def _find_pages(self):
        """The page tilemaps lie one after the other: info, skills, moves, move details, egg.
        Before them: the background tiles, its palettes, the HP and EXP bars and their palette.
        The background layer (header bar and stripes) is kept in the code's own data, as the
        moves page's and move details page's backgrounds, side by side."""
        d, words = self.d, self.rom.words
        targets = sorted({int(w) - ROM_BASE for w in words[self.rom.ptrs].tolist()})
        lz = {o: s for o in targets if (s := self._lz_size(o))}

        def chain(o, sizes):
            for s in sizes:
                if lz.get(o) != s and self._lz_size(o) != s:
                    return False
                o = _lz_end(d, o)
                if o is None:
                    return False
            return True

        pages = [o for o, s in lz.items() if s == 0x500 and chain(o, (0x500, 0x500, 0x800, 0x500, 0x500))]
        if not pages:
            raise ValueError("no summary screen")
        self.info = pages[0]
        self.skills = _lz_end(d, self.info)
        self.moves = _lz_end(d, self.skills)
        # the background tiles: compressed 0x4000 bytes, then 7 palettes, the EXP bar, the HP bar, their palette
        for o, s in lz.items():
            if s == 0x4000 and (e := _lz_end(d, o)) and self._lz_size(e + 0xE0) == 0x180:
                bar = _lz_end(d, _lz_end(d, e + 0xE0))
                if bar is not None and bar + 0x20 == self.info:
                    self.gfx, self.pal = o, e
                    break
        else:
            raise ValueError("no summary screen tiles")
        # the background layer: a compressed 32x20 map, then a 32x32 one, with the header bar on top
        def full(o):  # covers the whole screen with the summary's own 512 tiles
            e = np.frombuffer(lz77_decompress(self.rom.data, o), dtype="<u2").reshape(32, 32)[:20, :30]
            return bool((e & 1023).max() < 512 and (e != 0).mean() > 0.95)

        found = [e for o, s in lz.items() if s == 0x500 and (e := _lz_end(d, o)) and lz.get(e) == 0x800
                 and o not in (self.info, self.skills) and e != self.moves and full(e)]
        if not found:
            raise ValueError("no summary background")
        self.back = found[0]

    def _find_icons(self):
        d = self.d
        at = d.find(ICON_FIRST)
        while at >= 0 and at % 4:
            at = d.find(ICON_FIRST, at + 1)
        if at < 0:
            raise ValueError("no type icons")
        self.icons = [tuple(d[at + k * 4:at + k * 4 + 3]) for k in range(ICON_TYPES + 1)]
        # the code names the icon table and then the sheet, next to each other
        words = self.rom.words
        hits = np.flatnonzero(words == at + ROM_BASE).tolist()
        for i in hits:
            nxt = int(words[i + 1]) - ROM_BASE
            if 0 <= nxt < len(d) - 0x2000:
                self.sheet = nxt
                # two palettes come right before the sheet
                self.icon_pals = (nxt - 0x40, nxt - 0x20)
                return
        raise ValueError("no type icon sheet")

    # ---------- pictures ----------
    def _layer(self, off: int, rows: int = 20) -> np.ndarray:
        """A compressed tilemap drawn with the summary tiles, colour 0 see-through."""
        tiles = _tiles(lz77_decompress(self.rom.data, self.gfx))
        pal = bgr555(self.d[self.pal:self.pal + 0xE0])
        e = np.frombuffer(lz77_decompress(self.rom.data, off), dtype="<u2")[:32 * rows].astype(int)
        t = tiles[np.minimum(e & 1023, len(tiles) - 1)]
        t = np.where((e & 0x400)[:, None, None] != 0, t[:, :, ::-1], t)
        t = np.where((e & 0x800)[:, None, None] != 0, t[:, ::-1], t)
        color = np.minimum((e >> 12)[:, None, None] * 16 + t, len(pal) - 1)
        rgba = np.zeros((32 * rows, 8, 8, 4), dtype=np.uint8)
        rgba[..., :3] = pal[color]
        rgba[..., 3] = np.where(t == 0, 0, 255)
        return rgba.reshape(rows, 32, 8, 8, 4).transpose(0, 2, 1, 3, 4).reshape(rows * 8, 256, 4)[:160, :240]

    def page(self, name: str) -> np.ndarray | None:
        """A whole page without its words: the background, then the page's own panels on top."""
        top = {"info": self.info, "skills": self.skills, "moves": self.moves}.get(name)
        if top is None:
            return None
        out = self._layer(self.back)
        over = self._layer(top)
        seen = over[..., 3] > 0
        out[seen] = over[seen]
        out[..., 3] = 255
        return out

    def types(self) -> np.ndarray:
        """The type icons, one under the other, 32x12 each: "?" first, then the types in the game's order."""
        tiles = _tiles(self.d[self.sheet:self.sheet + 0x2000])
        pals = [bgr555(self.d[p:p + 0x20]) for p in self.icon_pals]
        out = np.zeros((12 * ICON_TYPES, 32, 4), dtype=np.uint8)
        for k in range(ICON_TYPES):
            w, h, first = self.icons[k + 1]
            for ty in range(2):
                for tx in range(4):
                    n = first + ty * 16 + tx
                    t = tiles[n]
                    pal = pals[1]  # the summary draws them with the second palette
                    y = k * 12 + ty * 8
                    rows = min(8, 12 - ty * 8)
                    rgba = np.zeros((8, 8, 4), dtype=np.uint8)
                    rgba[..., :3], rgba[..., 3] = pal[t], np.where(t == 0, 0, 255)
                    out[y:y + rows, tx * 8:tx * 8 + 8] = rgba[:rows]
        return out
