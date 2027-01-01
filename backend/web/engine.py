"""Better Town Map's Rust engine (pokemap-rs/) as the server's reader: the native library reads Red to
Emerald and the DS games and answers their /api requests with the same JSON and pictures as the
Python readers, several times faster, plus what only it has (the Game Boy games' music). The Python
readers stay for any request the engine answers 501 (not in Rust yet).

The library is built with `cargo build --release` in pokemap-rs/; POKEMAP_TILES_LIB names another
copy. POKEMAP_ENGINE=python keeps every game in Python."""
from __future__ import annotations

import ctypes
import json
import os
import sys
import threading
from pathlib import Path

from web.config import ROOT

KINDS = {0: "application/json", 1: "image/png", 2: "audio/wav"}  # api::pack's kinds


def lib_path() -> str:
    """Where the native library is (or would be once built), named as cargo names it here."""
    name = {"win32": "pokemap.dll", "darwin": "libpokemap.dylib"}.get(sys.platform, "libpokemap.so")
    return os.environ.get("POKEMAP_TILES_LIB") or str(ROOT / "pokemap-rs" / "target" / "release" / name)


class RustEngine:
    """The games in the native library (pk_new, pk_add, pk_request in pokemap-rs/src/lib.rs): one
    set per game, each with its own lock, so a slow answer about one game doesn't hold up another."""

    def __init__(self, lib: ctypes.CDLL):
        lib.pk_new.restype = ctypes.c_void_p
        lib.pk_add.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t]
        lib.pk_add.restype = ctypes.c_int32
        lib.pk_request.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
        lib.pk_request.restype = ctypes.POINTER(ctypes.c_uint8)
        lib.tiles_free.argtypes = [ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t]
        self.lib = lib
        self.games: dict[str, tuple[int, str, threading.Lock]] = {}  # id -> (its set, its id there, its lock)

    @classmethod
    def load(cls) -> RustEngine | None:
        """The engine, if it's been built and isn't turned off."""
        if os.environ.get("POKEMAP_ENGINE", "").lower() == "python" or not os.path.exists(lib_path()):
            return None
        try:
            lib = ctypes.CDLL(lib_path())
            if not hasattr(lib, "pk_request"):  # an old build with only the PNG writer
                return None
            return cls(lib)
        except OSError:
            return None

    def add(self, rid: str, path: Path) -> bool:
        """Read a game file: True if the engine reads this game."""
        name, data = path.name.encode(errors="replace"), path.read_bytes()
        handle = self.lib.pk_new()
        if self.lib.pk_add(handle, name, len(name), data, len(data)) != 1:
            return False
        roms = json.loads(self._ask(handle, "roms")[2]).get("roms")
        if not roms:
            return False
        self.games[rid] = (handle, roms[0]["id"], threading.Lock())
        return True

    def _ask(self, handle: int, path: str) -> tuple[int, str, bytes]:
        p = path.encode(errors="replace")
        n = ctypes.c_size_t()
        out = self.lib.pk_request(handle, p, len(p), ctypes.byref(n))
        try:
            raw = ctypes.string_at(out, n.value)
        finally:
            self.lib.tiles_free(out, n.value)
        return raw[0] | raw[1] << 8, KINDS.get(raw[2], "application/octet-stream"), raw[3:]

    def request(self, path: str) -> tuple[int, str, bytes]:
        """(status, content type, body) for api/{path} (with its "?query", if any)."""
        rid, _, rest = path.partition("/")
        handle, name, lock = self.games[rid]
        with lock:
            return self._ask(handle, f"{name}/{rest}")

    def summary(self, rid: str) -> dict:
        """Its game's entry in /api/roms; which other game is its counterpart is the library's to say."""
        handle, _, lock = self.games[rid]
        with lock:
            return {**json.loads(self._ask(handle, "roms")[2])["roms"][0], "id": rid}
