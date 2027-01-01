"""Parser for Gen 3 ROM map data: FireRed/LeafGreen, and Emerald/Ruby/Sapphire.

Nothing is hardcoded per ROM revision: the map group table and map-name table
are located by scanning the ROM for their structure. The two engine families differ in a
few constants, kept in the ROM's profile (see Rom.__init__):

- FireRed/LeafGreen: 640 primary tiles and metatiles, 7 primary palettes, u32 metatile
  attributes at tileset +0x14 (behavior in bits 0-8, encounter type in bits 24-26).
- Ruby/Sapphire/Emerald: 512 primary tiles and metatiles, 6 primary palettes, u16 metatile
  attributes at tileset +0x10 (behavior in bits 0-7), and no encounter type: whether a tile
  has encounters comes from its behavior.
"""
from __future__ import annotations

import struct
from array import array
from dataclasses import dataclass, field

import numpy as np

ROM_BASE = 0x08000000

# FRLG fieldmap constants (the defaults; a Rom's profile has the values for its game)
NUM_TILES_IN_PRIMARY = 640
NUM_METATILES_IN_PRIMARY = 640
NUM_PALS_IN_PRIMARY = 7
NUM_PALS_TOTAL = 13

FRLG_CODES = ("BPR", "BPG")
RSE_CODES = ("BPE", "AXV", "AXP")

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


