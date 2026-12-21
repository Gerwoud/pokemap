"""PNG encoding and a small cache for finished images."""
from __future__ import annotations

import io
from collections import OrderedDict

import numpy as np
from PIL import Image


def png_bytes(arr: np.ndarray) -> bytes:
    buf = io.BytesIO()
    Image.fromarray(arr).save(buf, "PNG", compress_level=3)
    return buf.getvalue()


EMPTY_PNG = png_bytes(np.zeros((1, 1, 4), dtype=np.uint8))


def rgb_of(color: str) -> bytes:
    """An rrggbb color from a request, or yellow if it isn't one."""
    try:
        return bytes.fromhex(color)
    except ValueError:
        return bytes.fromhex("f2c94c")


class LRU(OrderedDict):
    def __init__(self, cap: int):
        super().__init__()
        self.cap = cap

    def get(self, k, default=None):
        if k in self:
            self.move_to_end(k)
            return self[k]
        return default

    def put(self, k, v):
        self[k] = v
        self.move_to_end(k)
        while len(self) > self.cap:
            self.popitem(last=False)
