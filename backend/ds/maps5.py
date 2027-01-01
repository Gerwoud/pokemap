"""Gen 5 DS maps (Black, White): the Gen 4 reader (maps.py) over Black and White's own containers."""
from __future__ import annotations

import struct
import threading

import numpy as np

from ds.maps import CHUNK, PROFILES5, SEASON, DsWorld, Gen4, Matrix
from ds.nds import NdsRom
from ds.nsbmd import load_models, load_texset


class Gen5(Gen4):
    """Black/White: same idea, new containers. Headers live in their own archive, matrices
    hold 32-bit ids, map files are 'WB' bundles (model, collision, buildings) and each header
    names its terrain texture set directly. Building models carry their own textures."""

    HEADER5 = 48
    gen5 = True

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
        self._texsets, self._buildings, self._chunks, self._faces, self._tops = {}, {}, {}, {}, {}
        self.lock = threading.RLock()
        self._world_ids: set[str] | None = None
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

    def _building(self, mid: int, pack: int = 0, indoor: bool = False):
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
