"""What's on Red, Blue and Yellow's maps: wild Pokémon (grass, caves, surfing, the three rods),
trainers with their parties, sight and what they say, items on the ground and hidden, people and
signs, the Pokémon you're given or can battle once (Snorlax, the birds, Mewtwo, Eevee, Lapras), and
the pictures and sprites they're drawn with.

Formats follow pret's pokered and pokeyellow. Species are given by Pokédex number; the games number
them in their own order inside (PokedexOrder turns one into the other)."""
from __future__ import annotations

import random

import numpy as np

from gb1.maps import CAVERN, MapInfo, decode_tiles, palette_of
from gb1.pics import in_box, uncompress
from gb1.rom import Gb1Rom
from gbc.things import nice_name, outside

FOREST = 3  # tileset: Viridian Forest and the Safari Zone, where only grass has Pokémon
WATER_TILE = 0x14  # "in all tilesets with a water tile, this is its id"
NO_GRASS = 0xFF
OPP_ID_OFFSET = 200  # a person's "trainer class" below this is a Pokémon, and the party byte its level
GRASS_ODDS = [51, 51, 39, 25, 25, 25, 13, 13, 11, 3]  # out of 256 (WildMonEncounterSlotChances)
YELLOW_SUPER_ROD_ODDS = [102, 76, 51, 27]  # cp 40, 70 and 90 percent, out of 256
TRAINER_HEADER = 12
STAY, WALK = 0xFF, 0xFE
FACINGS = {0xD0: "down", 0xD1: "up", 0xD2: "left", 0xD3: "right"}
WALK_LOOKS = {0: ["down", "up", "left", "right"], 1: ["down", "up"], 2: ["left", "right"]}
SPRITE_BLUE = 2  # the rival
SPRITE_OAK = 3
# How sprites are coloured: rOBP0 = %11010000, colour 1 white, 2 light, 3 black (0 is clear)
OBP0 = [0, 0, 1, 3]
# Internal species numbers that decide which bank a Pokémon's picture is in (UncompressMonSprite)
MEW, FOSSIL_KABUTOPS, TANGELA, MOLTRES, BEEDRILL, STARMIE = 0x15, 0xB6, 0x1E, 0x49, 0x72, 0x98
# The rival takes the starter strong against yours: his family -> the one you chose
STARTER_COUNTERS = {(7, 8, 9): 4, (1, 2, 3): 7, (4, 5, 6): 1}
EEVEELUTIONS = (134, 135, 136)  # Yellow's rival: which one depends on your first battles
TM01, HM01 = 0xC9, 0xC4
TRADE_SIZE = 3 + 11  # give, get, dialogue set, nickname
TX_SCRIPT_PRIZE_VENDOR = 0xF7

CHARS = {0x7F: " ", 0x9A: "(", 0x9B: ")", 0x9C: ":", 0x9D: ";", 0x9E: "[", 0x9F: "]", 0xBA: "é", 0xBB: "'d",
         0xBC: "'l", 0xBD: "'s", 0xBE: "'t", 0xBF: "'v", 0xE0: "'", 0xE1: "Pk", 0xE2: "Mn", 0xE3: "-", 0xE4: "'r",
         0xE5: "'m", 0xE6: "?", 0xE7: "!", 0xE8: ".", 0xEF: "♂", 0xF0: "¥", 0xF1: "×", 0xF2: ".", 0xF3: "/",
         0xF4: ",", 0xF5: "♀", 0x70: "‘", 0x71: "’", 0x72: "“", 0x73: "”", 0x75: "…",
         0x4A: "POKéMON", 0x52: "PLAYER", 0x53: "RIVAL", 0x54: "POKé", 0x56: "……", 0x5B: "PC", 0x5C: "TM",
         0x5D: "TRAINER", 0x5E: "ROCKET", 0x5F: ".", 0x4F: "\n", 0x51: "\n\n", 0x55: "\n", 0x49: "\n\n", 0x4E: "\n"}
CHARS.update({0x80 + i: chr(65 + i) for i in range(26)})
CHARS.update({0xA0 + i: chr(97 + i) for i in range(26)})
CHARS.update({0xF6 + i: str(i) for i in range(10)})
# Text commands and how many bytes follow them (macros/scripts/text.asm)
TX_ARGS = {0x01: 2, 0x02: 3, 0x03: 2, 0x04: 4, 0x05: 0, 0x06: 0, 0x07: 0, 0x09: 3, 0x0A: 0, 0x0C: 1, 0x0D: 0,
           **{k: 0 for k in range(0x0B, 0x17) if k not in (0x0C, 0x0D)}}


def chars(rom: Gb1Rom, o: int, limit: int = 20) -> str:
    out = []
    for b in rom.data[o:o + limit]:
        if b == 0x50:
            break
        out.append(CHARS.get(b, ""))
    return "".join(out)


def text_at(rom: Gb1Rom, o: int, depth: int = 0, ram: dict[int, str] | None = None) -> str:
    """A text script as plain text, following text_far, up to its end or the first bit of code.
    ram: what the game would have put at the addresses text_ram prints (names)."""
    d, out = rom.data, []
    for _ in range(64):
        if not 0 <= o < len(d) - 8:
            break
        c = d[o]
        if c == 0x00:  # text: characters up to "@"
            o += 1
            while o < len(d) and d[o] != 0x50:
                if d[o] in (0x57, 0x58):  # done, prompt: the end
                    return _tidy(out)
                if d[o] == 0x5F:  # the end of a Pokédex entry, shown as a full stop
                    return _tidy(out + ["."])
                if d[o] in (0x4E, 0x4F, 0x55, 0x49) and len(out) > 1 and out[-1] == "-" and out[-2].isalpha():
                    out.pop()  # a word broken over two lines
                else:
                    out.append(CHARS.get(d[o], ""))
                o += 1
            o += 1
        elif c == 0x17 and depth < 4:  # text_far
            out.append(text_at(rom, rom.offset(d[o + 3], rom.u16(o + 1)), depth + 1, ram))
            o += 4
        elif c in TX_ARGS:
            if c == 0x01 and ram and rom.u16(o + 1) in ram:
                out.append(ram[rom.u16(o + 1)])
            elif c in (0x01, 0x02, 0x09):
                out.append("…")  # a number or name the game fills in
            o += 1 + TX_ARGS[c]
        else:  # end, or code
            break
    return _tidy(out)


def _tidy(out: list[str]) -> str:
    return " ".join("".join(out).replace("\n\n", "\x00").replace("\n", " ").split()).replace("\x00", "\n").replace(" \n", "\n").replace("\n ", "\n")


