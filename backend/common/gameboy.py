"""What both Game Boy generations draw with: 2bpp tiles."""
from __future__ import annotations

import numpy as np


def decode_tiles(gfx: bytes) -> np.ndarray:
    """2bpp tile data (16 bytes a tile, two bit planes a row) as colour numbers 0-3: (n, 8, 8). A
    partial tile at the end is left out."""
    raw = np.frombuffer(bytes(gfx[:len(gfx) // 16 * 16]), dtype=np.uint8).reshape(-1, 8, 2)
    bits = np.arange(7, -1, -1)
    return (((raw[:, :, 0:1] >> bits) & 1) | (((raw[:, :, 1:2] >> bits) & 1) << 1)).astype(np.uint8)
