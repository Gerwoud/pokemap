"""Nintendo DS ROM file system (FNT/FAT) and NARC archives.

A DS cartridge holds a small file system: the FAT lists each file's start and end, the FNT
names them in folders. Pokémon games pack most data into NARC archives, each a list of
numbered sub-files.
"""
from __future__ import annotations

import struct


class NdsRom:
    def __init__(self, path: str):
        with open(path, "rb") as f:
            self.data = f.read()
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
        """The main program. Its body may be BLZ-compressed (HG/SS, B/W); D/P/Pt are plain."""
        return self.data[self.arm9_off:self.arm9_off + self.arm9_size]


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
