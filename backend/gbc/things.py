"""What's on Gold, Silver and Crystal's maps, read once at the start: the names, then the wild
Pokémon (wild.py), the people (people.py), and the pictures they're drawn with (sprites.py)."""
from __future__ import annotations

from common.names import nice_name, unjoin
from gbc.maps import MapInfo, read_events
from gbc.obstacles import Obstacles
from gbc.people import People
from gbc.rom import GbcRom
from gbc.savedata import SaveData
from gbc.sprites import Sprites
from gbc.terrain import Terrain
from gbc.text import names_list
from gbc.wild import Wild


class GbcThings(Wild, People, Sprites, Obstacles, Terrain, SaveData):
    ball_sprite = 0x54  # SPRITE_POKE_BALL: items on the ground

    def __init__(self, rom: GbcRom, maps: dict[str, MapInfo], drawing):
        self.rom, self.maps, self.drawing = rom, maps, drawing
        self._grids: dict[str, tuple] = {}
        self.species_names = {i + 1: nice_name(n) for i, n in enumerate(
            [rom.text(rom.at("PokemonNames") + 10 * i, 10) for i in range(251)])}
        self.item_names = {i + 1: nice_name(n) for i, n in enumerate(names_list(rom, rom.at("ItemNames"), 255))}
        self.class_names = [nice_name(n) for n in names_list(rom, rom.at("TrainerClassNames"), rom.layout["TrainerClasses"])]
        self.move_names = [unjoin(nice_name(n)) for n in names_list(rom, rom.at("MoveNames"), 251)]
        self.events = {k: read_events(rom, m) for k, m in maps.items()}
        self.by_map = self._wild()
        self.trainers_by_map, self.items_by_map, self.npcs_by_map = {}, {}, {}
        for k, m in maps.items():
            self._people(m)
        self._obstacles()
