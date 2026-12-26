"""What the page needs to read a Gold, Silver or Crystal save file in the browser: where each thing
is in the file. What's on the maps already carries its event flag: an item ball's or a special
Pokémon's object flag (set once it's gone), a hidden item's flag, a trainer's flag (set once you've
won); the page reads wEventFlags from the save to see which are set."""
from __future__ import annotations


NUM_TMS, NUM_HMS = 50, 7


class SaveData:
    """`save_layout()` for the page."""

    def save_layout(self) -> dict:
        S = self.rom.layout["Save"]
        by_name = {n: i for i, n in self.item_names.items()}
        tm = lambda name: next((i for n, i in by_name.items() if n.startswith(name)), 0)
        return {"format": "gbc", "offsets": dict(S), "flagBlocks": [[S["EventFlags"], S["EventFlagsSize"]]],
                "species": [],  # Gold, Silver and Crystal number Pokémon by the Pokédex
                "tmItems": [tm(f"TM{i:02d}") for i in range(1, NUM_TMS + 1)] + [tm(f"HM{i:02d}") for i in range(1, NUM_HMS + 1)]}
