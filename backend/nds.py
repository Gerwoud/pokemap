"""Nintendo DS ROM file system (FNT/FAT) and NARC archives.

A DS cartridge holds a small file system: the FAT lists each file's start and end, the FNT
names them in folders. Pokémon games pack most data into NARC archives, each a list of
numbered sub-files.
"""
from __future__ import annotations

import mmap
import struct


class NdsRom:
    def __init__(self, path: str):
        # Mapped, not read: DS ROMs are big and pre-render workers share the OS page cache.
        with open(path, "rb") as f:
            self.data = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        d = self.data
        if len(d) < 0x200:
            raise ValueError("not a DS ROM")
        self.title = d[0:12].rstrip(b"\0").decode("ascii", "replace")
        self.code = d[0x0C:0x10].decode("ascii", "replace")
        self.version = d[0x1E]
        fnt, _fnt_size, fat, fat_size = struct.unpack_from("<4I", d, 0x40)
        self.arm9_off, _entry, _load, self.arm9_size = struct.unpack_from("<4I", d, 0x20)
        n = fat_size // 8
        self.fat = [struct.unpack_from("<2I", d, fat + i * 8) for i in range(n)]
        self.paths: dict[str, int] = {}
        self._walk(fnt, 0xF000, "")

    def _walk(self, fnt: int, dir_id: int, prefix: str):
        d = self.data
        sub, first = struct.unpack_from("<IH", d, fnt + (dir_id & 0xFFF) * 8)
        o, fid = fnt + sub, first
        while True:
            ln = d[o]
            o += 1
            if ln == 0:
                break
            name = d[o:o + (ln & 0x7F)].decode("latin-1")
            o += ln & 0x7F
            if ln & 0x80:
                child = struct.unpack_from("<H", d, o)[0]
                o += 2
                self._walk(fnt, child, prefix + name + "/")
            else:
                self.paths[prefix + name] = fid
                fid += 1

    def file(self, path_or_id: str | int) -> bytes:
        fid = self.paths[path_or_id] if isinstance(path_or_id, str) else path_or_id
        a, b = self.fat[fid]
        return self.data[a:b]

    def narc(self, path: str) -> "Narc":
        return Narc(self.file(path))

    def arm9(self) -> bytes:
        """The main program, decompressed. HG/SS and B/W pack it with backwards LZ (BLZ);
        its module parameters say where the packed part ends (0 = not packed)."""
        if getattr(self, "_arm9", None) is None:
            raw = self.data[self.arm9_off:self.arm9_off + self.arm9_size]
            ram = struct.unpack_from("<I", self.data, 0x28)[0]
            i = raw.find(b"\x21\x06\xc0\xde\xde\xc0\x06\x21")
            end = struct.unpack_from("<I", raw, i - 8)[0] if i >= 8 else 0
            self._arm9 = blz_decompress(raw, end - ram) if end else raw
        return self._arm9


def blz_decompress(data: bytes, end: int) -> bytes:
    """Undo the DS's backwards LZ: data before the packed part stays, the rest is unpacked
    from the end towards the start."""
    enc, extra = struct.unpack_from("<II", data, end - 8)
    enc_len, hdr_len = enc & 0xFFFFFF, enc >> 24
    start = end - enc_len
    out = bytearray(data[:end]) + bytearray(extra)
    src, dst = end - hdr_len, end + extra
    while src > start:
        src -= 1
        flags = data[src]
        for _ in range(8):
            if src <= start:
                break
            if flags & 0x80:
                src -= 2
                v = data[src] | data[src + 1] << 8
                disp, n = (v & 0xFFF) + 3, (v >> 12) + 3
                for _ in range(n):
                    dst -= 1
                    out[dst] = out[dst + disp]
            else:
                src -= 1
                dst -= 1
                out[dst] = data[src]
            flags = (flags << 1) & 0xFF
    return bytes(out) + data[end:]


class Narc:
    def __init__(self, data: bytes):
        if data[:4] != b"NARC":
            raise ValueError("not a NARC archive")
        hsize = struct.unpack_from("<H", data, 0x0C)[0]
        o = hsize
        if data[o:o + 4] != b"BTAF":
            raise ValueError("NARC without a file table")
        fat_size, count = struct.unpack_from("<IH", data, o + 4)
        self.offsets = [struct.unpack_from("<2I", data, o + 12 + i * 8) for i in range(count)]
        o += fat_size
        o += struct.unpack_from("<I", data, o + 4)[0]  # skip BTNF (names)
        if data[o:o + 4] != b"GMIF":
            raise ValueError("NARC without file data")
        self.base = o + 8
        self.data = data

    def __len__(self) -> int:
        return len(self.offsets)

    def __getitem__(self, i: int) -> bytes:
        a, b = self.offsets[i]
        return self.data[self.base + a:self.base + b]
