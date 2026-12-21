"""Gen 4 DS maps (Platinum, HeartGold, SoulSilver): map matrices, chunks and their 3D models.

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

from ds.nds import NdsRom
from ds.nsbmd import load_models, load_texset
from ds.raster import Canvas

SEASON = 2  # Black/White outdoor texture set within its group of four; 2 is the one headers name
TILT = 0.7  # 0: straight down; > 0: seen from the south at an angle, like the games' camera
RENDER_VERSION = 6  # bump when the renderer changes, to refresh cached chunk images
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
    headers: np.ndarray | None  # header id per cell (-1 = none), or None
    heights: np.ndarray | None
    chunks: np.ndarray  # map file id per cell (-1 = none)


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


_PT = {"region": "Sinnoh", "headers": 0xE601C, "count": 593, "names": ("msgdata/pl_msg.narc", 433),
       "events": "fielddata/eventdata/zone_event.narc",
       "matrix": "fielddata/mapmatrix/map_matrix.narc", "land": "fielddata/land_data/land_data.narc",
       "areas": "fielddata/areadata/area_data.narc", "map_tex": "fielddata/areadata/area_map_tex/map_tex_set.narc",
       "build_tex": "fielddata/areadata/area_build_model/areabm_texset.narc",
       "build_models": "fielddata/build_model/build_model.narc",
       # header byte offsets: area, matrix (u16), wild (u16), events (u16), name, weather
       "fields": (0, 2, 14, 16, 18, 20), "land_extra": False}
_HGSS = {"region": "Johto & Kanto", "headers": 0xF6BE0, "count": 540, "names": ("a/0/2/7", 279),
         "events": "a/0/3/2",
         "matrix": "a/0/4/1", "land": "a/0/6/5", "areas": "a/0/4/2", "map_tex": "a/0/4/4", "build_tex": "a/0/7/0",
         "build_models": "a/0/4/0", "fields": (1, 4, 0, 16, 18, None), "land_extra": True}
PROFILES = {"CPUE": _PT, "IPKE": _HGSS, "IPGE": _HGSS}
_BW = {"region": "Unova", "headers": "a/0/1/2", "names": ("a/0/0/2", 89), "matrix": "a/0/0/9", "land": "a/0/0/8",
       "events": "a/1/2/5",
       "map_tex": "a/0/1/4", "build_packs": "a/2/2/9", "build_tex": "a/1/7/6",
       "indoor_packs": "a/2/3/0", "indoor_tex": "a/1/7/7", "indoor_from": 210}
PROFILES5 = {"IRBO": _BW, "IRAO": _BW}


class Gen4:
    def __init__(self, rom: NdsRom):
        self.rom = rom
        code = rom.code
        if code in PROFILES5 and type(self) is Gen4:
            raise ValueError(f"{code} is a Gen 5 game: use Gen5")
        if code not in PROFILES:
            raise ValueError(f"DS game {code} is not supported yet")
        pf = self.profile = PROFILES[code]
        a9 = rom.arm9()
        self.headers = []
        f_area, f_mx, f_wild, f_ev, f_name, f_weather = pf["fields"]
        for k in range(pf["count"]):
            o = pf["headers"] + k * HEADER_SIZE
            self.headers.append({"area": a9[o + f_area], "matrix": struct.unpack_from("<H", a9, o + f_mx)[0],
                                 "name": a9[o + f_name], "weather": a9[o + f_weather] if f_weather else 0,
                                 "wild": a9[o] if f_wild == 0 else struct.unpack_from("<H", a9, o + f_wild)[0],
                                 "events": struct.unpack_from("<H", a9, o + f_ev)[0]})
        path, idx = pf["names"]
        self.place_names = decode_msgs(rom.narc(path)[idx])
        self.matrices = rom.narc(pf["matrix"])
        self.land = rom.narc(pf["land"])
        self.areas = rom.narc(pf["areas"])
        self.map_tex = rom.narc(pf["map_tex"])
        self.build_tex = rom.narc(pf["build_tex"])
        self.build_models = rom.narc(pf["build_models"])
        self._texsets: dict[tuple[str, int], object] = {}
        self._buildings: dict[int, tuple] = {}
        self._chunks: dict[int, tuple] = {}
        self._faces: dict[int, np.ndarray] = {}
        self.lock = threading.RLock()
        self.worlds = self._build_worlds()

    # ---------- layout ----------
    def matrix(self, mid: int) -> Matrix:
        d = self.matrices[mid]
        w, h, has_h, has_z, nl = d[0], d[1], d[2], d[3], d[4]
        o = 5 + nl
        headers = heights = None
        if has_h:
            headers = np.frombuffer(d, "<u2", w * h, o).reshape(h, w).astype(np.int64)
            o += 2 * w * h
        if has_z:
            heights = np.frombuffer(d, np.uint8, w * h, o).reshape(h, w)
            o += w * h
        chunks = np.frombuffer(d, "<u2", w * h, o).reshape(h, w).astype(np.int64)
        chunks[chunks == 0xFFFF] = -1
        return Matrix(mid, w, h, headers, heights, chunks)

    def header_name(self, hid: int) -> str:
        n = self.headers[hid]["name"] if 0 <= hid < len(self.headers) else 0
        name = self.place_names[n].strip() if n < len(self.place_names) else ""
        if not name.strip("-－ ") or name == "Mystery Zone":
            return f"Unnamed map {hid}"
        return name

    def _build_worlds(self) -> list[DsWorld]:
        worlds = []
        over = self.matrix(0)
        w = DsWorld("w0", self.profile["region"], "overworld", over, 0)
        if over.headers is not None:
            cells: dict[int, list[tuple[int, int]]] = {}
            for y in range(over.height):
                for x in range(over.width):
                    if over.chunks[y, x] >= 0:
                        cells.setdefault(int(over.headers[y, x]), []).append((x, y))
            for hid, cs in sorted(cells.items()):
                if hid <= 0 or hid >= len(self.headers):  # filler around the playable area
                    continue
                xs, ys = [c[0] for c in cs], [c[1] for c in cs]
                m = DsMap(f"h{hid}", self.header_name(hid), hid,
                          (max(xs) - min(xs) + 1) * CHUNK, (max(ys) - min(ys) + 1) * CHUNK,
                          self.headers[hid]["weather"])
                w.placed.append(DsPlaced(m, min(xs) * CHUNK, min(ys) * CHUNK))
        worlds.append(w)
        # Every other matrix belongs to the headers that point at it: interiors, caves, etc.
        by_matrix: dict[int, list[int]] = {}
        for hid, h in enumerate(self.headers):
            if h["matrix"] != 0 and h["matrix"] < len(self.matrices):
                by_matrix.setdefault(h["matrix"], []).append(hid)
        for mid, hids in sorted(by_matrix.items()):
            mx = self.matrix(mid)
            if not (mx.chunks >= 0).any():
                continue
            hid = hids[0]
            name = self.header_name(hid)
            m = DsMap(f"h{hid}", name, hid, mx.width * CHUNK, mx.height * CHUNK, self.headers[hid]["weather"])
            worlds.append(DsWorld(f"m{mid}", name, "interior", mx, hid, self._areas(mx, name) or [DsPlaced(m, 0, 0)]))
        return worlds

    def _areas(self, mx: Matrix, name: str) -> list[DsPlaced]:
        """One place split in areas that each have a header on the grid (Platinum's Great Marsh),
        named by where they lie."""
        if mx.headers is None:
            return []
        hids = [int(h) for h in np.unique(mx.headers[mx.chunks >= 0])
                if 0 <= h < len(self.headers) and self.headers[h]["matrix"] == mx.id]
        if len(hids) < 2 or {self.header_name(h) for h in hids} != {name}:
            return []
        boxes = {}
        for h in hids:
            ys, xs = np.nonzero((mx.headers == h) & (mx.chunks >= 0))
            boxes[h] = (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1)

        def side(at: int, all_at: list[int], names: tuple[str, str, str]) -> str:
            spots = sorted(set(all_at))
            return names[0] if at == spots[0] else names[2] if at == spots[-1] else names[1]
        out = []
        for h, (x0, y0, x1, y1) in boxes.items():
            row = side(y0, [b[1] for b in boxes.values()], ("north", "middle", "south"))
            col = side(x0, [b[0] for b in boxes.values()], ("west", "middle", "east"))
            m = DsMap(f"h{h}", f"{name} ({row}-{col})".replace("middle-", ""), h, (x1 - x0) * CHUNK, (y1 - y0) * CHUNK, self.headers[h]["weather"])
            out.append(DsPlaced(m, x0 * CHUNK, y0 * CHUNK))
        return out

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
        area = self.headers[hid]["area"] if 0 <= hid < len(self.headers) else 0
        if area >= len(self.areas):
            return 0, 0
        build, maptex = struct.unpack_from("<HH", self.areas[area], 0)
        return build, maptex

    def _chunk(self, cid: int):
        """(terrain model, building placements [(model, x, y, z, turn)]) of a land_data file."""
        if cid not in self._chunks:
            d = self.land[cid]
            perm, bld, mdl, _bdhc = struct.unpack_from("<4I", d, 0)
            base = self._land_base(d)
            builds = []
            for k in range(bld // 0x30):
                mid, x, y, z = struct.unpack_from("<I3i", d, base + perm + k * 0x30)
                builds.append((mid, x / 4096, y / 4096, z / 4096, 0.0))
            try:
                models, _ = load_models(d[base + perm + bld:base + perm + bld + mdl])
            except (ValueError, IndexError, KeyError, struct.error):
                models = []
            self._chunks[cid] = (models[0] if models else None, builds)
        return self._chunks[cid]

    # ---------- warps ----------
    def _event_file(self, hid: int) -> bytes | None:
        if not hasattr(self, "_events"):
            self._events = self.rom.narc(self.profile["events"]) if "events" in self.profile else None
        i = self._event_index(hid)
        return self._events[i] if self._events is not None and 0 <= i < len(self._events) else None

    def _event_index(self, hid: int) -> int:
        return self.headers[hid]["events"]

    def warps(self, hid: int) -> list[dict]:
        """A header's warps: tile x, y on its matrix, destination header and the index of the
        warp you arrive at there. Zone events: signs (20 bytes each), people (32), warps (12),
        triggers (16), each list after a u32 count."""
        d = self._event_file(hid)
        if not d:
            return []
        try:
            o = 0
            for size in (20, 32):
                o += 4 + struct.unpack_from("<I", d, o)[0] * size
            n = struct.unpack_from("<I", d, o)[0]
            return [dict(zip(("x", "y", "dest", "anchor"), struct.unpack_from("<4H", d, o + 4 + k * 12)))
                    for k in range(n)]
        except struct.error:
            return []

    def world_of_header(self, hid: int) -> str | None:
        """The id of the world a header's map is drawn in."""
        if not 0 <= hid < len(self.headers):
            return None
        mid = self.headers[hid]["matrix"]
        wid = "w0" if mid == 0 else f"m{mid}"
        return wid if any(w.id == wid for w in self.worlds) else None

    def _land_base(self, d: bytes) -> int:
        """Where a land_data file's sections start (HG/SS put a sound-trigger section first)."""
        if self.profile["land_extra"]:
            return 0x14 + struct.unpack_from("<H", d, 0x12)[0]
        return 16

    def perm(self, cid: int) -> np.ndarray:
        """(32, 32) u16 tile permissions of a chunk: low byte behaviour (0x02 tall grass, 0x15
        sea...), bit 15 blocked."""
        d = self.land[cid]
        return np.frombuffer(d, dtype="<u2", count=CHUNK * CHUNK, offset=self._land_base(d)).reshape(CHUNK, CHUNK)

    def ground_height(self, world: DsWorld, x: int, y: int, water: bool = False) -> float:
        """Height of the ground at the middle of a world tile, in tiles: the highest level
        surface of the terrain model there (0 without one), or what's just under it, since
        grass is a layer half a tile above the ground. On water it's always the surface."""
        cx, cy = x // CHUNK, y // CHUNK
        mx = world.matrix
        if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] < 0:
            return 0.0
        tri = self._level_faces(int(mx.chunks[cy, cx]))
        px, pz = ((v % CHUNK + 0.5 - CHUNK / 2) * UNITS for v in (x, y))
        near = tri[(tri[..., 0].min(1) <= px) & (tri[..., 0].max(1) >= px)
                   & (tri[..., 2].min(1) <= pz) & (tri[..., 2].max(1) >= pz)]
        if not len(near):
            return 0.0
        a, b, c = near[:, 0], near[:, 1], near[:, 2]
        area = (b[:, 0] - a[:, 0]) * (c[:, 2] - a[:, 2]) - (b[:, 2] - a[:, 2]) * (c[:, 0] - a[:, 0])
        w0 = ((b[:, 0] - px) * (c[:, 2] - pz) - (b[:, 2] - pz) * (c[:, 0] - px)) / area
        w1 = ((c[:, 0] - px) * (a[:, 2] - pz) - (c[:, 2] - pz) * (a[:, 0] - px)) / area
        w2 = 1 - w0 - w1
        hit = (w0 >= -1e-6) & (w1 >= -1e-6) & (w2 >= -1e-6)
        if not hit.any():
            return 0.0
        found = (w0 * a[:, 1] + w1 * b[:, 1] + w2 * c[:, 1])[hit] / UNITS
        top = found.max()
        return float(top if water else found[found >= top - 0.75].min())

    def lift(self, world: DsWorld, x: int, y: int, water: bool = False) -> float:
        """How far up the picture (in tiles) the camera angle moves the ground of a tile."""
        return round(TILT * self.ground_height(world, x, y, water), 2)

    def _level_faces(self, cid: int) -> np.ndarray:
        """(n, 3, 3) triangles of a chunk's terrain that are close to level."""
        if cid not in self._faces:
            with self.lock:
                model, parts = self._chunk(cid)[0], [np.zeros((0, 3, 3))]
                for mi, si, ni in model.draws if model else []:
                    if mi >= len(model.materials) or si >= len(model.shapes):
                        continue
                    pos = model.triangles(si, model.materials[mi].color)[0]
                    if len(pos) and ni < len(model.nodes):
                        m = model.nodes[ni]
                        pos = pos @ m[:3, :3].T + m[:3, 3]
                    if len(pos):
                        n = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
                        parts.append(pos[(np.abs(n[:, 1]) > 0.9 * np.linalg.norm(n, axis=1)) & (np.abs(n[:, 1]) > 1e-6)])
                self._faces[cid] = np.concatenate(parts)
        return self._faces[cid]

    def map_cells(self, world: DsWorld, placed: DsPlaced) -> list[tuple[int, int, int]]:
        """(cx, cy, chunk id) of the grid cells that belong to a placed map, in world cells."""
        mx, hid = world.matrix, placed.map.header
        out = []
        for cy in range(placed.y // CHUNK, (placed.y + placed.map.height) // CHUNK):
            for cx in range(placed.x // CHUNK, (placed.x + placed.map.width) // CHUNK):
                cid = int(mx.chunks[cy, cx])
                if cid < 0 or (mx.headers is not None and (world.id == "w0" or len(world.placed) > 1)
                               and int(mx.headers[cy, cx]) != hid):
                    continue
                out.append((cx, cy, cid))
        return out

    def _building(self, mid: int, pack: int = 0):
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
        if mx.headers is None or mx.headers[cy, cx] < 0:
            return world.header
        return int(mx.headers[cy, cx])

    def signature(self, world: DsWorld, cx: int, cy: int) -> str | None:
        """What a cell's image depends on: identical filler cells share one render."""
        mx = world.matrix
        if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] < 0:
            return None
        parts = [RENDER_VERSION, TILT]
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                nx, ny = cx + dx, cy + dy
                if 0 <= nx < mx.width and 0 <= ny < mx.height and mx.chunks[ny, nx] >= 0:
                    parts.append((dx, dy, int(mx.chunks[ny, nx]), self._area_tex(self._cell_header(world, nx, ny))))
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
        if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] < 0:
            return None
        with self.lock:
            size = CHUNK * UNITS
            cv = Canvas(size, size, -size / 2, -size / 2, tilt=TILT)
            hid = self._cell_header(world, cx, cy)
            build_ts, map_ts = self._area_tex(hid)
            terrain, _ = self._chunk(int(mx.chunks[cy, cx]))
            if terrain is not None:
                self._draw_model(cv, terrain, None, self._texset("map", map_ts), (0, 0, 0))
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    nx, ny = cx + dx, cy + dy
                    if not (0 <= nx < mx.width and 0 <= ny < mx.height) or mx.chunks[ny, nx] < 0:
                        continue
                    nb_build, nb_tex = self._area_tex(self._cell_header(world, nx, ny))
                    nb_terrain, builds = self._chunk(int(mx.chunks[ny, nx]))
                    if (dx or dy) and nb_terrain is not None:  # edges that reach over the border
                        self._draw_model(cv, nb_terrain, None, self._texset("map", nb_tex), (dx * size, 0, dy * size))
                    for bid, x, y, z, turn in builds:
                        model, own = self._building(bid, nb_build)
                        if model is None:
                            continue
                        self._draw_model(cv, model, own, self._texset("build", nb_build),
                                         (x + dx * size, y, z + dy * size), turn)
            return cv.finish()

    def _draw_model(self, cv: Canvas, model, own_tex, area_tex, offset, turn: float = 0.0):
        """Draw a model moved by offset and turned by `turn` (fraction of a full turn) about y."""
        off = np.array(offset, dtype=float)
        c, s = np.cos(turn * 2 * np.pi), np.sin(turn * 2 * np.pi)
        rot = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]]) if turn else None
        for mi, si, ni in model.draws:
            if mi >= len(model.materials) or si >= len(model.shapes):
                continue
            mat = model.materials[mi]
            pos, uv, col = model.triangles(si, mat.color)
            if len(pos) == 0:
                continue
            if ni < len(model.nodes) and not np.allclose(model.nodes[ni], np.eye(4)):
                m = model.nodes[ni]  # the node's scale, rotation and position
                pos = pos @ m[:3, :3].T + m[:3, 3]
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
            if rot is not None:
                pos = pos @ rot
            cv.draw(pos + off, uv, col, tex, mat.repeat, mat.flip, mat.alpha)


