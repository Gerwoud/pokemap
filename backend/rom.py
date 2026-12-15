"""Parser for Gen 3 FireRed/LeafGreen ROM map data.

Nothing is hardcoded per ROM revision: the map group table and map-name table
are located by scanning the ROM for their structure.
"""
from __future__ import annotations

import struct
from array import array
from dataclasses import dataclass, field

ROM_BASE = 0x08000000

# FRLG fieldmap constants
NUM_TILES_IN_PRIMARY = 640
NUM_METATILES_IN_PRIMARY = 640
NUM_PALS_IN_PRIMARY = 7
NUM_PALS_TOTAL = 13

# Connection directions
DIR_SOUTH, DIR_NORTH, DIR_WEST, DIR_EAST = 1, 2, 3, 4

# Gen 3 character encoding (subset sufficient for map names)
_CHARMAP = {0x00: " ", 0xAB: "!", 0xAC: "?", 0xAD: ".", 0xAE: "-", 0xB0: "...",
            0xB1: '"', 0xB2: '"', 0xB3: "'", 0xB4: "'", 0xB5: "♂", 0xB6: "♀",
            0xB8: ",", 0xBA: "/", 0x1B: "é", 0x5C: "(", 0x5D: ")", 0xB9: ":", 0xFA: " ",
            0xFB: " ", 0xFE: " ", 0x2D: "&", 0x5A: "%"}
for _i in range(10):
    _CHARMAP[0xA1 + _i] = str(_i)
for _i in range(26):
    _CHARMAP[0xBB + _i] = chr(ord("A") + _i)
    _CHARMAP[0xD5 + _i] = chr(ord("a") + _i)
_ENCODE: dict[str, int] = {}
for _k, _v in _CHARMAP.items():  # first mapping wins, so " " encodes as 0x00
    if len(_v) == 1:
        _ENCODE.setdefault(_v, _k)


def decode_text(data: bytes, start: int, limit: int = 64, lenient: bool = False) -> str | None:
    """Decode Gen 3 text. Unknown bytes make it fail, or are skipped when lenient."""
    out = []
    for i in range(start, min(start + limit, len(data))):
        b = data[i]
        if b == 0xFF:
            return "".join(out)
        if b == 0xFC:  # control code with argument (e.g. colour); skip it
            continue
        ch = _CHARMAP.get(b)
        if ch is None:
            if lenient:
                continue
            return None
        out.append(ch)
    return None


def encode_text(s: str) -> bytes:
    return bytes(_ENCODE[c] for c in s) + b"\xff"


def lz77_decompress(data: bytes, off: int) -> bytes:
    """GBA BIOS LZ77 (type 0x10) decompression."""
    if data[off] != 0x10:
        raise ValueError(f"not LZ77 data at {off:#x}")
    size = data[off + 1] | (data[off + 2] << 8) | (data[off + 3] << 16)
    out = bytearray()
    src = off + 4
    while len(out) < size:
        flags = data[src]
        src += 1
        for bit in range(8):
            if len(out) >= size:
                break
            if flags & (0x80 >> bit):
                b1, b2 = data[src], data[src + 1]
                src += 2
                length = (b1 >> 4) + 3
                disp = (((b1 & 0xF) << 8) | b2) + 1
                for _ in range(length):
                    out.append(out[-disp])
            else:
                out.append(data[src])
                src += 1
    return bytes(out[:size])


@dataclass
class Tileset:
    offset: int
    is_compressed: bool
    is_secondary: bool
    tiles_ptr: int
    palettes_ptr: int
    metatiles_ptr: int


@dataclass
class Connection:
    direction: int
    offset: int
    group: int
    num: int


@dataclass
class MapInfo:
    group: int
    num: int
    header_offset: int
    layout_offset: int
    width: int
    height: int
    blocks_ptr: int
    primary: int  # tileset struct offset
    secondary: int
    mapsec: int
    map_type: int
    connections: list[Connection] = field(default_factory=list)
    name: str = ""

    @property
    def key(self) -> str:
        return f"{self.group}.{self.num}"


