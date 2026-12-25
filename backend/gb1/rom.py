"""A Game Boy Pokémon ROM of the first generation (Red, Blue, Yellow): banked addresses and where
the tables are.

Tables are looked up by the ROM's checksum. The addresses come from pret's disassemblies
(github.com/pret/pokered, pokeyellow), which rebuild these exact ROMs; only the addresses are used
here, all data is read from your own ROM."""
from __future__ import annotations

import hashlib
from pathlib import Path

_RED_BLUE = {
    "MapHeaderPointers": (0x00, 0x01AE), "MapHeaderBanks": (0x03, 0x423D), "Tilesets": (0x03, 0x47BE),
    "SuperPalettes": (0x1C, 0x6660), "maps": 248,
}
LAYOUTS = {
    "ea9bcae617fdf159b045185467ae58b2e4a48b9a": {"game": "Red", "code": "RED", **_RED_BLUE},   # Red (USA, Europe)
    "d7037c83e1ae5b39bde3c30787637ba1d4c48ce2": {"game": "Blue", "code": "BLUE", **_RED_BLUE},  # Blue (USA, Europe)
    "cc7d03262ebfaf2f06772c1a480c7d9d5f4a38e1": {  # Yellow (USA, Europe)
        "game": "Yellow", "code": "YELLOW",
        "MapHeaderPointers": (0x3F, 0x41F2), "MapHeaderBanks": (0x3F, 0x43E4), "Tilesets": (0x03, 0x4558),
        "SuperPalettes": (0x1C, 0x69B9), "CGBBasePalettes": (0x1C, 0x6AF9), "maps": 249,
    },
}


def known(path: Path) -> bool:
    """Whether this file is one of the Gen 1 ROMs above."""
    try:
        return hashlib.sha1(path.read_bytes()).hexdigest() in LAYOUTS
    except OSError:
        return False


class Gb1Rom:
    def __init__(self, path: str):
        self.path = Path(path)
        self.data = self.path.read_bytes()
        self.sha1 = hashlib.sha1(self.data).hexdigest()
        self.layout = LAYOUTS.get(self.sha1)
        if self.layout is None:
            raise ValueError(f"unknown Game Boy ROM (sha1 {self.sha1}); only Pokémon Red, Blue and Yellow (USA, Europe)")
        self.title = self.data[0x134:0x144].split(b"\0")[0].decode("ascii", "replace").strip()
        self.game, self.code = self.layout["game"], self.layout["code"]
        self.version = self.data[0x14C]

    @staticmethod
    def offset(bank: int, addr: int) -> int:
        return addr if addr < 0x4000 else bank * 0x4000 + (addr - 0x4000)

    def at(self, name: str) -> int:
        return self.offset(*self.layout[name])

    def u16(self, o: int) -> int:
        return self.data[o] | self.data[o + 1] << 8

    def s8(self, o: int) -> int:
        v = self.data[o]
        return v - 256 if v > 127 else v
