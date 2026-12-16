"""Pokémon Platinum (and Diamond/Pearl layout) maps: map matrices, chunks and their 3D models.

The world is a grid (map matrix) of 32x32-tile chunks. Each chunk file in land_data holds
its collision, building placements, a terrain model and height data. Terrain textures come
from the area's texture set, named by the map header that owns the grid cell.
"""
from __future__ import annotations

import hashlib
import io
import os
import struct
import threading
from dataclasses import dataclass, field

import numpy as np

from nds import NdsRom
from nsbmd import load_models, load_texset
from raster import Canvas

RENDER_VERSION = 1  # bump when the renderer changes, to refresh cached chunk images
CHUNK = 32  # tiles per chunk side
UNITS = 16  # model units per tile
HEADER_SIZE = 24

# Gen 4 character codes (the common part of the table).
_CHARS = {0x1DE: " ", 0x188: "é", 0x1AB: "!", 0x1AC: "?", 0x1AD: ",", 0x1AE: ".", 0x1AF: "…", 0x1B1: "/",
          0x1B2: "‘", 0x1B3: "’", 0x1B4: "“", 0x1B5: "”", 0x1B9: "(", 0x1BA: ")", 0x1BB: "♂", 0x1BC: "♀",
          0x1BD: "+", 0x1BE: "-", 0x1BF: "*", 0x1C0: "#", 0x1C1: "=", 0x1C2: "&", 0x1C3: "~", 0x1C4: ":",
          0x1C5: ";", 0xE000: "\n", 0x25BC: "\n", 0x25BD: "\n"}
for _i in range(10):
    _CHARS[0x121 + _i] = chr(48 + _i)
for _i in range(26):
    _CHARS[0x12B + _i] = chr(65 + _i)
    _CHARS[0x145 + _i] = chr(97 + _i)


def decode_msgs(d: bytes) -> list[str]:
    """A Gen 4 message file: entry table and text are both XOR-encrypted."""
    count, seed = struct.unpack_from("<HH", d, 0)
    out = []
    for i in range(count):
        k = (seed * 0x2FD * (i + 1)) & 0xFFFF
        k2 = k | (k << 16)
        off, ln = struct.unpack_from("<II", d, 4 + i * 8)
        off, ln = off ^ k2, ln ^ k2
        key, s, j = (0x91BD3 * (i + 1)) & 0xFFFF, [], 0
        codes = []
        for j in range(ln):
            if off + j * 2 + 2 > len(d):
                break
            codes.append(struct.unpack_from("<H", d, off + j * 2)[0] ^ key)
            key = (key + 0x493D) & 0xFFFF
        j = 0
        while j < len(codes):
            c = codes[j]
            if c == 0xFFFF:
                break
            if c == 0xFFFE and j + 2 < len(codes):  # variable: command, arg count, args
                j += 3 + codes[j + 2]
                continue
            s.append(_CHARS.get(c, ""))
            j += 1
        out.append("".join(s))
    return out


@dataclass
class DsMap:
    key: str
    name: str
    header: int
    width: int = 0  # tiles
    height: int = 0
    weather: int = 0


@dataclass
class DsPlaced:
    map: DsMap
    x: int
    y: int


@dataclass
class Matrix:
    id: int
    width: int
    height: int
    headers: np.ndarray | None  # header id per cell, or None
    heights: np.ndarray | None
    chunks: np.ndarray  # land_data id per cell (0xFFFF = none)


@dataclass
class DsWorld:
    id: str
    name: str
    kind: str
    matrix: Matrix
    header: int  # the owning header for single-header worlds (interiors)
    placed: list[DsPlaced] = field(default_factory=list)

    @property
    def width(self) -> int:
        return self.matrix.width * CHUNK

    @property
    def height(self) -> int:
        return self.matrix.height * CHUNK


class PlatinumData:
    """Where things live in a D/P/Pt ROM."""
    HEADER_TABLE = {"CPUE": 0xE601C}
    NAMES_MSG = {"CPUE": ("msgdata/pl_msg.narc", 433)}


