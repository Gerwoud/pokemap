"""Animated map tiles (water, shorelines, waterfalls, fountains, ...).

Tileset animations are run by code: every few frames a callback copies the next frame of raw
4bpp tile graphics over a range of tiles in VRAM. The code isn't parsed; instead the frame
tables are found as pointer arrays whose targets are equally sized blocks of tile graphics,
and each table's destination is found by matching its frames against the tilesets' own tiles
(exactly, or for the few that start from a different static picture, by closest pixels).
"""
from __future__ import annotations

import threading

from dataclasses import dataclass, field

import numpy as np

from gba.rom import ROM_BASE, Rom, lz77_decompress, runs

TILE_BYTES = 32
MAX_FRAMES = 16
NEARBY = 0x10000  # frame tables are stored together; fuzzy matching only looks near exact ones
MIN_SIMILARITY = 0.85
STEP_MS = 16 * 1000 // 60  # the callbacks advance an animation every 16 game frames


@dataclass
class TileAnim:
    tileset: int        # tileset struct offset
    dest: int           # first VRAM tile index replaced (secondary tilesets start at 640 in FRLG, 512 in RSE)
    count: int          # number of tiles replaced
    frames: list[int] = field(default_factory=list)  # offsets of each frame's tile data, in play order


def _pixels(raw: bytes) -> np.ndarray:
    b = np.frombuffer(raw, dtype=np.uint8)
    p = np.empty(b.size * 2, dtype=np.uint8)
    p[0::2], p[1::2] = b & 0x0F, b >> 4
    return p


class TileAnims:
    def __init__(self, rom: Rom):
        self.rom = rom
        self._by_tileset: dict[int, list[TileAnim]] | None = None
        self._finding = threading.Lock()  # the server's threads may ask at once

    @property
    def by_tileset(self) -> dict[int, list[TileAnim]]:
        """Found when first asked for: the search takes a second or two, and a still map never needs it."""
        with self._finding:
            if self._by_tileset is None:
                found: dict[int, list[TileAnim]] = {}
                try:
                    self._find(found)
                except Exception as e:  # animation is decoration; never break the map over it
                    print(f"Tile animations unavailable: {e}")
                    found = {}
                self._by_tileset = found
        return self._by_tileset

    def _tileset_tiles(self) -> dict[int, tuple[bytes, bool]]:
        d, out = self.rom.data, {}
        for m in self.rom.maps.values():
            for off, secondary in ((m.primary, False), (m.secondary, True)):
                if off in out:
                    continue
                ts = self.rom.tileset(off)
                n = 1024 - self.rom.tiles_primary if secondary else self.rom.tiles_primary
                raw = lz77_decompress(d, ts.tiles_ptr) if ts.is_compressed else d[ts.tiles_ptr:ts.tiles_ptr + n * 32]
                out[off] = (bytes(raw[:n * TILE_BYTES]), secondary)
        return out

    def _candidates(self) -> list[tuple[int, list[int], int]]:
        """Pointer arrays (2..16 entries) whose targets are equal-sized blocks of tile data."""
        words, out = self.rom.words, []
        starts, lengths = runs(self.rom.ptrs)
        fits = (lengths >= 2) & (lengths <= MAX_FRAMES)
        starts, lengths = starts[fits], lengths[fits]
        # Frames are whole tiles apart; checking the first two rules out most arrays.
        near = (words[starts] - words[starts + 1]) % TILE_BYTES == 0
        for i, n in zip(starts[near].tolist(), lengths[near].tolist()):
            arr = [w - ROM_BASE for w in words[i:i + n].tolist()]
            u = sorted(set(arr))
            if len(u) >= 2:
                size = min(b - a for a, b in zip(u, u[1:]))
                if (size % TILE_BYTES == 0 and TILE_BYTES <= size <= 0x2000
                        and all((x - u[0]) % size == 0 for x in u) and (u[-1] - u[0]) // size < MAX_FRAMES):
                    out.append((i * 4, arr, size))
        return out

    def _find(self, found: dict):
        d = self.rom.data
        tilesets = self._tileset_tiles()
        index: dict[bytes, list[tuple[int, int]]] = {}
        for off, (raw, _sec) in tilesets.items():
            for t in range(len(raw) // TILE_BYTES):
                blk = raw[t * TILE_BYTES:(t + 1) * TILE_BYTES]
                if any(blk):
                    index.setdefault(blk, []).append((off, t))

        def add(off: int, t: int, arr: list[int], size: int):
            base = self.rom.tiles_primary if tilesets[off][1] else 0
            found.setdefault(off, []).append(TileAnim(off, base + t, size // TILE_BYTES, arr))

        cands = self._candidates()
        exact_at: list[int] = []
        rest = []
        for at, arr, size in cands:
            hit = None
            for p in arr:
                frame = bytes(d[p:p + size])
                for off, t in index.get(frame[:TILE_BYTES], []):
                    if tilesets[off][0][t * TILE_BYTES:t * TILE_BYTES + size] == frame:
                        hit = (off, t)
                        break
                if hit:
                    break
            if hit:
                add(hit[0], hit[1], arr, size)
                exact_at.append(at)
            else:
                rest.append((at, arr, size))

        # Frames whose static tiles differ slightly: closest match, only near the known tables.
        pix = {off: _pixels(raw) for off, (raw, _sec) in tilesets.items()}
        for at, arr, size in rest:
            if not any(abs(at - e) < NEARBY for e in exact_at):
                continue
            ntiles = size // TILE_BYTES
            frames = [_pixels(bytes(d[p:p + size])) for p in dict.fromkeys(arr)]
            best = (0.0, None)
            for off, T in pix.items():
                n = len(T) // 64
                if n < ntiles:
                    continue
                # all windows of ntiles tiles at once: (positions, ntiles*64)
                win = np.lib.stride_tricks.sliding_window_view(T, ntiles * 64)[::64]
                # Windows whose first third already has too many wrong pixels can't reach
                # MIN_SIMILARITY; ruling them out first saves most of the comparing.
                pixels = ntiles * 64
                part = pixels // 3
                for F in frames:
                    wrong = np.count_nonzero(win[:, :part] != F[:part], axis=1)
                    at = np.flatnonzero(wrong <= (1 - MIN_SIMILARITY) * pixels + 1)
                    if not len(at):
                        continue
                    sim = np.count_nonzero(win[at] == F, axis=1) / pixels
                    k = int(sim.argmax())
                    if sim[k] > best[0]:
                        best = (float(sim[k]), (off, int(at[k])))
            if best[0] >= MIN_SIMILARITY and best[1]:
                add(best[1][0], best[1][1], arr, size)

    # ---------- use ----------
    def for_pair(self, primary: int, secondary: int) -> list[TileAnim]:
        return self.by_tileset.get(primary, []) + self.by_tileset.get(secondary, [])

    def tiles_for_step(self, anim: TileAnim, step: int) -> np.ndarray:
        """(count, 8, 8) colour indices of the frame shown at animation step `step`."""
        p = anim.frames[step % len(anim.frames)]
        return _pixels(bytes(self.rom.data[p:p + anim.count * TILE_BYTES])).reshape(anim.count, 8, 8)

    @staticmethod
    def cycle(anims: list[TileAnim]) -> int:
        """Steps before the picture repeats. Long cycles are capped (one table then skips a frame)."""
        n = 1
        for a in anims:
            n = n * len(a.frames) // np.gcd(n, len(a.frames))
        return n if n <= MAX_FRAMES else max(len(a.frames) for a in anims)
