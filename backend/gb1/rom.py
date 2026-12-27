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
    "SuperPalettes": (0x1C, 0x6660), "maps": 248, "LedgeTiles": (0x06, 0x66CF),
    "ToggleableObjectStates": (0x03, 0x4AEA), "HiddenItemCoords": (0x1D, 0x66B8), "HiddenCoinCoords": (0x1D, 0x6822),
    # where the save file keeps things (ram/sram.asm: what the game copies from memory, and where)
    "Save": {
        "PlayerID": 0x2605, "PlayerFacing": 0x2D35, "PlayerMoney": 0x25F3, "ObtainedBadges": 0x2602, "PokedexOwned": 0x25A3,
        "PokedexSeen": 0x25B6, "NumBagItems": 0x25C9, "BagItems": 0x25CA, "NumBoxItems": 0x27E6,
        "BoxItems": 0x27E7, "CurMap": 0x260A, "YCoord": 0x260D, "XCoord": 0x260E, "PlayTimeHours": 0x2CED,
        "PlayTimeMinutes": 0x2CEF, "EventFlags": 0x29F3, "ToggleableObjectFlags": 0x2852,
        "ObtainedHiddenItemsFlags": 0x299C, "ObtainedHiddenCoinsFlags": 0x29AA, "PartyCount": 0x2F2C,
        "PartySpecies": 0x2F2D, "PartyMons": 0x2F34, "PartyMonOT": 0x303C, "PartyMonNicks": 0x307E,
        "BoxCount": 0x30C0, "BoxSpecies": 0x30C1, "BoxMons": 0x30D6, "BoxMonOT": 0x336A,
        "BoxMonNicks": 0x3446, "PlayerName": 0x2598, "Checksum": 0x3523, "GameData": 0x2598,
        "GameDataEnd": 0x3523, "EventFlagsRam": 0xD747, "EventFlagsSize": 0x140,
        "ToggleableObjectFlagsSize": 0x20, "HiddenItemsSize": 0xE, "HiddenCoinsSize": 0x2},
    # what's on the maps
    "WildDataPointers": (0x03, 0x4EEB), "ItemUseOldRod": (0x03, 0x624C), "GoodRodMons": (0x03, 0x627F),
    "SuperRodData": (0x03, 0x6919), "WaterTilesets": (0x03, 0x68E0), "ToggleableObjectStates": (0x03, 0x4AEA),
    "PokedexOrder": (0x10, 0x5024), "MonsterNames": (0x07, 0x421E), "ItemNames": (0x01, 0x472B),
    "BaseStats": (0x0E, 0x43DE), "MewBaseStats": (0x01, 0x425B), "MonsterPalettes": (0x1C, 0x65C8),
    "TrainerNames": (0x0E, 0x59FF), "TrainerDataPointers": (0x0E, 0x5D3B), "TrainerPicAndMoneyPointers": (0x0E, 0x5914),
    "TrainerPics": (0x13, 0x4000), "SpriteSheetPointerTable": (0x05, 0x7B27),
    "Moves": (0x0E, 0x4000), "MoveNames": (0x2C, 0x4000), "TypeNames": (0x09, 0x7DAE), "TechnicalMachines": (0x04, 0x7773),
    "EvosMovesPointerTable": (0x0E, 0x705C), "PokedexEntryPointers": (0x10, 0x447E),
    "HiddenEventMaps": (0x11, 0x6A40), "HiddenItems": (0x1D, 0x6688), "HiddenCoins": (0x1D, 0x6799),
    # code and RAM the map scripts use, to find who they battle or give you
    "GivePokemon": (0x00, 0x3E48), "TalkToTrainer": (0x00, 0x31CC),
    "wCurOpponent": (0x00, 0xD059), "wBattleType": (0x00, 0xD05A), "wTrainerNo": (0x00, 0xD05D),
    "wCurEnemyLevel": (0x00, 0xD127), "wRivalStarter": (0x00, 0xD715), "wToggleableObjectIndex": (0x00, 0xCC4D),
    # trades, Game Corner prizes, fossils, the Pokémon you pick from a ball
    "TradeMons": (0x1C, 0x5B7B), "PrizeDifferentMenuPtrs": (0x14, 0x6843), "PrizeMonLevelDictionary": (0x14, 0x698A),
    "GiveFossilToCinnabarLab": (0x18, 0x5006), "DisplayPokedex": (0x00, 0x349B), "AddPartyMon": (0x00, 0x3927),
    "wWhichTrade": (0x00, 0xCD3D), "wFossilMon": (0x00, 0xD710), "wCurPartySpecies": (0x00, 0xCF91),
    "FlowerTile1": (0x00, 0x1F19), "InGameTradeTextPointers": (0x1C, 0x5D64), "wInGameTradeGiveMonName": (0x00, 0xCD13),
    "wInGameTradeReceiveMonName": (0x00, 0xCD1E),
    # the music (audio/engine_*.asm): each map's song and its bank, and the wave channel's shapes,
    # which each of the three audio banks keeps for its own copy of the sound engine
    "MapSongBanks": (0x03, 0x404D), "Audio1_WavePointers": (0x02, 0x4361),
    "Audio2_WavePointers": (0x08, 0x4361), "Audio3_WavePointers": (0x1F, 0x4361),
}
LAYOUTS = {
    "ea9bcae617fdf159b045185467ae58b2e4a48b9a": {"game": "Red", "code": "RED", **_RED_BLUE},   # Red (USA, Europe)
    "d7037c83e1ae5b39bde3c30787637ba1d4c48ce2": {"game": "Blue", "code": "BLU", **_RED_BLUE,  # Blue (USA, Europe)
                                                 "HiddenItems": (0x1D, 0x6689), "HiddenCoins": (0x1D, 0x679A),
                                                 "HiddenItemCoords": (0x1D, 0x66B9), "HiddenCoinCoords": (0x1D, 0x6823)},
    "cc7d03262ebfaf2f06772c1a480c7d9d5f4a38e1": {  # Yellow (USA, Europe)
        "game": "Yellow", "code": "YELLOW", "LedgeTiles": (0x06, 0x6851),
        "ToggleableObjectStates": (0x03, 0x4892), "HiddenItemCoords": (0x1D, 0x5FAA), "HiddenCoinCoords": (0x1D, 0x611E),
        "Save": {
            "PlayerID": 0x2605, "PlayerFacing": 0x2D35, "PlayerMoney": 0x25F3, "ObtainedBadges": 0x2602, "PokedexOwned": 0x25A3,
            "PokedexSeen": 0x25B6, "NumBagItems": 0x25C9, "BagItems": 0x25CA, "NumBoxItems": 0x27E6,
            "BoxItems": 0x27E7, "CurMap": 0x260A, "YCoord": 0x260D, "XCoord": 0x260E,
            "PlayTimeHours": 0x2CED, "PlayTimeMinutes": 0x2CEF, "EventFlags": 0x29F3,
            "ToggleableObjectFlags": 0x2852, "ObtainedHiddenItemsFlags": 0x299C,
            "ObtainedHiddenCoinsFlags": 0x29AA, "PartyCount": 0x2F2C, "PartySpecies": 0x2F2D,
            "PartyMons": 0x2F34, "PartyMonOT": 0x303C, "PartyMonNicks": 0x307E, "BoxCount": 0x30C0,
            "BoxSpecies": 0x30C1, "BoxMons": 0x30D6, "BoxMonOT": 0x336A, "BoxMonNicks": 0x3446,
            "PlayerName": 0x2598, "Checksum": 0x3523, "GameData": 0x2598, "GameDataEnd": 0x3523,
            "EventFlagsRam": 0xD746, "EventFlagsSize": 0x140, "ToggleableObjectFlagsSize": 0x20,
            "HiddenItemsSize": 0xE, "HiddenCoinsSize": 0x2},
        "MapHeaderPointers": (0x3F, 0x41F2), "MapHeaderBanks": (0x3F, 0x43E4), "Tilesets": (0x03, 0x4558),
        "SuperPalettes": (0x1C, 0x69B9), "CGBBasePalettes": (0x1C, 0x6AF9), "maps": 249,
        "WildDataPointers": (0x03, 0x4B95), "ItemUseOldRod": (0x03, 0x60F9), "GoodRodMons": (0x03, 0x612C),
        "SuperRodFishingSlots": (0x3D, 0x5EDA), "WaterTilesets": (0x03, 0x6834), "ToggleableObjectStates": (0x03, 0x4892),
        "PokedexOrder": (0x10, 0x50B1), "MonsterNames": (0x3A, 0x4000), "ItemNames": (0x01, 0x45B7),
        "BaseStats": (0x0E, 0x43DE), "MonsterPalettes": (0x1C, 0x6921),
        "TrainerNames": (0x0E, 0x597E), "TrainerDataPointers": (0x0E, 0x5DD1), "TrainerPicAndMoneyPointers": (0x0E, 0x5893),
        "TrainerPics": (0x13, 0x4000), "SpriteSheetPointerTable": (0x05, 0x42A9),
        "Moves": (0x0E, 0x4000), "MoveNames": (0x2F, 0x4000), "TypeNames": (0x09, 0x7D63), "TechnicalMachines": (0x04, 0x632D),
        "EvosMovesPointerTable": (0x0E, 0x71E5), "PokedexEntryPointers": (0x10, 0x450B),
        "HiddenEventMaps": (0x3C, 0x668D), "HiddenEventMapsWithPointers": True, "HiddenItems": (0x1D, 0x5F74), "HiddenCoins": (0x1D, 0x608E),
        "GivePokemon": (0x00, 0x3E59), "TalkToTrainer": (0x00, 0x3168),
        "wCurOpponent": (0x00, 0xD058), "wBattleType": (0x00, 0xD059), "wTrainerNo": (0x00, 0xD05C),
        "wCurEnemyLevel": (0x00, 0xD126), "wRivalStarter": (0x00, 0xD714), "wToggleableObjectIndex": (0x00, 0xCC4D),
        "TradeMons": (0x1C, 0x5C1D), "PrizeDifferentMenuPtrs": (0x14, 0x67AE), "PrizeMonLevelDictionary": (0x14, 0x68EA),
        "GiveFossilToCinnabarLab": (0x18, 0x4FF2), "DisplayPokedex": (0x00, 0x347D), "AddPartyMon": (0x00, 0x391C),
        "wWhichTrade": (0x00, 0xCD3D), "wFossilMon": (0x00, 0xD70F), "wCurPartySpecies": (0x00, 0xCF90),
        "FlowerTile1": (0x00, 0x1CD5), "InGameTradeTextPointers": (0x1C, 0x5E38), "wInGameTradeGiveMonName": (0x00, 0xCD13),
        "wInGameTradeReceiveMonName": (0x00, 0xCD1E),
        # Yellow plays every song with the first sound engine, so one set of wave shapes
        "MapSongBanks": (0x3F, 0x4000), "Audio1_WavePointers": (0x02, 0x5A16),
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

    def ptr(self, bank: int, o: int) -> int:
        """The file offset a 2-byte pointer at o points to, in that bank."""
        return self.offset(bank, self.u16(o))

    def addr(self, name: str) -> int:
        """A RAM or code address as the game's code writes it."""
        return self.layout[name][1]