class Sinnoh:
    def __init__(self, rom: NdsRom):
        self.rom = rom
        code = rom.code
        if code not in PlatinumData.HEADER_TABLE:
            raise ValueError(f"DS game {code} is not supported yet")
        a9 = rom.arm9()
        self.headers = []
        o = PlatinumData.HEADER_TABLE[code]
        n_mat = len(rom.narc("fielddata/mapmatrix/map_matrix.narc"))
        while o + HEADER_SIZE <= len(a9):
            area, _u, matrix = struct.unpack_from("<BBH", a9, o)
            if area >= 200 or matrix >= n_mat:
                break
            self.headers.append({"area": area, "matrix": matrix, "name": a9[o + 18], "weather": a9[o + 20],
                                 "wild": struct.unpack_from("<H", a9, o + 14)[0],
                                 "events": struct.unpack_from("<H", a9, o + 16)[0]})
            o += HEADER_SIZE
        path, idx = PlatinumData.NAMES_MSG[code]
        self.place_names = decode_msgs(rom.narc(path)[idx])
        self.matrices = rom.narc("fielddata/mapmatrix/map_matrix.narc")
        self.land = rom.narc("fielddata/land_data/land_data.narc")
        self.areas = rom.narc("fielddata/areadata/area_data.narc")
        self.map_tex = rom.narc("fielddata/areadata/area_map_tex/map_tex_set.narc")
        self.build_tex = rom.narc("fielddata/areadata/area_build_model/areabm_texset.narc")
        self.build_models = rom.narc("fielddata/build_model/build_model.narc")
        self._texsets: dict[tuple[str, int], object] = {}
        self._buildings: dict[int, tuple] = {}
        self._chunks: dict[int, tuple] = {}
        self.lock = threading.RLock()
        self.worlds = self._build_worlds()

    # ---------- layout ----------
    def matrix(self, mid: int) -> Matrix:
        d = self.matrices[mid]
        w, h, has_h, has_z, nl = d[0], d[1], d[2], d[3], d[4]
        o = 5 + nl
        headers = heights = None
        if has_h:
            headers = np.frombuffer(d, "<u2", w * h, o).reshape(h, w)
            o += 2 * w * h
        if has_z:
            heights = np.frombuffer(d, np.uint8, w * h, o).reshape(h, w)
            o += w * h
        chunks = np.frombuffer(d, "<u2", w * h, o).reshape(h, w)
        return Matrix(mid, w, h, headers, heights, chunks)

    def header_name(self, hid: int) -> str:
        n = self.headers[hid]["name"] if hid < len(self.headers) else 0
        return self.place_names[n] if n < len(self.place_names) else f"Map {hid}"

    def _build_worlds(self) -> list[DsWorld]:
        worlds = []
        over = self.matrix(0)
        w = DsWorld("w0", "Sinnoh", "overworld", over, 0)
        if over.headers is not None:
            cells: dict[int, list[tuple[int, int]]] = {}
            for y in range(over.height):
                for x in range(over.width):
                    if over.chunks[y, x] != 0xFFFF:
                        cells.setdefault(int(over.headers[y, x]), []).append((x, y))
            for hid, cs in sorted(cells.items()):
                if hid == 0:  # filler around the playable area
                    continue
                xs, ys = [c[0] for c in cs], [c[1] for c in cs]
                m = DsMap(f"h{hid}", self.header_name(hid), hid,
                          (max(xs) - min(xs) + 1) * CHUNK, (max(ys) - min(ys) + 1) * CHUNK,
                          self.headers[hid]["weather"] if hid < len(self.headers) else 0)
                w.placed.append(DsPlaced(m, min(xs) * CHUNK, min(ys) * CHUNK))
        worlds.append(w)
        # Every other matrix belongs to the headers that point at it: interiors, caves, etc.
        by_matrix: dict[int, list[int]] = {}
        for hid, h in enumerate(self.headers):
            if h["matrix"] != 0:
                by_matrix.setdefault(h["matrix"], []).append(hid)
        for mid, hids in sorted(by_matrix.items()):
            mx = self.matrix(mid)
            if not (mx.chunks != 0xFFFF).any():
                continue
            hid = hids[0]
            name = self.header_name(hid)
            m = DsMap(f"h{hid}", name, hid, mx.width * CHUNK, mx.height * CHUNK, self.headers[hid]["weather"])
            worlds.append(DsWorld(f"m{mid}", name, "interior", mx, hid, [DsPlaced(m, 0, 0)]))
        return worlds

    # ---------- assets ----------
    def _texset(self, kind: str, idx: int):
        key = (kind, idx)
        if key not in self._texsets:
            arc = self.map_tex if kind == "map" else self.build_tex
            try:
                self._texsets[key] = load_texset(arc[idx]) if idx < len(arc) else None
            except (ValueError, IndexError, struct.error):
                self._texsets[key] = None
        return self._texsets[key]

    def _any_texture(self, tex: str, pal: str | None):
        """A texture missing from the area's set: filler cells borrow from other areas."""
        key = ("any", tex, pal)
        if key not in self._texsets:
            found = None
            for kind, arc in (("map", self.map_tex), ("build", self.build_tex)):
                for i in range(len(arc)):
                    ts = self._texset(kind, i)
                    if ts is not None and tex in ts.textures and (pal is None or pal in ts.palettes):
                        found = ts.rgba(tex, pal)
                        if found is not None:
                            break
                if found is not None:
                    break
            self._texsets[key] = found
        return self._texsets[key]

    def _area_tex(self, hid: int) -> tuple[int, int]:
        area = self.headers[hid]["area"] if hid < len(self.headers) else 0
        if area >= len(self.areas):
            return 0, 0
        build, maptex = struct.unpack_from("<HH", self.areas[area], 0)
        return build, maptex

    def _chunk(self, cid: int):
        """(terrain model, building placements [(model, x, y, z)]) of a land_data file."""
        if cid not in self._chunks:
            d = self.land[cid]
            perm, bld, mdl, _bdhc = struct.unpack_from("<4I", d, 0)
            builds = []
            for k in range(bld // 0x30):
                mid, x, y, z = struct.unpack_from("<I3i", d, 16 + perm + k * 0x30)
                builds.append((mid, x / 4096, y / 4096, z / 4096))
            try:
                models, _ = load_models(d[16 + perm + bld:16 + perm + bld + mdl])
            except (ValueError, IndexError, KeyError, struct.error):
                models = []
            self._chunks[cid] = (models[0] if models else None, builds)
        return self._chunks[cid]

    def _building(self, mid: int):
        if mid not in self._buildings:
            try:
                models, tex = load_models(self.build_models[mid])
                self._buildings[mid] = (models[0] if models else None, tex)
            except (ValueError, IndexError, KeyError, struct.error):
                self._buildings[mid] = (None, None)
        return self._buildings[mid]

    # ---------- rendering ----------
    def _cell_header(self, world: DsWorld, cx: int, cy: int) -> int:
        mx = world.matrix
        return int(mx.headers[cy, cx]) if mx.headers is not None else world.header

    def signature(self, world: DsWorld, cx: int, cy: int) -> str | None:
        """What a cell's image depends on: identical filler cells share one render."""
        mx = world.matrix
        if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] == 0xFFFF:
            return None
        parts = [RENDER_VERSION, int(mx.chunks[cy, cx]), self._area_tex(self._cell_header(world, cx, cy))[1]]
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                nx, ny = cx + dx, cy + dy
                if 0 <= nx < mx.width and 0 <= ny < mx.height and mx.chunks[ny, nx] != 0xFFFF:
                    cid = int(mx.chunks[ny, nx])
                    if self._chunk(cid)[1]:
                        parts.append((dx, dy, cid, self._area_tex(self._cell_header(world, nx, ny))[0]))
        return hashlib.sha1(repr(parts).encode()).hexdigest()[:20]

    def cached_chunk(self, world: DsWorld, cx: int, cy: int, cache_dir: str | None) -> np.ndarray | None:
        """render_chunk through an on-disk PNG cache."""
        from PIL import Image
        sig = self.signature(world, cx, cy)
        if sig is None:
            return None
        path = os.path.join(cache_dir, sig + ".png") if cache_dir else None
        if path and os.path.exists(path):
            try:
                return np.asarray(Image.open(path).convert("RGBA"))
            except OSError:
                pass
        img = self.render_chunk(world, cx, cy)
        if path and img is not None:
            os.makedirs(cache_dir, exist_ok=True)
            buf = io.BytesIO()
            Image.fromarray(img).save(buf, "PNG", compress_level=3)
            tmp = path + f".{os.getpid()}.tmp"
            with open(tmp, "wb") as f:
                f.write(buf.getvalue())
            os.replace(tmp, path)
        return img

    def render_chunk(self, world: DsWorld, cx: int, cy: int) -> np.ndarray | None:
        """RGBA image (512x512) of one grid cell, with the buildings that reach into it."""
        mx = world.matrix
        if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] == 0xFFFF:
            return None
        with self.lock:
            size = CHUNK * UNITS
            cv = Canvas(size, size, -size / 2, -size / 2)
            hid = self._cell_header(world, cx, cy)
            build_ts, map_ts = self._area_tex(hid)
            terrain, _ = self._chunk(int(mx.chunks[cy, cx]))
            if terrain is not None:
                self._draw_model(cv, terrain, None, self._texset("map", map_ts), (0, 0, 0))
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    nx, ny = cx + dx, cy + dy
                    if not (0 <= nx < mx.width and 0 <= ny < mx.height) or mx.chunks[ny, nx] == 0xFFFF:
                        continue
                    nb_build, _ = self._area_tex(self._cell_header(world, nx, ny))
                    _, builds = self._chunk(int(mx.chunks[ny, nx]))
                    for bid, x, y, z in builds:
                        model, own = self._building(bid)
                        if model is None:
                            continue
                        self._draw_model(cv, model, own, self._texset("build", nb_build),
                                         (x + dx * size, y, z + dy * size))
            return cv.finish()

    def _draw_model(self, cv: Canvas, model, own_tex, area_tex, offset):
        off = np.array(offset, dtype=float)
        for mi, si, _ni in model.draws:
            if mi >= len(model.materials) or si >= len(model.shapes):
                continue
            mat = model.materials[mi]
            pos, uv, col = model.triangles(si, mat.color)
            if len(pos) == 0:
                continue
            tex = None
            if mat.tex:
                for ts in (own_tex, area_tex):
                    if ts is not None and mat.tex in ts.textures:
                        tex = ts.rgba(mat.tex, mat.pal)
                        if tex is not None:
                            break
                if tex is None:
                    tex = self._any_texture(mat.tex, mat.pal)
                if tex is None:
                    continue  # better nothing than a white patch
            cv.draw(pos + off, uv, col, tex, mat.repeat, mat.flip, mat.alpha)