def runs(mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """(starts, lengths) of the stretches of True in a 1D bool array."""
    edge = np.flatnonzero(np.diff(mask.view(np.int8), prepend=0, append=0))
    return edge[0::2], edge[1::2] - edge[0::2]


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
        if self.code[:3] not in FRLG_CODES + RSE_CODES:
            raise ValueError(f"Unsupported ROM {self.code!r}: only Gen 3 (FireRed, LeafGreen, Emerald, Ruby, Sapphire)")
        self.frlg = self.code[:3] in FRLG_CODES
        self.emerald = self.code[:3] == "BPE"
        self.tiles_primary = NUM_TILES_IN_PRIMARY if self.frlg else 512
        self.metatiles_primary = NUM_METATILES_IN_PRIMARY if self.frlg else 512
        self.pals_primary = NUM_PALS_IN_PRIMARY if self.frlg else 6
        self.pals_total = NUM_PALS_TOTAL
        self.encounter_behaviors: set[int] | None = None  # RSE: behaviors with encounters, set lazily
        self._attr_cache: dict[tuple[int, int], np.ndarray] = {}
        # The ROM as aligned 32-bit words, and which of them are pointers into the ROM. Tables are
        # found by filtering these arrays; only the few spots that are left get checked in detail.
        self.words = np.frombuffer(self.data, dtype="<u4", count=self.size // 4)
        self.ptrs = (self.words >= ROM_BASE) & (self.words < ROM_BASE + self.size)
        self._bytes = np.frombuffer(self.data, dtype=np.uint8)
        self.walk_cache: dict[tuple, list[dict]] = {}  # script walks, shared by every ScriptWalker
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

    def pointers_to(self, prefix: bytes) -> np.ndarray:
        """Indices of the words that point at data starting with `prefix`."""
        at = np.flatnonzero(self.ptrs)
        target = self.words[at].astype(np.int64) - ROM_BASE
        for k, b in enumerate(prefix):
            fits = target + k < self.size
            at, target = at[fits], target[fits]
            hit = self._bytes[target + k] == b
            at, target = at[hit], target[hit]
        return at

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
        aligned = self.ptrs & (self.words & 3 == 0)
        # Four pointers in a row, the first of them to another pointer.
        cand = np.flatnonzero(aligned[:-8] & self.ptrs[1:-7] & self.ptrs[2:-6] & self.ptrs[3:-5])
        target = (self.words[cand].astype(np.int64) - ROM_BASE) >> 2
        fits = target < len(aligned)
        cand, target = cand[fits], target[fits]
        for i in cand[aligned[target]].tolist():
            # Require the first 4 groups each to start with valid headers.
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
        """Locate the region-map section name table by its first two names. FRLG: a list of
        string pointers starting at mapsec 0x58 (PALLET TOWN). RSE: 8-byte entries {x, y, w, h,
        name} starting at mapsec 0 (LITTLEROOT TOWN)."""
        self.mapsec_names: dict[int, str] = {}
        if self.frlg:
            first, second, first_mapsec, stride, last = "PALLET TOWN", "VIRIDIAN CITY", 0x58, 4, 0xC5
        else:
            first, second, first_mapsec, stride, last = "LITTLEROOT TOWN", "OLDALE TOWN", 0, 8, 0xD5
        table = None
        # Ruby and Sapphire write a control code before the space: LITTLEROOT{NAME_END} TOWN.
        for needle in (encode_text(first), encode_text(first).replace(b"\x00", b"\xfc\x00\x00")):
            pos = self.data.find(needle)
            # Several tables reference the string; the right one lists the second town next.
            while pos != -1 and table is None:
                p = struct.pack("<I", pos + ROM_BASE)
                ref = self.data.find(p)
                while ref != -1:
                    nxt = self.ptr(ref + stride) if ref % 4 == 0 else None
                    if nxt is not None and " ".join((decode_text(self.data, nxt) or "").split()) == second:
                        table = ref
                        break
                    ref = self.data.find(p, ref + 1)
                pos = self.data.find(needle, pos + 1)
        if table is not None:
            for k in range(last - first_mapsec):
                sp = self.ptr(table + k * stride)
                if sp is None:
                    break
                s = decode_text(self.data, sp, lenient=True)
                if s is None:
                    break
                if s.strip():  # RSE's "dynamic" section (named after where you came from) is empty
                    self.mapsec_names[first_mapsec + k] = " ".join(s.title().replace("'S", "'s").split())
        counts: dict[str, int] = {}
        for m in self.maps.values():
            base = self.mapsec_names.get(m.mapsec, f"Area {m.mapsec:#04x}")
            m.name = base
            counts[base] = counts.get(base, 0) + 1
        if not self.frlg:
            # RSE's "dynamic" section: these buildings take the name of the place you entered
            # them from, so name them after where their doors lead.
            for m in self.maps.values():
                if m.mapsec == 0x57:
                    m.name = self._name_via_warps(m) or "Building"

    def _name_via_warps(self, m: MapInfo, seen: set | None = None) -> str | None:
        seen = (seen or set()) | {m.key}
        ev = self.ptr(m.header_offset + 4)
        warps = self.ptr(ev + 8) if ev is not None else None
        if warps is None:
            return None
        for i in range(min(self.data[ev + 1], 64)):
            num, group = self.data[warps + i * 8 + 6], self.data[warps + i * 8 + 7]
            dest = self.maps.get(f"{group}.{num}")
            if dest is None or dest.key in seen:
                continue
            if dest.mapsec != 0x57:
                return self.mapsec_names.get(dest.mapsec)
            name = self._name_via_warps(dest, seen)
            if name:
                return name
        return None

    # ---------- graphics ----------
    def tileset(self, off: int) -> Tileset:
        ts = self._tileset_cache.get(off)
        if ts is None:
            ts = Tileset(off, bool(self.data[off]), bool(self.data[off + 1]),
                         self.ptr(off + 4), self.ptr(off + 8), self.ptr(off + 12))
            self._tileset_cache[off] = ts
        return ts

    # ---------- metatile attributes ----------
    def attributes_ptr(self, ts_off: int) -> int | None:
        """Pointer to a tileset's metatile attributes (FRLG u32 at +0x14, RSE u16 at +0x10)."""
        v = self.u32(ts_off + (20 if self.frlg else 16))
        return v - ROM_BASE if self.is_ptr(v) and not v & 1 else None

    def _attributes(self, m: MapInfo) -> np.ndarray:
        """The attributes of all 1024 metatiles of a map's tileset pair (as u32)."""
        key = (m.primary, m.secondary)
        if key in self._attr_cache:
            return self._attr_cache[key]
        out = np.zeros(1024, dtype=np.uint32)
        self._attr_cache[key] = out
        size = 4 if self.frlg else 2
        for ts, first, count in ((m.primary, 0, self.metatiles_primary),
                                 (m.secondary, self.metatiles_primary, 1024 - self.metatiles_primary)):
            a = self.attributes_ptr(ts)
            if a is None:
                continue
            count = min(count, (self.size - a) // size)
            out[first:first + count] = np.frombuffer(self.data, dtype="<u4" if self.frlg else "<u2", count=count, offset=a)
        return out

    def metatile_behaviors(self, m: MapInfo) -> np.ndarray:
        """Behavior of each of the 1024 metatiles of a map."""
        return (self._attributes(m) & (0x1FF if self.frlg else 0xFF)).astype(np.uint16)

    def metatile_encounters(self, m: MapInfo) -> np.ndarray:
        """Encounter type of each of the 1024 metatiles: 0 none, 1 land, 2 water."""
        if self.frlg:
            return ((self._attributes(m) >> 24) & 7).astype(np.uint8)
        if self.encounter_behaviors is None:
            self._find_tile_flags()
        beh = self.metatile_behaviors(m)
        out = np.zeros(1024, dtype=np.uint8)
        out[np.isin(beh, list(self.encounter_behaviors))] = 1
        out[np.isin(beh, list(self.surf_behaviors & self.encounter_behaviors))] = 2
        return out

    def _find_tile_flags(self):
        """RSE: find sTileBitAttributes, one byte of flags per behavior. Normal ground (0) has
        only the unused flag, tall and long grass (2, 3) add the encounter flag, pond and
        deep water (0x10, 0x11, 0x12) also have the surfable one."""
        self.surf_behaviors: set[int] = set()
        d = self.data
        self.encounter_behaviors, self.surf_behaviors = set(), set()
        for i in range(0, self.size - 256, 4):
            t = d[i:i + 256]
            if not (t[2] == t[3] and t[0x10] == t[0x11] == t[0x12] and t[2] != t[0] and t[0x10] not in (t[0], t[2])):
                continue
            if max(t[:0xC0]) >= 8 or t[0] == 0 or not (t[2] & ~t[0]):
                continue
            enc = t[2] & ~t[0]
            surf = t[0x10] & ~t[2]
            if not surf or t[0x10] & enc == 0:
                continue
            # short grass (7) is plain ground, caves (8) have encounters, a waterfall (0x13) is
            # surfable without encounters
            if t[7] != t[0] or t[8] != t[2] or t[0x13] != t[0] | surf:
                continue
            self.encounter_behaviors = {b for b in range(0xF0) if t[b] & enc}
            self.surf_behaviors = {b for b in range(0xF0) if t[b] & surf}
            self.tile_flags_offset = i
            return

    def map_blocks(self, m: MapInfo) -> array:
        raw = self.data[m.blocks_ptr: m.blocks_ptr + m.width * m.height * 2]
        return array("H", raw)
