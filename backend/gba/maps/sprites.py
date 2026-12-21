"""Overworld object sprites (NPCs, trainers, item balls) and other shared sprite helpers."""
from __future__ import annotations

import struct

import numpy as np

from gba.rom import ROM_BASE, Rom, runs

# Standard walking-sprite frame order: 0 south, 1 north, 2 west (east is west mirrored).
FACING_FRAME = {"down": (0, False), "up": (1, False), "left": (2, False), "right": (2, True)}
PAL_TAG_MIN, PAL_TAG_MAX = 0x1100, 0x11FF  # object event palette tags in FRLG


def bgr555(raw: bytes) -> np.ndarray:
    v = np.frombuffer(raw, dtype="<u2").astype(np.uint32)
    rgb = np.stack([v & 0x1F, (v >> 5) & 0x1F, (v >> 10) & 0x1F], -1)
    return ((rgb * 255 + 15) // 31).astype(np.uint8)


def decode_sprite(raw: bytes, pal: np.ndarray, w: int, h: int) -> np.ndarray:
    """Decode a 4bpp sprite with row-major 8x8 tiles into RGBA (colour 0 transparent)."""
    b = np.frombuffer(raw[: w * h // 2], dtype=np.uint8)
    pix = np.empty(b.size * 2, dtype=np.uint8)
    pix[0::2], pix[1::2] = b & 0xF, b >> 4
    img = pix.reshape(h // 8, w // 8, 8, 8).transpose(0, 2, 1, 3).reshape(h, w)
    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[..., :3] = pal[img]
    rgba[..., 3] = np.where(img == 0, 0, 255)
    return rgba


def _pointer_runs(rom: Rom, target_ok) -> tuple[np.ndarray, np.ndarray]:
    """(starts, lengths), in words, of the runs of pointers to structs that start with the tile
    tag 0xFFFF and pass target_ok(offset)."""
    at = rom.pointers_to(b"\xff\xff")
    targets = rom.words[at].astype(np.int64) - ROM_BASE
    good = {p for p in np.unique(targets).tolist() if target_ok(p)}
    ok = np.zeros(len(rom.words), dtype=bool)
    ok[at] = [p in good for p in targets.tolist()]
    return runs(ok)


class ObjectSprites:
    """gObjectEventGraphicsInfoPointers and the object palette table, found by structure."""

    def __init__(self, rom: Rom):
        self.rom = rom
        self.table = self._find_gfx_table()
        self.palettes = self._find_palettes()
        self._cache: dict[tuple[int, str], np.ndarray | None] = {}

    def _info_ok(self, p: int) -> bool:
        rom = self.rom
        if p + 36 > rom.size:
            return False
        tile_tag, _pal, _refl, size, w, h = struct.unpack_from("<HHHHhh", rom.data, p)
        # size is not always w*h/2 (some sprites share larger frames), so only sanity-check it
        # Most are 16x16, 16x32 or 32x32; Emerald also has odd ones like the 48x48 truck and the
        # 96x40 S.S. Tidal.
        return (tile_tag == 0xFFFF and 8 <= w <= 128 and 8 <= h <= 128 and w % 8 == 0 and h % 8 == 0
                and 0 < size <= 0x2000 and size % 32 == 0)

    def _find_gfx_table(self) -> int | None:
        starts, lengths = _pointer_runs(self.rom, self._info_ok)
        long = starts[lengths >= 100]
        return int(long[0]) * 4 if len(long) else None

    def _find_palettes(self) -> dict[int, int]:
        """Map palette tag -> palette offset, from the {ptr, tag, 0} palette table."""
        rom, d = self.rom, self.rom.data

        def entry(o):
            if o < 0 or o + 8 > rom.size:
                return None
            ptr, tag, pad = struct.unpack_from("<IHH", d, o)
            if rom.is_ptr(ptr) and pad == 0 and PAL_TAG_MIN <= tag <= PAL_TAG_MAX:
                return tag, ptr - ROM_BASE
            return None

        # Anchor: three consecutive entries with sequential tags.
        w = rom.words
        ok = rom.ptrs[:-1] & (w[1:] >= PAL_TAG_MIN) & (w[1:] <= PAL_TAG_MAX)
        first = np.flatnonzero(ok[:-4] & ok[2:-2] & ok[4:])
        first = first[(w[first + 3] == w[first + 1] + 1) & (w[first + 5] == w[first + 3] + 1)]
        if not len(first):
            return {}
        start = int(first[0]) * 4
        while entry(start - 8):
            start -= 8
        out = {}
        while (e := entry(start)):
            out.setdefault(e[0], e[1])
            start += 8
        return out

    def render(self, gfx_id: int, facing: str = "down") -> np.ndarray | None:
        key = (gfx_id, facing)
        if key in self._cache:
            return self._cache[key]
        self._cache[key] = img = self._render(gfx_id, facing)
        return img

    def _render(self, gfx_id: int, facing: str) -> np.ndarray | None:
        rom, d = self.rom, self.rom.data
        if self.table is None:
            return None
        gi = rom.ptr(self.table + gfx_id * 4)
        if gi is None or not self._info_ok(gi):
            return None
        _tt, pal_tag, _rt, _size, w, h = struct.unpack_from("<HHHHhh", d, gi)
        pal_off = self.palettes.get(pal_tag)
        images = rom.ptr(gi + 28)
        if pal_off is None or images is None:
            return None
        frame, mirror = FACING_FRAME.get(facing, (0, False))
        # Fall back to frame 0 for sprites without directional frames (signs, balls, ...).
        fptr = rom.ptr(images + frame * 8)
        if fptr is None or rom.u16(images + frame * 8 + 4) != w * h // 2:
            fptr, mirror = rom.ptr(images), False
        if fptr is None:
            return None
        img = decode_sprite(d[fptr: fptr + w * h // 2], bgr555(d[pal_off: pal_off + 32]), w, h)
        return img[:, ::-1].copy() if mirror else img


    def sheet(self, gfx_id: int) -> np.ndarray | None:
        """Walking sheet: rows down, up, left, right; columns standing, step A, step B.
        Standard sprites store 9 frames: stand S/N/W, then two steps each for S, N, W
        (east is west mirrored). Sprites without walking frames repeat their standing frame."""
        rom, d = self.rom, self.rom.data
        if self.table is None:
            return None
        gi = rom.ptr(self.table + gfx_id * 4)
        if gi is None or not self._info_ok(gi):
            return None
        _tt, pal_tag, _rt, _size, w, h = struct.unpack_from("<HHHHhh", d, gi)
        pal_off, images = self.palettes.get(pal_tag), rom.ptr(gi + 28)
        if pal_off is None or images is None:
            return None
        pal = bgr555(d[pal_off: pal_off + 32])

        def frame(k: int, fallback: int) -> np.ndarray | None:
            for idx in (k, fallback, 0):
                fp = rom.ptr(images + idx * 8)
                if fp is not None and rom.u16(images + idx * 8 + 4) == w * h // 2:
                    return decode_sprite(d[fp: fp + w * h // 2], pal, w, h)
            return None

        out = np.zeros((h * 4, w * 3, 4), dtype=np.uint8)
        for row, (stand, a, b) in enumerate([(0, 3, 4), (1, 5, 6), (2, 7, 8), (2, 7, 8)]):
            for col, k in enumerate((stand, a, b)):
                img = frame(k, stand)
                if img is None:
                    return None
                if row == 3:
                    img = img[:, ::-1]
                out[row * h:(row + 1) * h, col * w:(col + 1) * w] = img
        return out


# ---------- field effects ----------
FLDEFFOBJ_ARROW = 8  # index in gFieldEffectObjectTemplatePointers (after 4 shadows, grass, ripple, ash, surf blob)
PLAYER_PAL_TAG = 0x1100  # the warp arrow is drawn with palette slot 0, the player's palette


class FieldEffects:
    """gFieldEffectObjectTemplatePointers: SpriteTemplates {u16 tileTag, u16 palTag, oam, anims,
    images, affine, callback}, found as the longest run of such templates."""

    def __init__(self, rom: Rom, sprites: ObjectSprites):
        self.rom = rom
        self.sprites = sprites
        self.table = self._find_table()

    def _template_ok(self, p: int) -> bool:
        rom = self.rom
        if p + 24 > rom.size:
            return False
        tile_tag = rom.u16(p)
        oam, anims, images, _affine, callback = struct.unpack_from("<5I", rom.data, p + 4)
        return (tile_tag == 0xFFFF and rom.is_ptr(oam) and rom.is_ptr(anims) and rom.is_ptr(images)
                and rom.is_ptr(callback) and callback & 1 == 1)

    def _find_table(self) -> int | None:
        starts, lengths = _pointer_runs(self.rom, self._template_ok)
        if not len(lengths) or lengths.max() <= FLDEFFOBJ_ARROW:
            return None
        return int(starts[lengths.argmax()]) * 4

    def arrow_sheet(self) -> np.ndarray | None:
        """The 8 warp-arrow frames side by side (16x16 each): up x2, down x2, left x2, right x2."""
        rom = self.rom
        if self.table is None:
            return None
        tmpl = rom.ptr(self.table + FLDEFFOBJ_ARROW * 4)
        images = rom.ptr(tmpl + 12)
        pal = self.sprites.palettes.get(PLAYER_PAL_TAG)
        if images is None or pal is None:
            return None
        palette = bgr555(rom.data[pal:pal + 32])
        out = np.zeros((16, 16 * 8, 4), dtype=np.uint8)
        for f in range(8):
            fp = rom.ptr(images + f * 8)
            if fp is None or rom.u16(images + f * 8 + 4) != 128:
                return None
            out[:, f * 16:(f + 1) * 16] = decode_sprite(rom.data[fp:fp + 128], palette, 16, 16)
        return out
