"""What's on Red, Blue and Yellow's maps: wild Pokémon (grass, caves, surfing, the three rods),
trainers with their parties, sight and what they say, items on the ground and hidden, people and
signs, the Pokémon you're given or can battle once (Snorlax, the birds, Mewtwo, Eevee, Lapras), and
the pictures and sprites they're drawn with.

Formats follow pret's pokered and pokeyellow. Species are given by Pokédex number; the games number
them in their own order inside (PokedexOrder turns one into the other)."""
from __future__ import annotations

from common.names import nice_name, unjoin
from gb1.maps import MapInfo
from gb1.obstacles import Obstacles
from gb1.people import People
from gb1.rom import Gb1Rom
from gb1.savedata import SaveData
from gb1.scripts import Scripts
from gb1.sprites import Sprites
from gb1.terrain import Terrain
from gb1.text import chars, names
from gb1.wild import Wild


TM01, HM01 = 0xC9, 0xC4


class Gb1Things(Wild, People, Scripts, Sprites, Obstacles, Terrain, SaveData):
    def __init__(self, rom: Gb1Rom, maps: dict[str, MapInfo], drawing):
        self.rom, self.maps, self.drawing = rom, maps, drawing
        d = rom.data
        self.dex_of = {i + 1: d[rom.at("PokedexOrder") + i] for i in range(190)}  # internal -> dex
        self.internal_of = {v: k for k, v in sorted(self.dex_of.items(), reverse=True) if v}
        self.species_names = {}
        for i, dex in self.dex_of.items():
            if dex and dex not in self.species_names:
                self.species_names[dex] = nice_name(chars(rom, rom.at("MonsterNames") + 10 * (i - 1), 10))
        self.item_names = {i + 1: nice_name(n) for i, n in enumerate(names(rom, rom.at("ItemNames"), 97))}
        # "TM23 Dragon Rage": TechnicalMachines has the move of TM01-TM50, then HM01-HM05
        moves = self.move_names = [unjoin(nice_name(n)) for n in names(rom, rom.at("MoveNames"), 165)]
        tms = d[rom.at("TechnicalMachines"):rom.at("TechnicalMachines") + 55]
        self.hm_moves = list(tms[50:55])
        move = lambda k: f" {moves[tms[k] - 1]}" if 1 <= tms[k] <= len(moves) else ""
        self.item_names.update({HM01 + i: f"HM{i + 1:02d}{move(50 + i)}" for i in range(5)})
        self.item_names.update({TM01 + i: f"TM{i + 1:02d}{move(i)}" for i in range(50)})
        # "RIVAL1".."RIVAL3" are one person at three points in the story
        self.class_names = [nice_name(n).rstrip("123") for n in names(rom, rom.at("TrainerNames"), 47)]
        self._grids: dict[str, tuple] = {}
        self._regions = self._code_regions()
        self._rival_value: dict[tuple[int, int], int] = {}  # (class, party) -> wRivalStarter
        self._sprite_starts = {self._sprite_entry(s)[:2] for s in range(1, 0x60) if self._sprite_entry(s)}
        self.by_map = self._wild()
        self.trainers_by_map: dict[str, list] = {}
        self.items_by_map: dict[str, list] = {}
        self.npcs_by_map: dict[str, dict] = {}
        self.events_by_map: dict[str, list] = {}
        sprite_maps: dict[int, set] = {}
        for m in maps.values():
            for p in m.people:
                sprite_maps.setdefault(p["sprite"], set()).add(m.key)
        self._sprite_maps = sprite_maps
        for m in maps.values():
            self._people(m)
        self._hidden_items()
        for m in maps.values():
            self._scripts(m)
        self.far_gifts()
        for m in maps.values():
            self._extras(m)
        self._label_by_evolution()
        balls = [p["sprite"] for m in maps.values() for p in m.people if p["kind"] == "item"]
        self.ball_sprite = max(set(balls), key=balls.count) if balls else None
        self._obstacles()
        self._save_flags()















