"""Wild Pokémon on Red, Blue and Yellow's maps, and what each step of a map is (grass, water),
which says where they appear."""
from __future__ import annotations

import numpy as np

from common.spawns import place_spawns
from gb1.maps import CAVERN, MapInfo


FOREST = 3  # tileset: Viridian Forest and the Safari Zone, where only grass has Pokémon
WATER_TILE = 0x14  # "in all tilesets with a water tile, this is its id"
NO_GRASS = 0xFF
GRASS_ODDS = [51, 51, 39, 25, 25, 25, 13, 13, 11, 3]  # out of 256 (WildMonEncounterSlotChances)
YELLOW_SUPER_ROD_ODDS = [102, 76, 51, 27]  # cp 40, 70 and 90 percent, out of 256


class Wild:
    """Wild Pokémon: grass and caves, surfing and the three rods; what each step of a map is, and where they're drawn."""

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
                rods = self._fishing(m)
                if not self._shore(m).any():  # the game would let you, but there's nowhere to stand
                    rods = [{**r, "quirk": "The game lets you fish here, but no water here is beside a step you can "
                                           "stand on, so it never happens."} for r in rods]
                methods += rods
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
        return m.tileset in tilesets and bool((self._tiles(m) == WATER_TILE).any())

    def _shore(self, m: MapInfo) -> np.ndarray:
        """Water steps beside a step you can stand on: where you can fish from."""
        walk, _grass, water = self.grid(m)
        ground = np.pad(walk & ~water, 1, constant_values=False)
        return water & (ground[:-2, 1:-1] | ground[2:, 1:-1] | ground[1:-1, :-2] | ground[1:-1, 2:])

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
        e = self.by_map.get(m.key)
        if not e:
            return []
        _walk, _grass, water = self.grid(m)
        cell = lambda mask: [(int(x), int(y)) for y, x in zip(*np.nonzero(mask))]
        return place_spawns(m.key, e, cell(self.land_mask(m)), cell(water), cell(self._shore(m)))

    def to_json(self) -> dict:
        species = {}
        for e in self.by_map.values():
            for meth in e["methods"]:
                for mon in meth["mons"]:
                    species[mon["species"]] = self.species_names.get(mon["species"], "")
        return {"maps": self.by_map, "species": species}
