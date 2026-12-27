"""A Game Boy Color Pokémon ROM (Gold, Silver and Crystal): banked addresses, the games' LZ compression,
their text encoding, and where the tables are.

Tables are looked up by the ROM's checksum. The addresses come from pret's disassembly
(github.com/pret/pokegold, github.com/pret/pokecrystal), which rebuild these exact ROMs; only the addresses are used here, all
data is read from your own ROM."""
from __future__ import annotations

import hashlib
from pathlib import Path

# bank:address of each table, per ROM (sha1)
LAYOUTS = {
    "49b163f7e57702bc939d642a18f591de55d92dae": {  # Silver (USA, Europe)
        "game": "Silver", "code": "AAXE", "MapNames": "pokegold",
        "MapGroupPointers": (0x25, 0x40ED), "Tilesets": (0x05, 0x56BE), "RoofTilesets": {1, 2},
        "CaveTilesets": {0x15, 0x17, 0x19, 0x1A, 0x1B}, "OutdoorTilesets": {0x01, 0x02, 0x03, 0x16, 0x1C}, "ForestTileset": 0x1C,
        "TrainerClasses": 66, "OverworldSpriteCount": 0x65,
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
        "PhoneContacts": (0x24, 0x443A), "PhoneContactCount": 37, "ActivateFishingSwarm": (0x03, 0x4554),
        # where the save file keeps things (ram/sram.asm: what the game copies from memory, and where)
        "Save": {
            "PlayerName": 0x200B, "PlayerID": 0x2009, "Money": 0x23DB, "PlayerDirection": 0x206D, "JohtoBadges": 0x23E4,
            "KantoBadges": 0x23E5, "PokedexCaught": 0x2A4C, "PokedexSeen": 0x2A6C, "NumItems": 0x241F,
            "Items": 0x2420, "NumKeyItems": 0x2449, "KeyItems": 0x244A, "NumBalls": 0x2464, "Balls": 0x2465,
            "TMsHMs": 0x23E6, "NumPCItems": 0x247E, "PCItems": 0x247F, "GameTimeHours": 0x2053,
            "GameTimeMinutes": 0x2055, "EventFlags": 0x261F, "MapGroup": 0x2868, "MapNumber": 0x2869,
            "YCoord": 0x286A, "XCoord": 0x286B, "PartyCount": 0x288A, "PartySpecies": 0x288B,
            "PartyMons": 0x2892, "PartyMonOTs": 0x29B2, "PartyMonNicknames": 0x29F4, "BoxCount": 0x2D6C,
            "BoxSpecies": 0x2D6D, "BoxMons": 0x2D82, "BoxMonOTs": 0x3002, "BoxMonNicknames": 0x30DE,
            "Checksum": 0x2D69, "GameData": 0x2009, "GameDataEnd": 0x2D69, "EventFlagsSize": 0x100},
        # The tileset animation routines (engine/tilesets/tileset_anims.asm), all in this bank
        "TileAnimBank": 0x3F, "TileAnims": {
            0x42A2: "done", 0x42A5: "wait", 0x42A6: "tick8", 0x448E: "tick", 0x42B0: "scroll_right_left",
            0x4311: "scroll_down", 0x44BD: "read_buffer", 0x44B1: "write_buffer", 0x432E: "water",
            0x4388: "flower", 0x43E7: "lava1", 0x4406: "lava2", 0x4460: "pillar", 0x4493: "whirlpool",
            0x44F2: "water_palette", 0x452D: "cave_palette"},
        "WaterTileFrames": (0x3F, 0x4348), "FlowerTileFrames": (0x3F, 0x43A7),
        "LavaBubbleTileFrames": (0x3F, 0x4420), "TowerPillarTileFrameOffsets": (0x3F, 0x4486),
        # the music (audio/engine.asm): the songs' headers, the notes' frequencies, the wave
        # channel's shapes and the drum kits
        "Music": (0x3A, 0x506E), "FrequencyTable": (0x3A, 0x4D80), "WaveSamples": (0x3A, 0x4DB2),
        "Drumkits": (0x3A, 0x4E52),
        # what each move does, for the move's window (data/moves/descriptions.asm)
        "MoveDescriptions": (0x6D, 0x4000),
    },
}

# Gold: the same game, built from the same source; a few tables sit a little further on
LAYOUTS["d8b8a3600a465308c9953dfa04f0081c05bdcb94"] = {  # Gold (USA, Europe)
    **LAYOUTS["49b163f7e57702bc939d642a18f591de55d92dae"],
    "game": "Gold", "code": "AAUE", "Version": 0,
    "MonMenuIcons": (0x23, 0x6975), "IconPointers": (0x23, 0x6A70), "Icons": (0x23, 0x6ABE),
    "GiveShuckle": (0x01, 0x73E1), "SnorlaxAwake": (0x03, 0x45D6), "ActivateFishingSwarm": (0x03, 0x4556),
}

