"""A Game Boy Color Pokémon ROM (Gold and Silver): banked addresses, the games' LZ compression,
their text encoding, and where the tables are.

Tables are looked up by the ROM's checksum. The addresses come from pret's disassembly
(github.com/pret/pokegold), which rebuilds these exact ROMs; only the addresses are used here, all
data is read from your own ROM."""
from __future__ import annotations

import hashlib
from pathlib import Path

# bank:address of each table, per ROM (sha1)
LAYOUTS = {
    "49b163f7e57702bc939d642a18f591de55d92dae": {  # Silver (USA, Europe)
        "game": "Silver", "code": "AAXE", "MapNames": "pokegold",
        "MapGroupPointers": (0x25, 0x40ED), "Tilesets": (0x05, 0x56BE),
        "TilesetBGPalette": (0x02, 0x775E), "EnvironmentColorsPointers": (0x02, 0x76CE),
        "RoofPals": (0x02, 0x79AE), "MapGroupPalettes": (0x02, 0x45D7),
        "MapGroupRoofs": (0x07, 0x4021), "PalMapBank": 0x02,
        "PokemonNames": (0x6C, 0x4B74), "ItemNames": (0x6C, 0x4000), "TrainerClassNames": (0x6C, 0x4955),
        "MoveNames": (0x6C, 0x5574), "TrainerGroups": (0x0E, 0x593E), "OverworldSprites": (0x05, 0x47DE), "InitializeEventsScript": (0x40, 0x4368), "SpriteMons": (0x05, 0x4669),
        "MapObjectPals": (0x02, 0x78AE), "MonMenuIcons": (0x23, 0x695B), "IconPointers": (0x23, 0x6A56),
        "Icons": (0x23, 0x6AA4), "TrainerPicPointers": (0x20, 0x4000), "FixPicBankTable": (0x14, 0x5878), "FishGroups": (0x24, 0x69F7), "TimeFishGroups": (0x24, 0x6BDE),
        "JohtoGrassWildMons": (0x0A, 0x6B35), "JohtoWaterWildMons": (0x0A, 0x7669),
        "KantoGrassWildMons": (0x0A, 0x77C0), "KantoWaterWildMons": (0x0A, 0x7D43), "SwarmGrassWildMons": (0x0A, 0x7E1C),
        "SwarmWaterWildMons": (0x0A, 0x7ED9), "Roofs": (0x07, 0x403C), "Landmarks": (0x24, 0x6382),
        "BaseData": (0x14, 0x5B0B), "EvosAttacksPointers": (0x10, 0x67BD), "EggMovePointers": (0x08, 0x79FE),
        "Moves": (0x10, 0x5AFE), "TMHMMoves": (0x04, 0x5A66), "TypeNames": (0x14, 0x49AE),
        "PokedexDataPointerTable": (0x11, 0x4360), "DexEntryBank": 0x68, "NewPokedexOrder": (0x10, 0x4D60),
        "PokemonPicPointers": (0x12, 0x4000), "UnownPicPointers": (0x1F, 0x4000), "PokemonPalettes": (0x02, 0x6D3D),
        "InitRoamMons": (0x0A, 0x67D7), "RoamMaps": (0x0A, 0x695B),
        "SpecialsPointers": (0x03, 0x4239), "TreeMonMaps": (0x2E, 0x63E6), "RockMonMaps": (0x2E, 0x644D),
        "TreeMons": (0x2E, 0x6470), "TrainerPalettes": (0x02, 0x753D), "GiveShuckle": (0x01, 0x73A7), "Version": 1,
        "SnorlaxAwake": (0x03, 0x45D4), "SpecialPhoneCallList": (0x24, 0x45F6), "SpecialPhoneCalls": 8,
        # The tileset animation routines (engine/tilesets/tileset_anims.asm), all in this bank
        "TileAnimBank": 0x3F, "TileAnims": {
            0x42A2: "done", 0x42A5: "wait", 0x42A6: "tick8", 0x448E: "tick", 0x42B0: "scroll_right_left",
            0x4311: "scroll_down", 0x44BD: "read_buffer", 0x44B1: "write_buffer", 0x432E: "water",
            0x4388: "flower", 0x43E7: "lava1", 0x4406: "lava2", 0x4460: "pillar", 0x4493: "whirlpool",
            0x44F2: "water_palette", 0x452D: "cave_palette"},
        "WaterTileFrames": (0x3F, 0x4348), "FlowerTileFrames": (0x3F, 0x43A7),
        "LavaBubbleTileFrames": (0x3F, 0x4420), "TowerPillarTileFrameOffsets": (0x3F, 0x4486),
    },
}

