"""PNG encoding and a small cache for finished images."""
from __future__ import annotations

import ctypes
import io
import os
import sys
from pathlib import Path
from collections import OrderedDict

import numpy as np
from PIL import Image


def _pillow_png(arr: np.ndarray) -> bytes:
    buf = io.BytesIO()
    Image.fromarray(arr).save(buf, "PNG", compress_level=3)
    return buf.getvalue()


# PokéMap's picture writer in Rust (tiles-rs/): indexed PNGs with fast compression, several times
# faster than Pillow and smaller. The server loads the native library when it's been built (or
# POKEMAP_TILES_LIB names it); the static site's worker hands in the WebAssembly one
# (use_encoder). Without either, Pillow writes them.
_encoder = None


def use_encoder(fn) -> None:
    """Write PNGs with fn(rgba bytes, width, height) -> png bytes from now on."""
    global _encoder
    _encoder = fn


def _load_native() -> None:
    lib_path = os.environ.get("POKEMAP_TILES_LIB") or str(
        Path(__file__).resolve().parents[2] / "tiles-rs" / "target" / "release" / "libpokemap_tiles.so")
    if not os.path.exists(lib_path):
        return
    try:
        lib = ctypes.CDLL(lib_path)
    except OSError:
        return
    lib.tiles_encode_png.restype = ctypes.POINTER(ctypes.c_uint8)
    lib.tiles_encode_png.argtypes = [ctypes.c_char_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.c_size_t)]
    lib.tiles_free.argtypes = [ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t]

    def encode(rgba: bytes, width: int, height: int) -> bytes:
        n = ctypes.c_size_t()
        p = lib.tiles_encode_png(rgba, width, height, ctypes.byref(n))
        try:
            return ctypes.string_at(p, n.value)
        finally:
            lib.tiles_free(p, n.value)
    use_encoder(encode)


if sys.platform != "emscripten":  # in the browser, the worker sets it
    _load_native()


def png_bytes(arr: np.ndarray) -> bytes:
    if _encoder is None:
        return _pillow_png(arr)
    if arr.ndim == 2 or arr.shape[2] != 4:  # the writer takes RGBA
        arr = np.asarray(Image.fromarray(arr).convert("RGBA"))
    h, w = arr.shape[:2]
    return _encoder(np.ascontiguousarray(arr, dtype=np.uint8).tobytes(), w, h)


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