# Crystal (Rev 1): pret's pokecrystal (pokecrystal11). The same engine, grown: 0x60 + 0x60 tileset
# tiles in the two VRAM banks, special palettes for some tilesets, picture and dex entry banks from
# tables, a few more script commands (see script_ops), sprites and trainer classes.
LAYOUTS["f2f52230b536214ef7c9924f483392993e226cfb"] = {  # Crystal (USA, Europe) (Rev 1)
    "game": "Crystal", "code": "BYTE", "MapNames": "pokecrystal", "Version": 0, "Crystal": True,
    "MapGroupPointers": (0x25, 0x4000), "Tilesets": (0x13, 0x5596), "TilesetBGPalette": (0x02, 0x7319),
    "EnvironmentColorsPointers": (0x02, 0x7279), "RoofPals": (0x02, 0x7569),
    "MapGroupPalettes": (0x13, 0x4E05), "MapGroupRoofs": (0x07, 0x4021),
    "PokemonNames": (0x14, 0x7384), "ItemNames": (0x72, 0x4000), "TrainerClassNames": (0x0B, 0x41EF),
    "MoveNames": (0x72, 0x5F29), "TrainerGroups": (0x0E, 0x5999), "OverworldSprites": (0x05, 0x4736),
    "InitializeEventsScript": (0x2F, 0x43DB), "SpriteMons": (0x05, 0x4495),
    "MapObjectPals": (0x02, 0x7469), "MonMenuIcons": (0x23, 0x6AC4), "IconPointers": (0x23, 0x6BBF),
    "Icons": (0x23, 0x6C0D), "TrainerPicPointers": (0x4A, 0x4000), "FishGroups": (0x24, 0x6488),
    "TimeFishGroups": (0x24, 0x666F), "JohtoGrassWildMons": (0x0A, 0x65E9),
    "JohtoWaterWildMons": (0x0A, 0x711D), "KantoGrassWildMons": (0x0A, 0x7274),
    "KantoWaterWildMons": (0x0A, 0x77F7), "SwarmGrassWildMons": (0x0A, 0x78D0),
    "SwarmWaterWildMons": (0x0A, 0x792F), "Roofs": (0x07, 0x403C), "Landmarks": (0x72, 0x68C3),
    "BaseData": (0x14, 0x5424), "EvosAttacksPointers": (0x10, 0x65B1),
    "EggMovePointers": (0x08, 0x7B11), "Moves": (0x10, 0x5AFB), "TMHMMoves": (0x04, 0x567A),
    "TypeNames": (0x14, 0x497B), "PokedexDataPointerTable": (0x11, 0x4378),
    "NewPokedexOrder": (0x10, 0x4D60), "PokemonPicPointers": (0x48, 0x4000),
    "UnownPicPointers": (0x49, 0x4000), "PokemonPalettes": (0x02, 0x68CE),
    "InitRoamMons": (0x0A, 0x62A0), "RoamMaps": (0x0A, 0x640F), "SpecialsPointers": (0x03, 0x4029),
    "TreeMonMaps": (0x2E, 0x425E), "RockMonMaps": (0x2E, 0x42C5), "TreeMons": (0x2E, 0x42E8),
    "TrainerPalettes": (0x02, 0x70CE), "GiveShuckle": (0x01, 0x7305), "SnorlaxAwake": (0x03, 0x443D),
    "SpecialPhoneCallList": (0x24, 0x4627), "WaterTileFrames": (0x3F, 0x441C),
    "FlowerTileFrames": (0x3F, 0x458C), "LavaBubbleTileFrames": (0x3F, 0x4605),
    "TowerPillarTileFrameOffsets": (0x3F, 0x466B),
    "PalMapBank": 0x13, "SpecialPhoneCalls": 8, "TrainerClasses": 67, "OverworldSpriteCount": 0x66,
    "PicsBanks": (0x14, 0x51D4), "FixPicBank": (0x14, 0x51C5), "DexEntryBanks": (0x11, 0x4351),
    # tileset numbers (as the map headers store them: the constant + 1)
    "RoofTilesets": {1, 2, 4}, "CaveTilesets": {0x18, 0x1A, 0x1C, 0x1D, 0x1E},
    "OutdoorTilesets": {0x01, 0x02, 0x03, 0x04, 0x19, 0x1F}, "ForestTileset": 0x1F,
    # LoadSpecialMapPalette: these tilesets' 8 palettes come from their own table (not in the Hall of
    # Fame, an indoor map on the Ice Path's tileset); the mansion's also take three from elsewhere
    "SpecialPals": {0x15: (0x12, 0x5501), 0x16: (0x12, 0x5550), 0x1D: (0x12, 0x559F), 0x05: (0x12, 0x55EE),
                    0x1B: (0x12, 0x563D), 0x0D: (0x12, 0x567D)},
    "IcePathTileset": 0x1D, "MansionTileset": 0x0D,
    "PhoneContacts": (0x24, 0x445F), "PhoneContactCount": 38, "ActivateFishingSwarm": (0x03, 0x43FC),
    # the music: the same sound engine at the same addresses as Gold and Silver
    "Music": (0x3A, 0x506E), "FrequencyTable": (0x3A, 0x4D80), "WaveSamples": (0x3A, 0x4DB2),
    "Drumkits": (0x3A, 0x4E52),
    "MoveDescriptions": (0x0B, 0x4B52),
    "Save": {
        "PlayerName": 0x200B, "PlayerID": 0x2009, "Money": 0x23DC, "PlayerDirection": 0x206C, "PlayerGender": 0x3E3D, "JohtoBadges": 0x23E5,
        "KantoBadges": 0x23E6, "PokedexCaught": 0x2A27, "PokedexSeen": 0x2A47, "NumItems": 0x2420,
        "Items": 0x2421, "NumKeyItems": 0x244A, "KeyItems": 0x244B, "NumBalls": 0x2465, "Balls": 0x2466,
        "TMsHMs": 0x23E7, "NumPCItems": 0x247F, "PCItems": 0x2480, "GameTimeHours": 0x2052,
        "GameTimeMinutes": 0x2054, "EventFlags": 0x2600, "MapGroup": 0x2843, "MapNumber": 0x2844,
        "YCoord": 0x2845, "XCoord": 0x2846, "PartyCount": 0x2865, "PartySpecies": 0x2866,
        "PartyMons": 0x286D, "PartyMonOTs": 0x298D, "PartyMonNicknames": 0x29CF, "BoxCount": 0x2D10,
        "BoxSpecies": 0x2D11, "BoxMons": 0x2D26, "BoxMonOTs": 0x2FA6, "BoxMonNicknames": 0x3082,
        "Checksum": 0x2D0D, "GameData": 0x2009, "GameDataEnd": 0x2B83, "EventFlagsSize": 0x100},
    "GiveOddEgg": (0x45, 0x7656), "OddEggProbabilities": (0x7E, 0x7552), "OddEggs": (0x7E, 0x756E), "OddEggCount": 14,
    "MansionPals": {4: (0x12, 0x56FE), 3: (0x12, 0x567D + 6 * 8), 6: (0x12, 0x567D + 8 * 8)},
    "TileAnimBank": 0x3F, "TileAnims": {
        0x42FB: 'done', 0x42FE: 'wait', 0x42FF: 'tick8', 0x4673: 'tick', 0x4309: 'scroll_right_left',
        0x436A: 'scroll_down', 0x46A2: 'read_buffer', 0x4696: 'write_buffer', 0x4402: 'water',
        0x456D: 'flower', 0x45CC: 'lava1', 0x45EB: 'lava2', 0x4645: 'pillar', 0x4678: 'whirlpool',
        0x46D7: 'water_palette', 0x471E: 'cave_palette', 0x4387: 'fountain', 0x445C: 'tree_left',
        0x44C4: 'tree_right', 0x44F2: 'tree_left', 0x451C: 'tree_right',},
    "FountainTileFramePointers": (0x3F, 0x43A2), "ForestTreeLeftFrames": (0x3F, 0x4484),
    "ForestTreeRightFrames": (0x3F, 0x44A4),
}