# Gold: the same game, built from the same source; a few tables sit a little further on
LAYOUTS["d8b8a3600a465308c9953dfa04f0081c05bdcb94"] = {  # Gold (USA, Europe)
    **LAYOUTS["49b163f7e57702bc939d642a18f591de55d92dae"],
    "game": "Gold", "code": "AAUE", "Version": 0,
    "MonMenuIcons": (0x23, 0x6975), "IconPointers": (0x23, 0x6A70), "Icons": (0x23, 0x6ABE),
    "GiveShuckle": (0x01, 0x73E1), "SnorlaxAwake": (0x03, 0x45D6),
}

# The games' character set, as far as names use it
CHARS = {0x7F: " ", 0x1F: " ", 0xE0: "'", 0xE1: "Pk", 0xE2: "Mn", 0xE3: "-", 0xE6: "?", 0xE7: "!", 0xE8: ".",
         0xE9: "&", 0xEA: "é", 0xEF: "♂", 0xF2: ".", 0xF3: "/", 0xF4: ",", 0xF5: "♀", 0x9C: ":", 0x9A: "(", 0x9B: ")", 0x9D: ";",
         0xD0: "'d", 0xD1: "'l", 0xD2: "'m", 0xD3: "'r", 0xD4: "'s", 0xD5: "'t", 0xD6: "'v", 0x54: "POKé", 0x4A: "POKéMON"}
CHARS.update({0x80 + i: chr(65 + i) for i in range(26)})
CHARS.update({0xA0 + i: chr(97 + i) for i in range(26)})
CHARS.update({0xF6 + i: str(i) for i in range(10)})


class GbcRom:
    def __init__(self, path: str):
        self.path = Path(path)
        self.data = self.path.read_bytes()
        self.sha1 = hashlib.sha1(self.data).hexdigest()
        self.layout = LAYOUTS.get(self.sha1)
        if self.layout is None:
            raise ValueError(f"unknown Game Boy Color ROM (sha1 {self.sha1}); only Pokémon Gold and Silver (USA, Europe) for now")
        self.title = self.data[0x134:0x143].split(b"\0")[0].decode("ascii", "replace").strip()
        self.code = self.layout["code"]
        self.version = self.data[0x14C]
        self.game = self.layout["game"]

    # ----- addresses -----
    @staticmethod
    def offset(bank: int, addr: int) -> int:
        """File offset of a bank:address pointer."""
        return addr if addr < 0x4000 else bank * 0x4000 + (addr - 0x4000)

    def at(self, name: str) -> int:
        return self.offset(*self.layout[name])

    def u8(self, o: int) -> int:
        return self.data[o]

    def u16(self, o: int) -> int:
        return self.data[o] | self.data[o + 1] << 8

    def s8(self, o: int) -> int:
        v = self.data[o]
        return v - 256 if v > 127 else v

    def ptr(self, bank: int, o: int) -> int:
        """The file offset of a 2-byte pointer at o into `bank`."""
        return self.offset(bank, self.u16(o))

    def far(self, o: int) -> int:
        """A 3-byte bank + pointer ("dba") at o."""
        return self.offset(self.data[o], self.u16(o + 1))

    # ----- text -----
    def text(self, o: int, limit: int = 64) -> str:
        out = []
        for b in self.data[o:o + limit]:
            if b == 0x50:
                break
            out.append(CHARS.get(b, ""))
        return "".join(out)

    # ----- compression -----
    def lz(self, o: int) -> bytes:
        """The Gold/Silver/Crystal LZ variant ("lz3")."""
        d, out = self.data, bytearray()
        while d[o] != 0xFF:
            b = d[o]
            cmd = b >> 5
            if cmd == 7:  # long: a new command in bits 2-4, a 10-bit length
                cmd = (b >> 2) & 7
                n = (((b & 3) << 8) | d[o + 1]) + 1
                o += 2
            else:
                n = (b & 31) + 1
                o += 1
            if cmd == 0:
                out += d[o:o + n]
                o += n
            elif cmd == 1:
                out += bytes([d[o]]) * n
                o += 1
            elif cmd == 2:
                pair = (d[o], d[o + 1])
                out += bytes(pair[i & 1] for i in range(n))
                o += 2
            elif cmd == 3:
                out += bytes(n)
            else:
                if d[o] & 0x80:  # back from here
                    start = len(out) - (d[o] & 0x7F) - 1
                    o += 1
                else:            # from the start of the output
                    start = (d[o] << 8) | d[o + 1]
                    o += 2
                if cmd == 4:
                    for i in range(n):
                        out.append(out[start + i])
                elif cmd == 5:
                    for i in range(n):
                        out.append(int(f"{out[start + i]:08b}"[::-1], 2))
                else:
                    for i in range(n):
                        out.append(out[start - i])
        return bytes(out)