def names(rom: Gb1Rom, at: int, count: int) -> list[str]:
    """Names ended by "@", one after the other."""
    out, o = [], at
    for _ in range(count):
        end = rom.data.index(0x50, o)
        out.append(chars(rom, o, end - o + 1))
        o = end + 1
    return out


class Gb1Things:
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
        moves = [nice_name(n) for n in names(rom, rom.at("MoveNames"), 165)]
        tms = d[rom.at("TechnicalMachines"):rom.at("TechnicalMachines") + 55]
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

    # ----- wild Pokémon -----
    def _mons(self, slots, odds, total=256) -> list[dict]:
        mons: dict[int, dict] = {}
        for (level, internal), w in zip(slots, odds):
            sp = self.dex_of.get(internal, 0)
            if not sp:
                continue
            pct = w * 100 / total
            m = mons.setdefault(sp, {"species": sp, "name": self.species_names.get(sp, f"#{sp}"), "min": level,
                                     "max": level, "chance": 0, "slots": []})
            m["min"], m["max"] = min(m["min"], level), max(m["max"], level)
            m["chance"] = round(m["chance"] + pct, 1)
            m["slots"].append([level, level, round(pct, 1)])
        return sorted(mons.values(), key=lambda m: -m["chance"])

    def _wild(self) -> dict[str, dict]:
        rom, d = self.rom, self.rom.data
        out: dict[str, list] = {}
        ptrs = rom.at("WildDataPointers")
        for key, m in self.maps.items():
            o = rom.ptr(rom.layout["WildDataPointers"][0], ptrs + 2 * m.id)
            methods = []
            rate = d[o]
            o += 1
            if rate:
                slots = [(d[o + 2 * i], d[o + 2 * i + 1]) for i in range(10)]
                o += 20
                methods.append({"method": "land", "label": self._land_label(m), "rate": rate,
                                "mons": self._mons(slots, GRASS_ODDS)})
            rate = d[o]
            if rate:
                slots = [(d[o + 1 + 2 * i], d[o + 2 + 2 * i]) for i in range(10)]
                methods.append({"method": "water", "label": "Surfing", "rate": rate, "mons": self._mons(slots, GRASS_ODDS)})
            if self._can_fish(m):
                methods += self._fishing(m)
            if methods:
                out[key] = methods
        return {k: {"methods": v} for k, v in out.items()}

    def _land_label(self, m: MapInfo) -> str:
        if not self._anywhere(m):
            return "Grass"
        return "Cave" if m.tileset == CAVERN else "Walking around"

    def _anywhere(self, m: MapInfo) -> bool:
        """Inside, every step can find one, except in Viridian Forest and the Safari Zone."""
        return m.id >= 37 and m.tileset != FOREST

    def _can_fish(self, m: MapInfo) -> bool:
        d, o = self.rom.data, self.rom.at("WaterTilesets")
        tilesets = set()
        while d[o] != 0xFF:
            tilesets.add(d[o])
            o += 1
        if m.tileset not in tilesets:
            return False
        tiles = self._tiles(m)
        return bool((tiles == WATER_TILE).any())

    def _fishing(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        out = []
        o = rom.at("ItemUseOldRod")
        k = next(i for i in range(o, o + 16) if d[i] == 0x01)  # lb bc, level, species
        out.append({"method": "old_rod", "label": "Old Rod", "rate": 0, "mons": self._mons([(d[k + 2], d[k + 1])], [1], 1)})
        g = rom.at("GoodRodMons")
        out.append({"method": "good_rod", "label": "Good Rod", "rate": 0, "note": "Bites half the time",
                    "mons": self._mons([(d[g], d[g + 1]), (d[g + 2], d[g + 3])], [1, 1], 2)})
        if "SuperRodData" in rom.layout:  # Red and Blue: a group of up to 4, each as likely
            o = rom.at("SuperRodData")
            while d[o] != 0xFF:
                if d[o] == m.id:
                    p = rom.ptr(rom.layout["SuperRodData"][0], o + 1)
                    n = d[p]
                    slots = [(d[p + 1 + 2 * i], d[p + 2 + 2 * i]) for i in range(n)]
                    out.append({"method": "super_rod", "label": "Super Rod", "rate": 0, "note": "Bites half the time",
                                "mons": self._mons(slots, [1] * n, n)})
                    break
                o += 3
        else:  # Yellow: four slots, 40/30/20/10
            o = rom.at("SuperRodFishingSlots")
            while d[o] != 0xFF:
                if d[o] == m.id:
                    slots = [(d[o + 2 + 2 * i], d[o + 1 + 2 * i]) for i in range(4)]
                    out.append({"method": "super_rod", "label": "Super Rod", "rate": 0,
                                "mons": self._mons(slots, YELLOW_SUPER_ROD_ODDS)})
                    break
                o += 9
        return out

    # ----- the map's tiles, a step at a time -----
    def _tiles(self, m: MapInfo) -> np.ndarray:
        """Every 8×8 tile of the map: (height*2, width*2)."""
        d = self.rom.data
        blk, _gfx, _coll, _grass = self.drawing.tileset(m.tileset)
        ids = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w)
        n = int(ids.max()) + 1
        table = np.frombuffer(d[blk:blk + 16 * n], dtype=np.uint8).reshape(n, 4, 4)
        return table[ids].transpose(0, 1, 2, 3).transpose(0, 2, 1, 3).reshape(m.blocks_h * 4, m.blocks_w * 4)

    def grid(self, m: MapInfo) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        """For each step: whether you can walk on it, whether it's grass, whether it's water. The
        game looks at the step's bottom-left tile to walk and its bottom-right one for encounters."""
        if m.key not in self._grids:
            d = self.rom.data
            _blk, _gfx, coll, grass = self.drawing.tileset(m.tileset)
            passable = set()
            while d[coll] != 0xFF:
                passable.add(d[coll])
                coll += 1
            t = self._tiles(m)
            bl, br = t[1::2, 0::2], t[1::2, 1::2]
            walk = np.isin(bl, list(passable))
            is_grass = (br == grass) if grass != NO_GRASS else np.zeros_like(walk)
            water = br == WATER_TILE
            self._grids[m.key] = (walk, is_grass, water)
        return self._grids[m.key]

    def land_mask(self, m: MapInfo) -> np.ndarray:
        walk, grass, water = self.grid(m)
        if self._anywhere(m):
            return (walk | grass) & ~water
        return grass

    def tile_mask(self, m: MapInfo, group: str) -> np.ndarray | None:
        if group == "land":
            return self.land_mask(m)
        if group in ("water", "fishing"):
            return self.grid(m)[2]
        return None

    def spawns(self, m: MapInfo) -> list[dict]:
        from gba.data.encounters import Encounters
        e = self.by_map.get(m.key)
        if not e:
            return []
        walk, _grass, water = self.grid(m)
        cell = lambda mask: [(int(x), int(y)) for y, x in zip(*np.nonzero(mask))]
        ground = np.pad(walk & ~water, 1, constant_values=False)
        near = ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:]
        return Encounters.place_spawns(m.key, e, cell(self.land_mask(m)), cell(water), cell(water & near))

    def to_json(self) -> dict:
        species = {}
        for e in self.by_map.values():
            for meth in e["methods"]:
                for mon in meth["mons"]:
                    species[mon["species"]] = self.species_names.get(mon["species"], "")
        return {"maps": self.by_map, "species": species}

    # ----- people, trainers, items, signs -----
    def _texts(self, m: MapInfo) -> list[int]:
        """The file offsets of the map's texts, by text id - 1."""
        n = max([p["text"] for p in m.people] + [s["text"] for s in m.signs] + [0])
        return [self.rom.ptr(m.bank, m.texts + 2 * i) for i in range(n)]

    def _text_of(self, m: MapInfo, text_id: int) -> list[str]:
        """What a person or sign says: plain text, or the first text a bit of code prints."""
        rom, d = self.rom, self.rom.data
        texts = self._texts(m)
        if not 1 <= text_id <= len(texts):
            return []
        o = texts[text_id - 1]
        if d[o] in (0x00, 0x17):
            t = text_at(rom, o)
            return [t] if t else []
        if d[o] == 0x08:  # text_asm: the first ld hl, text it prints
            for i in range(o + 1, o + 24):
                if d[i] == 0x21:
                    t_at = rom.offset(m.bank, rom.u16(i + 1))
                    if d[t_at] in (0x00, 0x17):
                        t = text_at(rom, t_at)
                        if t:
                            return [t]
        return []

    def _trainer_header(self, m: MapInfo, text_id: int) -> int | None:
        """A trainer's text runs `ld hl, header / call TalkToTrainer`: the header's file offset."""
        rom, d = self.rom, self.rom.data
        texts = self._texts(m)
        if not 1 <= text_id <= len(texts):
            return None
        o = texts[text_id - 1]
        talk = rom.addr("TalkToTrainer")
        if d[o] == 0x08 and d[o + 1] == 0x21 and d[o + 4] == 0xCD and rom.u16(o + 5) == talk:
            return rom.offset(m.bank, rom.u16(o + 2))
        return None

    def party(self, cls: int, n: int) -> list[dict]:
        """Trainer class cls's n-th party: `level, species..., 0`, or `$FF, level, species, ..., 0`."""
        rom, d = self.rom, self.rom.data
        o = rom.ptr(rom.layout["TrainerDataPointers"][0], rom.at("TrainerDataPointers") + 2 * (cls - 1))
        for _ in range(n - 1):
            while d[o] != 0:
                o += 1
            o += 1
        out = []
        if d[o] == 0xFF:
            o += 1
            while d[o]:
                out.append((d[o], d[o + 1]))
                o += 2
        else:
            level = d[o]
            o += 1
            while d[o]:
                out.append((level, d[o]))
                o += 1
        return [{"species": self.dex_of.get(sp, 0), "name": self.species_names.get(self.dex_of.get(sp, 0), "?"),
                 "level": lv} for lv, sp in out]

    def money(self, cls: int) -> int:
        o = self.rom.at("TrainerPicAndMoneyPointers") + 5 * (cls - 1) + 2
        b = self.rom.data[o:o + 3]
        return int("".join(f"{x:02x}" for x in b))

    def _trainer(self, cls: int, n: int) -> dict:
        name = self.class_names[cls - 1] if 0 < cls <= len(self.class_names) else ""
        party = self.party(cls, n)
        return {"trainerId": cls * 256 + n, "class": name, "name": "(your rival)" if "Rival" in name else "",
                "pic": cls, "double": False, "items": [], "party": party,
                "money": self.money(cls) * (party[-1]["level"] if party else 0), "intro": "", "defeat": ""}

    def _gfx(self, m: MapInfo, sprite: int) -> int:
        """A sprite number with the map's palette on top: sprites take the colours of where they are."""
        return sprite | palette_of(m, self.drawing.outside.get(m.key)) << 8

    def _looks(self, p: dict) -> tuple[str, list[str]]:
        if p["movement"] == WALK:
            looks = WALK_LOOKS.get(p["facing"], ["down"])
            return looks[0], looks
        facing = FACINGS.get(p["facing"], "down")
        return facing, [facing]

    def _people(self, m: MapInfo):
        rom, d = self.rom, self.rom.data
        trainers, items, npcs, signs, events = [], [], [], [], []
        for i, p in enumerate(m.people):
            facing, looks = self._looks(p)
            spot = {"x": p["x"], "y": p["y"]}
            if p["kind"] == "trainer" and p["trainerClass"] < OPP_ID_OFFSET:  # a Pokémon to battle once
                sp = self.dex_of.get(p["trainerClass"], 0)
                if sp:
                    events.append({"kind": "wild", "mons": [{"species": sp, "name": self.species_names.get(sp, ""),
                                                             "level": p["trainerId"]}],
                                   **spot, "gfx": self._gfx(m, p["sprite"]), "facing": facing, "obj": i})
                continue
            if p["kind"] == "trainer":
                cls, n = p["trainerClass"] - OPP_ID_OFFSET, p["trainerId"]
                t = self._trainer(cls, n)
                h = self._trainer_header(m, p["text"])
                sight = 0
                if h is not None:
                    sight = d[h + 1] >> 4
                    t["intro"] = text_at(rom, rom.offset(m.bank, rom.u16(h + 4)))
                    t["defeat"] = text_at(rom, rom.offset(m.bank, rom.u16(h + 8)))
                    t["after"] = text_at(rom, rom.offset(m.bank, rom.u16(h + 6)))
                else:  # a gym leader: what they say when you talk to them
                    said = self._text_of(m, p["text"])
                    t["intro"] = said[0] if said else ""
                t.update(**spot, gfx=self._gfx(m, p["sprite"]), facing=facing, looks=looks, sight=sight,
                         reach={f: sight for f in looks}, obj=i)
                trainers.append(t)
            elif p["kind"] == "item":
                items.append({"item": p["item"], "name": self.item_names.get(p["item"], f"Item {p['item']}"), "qty": 1,
                              "hidden": False, "desc": "", **spot, "flag": None})
            else:
                npcs.append({**spot, "gfx": self._gfx(m, p["sprite"]), "facing": facing,
                             "texts": self._text_of(m, p["text"]), "hidden": False, "obj": i})
        for s in m.signs:
            signs.append({"x": s["x"], "y": s["y"], "texts": self._text_of(m, s["text"])})
        if trainers:
            self.trainers_by_map[m.key] = trainers
        if items:
            self.items_by_map[m.key] = items
        if npcs or signs:
            self.npcs_by_map[m.key] = {"npcs": npcs, "signs": signs, "obstacles": []}
        if events:
            self.events_by_map[m.key] = events

    def _hidden_items(self):
        """HiddenEventMaps (map ids, -1 ends), then a pointer for each to its events: y, x, an
        argument and the function to run (bank, address). HiddenItems gives the argument's item;
        HiddenCoins the coins above COIN."""
        rom, d = self.rom, self.rom.data
        bank = rom.layout["HiddenEventMaps"][0]
        o, lists = rom.at("HiddenEventMaps"), []
        if rom.layout.get("HiddenEventMapsWithPointers"):  # Yellow: map id and pointer together
            while d[o] != 0xFF:
                lists.append((d[o], rom.ptr(bank, o + 1)))
                o += 3
        else:  # Red and Blue: the map ids, then a pointer for each
            ids = []
            while d[o] != 0xFF:
                ids.append(d[o])
                o += 1
            lists = [(map_id, rom.ptr(bank, o + 1 + 2 * k)) for k, map_id in enumerate(ids)]
        item_fn, coin_fn = rom.layout["HiddenItems"], rom.layout["HiddenCoins"]
        coin = next((i for i, n in self.item_names.items() if n == "Coin"), None)
        for map_id, e in lists:
            m = self.maps.get(str(map_id))
            if m is None:
                continue
            while d[e] != 0xFF:
                y, x, arg, fb, fa = d[e], d[e + 1], d[e + 2], d[e + 3], rom.u16(e + 4)
                if (fb, fa) == item_fn:
                    self.items_by_map.setdefault(m.key, []).append({
                        "item": arg, "name": self.item_names.get(arg, f"Item {arg}"), "qty": 1, "hidden": True,
                        "desc": "", "x": x, "y": y, "flag": None})
                elif (fb, fa) == coin_fn and coin is not None:
                    self.items_by_map.setdefault(m.key, []).append({
                        "item": coin, "name": "Coins", "qty": arg - coin, "hidden": True, "desc": "",
                        "x": x, "y": y, "flag": None})
                e += 6

    # ----- map scripts: who battles you or gives you a Pokémon -----
    def _code_regions(self) -> dict[str, tuple[int, int]]:
        """Each map's script and texts, from its script up to the next thing of another map in
        the same bank (scripts/*.asm hold the script, the text pointers, trainer headers, texts)."""
        rom = self.rom
        starts: dict[int, set] = {}
        mine: dict[str, list[int]] = {}
        for m in self.maps.values():
            own = [m.script, m.texts]
            mine[m.key] = own
            for o in own + [m.header, m.objects]:
                starts.setdefault(o // 0x4000, set()).add(o)
        out = {}
        for key, own in mine.items():
            lo, hi = min(own), max(own)
            later = [s for s in starts[lo // 0x4000] if s > hi and s not in own]
            end = min(later) if later else hi + 0x800
            out[key] = (lo, min(end, hi + 0x1000, (lo // 0x4000 + 1) * 0x4000))
        return out

    def _scripts(self, m: MapInfo):
        rom, d = self.rom, self.rom.data
        lo, hi = self._regions[m.key]
        opp, lvl, btype = rom.addr("wCurOpponent"), rom.addr("wCurEnemyLevel"), rom.addr("wBattleType")
        writes = lambda i, addr: d[i] == 0x3E and d[i + 2] == 0xEA and rom.u16(i + 3) == addr  # ld a, n / ld [addr], a
        battles: list[tuple[int, list[int]]] = []
        for i in range(lo, hi - 5):
            if writes(i, opp):
                v = d[i + 1]
                if v >= OPP_ID_OFFSET:
                    parties = self._party_numbers(m, i + 5, v - OPP_ID_OFFSET)
                    if parties:
                        battles.append((v - OPP_ID_OFFSET, parties))
                else:
                    self._script_mon(m, i, v, lo, hi)
            elif d[i] == 0x01 and d[i + 3] == 0xCD and rom.u16(i + 4) == rom.addr("GivePokemon"):  # lb bc, species, level
                sp, level = self.dex_of.get(d[i + 2], 0), d[i + 1]
                if sp and 1 <= level <= 100:
                    self._attach(m, i, {"kind": "gift", "mons": [{"species": sp, "name": self.species_names.get(sp, ""),
                                                                   "level": level}]})
        if battles:
            self._script_battles(m, battles)

    def far_gifts(self):
        """GivePokemon in code a map's text far-calls (Yellow's Officer Jenny and her Squirtle):
        the call (`ld b, bank / ld hl, address`) is put where it's made from."""
        rom, d = self.rom, self.rom.data
        give = rom.addr("GivePokemon")
        inside = sorted(self._regions.values())
        for i in range(0x4000, len(d) - 6):
            if not (d[i] == 0x01 and d[i + 3] == 0xCD and rom.u16(i + 4) == give):
                continue
            if any(lo <= i < hi for lo, hi in inside):
                continue
            sp, level = self.dex_of.get(d[i + 2], 0), d[i + 1]
            if not sp or not 1 <= level <= 100:
                continue
            bank, addr = i // 0x4000, 0x4000 + i % 0x4000
            # the nearest routine start before it that a map far-calls
            # farcall is `ld b, bank / ld hl, address`, callfar the other way round
            target = lambda k: (rom.u16(k + 3) if d[k] == 0x06 and d[k + 1] == bank and d[k + 2] == 0x21 else
                                rom.u16(k + 1) if d[k] == 0x21 and d[k + 3] == 0x06 and d[k + 4] == bank else None)
            calls = [(addr - t, m, k) for m in self.maps.values() for k in range(*self._regions[m.key])
                     if (t := target(k)) is not None and 0 <= addr - t < 0x100]
            if calls:
                _, m, k = min(calls, key=lambda c: c[0])
                self._attach(m, k, {"kind": "gift", "mons": [{"species": sp, "name": self.species_names.get(sp, ""),
                                                               "level": level}]})

    # ----- trades, Game Corner prizes, fossils, Pokémon you pick from a ball -----
    def _person_at(self, m: MapInfo, at: int) -> int | None:
        """The person whose text a bit of code at file offset at is in."""
        texts = self._all_texts(m)
        before = [o for o in texts if o <= at]
        if not before or at - max(before) > 0x200:
            return None
        ids = {k + 1 for k, o in enumerate(texts) if o == max(before)}  # texts can share their code
        return next((i for i, p in enumerate(m.people) if p["text"] in ids and p["kind"] == "person"), None)

    def _all_texts(self, m: MapInfo) -> list[int]:
        """All the map's texts, also those only its script prints: pointers up to the first that
        isn't into the map's own code."""
        lo, hi = self._regions[m.key]
        out = self._texts(m)
        for k in range(len(out), 64):
            o = self.rom.ptr(m.bank, m.texts + 2 * k)
            if not lo <= o < hi:
                break
            out.append(o)
        return out

    def _npc(self, m: MapInfo, i: int) -> dict | None:
        return next((n for n in self.npcs_by_map.get(m.key, {}).get("npcs", []) if n.get("obj") == i), None)

    def _mon(self, internal: int, level: int, **more) -> dict | None:
        sp = self.dex_of.get(internal, 0)
        if not sp or not 1 <= level <= 100:
            return None
        return {"species": sp, "name": self.species_names.get(sp, ""), "level": level, **more}

    def _extras(self, m: MapInfo):
        rom, d = self.rom, self.rom.data
        lo, hi = self._regions[m.key]
        a = rom.addr
        w16 = lambda i, addr: rom.u16(i) == addr
        gives_at = lambda i: d[i] == 0xCD and w16(i + 1, a("GivePokemon"))
        balls = []  # Pokémon in a ball you pick one of: (person, mon)
        for i in range(lo, hi - 8):
            # ld a, TRADE_FOR_X (xor a for the first) / ld [wWhichTrade], a / predef DoInGameTradeDialogue
            # (or jr to a shared one); wRivalStarterTemp is at the same address, so the call matters
            if d[i] == 0x3E and d[i + 2] == 0xEA and w16(i + 3, a("wWhichTrade")) and self._predef_next(i + 5):
                self._trade(m, i, d[i + 1])
            elif d[i] == 0xAF and d[i + 1] == 0xEA and w16(i + 2, a("wWhichTrade")) and self._predef_next(i + 4):
                self._trade(m, i, 0)
            # the fossil you gave the lab: ld a, [wFossilMon] / ld b, a / ld c, level / call GivePokemon
            elif d[i] == 0xFA and w16(i + 1, a("wFossilMon")) and d[i + 3] == 0x47 and d[i + 4] == 0x0E and gives_at(i + 6):
                self._fossils(m, i, d[i + 5])
            # Hitmonlee or Hitmonchan: ld a, species / call DisplayPokedex, then ld a, [wCurPartySpecies]
            # / ld b, a / ld c, level / call GivePokemon
            elif d[i] == 0x3E and d[i + 2] == 0xCD and w16(i + 3, a("DisplayPokedex")):
                for k in range(i + 5, min(hi - 8, i + 48)):
                    if d[k] == 0xFA and w16(k + 1, a("wCurPartySpecies")) and d[k + 3] == 0x47 and d[k + 4] == 0x0E and gives_at(k + 6):
                        who, mon = self._person_at(m, i), self._mon(d[i + 1], d[k + 5])
                        if who is not None and mon:
                            balls.append((who, mon))
                        break
            # the starters: ld a, species / ld b, its ball (the object), then the choice code adds it
            # to the party at the level it sets (ld a, 5 / ld [wCurEnemyLevel], a ... call AddPartyMon)
            elif d[i] == 0x3E and d[i + 2] == 0x06 and 1 <= d[i + 3] <= len(m.people):
                who = self._person_at(m, i)
                if who == d[i + 3] - 1 and (level := self._party_level(lo, hi)):
                    if mon := self._mon(d[i + 1], level):
                        balls.append((who, mon))
        self._party_gifts(m, lo, hi)
        n = len(balls)
        for who, mon in balls:
            pick = {"when": f"Pick one of the {['two', 'three'][n - 2] if n <= 3 else n}"} if n > 1 else {}
            self._put_event(m, who, {"kind": "gift", "mons": [mon], **pick})
        self._prizes(m)

    def _party_gifts(self, m: MapInfo, lo: int, hi: int):
        """A Pokémon a script adds to your party itself (Yellow's Pikachu from Oak):
        ld a, level / ld [wCurEnemyLevel], a / ld a, species / ... ld [wCurPartySpecies], a / call
        AddPartyMon. A text that's no one's (the lab's script prints it) goes on Oak."""
        rom, d = self.rom, self.rom.data
        a = rom.addr
        for i in range(lo, hi - 3):
            if not (d[i] == 0xCD and rom.u16(i + 1) == a("AddPartyMon")):
                continue
            back = range(max(lo, i - 16), i)
            level = next((d[k + 1] for k in back if d[k] == 0x3E and d[k + 2] == 0xEA and rom.u16(k + 3) == a("wCurEnemyLevel")), None)
            sets = [k for k in back if d[k] == 0xEA and rom.u16(k + 1) == a("wCurPartySpecies")]
            species = next((d[k + 1] for k in reversed(back) if sets and k < sets[0] and d[k] == 0x3E and d[k + 2] == 0xEA
                            and rom.u16(k + 3) != a("wCurEnemyLevel")), None)
            mon = self._mon(species, level) if level and species else None
            if not mon:
                continue
            who = self._person_at(m, i)
            if who is None:
                who = next((k for k, p in enumerate(m.people) if p["sprite"] == SPRITE_OAK and p["kind"] == "person"), None)
            if who is not None:
                self._put_event(m, who, {"kind": "gift", "mons": [mon]})

    def _predef_next(self, o: int) -> bool:
        """`predef X` (ld a, X / call Predef) at o, or a jr straight to one."""
        d = self.rom.data
        if d[o] == 0x18:
            o += 2 + self.rom.s8(o + 1)
        return d[o] == 0x3E and d[o + 2] == 0xCD

    def _party_level(self, lo: int, hi: int) -> int | None:
        rom, d = self.rom, self.rom.data
        for i in range(lo, hi - 5):
            if d[i] == 0x3E and d[i + 2] == 0xEA and rom.u16(i + 3) == rom.addr("wCurEnemyLevel"):
                if any(d[k] == 0xCD and rom.u16(k + 1) == rom.addr("AddPartyMon") for k in range(i + 5, i + 24)):
                    return d[i + 1]
        return None

    def _trade(self, m: MapInfo, at: int, n: int):
        """TradeMons[n]: the species you give, the one you get, the dialogue set and its nickname.
        The game makes its OT "TRAINER" and gives it a random ID and DVs."""
        rom, d = self.rom, self.rom.data
        who = self._person_at(m, at)
        npc = self._npc(m, who) if who is not None else None
        if npc is None or n > 16:
            return
        o = rom.at("TradeMons") + TRADE_SIZE * n
        give, get, dialog = self.dex_of.get(d[o], 0), self.dex_of.get(d[o + 1], 0), d[o + 2]
        if not give or not get or dialog > 2:
            return
        nick = chars(rom, o + 3, 11)
        npc["trade"] = {"species": get, "name": self.species_names.get(get, ""), "request": give,
                        "requestName": self.species_names.get(give, ""), "nickname": nick, "ot": "TRAINER",
                        "otId": None, "ivs": None, "itemName": ""}
        # what they say: the dialogue set's "want to trade" and "thanks" texts, with the names in
        ram = {rom.addr("wInGameTradeGiveMonName"): chars(rom, rom.at("MonsterNames") + 10 * (d[o] - 1), 10),
               rom.addr("wInGameTradeReceiveMonName"): chars(rom, rom.at("MonsterNames") + 10 * (d[o + 1] - 1), 10)}
        bank = rom.layout["InGameTradeTextPointers"][0]
        texts = rom.ptr(bank, rom.at("InGameTradeTextPointers") + 2 * dialog)
        said = [text_at(rom, rom.ptr(bank, texts + 2 * k), ram=ram) for k in (0, 3)]
        npc["texts"] = [t for t in said if t]

    def _fossils(self, m: MapInfo, at: int, level: int):
        """GiveFossilToCinnabarLab: `cp FOSSIL / jr z, .chose` for each but the last, which falls
        through; each branch sets `ld b, species`. The last fossil is the one left of the lab's
        list (FossilsList: three items, 0)."""
        rom, d = self.rom, self.rom.data
        o = rom.at("GiveFossilToCinnabarLab")
        first = next((i for i in range(o, o + 0x80) if d[i] == 0xFE and d[i + 2] == 0x28), None)
        if first is None:
            return
        chose, i = {}, first
        while d[i] == 0xFE and d[i + 2] == 0x28:
            chose[d[i + 1]] = i + 4 + rom.s8(i + 3)  # cp item / jr z, target
            i += 4
        fall = i
        found = []
        for item, t in chose.items():
            if d[t] == 0x06:
                found.append((item, d[t + 1]))
        lo, hi = self._regions[m.key]
        rest = None
        for k in range(lo, hi - 4):
            three = set(d[k:k + 3])
            if d[k + 3] == 0 and set(chose) < three and len(three) == 3:
                rest = (three - set(chose)).pop()
                break
        if d[fall] == 0x06 and rest is not None:
            found.insert(0, (rest, d[fall + 1]))
        mons = [mon for item, sp in found
                if (mon := self._mon(sp, level, needs=self.item_names.get(item, f"Item {item}")))]
        who = self._person_at(m, at)
        if mons and who is not None:
            mons.sort(key=lambda x: x["species"])
            self._put_event(m, who, {"kind": "gift", "mons": mons, "when": "Revives a fossil you bring"})

    def _prizes(self, m: MapInfo):
        """The Game Corner's prize vendors: their text is script_prize_vendor, and which of the three
        menus they show goes by their text id (PrizeDifferentMenuPtrs: names, then prices in BCD).
        Pokémon come at the levels in PrizeMonLevelDictionary; the TM counter's prizes are items."""
        rom, d = self.rom, self.rom.data
        texts = self._texts(m)
        vendor_ids = [k + 1 for k, o in enumerate(texts) if d[o] == TX_SCRIPT_PRIZE_VENDOR]
        if not vendor_ids:
            return
        bank = rom.layout["PrizeDifferentMenuPtrs"][0]
        lv_at = rom.at("PrizeMonLevelDictionary")
        levels = {}
        for k in range(12):
            sp, lv = d[lv_at + 2 * k], d[lv_at + 2 * k + 1]
            if not self.dex_of.get(sp) or not 1 <= lv <= 100:
                break
            levels[sp] = lv
        bcd = lambda o: int(f"{d[o]:02x}{d[o + 1]:02x}")
        for menu, text_id in enumerate(vendor_ids[:3]):
            names_at = rom.ptr(bank, rom.at("PrizeDifferentMenuPtrs") + 4 * menu)
            cost_at = rom.ptr(bank, rom.at("PrizeDifferentMenuPtrs") + 4 * menu + 2)
            prizes = []
            for k in range(3):
                if d[names_at + k] == 0x50:
                    break
                prizes.append((d[names_at + k], bcd(cost_at + 2 * k)))
            # the clerks are drawn into the counter: what you talk to is a sign in front of them
            k = next((k for k, sg in enumerate(m.signs) if sg["text"] == text_id), None)
            sign = self.npcs_by_map.get(m.key, {}).get("signs", [])[k] if k is not None else None
            if sign is None:
                continue
            if all(x in levels for x, _ in prizes):
                mons = [mon for x, coins in prizes if (mon := self._mon(x, levels[x], coins=coins))]
                if mons:
                    self.events_by_map.setdefault(m.key, []).append(
                        {"kind": "prize", "mons": mons, "x": sign["x"], "y": sign["y"], "gfx": None, "facing": "down"})
            else:
                sign["gives"] = [{"item": x, "name": self.item_names.get(x, f"Item {x}"), "qty": 1, "coins": coins}
                                 for x, coins in prizes]

    def _party_numbers(self, m: MapInfo, o: int, cls: int) -> list[int]:
        """Which parties a script loads after setting the trainer class: `ld a, n` into wTrainerNo;
        the rival's by starter (a cp chain of `ld a, n`, a table of starter and number, or
        wRivalStarter + n in Yellow)."""
        rom, d = self.rom, self.rom.data
        tn, rs = rom.addr("wTrainerNo"), rom.addr("wRivalStarter")
        found = []
        for i in range(o, o + 48):
            if d[i] == 0xC9:  # ret
                break
            if d[i] == 0x3E and (d[i + 2] == 0x18 or (d[i + 2] == 0xEA and rom.u16(i + 3) == tn)):
                found.append(d[i + 1])  # ld a, n then jr .done or ld [wTrainerNo], a
            elif d[i] == 0xFA and rom.u16(i + 1) == rs and d[i + 3] == 0xC6 and d[i + 5] == 0xEA and rom.u16(i + 6) == tn:
                found += [d[i + 4] + k for k in (1, 2, 3)]  # ld a, [wRivalStarter] / add n
                for k in (1, 2, 3):  # Yellow: the same value picks his Eevee's evolution later
                    self._rival_value[(cls, d[i + 4] + k)] = k
            elif d[i] == 0x21 and d[i + 3] == 0xCD:  # ld hl, table / call: (starter, number) pairs
                t = rom.offset(m.bank, rom.u16(i + 1))
                found += [d[t + 2 * k + 1] for k in range(3)]
            if found and d[i] == 0xEA and rom.u16(i + 1) == tn:
                break
        return [n for n in dict.fromkeys(found) if 1 <= n <= 64]

    def _script_mon(self, m: MapInfo, i: int, internal: int, lo: int, hi: int):
        """A script battle with one Pokémon (Snorlax): its level, and the person the script hides
        after it (wToggleableObjectIndex); not the catching demonstration or Yellow's Pikachu."""
        rom, d = self.rom, self.rom.data
        sp = self.dex_of.get(internal, 0)
        if not sp:
            return
        near = range(max(lo, i - 24), min(hi - 5, i + 24))
        if any(d[k] == 0xEA and rom.u16(k + 1) == rom.addr("wBattleType") for k in near):
            return
        level = next((d[k + 1] for k in near if d[k] == 0x3E and d[k + 2] == 0xEA
                      and rom.u16(k + 3) == rom.addr("wCurEnemyLevel")), None)
        if not level:
            return
        entry = {"kind": "wild", "mons": [{"species": sp, "name": self.species_names.get(sp, ""), "level": level}]}
        tog = next((d[k + 1] for k in range(i, min(hi - 5, i + 24)) if d[k] == 0x3E and d[k + 2] == 0xEA
                    and rom.u16(k + 3) == rom.addr("wToggleableObjectIndex")), None)
        if tog is not None:
            o = rom.at("ToggleableObjectStates") + 3 * tog
            if d[o] == m.id and 1 <= d[o + 1] <= len(m.people):
                self._put_event(m, d[o + 1] - 1, entry)
                return
        self._attach(m, i, entry)

    def _attach(self, m: MapInfo, at: int, entry: dict):
        """Put what a bit of code does on the person or sign whose text it's in."""
        who = self._person_at(m, at)
        if who is not None:
            self._put_event(m, who, entry)

    def _put_event(self, m: MapInfo, i: int, entry: dict):
        p = m.people[i]
        found = self.events_by_map.setdefault(m.key, [])
        if any(e.get("obj") == i for e in found):
            return
        facing, _ = self._looks(p)
        found.append({**entry, "x": p["x"], "y": p["y"], "gfx": self._gfx(m, p["sprite"]), "facing": facing, "obj": i})
        people = self.npcs_by_map.get(m.key)
        if people:  # drawn by the special-Pokémon layer now
            people["npcs"] = [n for n in people["npcs"] if n.get("obj") != i]

    def _script_battles(self, m: MapInfo, battles: list[tuple[int, list[int]]]):
        """Trainers a map script battles you with: the rival (by your starter), Jessie and James.
        Drawn on the person they are; several battles in one place become one with variants."""
        groups: dict[int, list] = {}
        for cls, parties in battles:
            who = self._who(m, cls)
            if who is None:
                continue
            # trainers elsewhere on the map already have their team; the person's own (the rival
            # stands in Oak's Lab as a trainer with his first team) is replaced by all of them
            have = {t["trainerId"] for t in self.trainers_by_map.get(m.key, []) if t.get("obj") != who}
            teams = [t for t in (self._trainer(cls, n) for n in parties) if t["party"] and t["trainerId"] not in have]
            if teams and not any(t["trainerId"] in {x["trainerId"] for b in groups.get(who, []) for x in b} for t in teams):
                groups.setdefault(who, []).append(teams)
        for who, battle_list in groups.items():
            p = m.people[who]
            variants = []
            for k, teams in enumerate(battle_list):
                labels = self._labels(teams)
                first = f"Battle {k + 1}" if len(battle_list) > 1 else ""
                for t, label in zip(teams, labels):
                    variants.append({**t, "label": " · ".join(x for x in (first, label) if x) or "Battle"})
            facing, looks = self._looks(p)
            entry = {**variants[0], "x": p["x"], "y": p["y"], "gfx": self._gfx(m, p["sprite"]), "facing": facing,
                     "looks": [facing], "sight": 0, "reach": {}, "scripted": True, "obj": who}
            entry.pop("label", None)
            if len(variants) > 1:
                entry["variants"] = variants
            own = next((t for t in self.trainers_by_map.get(m.key, []) if t.get("obj") == who), None)
            if own is not None:  # keep what they say
                entry.update(intro=own["intro"], defeat=own["defeat"])
            self.trainers_by_map[m.key] = [t for t in self.trainers_by_map.get(m.key, []) if t.get("obj") != who] + [entry]
            people = self.npcs_by_map.get(m.key)
            if people:
                people["npcs"] = [n for n in people["npcs"] if n.get("obj") != who]

    def _label_by_evolution(self):
        """Yellow's rival before his Eevee evolves: "If his Eevee becomes Jolteon", from the team
        the same wRivalStarter value gives him later."""
        becomes = {}
        for (cls, n), v in self._rival_value.items():
            for mon in self.party(cls, n):
                if mon["species"] in EEVEELUTIONS:
                    becomes[v] = mon["name"]
        for lst in self.trainers_by_map.values():
            for t in lst:
                for var in t.get("variants", []):
                    cls, n = divmod(var["trainerId"], 256)
                    v = self._rival_value.get((cls, n))
                    if v in becomes and var["label"].split(" · ")[-1].startswith("Team"):
                        head = var["label"].split(" · ")[:-1]
                        var["label"] = " · ".join(head + [f"If his Eevee becomes {becomes[v]}"])

    def _who(self, m: MapInfo, cls: int) -> int | None:
        """The person a script battle is with: the rival's sprite for the rival, else the plain
        person whose sprite is the rarest in the game (Jessie, James)."""
        plain = [(i, p) for i, p in enumerate(m.people) if p["kind"] == "person"]
        if "Rival" in self.class_names[cls - 1]:
            return next((i for i, p in enumerate(m.people) if p["sprite"] == SPRITE_BLUE and p["kind"] != "item"), None)
        if not plain:
            return None
        return min(plain, key=lambda ip: (len(self._sprite_maps.get(ip[1]["sprite"], ())), ip[0]))[0]

    def _labels(self, teams: list[dict]) -> list[str]:
        """"If you chose Charmander" when the rival's starter differs (he takes the one strong against
        yours); "With Jolteon" for Yellow's rival's Eevee; else the order."""
        if len(teams) == 1:
            return [""]
        out = []
        for t in teams:
            label = None
            for mon in t["party"]:
                for fam, yours in STARTER_COUNTERS.items():
                    if mon["species"] in fam:
                        label = f"If you chose {self.species_names.get(yours, '')}"
                if mon["species"] in EEVEELUTIONS:
                    label = f"With {mon['name']}"
            out.append(label)
        if all(out) and len(set(out)) == len(out):
            return out
        return [f"Team {k + 1}" for k in range(len(teams))]

    # ----- pictures -----
    def colours(self, pal: int) -> np.ndarray:
        """Palette pal's four colours (Game Boy Color ones in Yellow, Super Game Boy ones else)."""
        from gb1.maps import _rgb
        table = "CGBBasePalettes" if "CGBBasePalettes" in self.rom.layout else "SuperPalettes"
        o = self.rom.at(table) + 8 * pal
        return np.array([_rgb(self.rom.u16(o + 2 * k)) for k in range(4)], dtype=np.uint8)

    def _pic(self, o: int, pal: int) -> np.ndarray:
        px = in_box(uncompress(self.rom.data, o)[0])
        rgba = np.zeros((56, 56, 4), dtype=np.uint8)
        rgba[:, :, :3] = self.colours(pal)[px]
        rgba[:, :, 3] = 255
        rgba[outside(px == 0), 3] = 0  # white is the background only where it reaches the edge
        return rgba

    def mon_pic(self, species: int) -> np.ndarray | None:
        """A Pokémon's front picture, 56×56, in its colours (MonsterPalettes)."""
        rom, d = self.rom, self.rom.data
        internal = self.internal_of.get(species)
        if internal is None:
            return None
        if species == 151 and "MewBaseStats" in rom.layout:
            base = rom.at("MewBaseStats")
        else:
            base = rom.at("BaseStats") + 28 * (species - 1)
        if d[base] != species:
            return None
        bank = (1 if internal == MEW and "MewBaseStats" in rom.layout else 0x0B if internal == FOSSIL_KABUTOPS
                else 0x09 if internal <= TANGELA else 0x0A if internal <= MOLTRES else 0x0B if internal <= BEEDRILL + 1
                else 0x0C if internal <= STARMIE else 0x0D)
        return self._pic(rom.ptr(bank, base + 11), d[rom.at("MonsterPalettes") + species])

    def pic_rgba(self, cls: int) -> np.ndarray | None:
        """A trainer class's picture, 56×56, in the colours trainers get in battle (MonsterPalettes' first)."""
        rom = self.rom
        if not 1 <= cls <= len(self.class_names):
            return None
        o = rom.ptr(rom.layout["TrainerPics"][0], rom.at("TrainerPicAndMoneyPointers") + 5 * (cls - 1))
        return self._pic(o, rom.data[rom.at("MonsterPalettes")])

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """The front picture, cut to the Pokémon and fitted in 32×32 (16×16 for one frame); two
        frames are the GBA sheet layout, 32×64, the second a step up like a menu icon's hop."""
        from PIL import Image
        pic = self.mon_pic(species)
        if pic is None:
            return None
        ys, xs = np.nonzero(pic[:, :, 3])
        crop = pic[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
        size = 32 if frames == 2 else 16
        h, w = crop.shape[:2]
        k = (size - 2) / max(h, w)
        img = Image.fromarray(crop, "RGBA").resize((max(1, round(w * k)), max(1, round(h * k))), Image.LANCZOS)
        a = np.array(img)
        a[:, :, 3] = np.where(a[:, :, 3] >= 128, 255, 0)
        out = np.zeros((size, size, 4), dtype=np.uint8)
        y0, x0 = size - 1 - a.shape[0], (size - a.shape[1]) // 2
        out[y0:y0 + a.shape[0], x0:x0 + a.shape[1]] = a
        if frames == 1:
            return out
        hop = np.zeros_like(out)
        hop[:-1] = out[1:]
        return np.vstack([out, hop])

    # ----- sprites -----
    def _sprite_entry(self, sprite: int) -> tuple[int, int, int] | None:
        """(bank, address, size in bytes) of an overworld sprite (SpriteSheetPointerTable)."""
        rom, d = self.rom, self.rom.data
        o = rom.at("SpriteSheetPointerTable") + 4 * (sprite - 1)
        if not 1 <= sprite or d[o + 2] not in (0x40, 0xC0) or not 1 <= d[o + 3] < len(d) // 0x4000:
            return None
        return d[o + 3], rom.u16(o), d[o + 2]

    def sprite_frames(self, sprite: int) -> list[np.ndarray] | None:
        """Standing down, up, left; then walking down, up, left where the sprite has them."""
        e = self._sprite_entry(sprite)
        if e is None:
            return None
        bank, addr, size = e
        o = self.rom.offset(bank, addr)
        walking = size == 0xC0 and (bank, addr + 0xC0) not in self._sprite_starts
        tiles = decode_tiles(self.rom.data[o:o + size * (2 if walking else 1)])
        frames = []
        for f in range(len(tiles) // 4):
            img = np.zeros((16, 16), dtype=np.uint8)
            for i in range(4):
                img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
            frames.append(img)
        return frames

    def _sprite_palette(self, gfx: int) -> np.ndarray:
        cols = self.colours(gfx >> 8)
        out = np.zeros((4, 4), dtype=np.uint8)
        for c in range(1, 4):
            out[c, :3], out[c, 3] = cols[OBP0[c]], 255
        return out

    def sprite_rgba(self, gfx: int, facing: str = "down") -> np.ndarray | None:
        frames = self.sprite_frames(gfx & 0xFF)
        if not frames:
            return None
        img = frames[min({"down": 0, "up": 1, "left": 2, "right": 2}.get(facing, 0), len(frames) - 1)]
        if facing == "right" and len(frames) > 1:
            img = img[:, ::-1]
        return self._sprite_palette(gfx)[img]

    def sprite_sheet(self, gfx: int) -> np.ndarray | None:
        """Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step."""
        frames = self.sprite_frames(gfx & 0xFF)
        if not frames:
            return None
        f = lambda i: frames[i] if i < len(frames) else frames[min(i - 3, len(frames) - 1)] if i >= 3 else frames[min(i, len(frames) - 1)]
        rows = [[f(0), f(3), f(3)[:, ::-1]], [f(1), f(4), f(4)[:, ::-1]], [f(2), f(5), f(2)]]
        rows.append([x[:, ::-1] for x in rows[2]])
        return self._sprite_palette(gfx)[np.vstack([np.hstack(r) for r in rows])]