# The games' character set, as far as names use it
CHARS = {0x7F: " ", 0x1F: " ", 0xE0: "'", 0xE1: "Pk", 0xE2: "Mn", 0xE3: "-", 0xE6: "?", 0xE7: "!", 0xE8: ".",
         0xE9: "&", 0xEA: "é", 0xEF: "♂", 0xF2: ".", 0xF3: "/", 0xF4: ",", 0xF5: "♀", 0x9C: ":", 0x9A: "(", 0x9B: ")", 0x9D: ";",
         0xD0: "'d", 0xD1: "'l", 0xD2: "'m", 0xD3: "'r", 0xD4: "'s", 0xD5: "'t", 0xD6: "'v", 0x54: "POKé", 0x4A: "POKéMON"}
CHARS.update({0x80 + i: chr(65 + i) for i in range(26)})
CHARS.update({0xA0 + i: chr(97 + i) for i in range(26)})
CHARS.update({0xF6 + i: str(i) for i in range(10)})


# Bytes after each script command, by Gold and Silver's numbers (pokegold's
# macros/scripts/events.asm); givepoke is longer when its "trainer" byte is set.
SCRIPT_ARGS = [2, 3, 2, 2, 3, 2, 3, 3, 2, 2, 3, 3, 2, 2, 3, 2, 2, 2, 3, 0, 1, 1, 1, 1, 0, 2, 2, 3, 1, 1, 2, 2,
               2, 1, 4, 4, 4, 2, 2, 2, 1, 1, 1, 1, 1, 4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 2, 3, 2, 4, 2, 1, 1,
               2, 2, 1, 3, 3, 0, 0, 0, 1, 0, 1, 3, 2, 2, 0, 2, 0, 2, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0,
               1, 1, 1, 4, 0, 0, 0, 1, 3, 2, 0, 2, 2, 1, 1, 2, 0, 3, 1, 1, 3, 2, 2, 1, 3, 3, 0, 0, 2, 1, 2, 0,
               3, 0, 0, 2, 2, 0, 0, 0, 3, 1, 1, 1, 2, 0, 2, 0, 0, 1, 0, 3, 2, 1, 1, 2, 0, 1, 1, 2, 0, 2, 2, 0,
               0, 5]