class Gen5(Gen4):
    """Black/White: same idea, new containers. Headers live in their own archive, matrices
    hold 32-bit ids, map files are 'WB' bundles (model, collision, buildings) and each header
    names its terrain texture set directly. Building models carry their own textures."""

    HEADER5 = 48

    def __init__(self, rom: NdsRom):
        from ds.text5 import decode_msgs5
        self.rom = rom
        if rom.code not in PROFILES5:
            raise ValueError(f"DS game {rom.code} is not supported yet")
        pf = self.profile = PROFILES5[rom.code]
        table = rom.narc(pf["headers"])[0]
        self.headers = []
        for k in range(len(table) // self.HEADER5):
            o = k * self.HEADER5
            self.headers.append({"tex": struct.unpack_from("<H", table, o + 2)[0],
                                 "matrix": struct.unpack_from("<H", table, o + 4)[0],
                                 "name": table[o + 0x1A], "weather": 0, "area": 0,
                                 "wild": struct.unpack_from("<H", table, o + 0x14)[0], "events": 0})
        path, idx = pf["names"]
        self.place_names = decode_msgs5(rom.narc(path)[idx])
        self.matrices = rom.narc(pf["matrix"])
        self.land = rom.narc(pf["land"])
        self.map_tex = rom.narc(pf["map_tex"])
        self.build_tex = rom.narc(pf["build_tex"])
        self.build_packs = rom.narc(pf["build_packs"])
        self.indoor_packs = rom.narc(pf["indoor_packs"])
        self.indoor_tex = rom.narc(pf["indoor_tex"])
        self._packs: dict[int, dict[int, bytes]] = {}
        self.areas = []
        self._texsets, self._buildings, self._chunks, self._faces = {}, {}, {}, {}
        self.lock = threading.RLock()
        self.worlds = self._build_worlds()

    def collision(self, cid: int) -> list[np.ndarray]:
        """The chunk's collision layers, (32, 32, 4) u16: slope, height, behaviour, flags (bit 0
        blocked, bit 1 water, bit 2 wild encounters)."""
        d = self.land[cid]
        n = struct.unpack_from("<H", d, 2)[0]
        offs = struct.unpack_from(f"<{n}I", d, 4)
        return [np.frombuffer(d, "<u2", CHUNK * CHUNK * 4, o + 4).reshape(CHUNK, CHUNK, 4)
                for o in offs[1:] if d[o:o + 4] == b"\x20\x00\x20\x00"]

    def _event_index(self, hid: int) -> int:
        return hid  # one event file per header

    def warps(self, hid: int) -> list[dict]:
        """Gen 5 zone events: u32 size, u8 counts (objects, people, warps, triggers), then
        objects (20 bytes), people (36) and warps (20: destination, arrival warp, ..., x and y
        in 16ths of a tile)."""
        d = self._event_file(hid)
        if not d or len(d) < 8:
            return []
        n_obj, n_npc, n_warp = d[4], d[5], d[6]
        o = 8 + n_obj * 0x14 + n_npc * 0x24
        out = []
        for k in range(n_warp):
            e = o + k * 0x14
            if e + 0x14 > len(d):
                break
            dest, anchor = struct.unpack_from("<HH", d, e)
            x, y = struct.unpack_from("<H", d, e + 8)[0], struct.unpack_from("<H", d, e + 12)[0]
            out.append({"x": x >> 4, "y": y >> 4, "dest": dest, "anchor": anchor})
        return out

    def matrix(self, mid: int) -> Matrix:
        d = self.matrices[mid]
        has_h, w, h = struct.unpack_from("<IHH", d, 0)
        chunks = np.frombuffer(d, "<u4", w * h, 8).reshape(h, w).astype(np.int64)
        chunks[chunks == 0xFFFFFFFF] = -1
        headers = None
        if has_h:
            headers = np.frombuffer(d, "<u4", w * h, 8 + 4 * w * h).reshape(h, w).astype(np.int64)
            headers[(headers == 0xFFFFFFFF) | (headers >= len(self.headers))] = -1
            headers = self._fill_headers(headers, chunks)
        return Matrix(mid, w, h, headers, None, chunks)

    @staticmethod
    def _fill_headers(headers: np.ndarray, chunks: np.ndarray) -> np.ndarray:
        """Cells without a header (scenery between routes) borrow the nearest one's textures;
        they stay marked as filler (-2 - header) so they are not listed as maps."""
        out = headers.copy()
        known = [(y, x) for y, x in zip(*np.nonzero(headers >= 0))]
        if not known:
            return out
        ky, kx = np.array([k[0] for k in known]), np.array([k[1] for k in known])
        for y, x in zip(*np.nonzero((headers < 0) & (chunks >= 0))):
            i = int(np.argmin((ky - y) ** 2 + (kx - x) ** 2))
            out[y, x] = -2 - int(headers[ky[i], kx[i]])
        return out

    def _cell_header(self, world: DsWorld, cx: int, cy: int) -> int:
        mx = world.matrix
        if mx.headers is None or mx.headers[cy, cx] == -1:
            return world.header
        v = int(mx.headers[cy, cx])
        return v if v >= 0 else -2 - v

    def _area_tex(self, hid: int) -> tuple[int, int]:
        """(building pack, terrain texture set). Outdoors each area has four texture sets, one
        per season, sharing one building pack; indoor sets (from 210 on) have a pack each,
        numbered from 1000 here."""
        tex = self.headers[hid]["tex"] if 0 <= hid < len(self.headers) else 0
        first = self.profile["indoor_from"]
        if tex >= first:
            return 1000 + tex - first, tex
        # Outdoor sets come in fours, one per season; headers name the green one (2).
        return tex // 4, tex // 4 * 4 + SEASON

    def _texset(self, kind: str, idx: int):
        if kind == "build" and idx >= 1000:
            key = ("indoor", idx)
            if key not in self._texsets:
                try:
                    self._texsets[key] = load_texset(self.indoor_tex[idx - 1000]) if idx - 1000 < len(self.indoor_tex) else None
                except (ValueError, IndexError, struct.error):
                    self._texsets[key] = None
            return self._texsets[key]
        return super()._texset(kind, idx)

    def _pack(self, pack: int) -> dict[int, bytes]:
        """An 'AB' building pack: n info records (u16 building id first), then n models."""
        if pack not in self._packs:
            out = {}
            arc, i = (self.indoor_packs, pack - 1000) if pack >= 1000 else (self.build_packs, pack)
            if 0 <= i < len(arc):
                d = arc[i]
                cnt = struct.unpack_from("<H", d, 2)[0]
                offs = struct.unpack_from(f"<{cnt + 1}I", d, 4)
                half = cnt // 2
                for k in range(half):
                    bid = struct.unpack_from("<H", d, offs[k])[0]
                    out[bid] = d[offs[half + k]:offs[half + k + 1]]
            self._packs[pack] = out
        return self._packs[pack]

    def _building(self, mid: int, pack: int = 0):
        key = (pack, mid)
        if key not in self._buildings:
            data = self._pack(pack).get(mid)
            try:
                models, _ = load_models(data) if data else ([], None)
                self._buildings[key] = (models[0] if models else None, None)
            except (ValueError, IndexError, KeyError, struct.error):
                self._buildings[key] = (None, None)
        return self._buildings[key]

    def _chunk(self, cid: int):
        if cid not in self._chunks:
            d = self.land[cid]
            n = struct.unpack_from("<H", d, 2)[0]
            offs = struct.unpack_from(f"<{n + 1}I", d, 4)
            builds = []
            # Sections: model, one or two collision layers (32x32), then buildings if any.
            # WB has 3 sections, GC 4 (two collision layers), NG 2 (no buildings).
            o = offs[n - 1] if n >= 3 else len(d)
            if o + 4 <= len(d) and d[o:o + 4] != b"\x20\x00\x20\x00":
                count = struct.unpack_from("<I", d, o)[0]
                for k in range(min(count, (offs[n] - o - 4) // 16)):
                    x, y, z, turn = struct.unpack_from("<3iH", d, o + 4 + k * 16)
                    # Building z runs the other way from the terrain model's z (north is +z),
                    # which mirrors the turn too.
                    builds.append((d[o + 4 + k * 16 + 15], x / 4096, y / 4096, -z / 4096, -turn / 65536))
            try:
                models, _ = load_models(d[offs[0]:offs[1]])
            except (ValueError, IndexError, KeyError, struct.error):
                models = []
            self._chunks[cid] = (models[0] if models else None, builds)
        return self._chunks[cid]


def open_maps(rom: NdsRom) -> Gen4:
    return Gen5(rom) if rom.code in PROFILES5 else Gen4(rom)


# ---------- parallel pre-rendering ----------
_worker: "Gen4 | None" = None


def _init_worker(path: str):
    global _worker
    _worker = open_maps(NdsRom(path))


def _render_cell(args) -> bool:
    world_id, cx, cy, cache_dir = args
    w = next(w for w in _worker.worlds if w.id == world_id)
    _worker.cached_chunk(w, cx, cy, cache_dir)
    return True


def prerender(path: str, maps: "Gen4", world: DsWorld, cache_dir: str, workers: int | None = None) -> int:
    """Render every cell of a world into the disk cache with a process pool; returns cells done."""
    from concurrent.futures import ProcessPoolExecutor
    todo, seen = [], set()
    for cy in range(world.matrix.height):
        for cx in range(world.matrix.width):
            sig = maps.signature(world, cx, cy)
            if sig and sig not in seen and not os.path.exists(os.path.join(cache_dir, sig + ".png")):
                seen.add(sig)
                todo.append((world.id, cx, cy, cache_dir))
    if not todo:
        return 0
    workers = workers or max(1, min(8, (os.cpu_count() or 2) - 1))
    with ProcessPoolExecutor(workers, initializer=_init_worker, initargs=(path,)) as ex:
        return sum(ex.map(_render_cell, todo, chunksize=4))
