"""Special Pokémon and shops placed on maps.

Object events whose scripts start a wild battle (Snorlax, the legendary birds, Electrode
disguised as items), give a Pokémon or an egg (starters, Lapras, Eevee, fossils, Game Corner
prizes) or open a Poké Mart. Coordinate triggers that start a battle (the ghost Marowak)
are included too, at the trigger tile, and so are signs that do (Southern Island's Latias or Latios).
"""
from __future__ import annotations

import struct

from gba.rom import MapInfo, Rom
from gba.scripts import ScriptWalker
from gba.data.trainers import FACING

OBJECT_SIZE, COORD_SIZE, BG_SIZE = 24, 16, 12
BG_SCRIPT_KINDS = 5  # BG events 0-4 run a script (any side, or facing one way); the rest are items and bases
# Ruby/Sapphire/Emerald hand out the starter from Birch's bag through a special (a choice
# screen), not `givemon`. The bag is the object whose script sets "got your first Pokémon"
# (FLAG_SYS_POKEMON_GET), and the three starters are a u16 list in the ROM.
RSE_POKEMON_GET = {"BPE": 0x860, "AXV": 0x800, "AXP": 0x800}
RSE_STARTERS, RSE_STARTER_LEVEL = (277, 280, 283), 5  # Treecko, Torchic, Mudkip


class MapEvents:
    def __init__(self, rom: Rom, species_names: dict[int, str], items: dict[int, dict]):
        self.rom = rom
        self.species_names = species_names
        self.items = items
        self.walker = ScriptWalker(rom, max_species=max(species_names, default=411))
        flag = RSE_POKEMON_GET.get(rom.code[:3])
        table = struct.pack("<3H", *RSE_STARTERS)
        self.starter_flag = flag if flag is not None and table in rom.data else None
        self.by_map: dict[str, list[dict]] = {}
        for m in rom.maps.values():
            found = self._map_events(m)
            if found:
                self.by_map[m.key] = found

    def _mon(self, e: dict) -> dict:
        out = {"species": e["species"], "name": self.species_names.get(e["species"], f"#{e['species']}")}
        if "level" in e:
            out["level"] = e["level"]
        if e.get("item"):
            out["item"] = self.items.get(e["item"], {}).get("name", f"Item {e['item']}")
        if "coins" in e:
            out["coins"] = e["coins"]
        return out

    def _entry(self, found: list[dict]) -> dict | None:
        """Summarise one script: a shop, or the Pokémon it battles / gives."""
        marts = [f for f in found if f["kind"] == "mart"]
        if marts:
            ids = list(dict.fromkeys(i for f in marts for i in f["items"]))
            return {"kind": "shop", "items": [{"id": i, "name": self.items.get(i, {}).get("name", f"Item {i}"),
                                               "price": self.items.get(i, {}).get("price", 0)} for i in ids]}
        mons = [f for f in found if f["kind"] in ("wild", "gift", "egg")]
        if not mons or any(f["kind"] == "trainer" for f in found):
            return None
        kinds = [f["kind"] for f in mons]
        kind = "wild" if "wild" in kinds else "egg" if kinds == ["egg"] * len(kinds) else "gift"
        if kind == "gift" and all("coins" in f for f in mons):
            kind = "prize"
        return {"kind": kind, "mons": [self._mon(f) for f in mons if f["kind"] != "wild" or kind == "wild"]}

    def _map_events(self, m: MapInfo) -> list[dict]:
        rom, d = self.rom, self.rom.data
        ev = rom.ptr(m.header_offset + 4)
        if ev is None:
            return []
        out: list[dict] = []
        objs = rom.ptr(ev + 4)
        if objs is not None and d[ev] < 128:
            for i in range(d[ev]):
                o = objs + i * OBJECT_SIZE
                script = rom.ptr(o + 16)
                if script is None:
                    continue
                walked = self.walker.walk(script)
                entry = self._entry(walked)
                if entry is None and self.starter_flag is not None and any(
                        f["kind"] == "setflag" and f["flag"] == self.starter_flag for f in walked):
                    entry = {"kind": "gift", "mons": [self._mon({"species": sp, "level": RSE_STARTER_LEVEL})
                                                      for sp in RSE_STARTERS]}
                x, y = struct.unpack_from("<hh", d, o + 4)
                if entry and 0 <= x < m.width and 0 <= y < m.height:
                    entry.update(x=x, y=y, gfx=d[o + 1], facing=FACING.get(d[o + 9], ["down"])[0])
                    if rom.u16(o + 20):
                        entry["flag"] = rom.u16(o + 20)  # set once it's gone (battled, taken)
                    out.append(entry)
        seen = set()
        coords = rom.ptr(ev + 12)
        if coords is not None and d[ev + 2] < 128:
            for i in range(d[ev + 2]):
                o = coords + i * COORD_SIZE
                script = rom.ptr(o + 12)
                if script is None:
                    continue
                entry = self._entry(self.walker.walk(script))
                if not entry or entry["kind"] == "shop":
                    continue
                sig = tuple(mon["species"] for mon in entry["mons"])
                if sig in seen:  # a row of triggers across a corridor: show one
                    continue
                seen.add(sig)
                x, y = struct.unpack_from("<hh", d, o)
                entry.update(x=x, y=y, gfx=None, facing="down", trigger=True)
                out.append(entry)
        bgs = rom.ptr(ev + 16)
        if bgs is not None and d[ev + 3] < 128:
            for i in range(d[ev + 3]):
                o = bgs + i * BG_SIZE
                script = rom.ptr(o + 8) if d[o + 5] < BG_SCRIPT_KINDS else None
                entry = self._entry(self.walker.walk(script)) if script is not None else None
                if not entry or entry["kind"] != "wild":
                    continue
                sig = tuple(mon["species"] for mon in entry["mons"])
                if sig in seen:
                    continue
                seen.add(sig)
                x, y = struct.unpack_from("<hh", d, o)
                entry.update(x=x, y=y, gfx=None, facing="down", trigger=True)
                out.append(entry)
        return out