GS_JUMPTEXT, GS_WAITBUTTON, GS_VERBOSEGIVEITEM, GS_SWARM = 0x52, 0x53, 0x9D, 0x9E


def script_ops(crystal: bool) -> tuple[list[int], list[int]]:
    """For each command byte: the Gold/Silver command it is, and how many bytes follow it. Crystal
    inserts farjumptext at $52 and verbosegiveitemvar at $9F, gives swarm a flag byte, and adds
    six commands at the end (Battle Tower text and such, here no-ops)."""
    if not crystal:
        n = len(SCRIPT_ARGS)
        return list(range(n)) + [0xFF] * (256 - n), SCRIPT_ARGS + [0] * (256 - n)
    norm, args = [], []
    for raw in range(256):
        if raw < 0x52:
            g, a = raw, SCRIPT_ARGS[raw]
        elif raw == 0x52:  # farjumptext: ends the script, like jumptext
            g, a = GS_JUMPTEXT, 3
        elif raw <= 0x9E:
            g, a = raw - 1, SCRIPT_ARGS[raw - 1]
        elif raw == 0x9F:  # verbosegiveitemvar
            g, a = GS_VERBOSEGIVEITEM, 2
        elif raw == 0xA0:  # swarm flag, map
            g, a = GS_SWARM, 3
        elif raw <= 0xA3:
            g, a = raw - 2, SCRIPT_ARGS[raw - 2]
        elif raw <= 0xA9:  # battletowertext, getlandmarkname, gettrainerclassname, getname, wait, checksave
            g, a = GS_WAITBUTTON, [1, 2, 2, 3, 1, 0][raw - 0xA4]
        else:
            g, a = 0xFF, 0
        norm.append(g)
        args.append(a)
    return norm, args


class GbcRom:
    def __init__(self, path: str):
        self.path = Path(path)
        self.data = self.path.read_bytes()
        self.sha1 = hashlib.sha1(self.data).hexdigest()
        self.layout = LAYOUTS.get(self.sha1)
        if self.layout is None:
            raise ValueError(f"unknown Game Boy Color ROM (sha1 {self.sha1}); only Pokémon Gold, Silver and Crystal (USA, Europe) for now")
        self.title = self.data[0x134:0x143].split(b"\0")[0].decode("ascii", "replace").strip()
        self.code = self.layout["code"]
        self.version = self.data[0x14C]
        self.game = self.layout["game"]
        self.crystal = bool(self.layout.get("Crystal"))
        self.ops, self.op_args = script_ops(self.crystal)

    def op(self, o: int) -> tuple[int, int]:
        """The script command at o, as Gold and Silver number it, and how many bytes follow it
        (0xFF: not a command)."""
        b = self.data[o]
        return self.ops[b], self.op_args[b]

    def pic_bank(self, stored: int) -> int:
        """A Pokémon or trainer picture's real bank from the one its pointer stores (FixPicBank)."""
        if "PicsBanks" in self.layout:  # Crystal: a table, after `sub n`
            base = self.data[self.at("FixPicBank") + 3]
            return self.data[self.at("PicsBanks") + stored - base]
        fix = self.at("FixPicBankTable")
        banks = {self.data[fix + 2 * i]: self.data[fix + 2 * i + 1] for i in range(3)}
        return banks.get(stored, stored)

    def dex_entry_bank(self, sp: int) -> int:
        """The bank of a Pokémon's dex entry: 64 entries a bank."""
        if "DexEntryBanks" in self.layout:
            return self.data[self.at("DexEntryBanks") + ((sp - 1) >> 6)]
        return self.layout["DexEntryBank"] + ((sp - 1) >> 6)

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
