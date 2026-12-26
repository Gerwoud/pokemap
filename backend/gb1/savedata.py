"""What the page needs to read a Red, Blue or Yellow save file in the browser: where each thing is in
the file, and, for what's on the maps, the flag in the save that says it's done.

The save keeps four sets of flags, which the page lays end to end as one row of bits, in this
order: event flags (a trainer you've beaten has one, in its trainer header), toggleable objects
(people and items that come and go: an item ball you've picked up is hidden, numbered by
ToggleableObjectStates: map, object, shown or not), hidden items and hidden coins (numbered by
HiddenItemCoords and HiddenCoinCoords: map, y, x)."""
from __future__ import annotations


TOGGLE_STATE_SIZE = 3  # map, object number (from 1), shown at the start or not


class SaveData:
    """Flag numbers for items, trainers and special Pokémon, and `save_layout()` for the page."""

    def _flag_bases(self) -> tuple[int, int, int]:
        S = self.rom.layout["Save"]
        toggles = S["EventFlagsSize"] * 8
        hidden = toggles + S["ToggleableObjectFlagsSize"] * 8
        return toggles, hidden, hidden + S["HiddenItemsSize"] * 8

    def trainer_flag(self, header: int) -> int:
        """The event flag a trainer header names: its bit, then its address in wEventFlags."""
        rom = self.rom
        return (rom.u16(header + 2) - rom.layout["Save"]["EventFlagsRam"]) * 8 + rom.data[header]

    def _save_flags(self):
        rom, d = self.rom, self.rom.data
        toggle_base, hidden_base, coin_base = self._flag_bases()
        toggles, o, k = {}, rom.at("ToggleableObjectStates"), 0
        while d[o] != 0xFF:
            toggles[(d[o], d[o + 1] - 1)] = toggle_base + k
            o += TOGGLE_STATE_SIZE
            k += 1
        coords = {}
        for table, base in (("HiddenItemCoords", hidden_base), ("HiddenCoinCoords", coin_base)):
            o, k = rom.at(table), 0
            while d[o] != 0xFF:
                coords.setdefault((d[o], d[o + 2], d[o + 1]), base + k)  # map, x, y
                o += 3
                k += 1
        for key, items in self.items_by_map.items():
            m = self.maps[key]
            balls = {(p["x"], p["y"]): i for i, p in enumerate(m.people) if p["kind"] == "item"}
            for it in items:
                if it["hidden"]:
                    it["flag"] = coords.get((m.id, it["x"], it["y"]))
                elif (it["x"], it["y"]) in balls:
                    it["flag"] = toggles.get((m.id, balls[(it["x"], it["y"])]))
        for key, events in self.events_by_map.items():  # a special Pokémon you've caught or beaten is hidden
            m = self.maps[key]
            for e in events:
                if "obj" in e and (m.id, e["obj"]) in toggles:
                    e["flag"] = toggles[(m.id, e["obj"])]

    def save_layout(self) -> dict:
        S = self.rom.layout["Save"]
        return {"format": "gb1", "offsets": dict(S),
                "flagBlocks": [[S["EventFlags"], S["EventFlagsSize"]], [S["ToggleableObjectFlags"], S["ToggleableObjectFlagsSize"]],
                               [S["ObtainedHiddenItemsFlags"], S["HiddenItemsSize"]], [S["ObtainedHiddenCoinsFlags"], S["HiddenCoinsSize"]]],
                "species": [self.dex_of.get(i, 0) for i in range(256)],  # the save numbers Pokémon in the games' own order
                "tmItems": []}
