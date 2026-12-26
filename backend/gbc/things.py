"""What's on Gold and Silver's maps: wild Pokémon (by time of day, surfing, fishing), trainers and
their parties, items on the ground and hidden, people and signs, with their sprites and the
Pokémon menu icons."""
from __future__ import annotations

from collections import Counter

import re

import numpy as np

from gbc.maps import CAVE, DUNGEON, FIRST_UNSET_SPRITE, INDOOR, MapInfo, hidden_at_start, read_events, variable_sprites
from gbc.rom import GbcRom

COLL_WALL, COLL_CUT_TREE, COLL_LONG_GRASS, COLL_HEADBUTT_TREE, COLL_TALL_GRASS = 0x07, 0x12, 0x14, 0x15, 0x18
COLL_WATER, COLL_WHIRLPOOL, COLL_BUOY, COLL_WATERFALL = 0x29, 0x24, 0x27, 0x33
BLOCKING = {COLL_WALL, COLL_CUT_TREE, COLL_HEADBUTT_TREE, COLL_BUOY, COLL_WATERFALL, COLL_WHIRLPOOL}
GRASS_ODDS = [30, 30, 20, 10, 5, 4, 1]
WATER_ODDS = [60, 30, 10]
TIMES = ["morning", "day", "night"]
# The rival's starter family -> the starter you picked (his is strong against yours)
STARTER_COUNTERS = {(152, 153, 154): 155, (155, 156, 157): 158, (158, 159, 160): 152}
SHINY_SPRITE = 0x100
SMASHABLE_ROCK = 0x18
# Big 32×32 sprites (pokegold's data/sprites/facings.asm): (y, x, flip, tile) for each 8×8 piece.
# Snorlax and the Lapras doll are a left half and its mirror; the Onix doll has its own layout.
_SYM = [(y, x, False, (y // 8) * 2 + x // 8) for y in (0, 8, 16, 24) for x in (0, 8)]
BIG_SYMMETRIC = _SYM + [(y, 24 - x, True, t) for y, x, _f, t in _SYM]
BIG_ASYMMETRIC = [(0, 0, False, 0), (0, 8, False, 1), (8, 0, False, 4), (8, 8, False, 5), (16, 8, False, 7),
                  (24, 8, False, 0xA), (0, 24, False, 3), (0, 16, False, 2), (8, 24, True, 2), (8, 16, False, 6),
                  (16, 24, False, 9), (16, 16, False, 8), (24, 24, True, 4), (24, 16, False, 0xB)]
BIG_SPRITES = {0x33: BIG_SYMMETRIC, 0x47: BIG_SYMMETRIC, 0x50: BIG_ASYMMETRIC}  # Snorlax, Lapras doll, Onix doll  # a person's movement: a rock Rock Smash breaks  # a sprite number + this: the same Pokémon in its shiny colours (the Red Gyarados)
OBJ_SCRIPT, OBJ_ITEMBALL, OBJ_TRAINER = 0, 1, 2
# A swarm call: getmonname STRING_BUFFER_4, mon; getstring STRING_BUFFER_5, place; then `swarm map` or
# `setval n` + `special ActivateFishingSwarm`. The caller's gettrainername STRING_BUFFER_3 comes before.
SWARM_CALL = re.compile(rb"\x40(.)\x01\x44..\x02(?:\x9e(..)|\x15([\x01\x02])\x0f)", re.S)
GETTRAINERNAME = 0x43
# wFishingSwarmFlag -> (the fish group it changes, the one fished there instead): Qwilfish, Remoraid
FISH_SWARMS = {1: (11, 6), 2: (12, 7)}
BG_READ, BG_ITEM = 0, 7
FACING = {6: "down", 7: "up", 8: "left", 9: "right", 5: "left"}  # movement -> the way it faces
SPINNING = {3, 10}  # looks every way
WALKING_SPRITE, STANDING_SPRITE, STILL_SPRITE = 1, 2, 3
# Text control codes, as plain text
TEXT = {0x4F: "\n", 0x51: "\n\n", 0x55: "\n", 0x52: "PLAYER", 0x53: "RIVAL", 0x54: "POKé", 0x56: "……", 0x5B: "PC",
        0x5C: "TM", 0x5D: "TRAINER", 0x5E: "ROCKET", 0x5F: ".", 0x4A: "Pk Mn", 0x49: "POKéMON"}


def names_list(rom: GbcRom, at: int, count: int) -> list[str]:
    """A list of names, each ended by "@", one after the other."""
    out, o = [], at
    for _ in range(count):
        end = rom.data.index(0x50, o)
        out.append(rom.text(o, end - o + 1))
        o = end + 1
    return out


def text_at(rom: GbcRom, o: int, limit: int = 600) -> str:
    """A text script as plain text: its first text command, up to its end. A word broken over
    two lines ("ex-" / "pecting") is joined again."""
    d = rom.data
    if d[o] == 0x00:  # text_start
        o += 1
    out = []
    for b in d[o:o + limit]:
        if b in (0x50, 0x57, 0x58):  # end, done, prompt
            break
        if b in (0x4F, 0x55) and out and out[-1] == "-" and len(out) > 1 and out[-2].isalpha():
            out.pop()  # a hyphenated line break
            continue
        out.append(TEXT[b] if b in TEXT else _char(b))
    return " ".join("".join(out).replace("\n\n", "\x00").replace("\n", " ").split()).replace("\x00", "\n")


def _char(b: int) -> str:
    from gbc.rom import CHARS
    return CHARS.get(b, "")


def nice_name(s: str) -> str:
    """"BUG CATCHER" -> "Bug Catcher"; "POTION" -> "Potion"; "HO-OH" -> "Ho-Oh"; "MR.MIME" -> "Mr. Mime"."""
    keep = {"TM", "HM", "PP", "HP", "S.S.", "PC"}
    words = []
    for w in s.replace("POKé", "Poké").split(" "):
        if w in keep or (w[:2] in ("TM", "HM") and w[2:].isdigit()):
            words.append(w)
            continue
        w = re.sub(r"\.(?=[A-Za-z])", ". ", w.capitalize())
        words.append(re.sub(r"(?<=[-.] )[a-z]|(?<=-)[a-z]", lambda c: c.group().upper(), w))
    return " ".join(words).replace("S. S. ", "S.S. ")


class GbcThings:
    def __init__(self, rom: GbcRom, maps: dict[str, MapInfo], drawing):
        self.rom, self.maps, self.drawing = rom, maps, drawing
        self._grids: dict[str, tuple] = {}
        self.species_names = {i + 1: nice_name(n) for i, n in enumerate(
            [rom.text(rom.at("PokemonNames") + 10 * i, 10) for i in range(251)])}
        self.item_names = {i + 1: nice_name(n) for i, n in enumerate(names_list(rom, rom.at("ItemNames"), 255))}
        self.class_names = [nice_name(n) for n in names_list(rom, rom.at("TrainerClassNames"), 66)]
        self.move_names = [nice_name(n) for n in names_list(rom, rom.at("MoveNames"), 251)]
        self.events = {k: read_events(rom, m) for k, m in maps.items()}
        self.by_map = self._wild()
        self.trainers_by_map, self.items_by_map, self.npcs_by_map = {}, {}, {}
        for k, m in maps.items():
            self._people(m)
        self._swarms()

    # ----- wild Pokémon -----
    def _grass(self, at: int, label_of) -> dict[str, list]:
        rom, d, o, out = self.rom, self.rom.data, at, {}
        while d[o] != 0xFF:
            key = f"{d[o]}.{d[o + 1]}"
            rates = d[o + 2:o + 5]
            slots = [(d[o + 5 + 2 * i], d[o + 6 + 2 * i]) for i in range(21)]
            tables = []
            for t in range(3):
                tables.append((rates[t], slots[t * 7:(t + 1) * 7]))
            out.setdefault(key, []).extend(self._land_methods(key, tables, label_of(key)))
            o += 5 + 42
        return out

    def _land_methods(self, key: str, tables, label: str) -> list[dict]:
        """One table per time of day, merged where they're the same; the daytime one first (it's the
        one drawn on the map)."""
        groups: list[tuple] = []  # (table, [times])
        for t in (1, 0, 2):
            same = next((g for g in groups if g[0] == tables[t]), None)
            if same:
                same[1].append(t)
            else:
                groups.append((tables[t], [t]))
        out = []
        for (rate, slots), times in groups:
            when = "" if len(times) == 3 else " (" + ", ".join(TIMES[t] for t in sorted(times)) + ")"
            out.append({"method": "land", "label": label + when, "rate": rate, "mons": self._mons(slots, GRASS_ODDS)})
        return out

    def _mons(self, slots, odds) -> list[dict]:
        mons: dict[int, dict] = {}
        for (level, sp), pct in zip(slots, odds):
            m = mons.setdefault(sp, {"species": sp, "name": self.species_names.get(sp, f"#{sp}"), "min": level,
                                     "max": level, "chance": 0, "slots": []})
            m["min"], m["max"] = min(m["min"], level), max(m["max"], level)
            m["chance"] += pct
            m["slots"].append([level, level, pct])
        return sorted(mons.values(), key=lambda m: -m["chance"])

    def _water(self, at: int) -> dict[str, list]:
        d, o, out = self.rom.data, at, {}
        while d[o] != 0xFF:
            key = f"{d[o]}.{d[o + 1]}"
            slots = [(d[o + 3 + 2 * i], d[o + 4 + 2 * i]) for i in range(3)]
            out.setdefault(key, []).append({"method": "water", "label": "Surfing", "rate": d[o + 2],
                                            "mons": self._mons(slots, WATER_ODDS)})
            o += 3 + 6
        return out

    def _fishing(self, group: int) -> list[dict]:
        rom, d = self.rom, self.rom.data
        bank = rom.layout["FishGroups"][0]
        g = rom.at("FishGroups") + 7 * (group - 1)
        time_groups = rom.at("TimeFishGroups")
        out = []
        for r, label in enumerate(("Old Rod", "Good Rod", "Super Rod")):
            o, prev, mons = rom.offset(bank, rom.u16(g + 1 + 2 * r)), 0, {}
            while True:
                cum, sp, level = d[o], d[o + 1], d[o + 2]
                pct = (cum - prev) * 100 / 255
                if sp == 0:  # a time group: one Pokémon by day, another at night
                    tg = time_groups + 4 * level
                    picks = [(d[tg], d[tg + 1], "day"), (d[tg + 2], d[tg + 3], "night")]
                else:
                    picks = [(sp, level, "")]
                for s, lv, when in picks:
                    m = mons.setdefault((s, when), {"species": s, "name": self.species_names.get(s, f"#{s}")
                                                    + (f" ({when})" if when else ""), "min": lv, "max": lv,
                                                    "chance": 0})
                    m["min"], m["max"] = min(m["min"], lv), max(m["max"], lv)
                    m["chance"] = round(m["chance"] + pct, 1)  # a time group: one by day, the other at night
                prev = cum
                o += 3
                if cum >= 0xFF:
                    break
            out.append({"method": ("old_rod", "good_rod", "super_rod")[r], "label": label, "rate": 0,
                        "mons": sorted(mons.values(), key=lambda m: -m["chance"])})
        return out

    def _wild(self) -> dict[str, dict]:
        label = lambda key: "Cave" if self.maps.get(key) and self.maps[key].environment in (CAVE, DUNGEON, INDOOR) else "Grass"
        by: dict[str, list] = {}
        for name in ("JohtoGrassWildMons", "KantoGrassWildMons"):
            for k, v in self._grass(self.rom.at(name), label).items():
                by.setdefault(k, []).extend(v)
        for name in ("JohtoWaterWildMons", "KantoWaterWildMons"):
            for k, v in self._water(self.rom.at(name)).items():
                by.setdefault(k, []).extend(v)
        for k, v in self._trees().items():
            by.setdefault(k, []).extend(v)
        for k, m in self.maps.items():  # fishing wherever there's water to fish in
            if m.fish_group and (k in by and any(x["method"] == "water" for x in by[k]) or self._has_water(m)):
                by.setdefault(k, []).extend(self._fishing(m.fish_group))
        return {k: {"methods": v} for k, v in by.items()}

    def trainer_label(self, group: int, tid: int) -> str:
        """"Falkner", "Black Belt Kiyo": the class, then the name unless it's the same."""
        cls = self.class_names[group - 1] if 0 < group <= len(self.class_names) else ""
        try:
            name = self._trainer_party(group, tid)["name"]
        except (ValueError, IndexError):
            return cls or "a trainer"
        return cls if name.lower() == cls.lower() else f"{cls} {name}".strip()

    def _swarms(self):
        """Swarms: a trainer whose number you have calls to say a Pokémon is swarming somewhere, and
        until the day ends that place uses another table (SwarmGrassWildMons, SwarmWaterWildMons, or
        a swarm fish group). The calls are found in the phone scripts; a table no call starts isn't
        added."""
        rom, d = self.rom, self.rom.data
        grass = self._grass(rom.at("SwarmGrassWildMons"), lambda key: "Swarm")
        water = self._water(rom.at("SwarmWaterWildMons"))
        for call in SWARM_CALL.finditer(d):
            o, mon = call.start(), d[call.start() + 1]
            starts = [i for i in range(o - 120, o) if d[i] == GETTRAINERNAME and d[i + 3] == 0]
            if not starts:
                continue
            k = starts[-1]
            group, tid = d[k + 1], d[k + 2]
            try:
                who = self._trainer_party(group, tid)["name"]
            except (ValueError, IndexError):
                continue
            cls = self.class_names[group - 1] if 0 < group <= len(self.class_names) else ""
            home = next((key for key, ts in self.trainers_by_map.items()
                         if any(t["class"] == cls and t["name"] == who for t in ts)), None)
            caller = f"{cls} {who}" + (f" ({self.maps[home].name})" if home in self.maps else "")
            note = (f"Only on a day {caller} phones to say {self.species_names.get(mon, '')} are swarming here. "
                    f"Those calls come at random once you've registered the number.")
            if call.group(2):  # grass, caves and water
                key = f"{call.group(2)[0]}.{call.group(2)[1]}"
                tables = grass.get(key, []) + [{**t, "label": "Surfing (swarm)"} for t in water.get(key, [])]
                places = [key]
            else:
                normal, swarm = FISH_SWARMS[call.group(3)[0]]
                tables = [{**t, "label": f"{t['label']} (swarm)"} for t in self._fishing(swarm)]
                places = [key for key, e in self.by_map.items()
                          if self.maps.get(key) and self.maps[key].fish_group == normal
                          and any(t["method"] == "old_rod" for t in e["methods"])]
            for key in places:
                if key in self.maps and tables:
                    self.by_map.setdefault(key, {"methods": []})["methods"].extend(
                        {**t, "note": note, "swarm": True} for t in tables)

    def _tree_table(self, o: int) -> tuple[list[dict], int]:
        """(chance %, species, level) rows up to -1; the mons and where the next table starts."""
        d, mons = self.rom.data, {}
        while d[o] != 0xFF:
            pct, sp, lv = d[o:o + 3]
            m = mons.setdefault(sp, {"species": sp, "name": self.species_names.get(sp, ""), "chance": 0, "min": lv, "max": lv})
            m["chance"] += pct
            m["min"], m["max"] = min(m["min"], lv), max(m["max"], lv)
            o += 3
        return sorted(mons.values(), key=lambda m: -m["chance"]), o + 1

    def _trees(self) -> dict[str, list]:
        """Headbutt trees and Rock Smash rocks (TreeMonMaps, RockMonMaps: map, set; -1 ends). A set
        has a common table and, for trees, a rare one: which trees give the rare one depends on
        the tree's place and your trainer ID. Sets 0 and the last two give nothing."""
        rom, d = self.rom, self.rom.data
        bank, sets = rom.layout["TreeMons"][0], rom.at("TreeMons")
        out: dict[str, list] = {}
        for table, rock in (("TreeMonMaps", False), ("RockMonMaps", True)):
            o = rom.at(table)
            while d[o] != 0xFF:
                key, s = f"{d[o]}.{d[o + 1]}", d[o + 2]
                o += 3
                if not 1 <= s <= 3 or key not in self.maps:
                    continue
                common, nxt = self._tree_table(rom.ptr(bank, sets + 2 * s))
                if rock:
                    out.setdefault(key, []).append({"method": "rock_smash", "label": "Rock Smash", "rate": 40, "mons": common})
                    continue
                rare, _ = self._tree_table(nxt)
                out.setdefault(key, []).extend([
                    {"method": "headbutt", "label": "Headbutt", "rate": 0, "mons": common,
                     "note": "Most trees; some give nothing most of the time"},
                    {"method": "headbutt", "label": "Headbutt (rare trees)", "rate": 0, "mons": rare,
                     "note": "One tree in ten, which ones depends on your trainer ID"}])
        return out

    def _has_water(self, m: MapInfo) -> bool:
        coll, _ = self.grid(m)
        return bool((coll == COLL_WATER).any())

    def grid(self, m: MapInfo) -> tuple[np.ndarray, np.ndarray]:
        """Each step's collision type, and whether you can stand on it."""
        if m.key not in self._grids:
            rom = self.rom
            coll_at = rom.far(rom.at("Tilesets") + 15 * m.tileset + 6)
            blocks = np.frombuffer(m.blocks, dtype=np.uint8).reshape(m.blocks_h, m.blocks_w)
            table = np.frombuffer(rom.data[coll_at:coll_at + 256 * 4], dtype=np.uint8).reshape(256, 2, 2)
            coll = table[blocks].transpose(0, 2, 1, 3).reshape(m.height, m.width)
            walk = ~np.isin(coll, list(BLOCKING)) & (coll < 0x90) & (coll != COLL_WATER)
            self._grids[m.key] = (coll, walk)
        return self._grids[m.key]

    def to_json(self) -> dict:
        species = {}
        for e in self.by_map.values():
            for meth in e["methods"]:
                for mon in meth["mons"]:
                    species[mon["species"]] = self.species_names.get(mon["species"], "")
        return {"maps": self.by_map, "species": species}

    def spawns(self, m: MapInfo) -> list[dict]:
        from gba.data.encounters import Encounters
        e = self.by_map.get(m.key)
        if not e:
            return []
        coll, walk = self.grid(m)
        cave = m.environment in (CAVE, DUNGEON, INDOOR)
        land_mask = walk & (np.ones_like(walk) if cave else np.isin(coll, [COLL_TALL_GRASS, COLL_LONG_GRASS]))
        water_mask = coll == COLL_WATER
        land = [(int(x), int(y)) for y, x in zip(*np.nonzero(land_mask))]
        water = [(int(x), int(y)) for y, x in zip(*np.nonzero(water_mask))]
        ground = np.pad(walk, 1, constant_values=False)
        near = ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:]
        shore = [(int(x), int(y)) for y, x in zip(*np.nonzero(water_mask & near))]
        return Encounters.place_spawns(m.key, e, land, water, shore) + self._tree_spawns(m, e, coll)

    def tile_mask(self, m: MapInfo, group: str) -> np.ndarray | None:
        """Where a kind of encounter happens, a step a pixel, for "Show on map": grass (any floor in
        caves), water, the water you can fish from, headbutt trees, and smashable rocks."""
        coll, walk = self.grid(m)
        if group == "land":
            cave = m.environment in (CAVE, DUNGEON, INDOOR)
            return walk & (np.ones_like(walk) if cave else np.isin(coll, [COLL_TALL_GRASS, COLL_LONG_GRASS]))
        if group in ("water", "fishing"):
            return coll == COLL_WATER
        if group == "headbutt":
            return coll == COLL_HEADBUTT_TREE
        if group == "rock_smash":
            mask = np.zeros_like(walk)
            for p in self.events[m.key]["people"]:
                if p["movement"] == SMASHABLE_ROCK and 0 <= p["y"] < m.height and 0 <= p["x"] < m.width:
                    mask[p["y"], p["x"]] = True
            return mask
        return None

    @staticmethod
    def _tree_spawns(m: MapInfo, e: dict, coll: np.ndarray) -> list[dict]:
        """A few of the common headbutt Pokémon on the map's headbutt trees (one spot a tree: the
        left end of its bottom row)."""
        import random
        from gba.data.encounters import Encounters
        tables = [x for x in e["methods"] if x["method"] == "headbutt"]
        if not tables:
            return []
        tree = coll == COLL_HEADBUTT_TREE
        bottom = tree & ~np.vstack([tree[1:], np.zeros((1, tree.shape[1]), bool)])
        start = bottom & ~np.hstack([np.zeros((tree.shape[0], 1), bool), bottom[:, :-1]])
        cells = [(int(x), int(y)) for y, x in zip(*np.nonzero(start))]
        if not cells:
            return []
        rng = random.Random(f"{m.key}/headbutt")
        n = max(2, min(12, len(cells) // 3))
        # Mostly the common table; a quarter from the rare trees' (Heracross, Pineco)
        picks = [(tables[0], mon) for mon in Encounters._allocate(tables[0]["mons"], n - max(1, n // 4))]
        if len(tables) > 1:
            rare_only = [mon for mon in tables[1]["mons"] if mon["species"] not in {x["species"] for x in tables[0]["mons"]}]
            picks += [(tables[1], mon) for mon in Encounters._allocate(rare_only or tables[1]["mons"], max(1, n // 4))]
        rng.shuffle(picks)
        return [{"x": x, "y": y, "species": mon["species"], "name": mon["name"], "min": mon["min"], "max": mon["max"],
                 "chance": round(mon["chance"], 1), "method": "headbutt", "label": meth["label"]}
                for (x, y), (meth, mon) in zip(Encounters._pick(cells, len(picks), rng), picks)]

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """The menu icon in the Pokémon's own two colours. One frame: 16×16. Two frames: the GBA
        games' sheet layout, 32×64, each frame doubled to fill its 32×32 square like theirs."""
        rom = self.rom
        if not 1 <= species <= 251:
            return None
        icon = rom.data[rom.at("MonMenuIcons") + species - 1]
        o = rom.offset(rom.layout["Icons"][0], rom.u16(rom.at("IconPointers") + 2 * icon))
        tiles = decode_tiles(rom.data[o:o + 8 * 16])
        img = np.zeros((32, 16), dtype=np.uint8)
        for i in range(8):
            img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[i]
        pal = self.mon_palette(species)[img]
        if frames == 1:
            return pal[:16]
        return pal.repeat(2, axis=0).repeat(2, axis=1)

    def mon_palette(self, species: int, shiny: bool = False) -> np.ndarray:
        """Clear, the Pokémon's light and dark colour (as on its picture), and black."""
        rom = self.rom
        p = rom.at("PokemonPalettes") + species * 8 + (4 if shiny else 0)
        out = [(0, 0, 0, 0)]
        for v in (rom.u16(p), rom.u16(p + 2)):
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out.append(((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 255))
        return np.array(out + [(16, 16, 24, 255)], dtype=np.uint8)

    # ----- people, trainers and items -----
    def _trainer_party(self, group: int, tid: int) -> dict:
        rom, d = self.rom, self.rom.data
        bank = rom.layout["TrainerGroups"][0]
        o = rom.offset(bank, rom.u16(rom.at("TrainerGroups") + 2 * (group - 1)))
        for _ in range(tid - 1):  # skip the trainers before it
            o = d.index(0x50, o) + 1
            kind = d[o]
            o += 1
            size = 2 + (1 if kind & 2 else 0) + (4 if kind & 1 else 0)
            while d[o] != 0xFF:
                o += size
            o += 1
        name = rom.text(o, 12)
        o = d.index(0x50, o) + 1
        kind = d[o]
        o += 1
        party = []
        while d[o] != 0xFF:
            level, sp = d[o], d[o + 1]
            mon = {"species": sp, "name": self.species_names.get(sp, f"#{sp}"), "level": level}
            p = o + 2
            if kind & 2:
                mon["item"] = self.item_names.get(d[p], "")
                p += 1
            if kind & 1:
                mon["moves"] = [self.move_names[m - 1] for m in d[p:p + 4] if m]
                p += 4
            party.append(mon)
            o = p
        return {"name": nice_name(name), "party": party}

    def _people(self, m: MapInfo):
        rom, d = self.rom, self.rom.data
        ev = self.events[m.key]
        trainers, items, npcs, signs = [], [], [], []
        for p in ev["people"]:
            facing = FACING.get(p["movement"], "down")
            looks = ["down", "up", "left", "right"] if p["movement"] in SPINNING else [facing]
            if p["type"] == OBJ_TRAINER:
                o = p["script"]
                group, tid = d[o + 2], d[o + 3]
                try:
                    info = self._trainer_party(group, tid)
                except (ValueError, IndexError):
                    continue
                cls = self.class_names[group - 1] if 0 < group <= len(self.class_names) else ""
                seen = rom.offset(m.scripts_bank, rom.u16(o + 4))
                win = rom.offset(m.scripts_bank, rom.u16(o + 6))
                trainers.append({"trainerId": group * 256 + tid, "class": cls, "name": info["name"], "pic": group,
                                 "double": False, "items": [], "party": info["party"],
                                 "intro": text_at(rom, seen), "defeat": text_at(rom, win),
                                 "x": p["x"], "y": p["y"], "gfx": p["sprite"], "facing": facing, "looks": looks,
                                 "sight": p["sight"], "reach": {f: p["sight"] for f in looks}})
            elif p["type"] == OBJ_ITEMBALL:
                item, qty = d[p["script"]], d[p["script"] + 1]
                items.append({"item": item, "name": self.item_names.get(item, f"Item {item}"), "qty": qty or 1,
                              "hidden": False, "desc": "", "x": p["x"], "y": p["y"], "flag": p["flag"]})
            elif p["sprite"] < FIRST_UNSET_SPRITE:  # the Day Care's Pokémon and your decorations aren't there yet
                npcs.append({"x": p["x"], "y": p["y"], "gfx": p["sprite"], "facing": facing,
                             "texts": self._script_texts(m, p["script"]), "hidden": False})
        for s in ev["signs"]:
            if s["kind"] == BG_ITEM:
                o = s["script"]
                flag, item = rom.u16(o), d[o + 2]
                items.append({"item": item, "name": self.item_names.get(item, f"Item {item}"), "qty": 1,
                              "hidden": True, "desc": "", "x": s["x"], "y": s["y"], "flag": flag})
            elif s["kind"] <= 4:
                signs.append({"x": s["x"], "y": s["y"], "texts": self._script_texts(m, s["script"])})
        if trainers:
            self.trainers_by_map[m.key] = trainers
        if items:
            self.items_by_map[m.key] = items
        if npcs or signs:
            self.npcs_by_map[m.key] = {"npcs": npcs, "signs": signs, "obstacles": []}

    def add_script_trainers(self, script_trainers: dict[str, list]):
        """People who battle from their script (gym leaders, the Elite Four, Red, the rival):
        their team, what they say first and when they lose. A script that can load several teams
        (the rival by your starter, rematches over the phone) gives them all as variants. They
        stop being plain people."""
        for key, found in script_trainers.items():
            spots = set()
            have = {t["trainerId"] for t in self.trainers_by_map.get(key, [])}
            for p, walked in found:
                teams = [t for t in self._script_teams(walked) if t["trainerId"] not in have]
                if not teams:
                    continue  # already there: a trainer who also has a step trigger
                have |= {t["trainerId"] for t in teams}
                same = next((t for t in self.trainers_by_map.get(key, []) if (t["x"], t["y"]) == (p["x"], p["y"])
                             and t["class"] == teams[0]["class"] and t.get("scripted")), None)
                if same is not None:  # the same person battles again later (the Radio Tower's executive)
                    first = same.get("variants") or [{**{k: v for k, v in same.items() if k not in ("variants",)}, "label": "Battle 1"}]
                    same["variants"] = first + [{**t, "label": f"Battle {len(first) + i + 1}"} for i, t in enumerate(teams)]
                    continue
                facing = FACING.get(p["movement"], "down")
                entry = {**teams[0], "x": p["x"], "y": p["y"], "gfx": p["sprite"], "facing": facing,
                         "looks": [facing], "sight": 0, "reach": {}}
                if p.get("trigger"):
                    entry["trigger"] = p["trigger"]  # the tile that starts it
                if p.get("scripted"):
                    entry["scripted"] = True
                    # the person's own trainer header is a placeholder then (Burned Tower's rival reads as a sailor)
                    self.trainers_by_map[key] = [t for t in self.trainers_by_map.get(key, [])
                                                 if t.get("scripted") or (t["x"], t["y"]) != (p["x"], p["y"])]
                if len(teams) > 1:
                    entry["variants"] = [{**t, "label": label} for t, label in zip(teams, self._team_labels(teams))]
                self.trainers_by_map.setdefault(key, []).append(entry)
                spots.add((p["x"], p["y"]))
            people = self.npcs_by_map.get(key)
            if people and spots:
                people["npcs"] = [n for n in people["npcs"] if (n["x"], n["y"]) not in spots]

    def pick_variable_sprites(self, sets: dict[int, list[tuple[str, int]]], events_by_map: dict[str, list]):
        """People whose sprite is a variable look as they do when you first meet them. A new game
        starts each variable at one sprite, and scripts change it later (Route 36 makes the Weird
        Tree a Twin once Sudowoodo is gone, Olivine its rival a Swimmer, the Slowpoke Well the Azalea
        Rocket the rival). A trainer looks like their class does elsewhere, if a script can make
        the variable that; someone hidden at first takes what another map's script sets; everyone
        else keeps the start."""
        d = self.rom.data
        start, hidden = variable_sprites(self.rom), hidden_at_start(self.rom)
        usual: dict[int, Counter] = {}  # trainer class -> the sprites it has where they're fixed
        for ev in self.events.values():
            for p in ev["people"]:
                if p["type"] == OBJ_TRAINER and "var" not in p:
                    usual.setdefault(d[p["script"] + 2], Counter())[p["sprite"]] += 1
        for key, ev in self.events.items():
            for p in ev["people"]:
                if "var" not in p:
                    continue
                v, now = p["var"], p["sprite"]
                options = {s for _, s in sets.get(v, [])} | {start.get(v)}
                elsewhere = [s for k, s in sets.get(v, []) if k != key]
                pick = now
                if p["type"] == OBJ_TRAINER:
                    pick = next((s for s, _ in usual.get(d[p["script"] + 2], Counter()).most_common() if s in options), now)
                elif p["flag"] in hidden and elsewhere:
                    pick = elsewhere[0]
                if pick == now:
                    continue
                p["sprite"] = pick
                spot = (p["x"], p["y"])
                lists = [self.trainers_by_map.get(key, []), self.npcs_by_map.get(key, {}).get("npcs", []),
                         events_by_map.get(key, [])]
                for lst in lists:
                    for e in lst:
                        if (e.get("x"), e.get("y")) == spot and e.get("gfx") == now:
                            e["gfx"] = pick

    def _script_teams(self, walked: list[dict]) -> list[dict]:
        rom = self.rom
        text = next((f["at"] for f in walked if f["kind"] == "text"), None)
        win = next((f["at"] for f in walked if f["kind"] == "win"), None)
        ok = lambda mon: 1 <= mon.get("species", 0) <= 251 and 1 <= mon.get("level", 0) <= 100
        teams, seen = [], set()
        for tr in (f for f in walked if f["kind"] == "trainer"):
            if (tr["group"], tr["id"]) in seen or not 0 < tr["group"] <= len(self.class_names):
                continue  # a trainer chosen while the game runs (loaded from a variable)
            seen.add((tr["group"], tr["id"]))
            try:
                info = self._trainer_party(tr["group"], tr["id"])
            except (ValueError, IndexError):
                continue
            if not info["party"] or not all(map(ok, info["party"])):
                continue
            teams.append({"trainerId": tr["group"] * 256 + tr["id"], "class": self.class_names[tr["group"] - 1],
                          "name": "(your rival)" if info["name"] == "?" else info["name"],  # you name him
                          "pic": tr["group"], "double": False, "items": [], "party": info["party"],
                          "intro": text_at(rom, text) if text is not None else "",
                          "defeat": text_at(rom, win) if win is not None else ""})
        return sorted(teams, key=lambda t: t["trainerId"])

    def _team_labels(self, teams: list[dict]) -> list[str]:
        """"If you chose Totodile" when the teams differ by the rival's starter (he takes the one
        strong against yours), else the first battle and the rematches, in the trainer table's order."""
        labels = []
        for t in teams:
            mine = None
            for mon in t["party"]:
                for fam, yours in STARTER_COUNTERS.items():
                    if mon["species"] in fam:
                        mine = self.species_names.get(yours, "")
            labels.append(f"If you chose {mine}" if mine else None)
        if all(labels) and len(set(labels)) == len(labels):
            return labels
        return [f"Battle {i + 1}" for i in range(len(teams))]

    def _script_texts(self, m: MapInfo, o: int) -> list[str]:
        """The text of the simplest scripts: jumptext, jumptextfaceplayer, or opentext + writetext."""
        d, rom = self.rom.data, self.rom
        for _ in range(4):
            op = d[o]
            if op in (0x51, 0x52):  # jumptextfaceplayer, jumptext
                return [text_at(rom, rom.offset(m.scripts_bank, rom.u16(o + 1)))]
            if op == 0x4C:  # writetext
                return [text_at(rom, rom.offset(m.scripts_bank, rom.u16(o + 1)))]
            if op in (0x47, 0x6A):  # opentext, faceplayer: one byte, look further
                o += 1
                continue
            break
        return []

    def pic_rgba(self, group: int) -> np.ndarray | None:
        """A trainer class's picture, 56×56, in its colours."""
        rom, d = self.rom, self.rom.data
        if not 1 <= group <= len(self.class_names):
            return None
        e = rom.at("TrainerPicPointers") + 3 * (group - 1)
        fix = rom.at("FixPicBankTable")
        banks = {d[fix + 2 * i]: d[fix + 2 * i + 1] for i in range(3)}
        bank = banks.get(d[e], d[e])
        tiles = decode_tiles(rom.lz(rom.offset(bank, rom.u16(e + 1)))[:49 * 16])
        img = np.zeros((56, 56), dtype=np.uint8)
        for i in range(min(49, len(tiles))):  # tiles go down the columns
            img[(i % 7) * 8:(i % 7) * 8 + 8, (i // 7) * 8:(i // 7) * 8 + 8] = tiles[i]
        p = rom.at("TrainerPalettes") + 4 * group  # the player's comes first
        out = [(248, 248, 248, 255)]
        for v in (rom.u16(p), rom.u16(p + 2)):
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out.append(((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 255))
        rgba = np.array(out + [(16, 16, 24, 255)], dtype=np.uint8)[img]
        rgba[outside(img == 0), 3] = 0  # white is the background only where it reaches the edge
        return rgba

    def sprite_sheet(self, sprite: int) -> np.ndarray | None:
        """Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step."""
        frames = self.sprite_frames(sprite)
        if not frames:
            return None
        pal = self._ob_palette(self._sprite_pal.get(sprite, 0))
        f = lambda i: frames[min(i, len(frames) - 1)]
        rows = [[f(0), f(3), f(3)[:, ::-1]], [f(1), f(4), f(4)[:, ::-1]], [f(2), f(5), f(2)]]
        rows.append([x[:, ::-1] for x in rows[2]])
        return pal[np.vstack([np.hstack(r) for r in rows])]

    # ----- sprites -----
    def sprite_frames(self, sprite: int) -> list[np.ndarray] | None:
        rom = self.rom
        self._sprite_pal = getattr(self, "_sprite_pal", {})
        shiny, sprite = sprite >= SHINY_SPRITE, sprite % SHINY_SPRITE
        if 0x80 <= sprite < 0xE0:  # a Pokémon, drawn with its menu icon
            species = rom.data[rom.at("SpriteMons") + sprite - 0x80]
            if not 1 <= species <= 251:
                return None
            icon = rom.data[rom.at("MonMenuIcons") + species - 1]
            o = rom.offset(rom.layout["Icons"][0], rom.u16(rom.at("IconPointers") + 2 * icon))
            tiles = decode_tiles(rom.data[o:o + 8 * 16])
            frames = []
            for f in range(2):
                img = np.zeros((16, 16), dtype=np.uint8)
                for i in range(4):
                    img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
                frames.append(img)
            self._sprite_pal[sprite + (SHINY_SPRITE if shiny else 0)] = -(species + (SHINY_SPRITE if shiny else 0))
            return [frames[0], frames[0], frames[0], frames[1], frames[1], frames[1]]
        if not 1 <= sprite < 0x66:
            return None  # the Day Care's two and the ones the story swaps in
        o = rom.at("OverworldSprites") + 6 * (sprite - 1)
        ptr, length, bank, kind, pal = rom.u16(o), rom.data[o + 2], rom.data[o + 3], rom.data[o + 4], rom.data[o + 5]
        gfx = rom.data[rom.offset(bank, ptr):rom.offset(bank, ptr) + length * 16]
        tiles = decode_tiles(gfx)
        self._sprite_pal[sprite] = pal
        if sprite in BIG_SPRITES:  # one 32×32 picture, whichever way it faces
            img = np.zeros((32, 32), dtype=np.uint8)
            for y, x, flip, t in BIG_SPRITES[sprite]:
                if t < len(tiles):
                    img[y:y + 8, x:x + 8] = tiles[t][:, ::-1] if flip else tiles[t]
            return [img] * 6
        frames = []
        for f in range(len(tiles) // 4):
            img = np.zeros((16, 16), dtype=np.uint8)
            for i in range(4):
                img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
            frames.append(img)
        self._sprite_pal[sprite] = pal
        return frames

    def sprite_rgba(self, sprite: int, facing: str = "down") -> np.ndarray | None:
        frames = self.sprite_frames(sprite)
        if not frames:
            return None
        pick = {"down": 0, "up": 1, "left": 2, "right": 2}.get(facing, 0)
        img = frames[min(pick, len(frames) - 1)]
        if facing == "right" and len(frames) > 2:
            img = img[:, ::-1]
        pal = self._ob_palette(self._sprite_pal.get(sprite, 0))
        return pal[img]

    def _ob_palette(self, p: int) -> np.ndarray:
        rom = self.rom
        if p < 0:  # a Pokémon standing in the world, drawn with its icon: -species (+ SHINY_SPRITE)
            return self.mon_palette(-p % SHINY_SPRITE, -p >= SHINY_SPRITE)
        base = rom.at("MapObjectPals") + 8 * 8 * 1  # daytime set
        out = np.zeros((4, 4), dtype=np.uint8)
        for c in range(4):
            v = rom.u16(base + (p & 7) * 8 + c * 2)
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out[c] = ((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 0 if c == 0 else 255)
        return out


def decode_tiles(gfx: bytes) -> np.ndarray:
    raw = np.frombuffer(bytes(gfx[:len(gfx) // 16 * 16]), dtype=np.uint8).reshape(-1, 8, 2)
    bits = np.arange(7, -1, -1)
    return (((raw[:, :, 0:1] >> bits) & 1) | (((raw[:, :, 1:2] >> bits) & 1) << 1)).astype(np.uint8)


def outside(blank: np.ndarray) -> np.ndarray:
    """The blank pixels joined to the picture's edge."""
    seen = np.zeros_like(blank)
    seen[0], seen[-1], seen[:, 0], seen[:, -1] = blank[0], blank[-1], blank[:, 0], blank[:, -1]
    while True:
        grow = seen.copy()
        grow[1:] |= seen[:-1]
        grow[:-1] |= seen[1:]
        grow[:, 1:] |= seen[:, :-1]
        grow[:, :-1] |= seen[:, 1:]
        grow &= blank
        if (grow == seen).all():
            return seen
        seen = grow