class Rom:
    def __init__(self, path: str):
        with open(path, "rb") as f:
            self.data = f.read()
        self.size = len(self.data)
        self.title = self.data[0xA0:0xAC].rstrip(b"\0").decode("ascii", "replace")
        self.code = self.data[0xAC:0xB0].decode("ascii", "replace")
        self.version = self.data[0xBC]
        if self.code[:3] not in ("BPR", "BPG"):
            raise ValueError(f"Unsupported ROM {self.code!r}: only FireRed/LeafGreen are supported")
        self._words = array("I", self.data[: self.size & ~3])
        self._tileset_cache: dict[int, Tileset] = {}
        self.maps: dict[str, MapInfo] = {}
        self._load_maps()
        self._load_names()

    # ---------- low level helpers ----------
    def u8(self, off): return self.data[off]
    def u16(self, off): return struct.unpack_from("<H", self.data, off)[0]
    def u32(self, off): return struct.unpack_from("<I", self.data, off)[0]
    def s32(self, off): return struct.unpack_from("<i", self.data, off)[0]

    def is_ptr(self, v: int) -> bool:
        return ROM_BASE <= v < ROM_BASE + self.size

    def ptr(self, off: int) -> int | None:
        v = self.u32(off)
        return v - ROM_BASE if self.is_ptr(v) else None

    # ---------- validation ----------
    def _tileset_ok(self, off: int | None, secondary: bool) -> bool:
        if off is None or off & 3 or off + 24 > self.size:
            return False
        if self.data[off] > 1 or self.data[off + 1] != int(secondary):
            return False
        return all(self.ptr(off + o) is not None for o in (4, 8, 12))

    def _layout_ok(self, off: int | None) -> bool:
        if off is None or off & 3 or off + 24 > self.size:
            return False
        w, h = self.s32(off), self.s32(off + 4)
        if not (1 <= w <= 1024 and 1 <= h <= 1024):
            return False
        blocks = self.ptr(off + 12)
        if blocks is None or blocks + w * h * 2 > self.size:
            return False
        return self._tileset_ok(self.ptr(off + 16), False) and self._tileset_ok(self.ptr(off + 20), True)

    def _header_ok(self, off: int | None) -> bool:
        if off is None or off & 3 or off + 28 > self.size:
            return False
        return self._layout_ok(self.ptr(off))

    # ---------- map table discovery ----------
    def _find_map_groups(self) -> int:
        """Find gMapGroups: table of pointers to arrays of pointers to map headers."""
        words, lo, hi = self._words, ROM_BASE, ROM_BASE + self.size
        n = len(words)
        for i in range(n - 8):
            w = words[i]
            if not (lo <= w < hi) or (w & 3):
                continue
            j = (w - lo) >> 2
            h = words[j] if j < n else 0
            if not (lo <= h < hi) or (h & 3):
                continue
            # Candidate. Require the first 4 groups each to start with valid headers.
            ok = True
            for g in range(4):
                gp = self.ptr((i + g) * 4)
                if gp is None or not self._header_ok(self.ptr(gp)):
                    ok = False
                    break
            if ok:
                return i * 4
        raise ValueError("Could not locate the map group table in this ROM")

    def _load_maps(self):
        table = self._find_map_groups()
        self.map_groups_offset = table
        group_ptrs = []
        g = 0
        while True:
            gp = self.ptr(table + g * 4)
            if gp is None or not self._header_ok(self.ptr(gp)):
                break
            group_ptrs.append(gp)
            g += 1
        starts = set(group_ptrs)
        for gi, gp in enumerate(group_ptrs):
            num = 0
            while True:
                entry = gp + num * 4
                if num > 0 and entry in starts:
                    break
                hdr = self.ptr(entry)
                if not self._header_ok(hdr):
                    break
                self.maps[f"{gi}.{num}"] = self._read_map(gi, num, hdr)
                num += 1
        self.group_count = len(group_ptrs)

    def _read_map(self, group: int, num: int, hdr: int) -> MapInfo:
        layout = self.ptr(hdr)
        conns = []
        cptr = self.ptr(hdr + 12)
        if cptr is not None:
            count = self.s32(cptr)
            arr = self.ptr(cptr + 4)
            if arr is not None and 0 < count < 32:
                for k in range(count):
                    c = arr + k * 12
                    conns.append(Connection(self.u8(c), self.s32(c + 4), self.u8(c + 8), self.u8(c + 9)))
        return MapInfo(
            group=group, num=num, header_offset=hdr, layout_offset=layout,
            width=self.s32(layout), height=self.s32(layout + 4),
            blocks_ptr=self.ptr(layout + 12),
            primary=self.ptr(layout + 16), secondary=self.ptr(layout + 20),
            mapsec=self.u8(hdr + 20), map_type=self.u8(hdr + 23), connections=conns,
        )

    # ---------- names ----------
    def _load_names(self):
        """Locate the region-map section name table via the 'PALLET TOWN' string."""
        self.mapsec_names: dict[int, str] = {}
        needle = encode_text("PALLET TOWN")
        pos = self.data.find(needle)
        table = None
        # Several tables reference the string; the right one lists Viridian City next.
        while pos != -1 and table is None:
            p = struct.pack("<I", pos + ROM_BASE)
            ref = self.data.find(p)
            while ref != -1:
                nxt = self.ptr(ref + 4) if ref % 4 == 0 else None
                if nxt is not None and decode_text(self.data, nxt) == "VIRIDIAN CITY":
                    table = ref
                    break
                ref = self.data.find(p, ref + 1)
            pos = self.data.find(needle, pos + 1)
        if table is not None:
            first_mapsec = 0x58  # KANTO_MAPSEC_START in FRLG
            for k in range(0xC5 - first_mapsec):
                sp = self.ptr(table + k * 4)
                if sp is None:
                    break
                s = decode_text(self.data, sp)
                if s is None:
                    break
                self.mapsec_names[first_mapsec + k] = s.title().replace("'S", "'s")
        counts: dict[str, int] = {}
        for m in self.maps.values():
            base = self.mapsec_names.get(m.mapsec, f"Area {m.mapsec:#04x}")
            m.name = base
            counts[base] = counts.get(base, 0) + 1

    # ---------- graphics ----------
    def tileset(self, off: int) -> Tileset:
        ts = self._tileset_cache.get(off)
        if ts is None:
            ts = Tileset(off, bool(self.data[off]), bool(self.data[off + 1]),
                         self.ptr(off + 4), self.ptr(off + 8), self.ptr(off + 12))
            self._tileset_cache[off] = ts
        return ts

    def map_blocks(self, m: MapInfo) -> array:
        raw = self.data[m.blocks_ptr: m.blocks_ptr + m.width * m.height * 2]
        return array("H", raw)
