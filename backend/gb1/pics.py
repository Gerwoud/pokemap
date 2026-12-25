"""Pokémon and trainer pictures of Red, Blue and Yellow: the games' own compression, undone.

The format is the one pret's tools/pkmncompress.c writes and reads: a size nybble pair, then two
bit planes, each run-length coded in pairs of bits, delta coded down its columns, and the second
one optionally XORed with the first."""
from __future__ import annotations

import numpy as np

_RUN = [(1 << (i + 1)) - 1 for i in range(16)]  # 1, 3, 7, ... : the shortest run a length of i+1 bits codes
_CODES = (
    (0x0, 0x1, 0x3, 0x2, 0x7, 0x6, 0x4, 0x5, 0xF, 0xE, 0xC, 0xD, 0x8, 0x9, 0xB, 0xA),
    (0xF, 0xE, 0xC, 0xD, 0x8, 0x9, 0xB, 0xA, 0x0, 0x1, 0x3, 0x2, 0x7, 0x6, 0x4, 0x5),
)


class _Bits:
    def __init__(self, data: bytes, o: int):
        self.data, self.o, self.bit = data, o, 7

    def read(self, n: int = 1) -> int:
        v = 0
        for _ in range(n):
            if self.bit < 0:
                self.o, self.bit = self.o + 1, 7
            v = (v << 1) | ((self.data[self.o] >> self.bit) & 1)
            self.bit -= 1
        return v


def _plane(bits: _Bits, w: int, h: int) -> bytearray:
    size = w * h * 0x20  # bit pairs
    pairs = bytearray(size)
    n, data_mode = 0, bits.read()
    while n < size:
        if data_mode:
            while n < size:
                g = bits.read(2)
                if not g:
                    break
                pairs[n] = g
                n += 1
        else:
            k = 0
            while bits.read():
                k += 1
            if k >= len(_RUN):
                raise ValueError("bad picture data")
            n = min(size, n + _RUN[k] + bits.read(k + 1))  # a run of zeros
        data_mode ^= 1
    # pairs go down a column of 2-pixel-wide strips, a tile column at a time
    ram = bytearray(w * h * 8)
    i = 0
    for y in range(w):
        for x in range(h * 8):
            ram[i] = (pairs[(y * 4) * h * 8 + x] << 6 | pairs[(y * 4 + 1) * h * 8 + x] << 4
                      | pairs[(y * 4 + 2) * h * 8 + x] << 2 | pairs[(y * 4 + 3) * h * 8 + x])
            i += 1
    return ram


def _undelta(ram: bytearray, w: int, h: int):
    for x in range(h * 8):
        bit = 0
        for y in range(w):
            i = y * h * 8 + x
            hi = _CODES[bit][ram[i] >> 4]
            bit = hi & 1
            lo = _CODES[bit][ram[i] & 0xF]
            bit = lo & 1
            ram[i] = hi << 4 | lo


def uncompress(data: bytes, o: int) -> tuple[np.ndarray, int, int]:
    """(pixels 0-3 of shape (h*8, w*8), w, h in tiles) of the picture at file offset o."""
    bits = _Bits(data, o)
    w, h = bits.read(4), bits.read(4)
    order = bits.read()
    rams = [None, None]
    rams[order] = _plane(bits, w, h)
    mode = bits.read()
    if mode:
        mode += bits.read()
    rams[order ^ 1] = _plane(bits, w, h)
    _undelta(rams[order], w, h)
    if mode != 1:
        _undelta(rams[order ^ 1], w, h)
    if mode:
        a, b = rams[order], rams[order ^ 1]
        for i in range(len(b)):
            b[i] ^= a[i]
    # each plane is the picture's columns of 8-pixel-wide strips, top to bottom
    p0 = np.frombuffer(bytes(rams[0]), dtype=np.uint8).reshape(w, h * 8)
    p1 = np.frombuffer(bytes(rams[1]), dtype=np.uint8).reshape(w, h * 8)
    shifts = np.arange(7, -1, -1)
    lo = (p0[:, :, None] >> shifts) & 1  # (column, row, pixel)
    hi = (p1[:, :, None] >> shifts) & 1
    px = (lo | hi << 1).astype(np.uint8)
    return px.transpose(1, 0, 2).reshape(h * 8, w * 8), w, h


def in_box(px: np.ndarray, size: int = 7) -> np.ndarray:
    """The picture as the game shows it: in a 7×7-tile box, at the bottom and centred
    (LoadUncompressedSpriteData)."""
    h, w = px.shape[0] // 8, px.shape[1] // 8
    out = np.zeros((size * 8, size * 8), dtype=np.uint8)
    top, left = (size - h) * 8, ((size + 1 - w) // 2) * 8
    out[top:top + h * 8, left:left + w * 8] = px[:(size - top // 8) * 8, :(size - left // 8) * 8]
    return out
