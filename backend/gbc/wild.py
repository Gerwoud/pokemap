"""Wild Pokémon on Gold, Silver and Crystal's maps, and what each step of a map is (grass, water,
trees), which says where they appear."""
from __future__ import annotations

import numpy as np

from common.spawns import allocate, pick, place_spawns
from gbc.maps import CAVE, DUNGEON, INDOOR, MapInfo


COLL_WALL, COLL_CUT_TREE, COLL_LONG_GRASS, COLL_HEADBUTT_TREE, COLL_TALL_GRASS = 0x07, 0x12, 0x14, 0x15, 0x18
COLL_WATER, COLL_WHIRLPOOL, COLL_BUOY, COLL_WATERFALL = 0x29, 0x24, 0x27, 0x33
BLOCKING = {COLL_WALL, COLL_CUT_TREE, COLL_HEADBUTT_TREE, COLL_BUOY, COLL_WATERFALL, COLL_WHIRLPOOL}
GRASS_ODDS = [30, 30, 20, 10, 5, 4, 1]
WATER_ODDS = [60, 30, 10]
TIMES = ["morning", "day", "night"]
SMASHABLE_ROCK = 0x18  # a person's movement: a rock Rock Smash breaks
# wFishingSwarmFlag -> (the fish group it changes, the one fished there instead): Qwilfish, Remoraid
FISH_SWARMS = {1: (11, 6), 2: (12, 7)}


class Wild:
    """Wild Pokémon: grass and caves by time of day, surfing, the three rods, headbutt trees, Rock Smash and swarms; where they're drawn on the map."""

    def _grass(self, at: int, label_of) -> dict[str, list]:
        d, o, out = self.rom.data, at, {}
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
            o, prev, slots = rom.offset(bank, rom.u16(g + 1 + 2 * r)), 0, []
            while True:  # (chance, species, level), a time group's species 0 and its number as the level
                cum, sp, level = d[o], d[o + 1], d[o + 2]
                slots.append(((cum - prev) * 100 / 255, sp, level))
                prev = cum
                o += 3
                if cum >= 0xFF:
                    break
            # A time group is one Pokémon by morning and day and another at night: where that makes
            # the rod's odds differ, it gets a table for each, like grass.
            tables = []
            for half, suffix in ((0, " (morning, day)"), (2, " (night)")):
                mons = {}
                for pct, sp, lv in slots:
                    if sp == 0:
                        tg = time_groups + 4 * lv
                        sp, lv = d[tg + half], d[tg + half + 1]
                    m = mons.setdefault(sp, {"species": sp, "name": self.species_names.get(sp, f"#{sp}"),
                                             "min": lv, "max": lv, "chance": 0})
                    m["min"], m["max"] = min(m["min"], lv), max(m["max"], lv)
                    m["chance"] = round(m["chance"] + pct, 1)
                tables.append({"method": ("old_rod", "good_rod", "super_rod")[r], "label": label + suffix, "rate": 0,
                               "mons": sorted(mons.values(), key=lambda m: -m["chance"])})
            if tables[0]["mons"] == tables[1]["mons"]:  # the same by day and night: one table
                tables = [{**tables[0], "label": label}]
            out.extend(tables)
        return out

    def _wild(self) -> dict[str, dict]:
        forest = self.rom.layout["ForestTileset"]  # Ilex Forest counts as a cave, but it's grass you walk in
        label = lambda key: ("Cave" if self.maps.get(key) and self.maps[key].environment in (CAVE, DUNGEON, INDOOR)
                             and self.maps[key].tileset != forest else "Grass")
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

    def add_swarms(self, calls: list[dict]):
        """Swarms: a trainer whose number you have calls to say a Pokémon is swarming somewhere, and
        until the day ends that place uses another table (SwarmGrassWildMons, SwarmWaterWildMons, or
        a swarm fish group). `calls` are the phone calls that start one (GbcEvents.swarm_calls); a
        table no call starts isn't added."""
        rom = self.rom
        grass = self._grass(rom.at("SwarmGrassWildMons"), lambda key: "Swarm")
        water = self._water(rom.at("SwarmWaterWildMons"))
        for call in calls:
            home = self.maps.get(call["home"])
            caller = self.trainer_label(*call["caller"]) + (f" ({home.name})" if home and home.name else "")
            note = (f"Only on a day {caller} phones to say {self.species_names.get(call['species'], '')} are swarming "
                    f"here. Those calls come at random once you've registered the number.")
            if "map" in call:  # grass, caves and water
                key = call["map"]
                tables = grass.get(key, []) + [{**t, "label": "Surfing (swarm)"} for t in water.get(key, [])]
                places = [key]
            elif call["fish"] in FISH_SWARMS:
                normal, swarm = FISH_SWARMS[call["fish"]]
                tables = [{**t, "label": f"{t['label']} (swarm)"} for t in self._fishing(swarm)]
                places = [key for key, e in self.by_map.items()
                          if self.maps.get(key) and self.maps[key].fish_group == normal
                          and any(t["method"] == "old_rod" for t in e["methods"])]
            else:
                continue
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
        return place_spawns(m.key, e, land, water, shore) + self._tree_spawns(m, e, coll)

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
        picks = [(tables[0], mon) for mon in allocate(tables[0]["mons"], n - max(1, n // 4))]
        if len(tables) > 1:
            rare_only = [mon for mon in tables[1]["mons"] if mon["species"] not in {x["species"] for x in tables[0]["mons"]}]
            picks += [(tables[1], mon) for mon in allocate(rare_only or tables[1]["mons"], max(1, n // 4))]
        rng.shuffle(picks)
        return [{"x": x, "y": y, "species": mon["species"], "name": mon["name"], "min": mon["min"], "max": mon["max"],
                 "chance": round(mon["chance"], 1), "method": "headbutt", "label": meth["label"]}
                for (x, y), (meth, mon) in zip(pick(cells, len(picks), rng), picks)]