# ---------- parallel pre-rendering ----------
_worker: Sinnoh | None = None


def _init_worker(path: str):
    global _worker
    _worker = Sinnoh(NdsRom(path))


def _render_cell(args) -> bool:
    world_id, cx, cy, cache_dir = args
    w = next(w for w in _worker.worlds if w.id == world_id)
    _worker.cached_chunk(w, cx, cy, cache_dir)
    return True


def prerender(path: str, sinnoh: Sinnoh, world: DsWorld, cache_dir: str, workers: int | None = None) -> int:
    """Render every cell of a world into the disk cache with a process pool; returns cells done."""
    from concurrent.futures import ProcessPoolExecutor
    todo, seen = [], set()
    for cy in range(world.matrix.height):
        for cx in range(world.matrix.width):
            sig = sinnoh.signature(world, cx, cy)
            if sig and sig not in seen and not os.path.exists(os.path.join(cache_dir, sig + ".png")):
                seen.add(sig)
                todo.append((world.id, cx, cy, cache_dir))
    if not todo:
        return 0
    workers = workers or max(1, min(8, (os.cpu_count() or 2) - 1))
    with ProcessPoolExecutor(workers, initializer=_init_worker, initargs=(path,)) as ex:
        return sum(ex.map(_render_cell, todo, chunksize=4))
