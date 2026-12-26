"""The people on Red, Blue and Yellow's maps: trainers and their parties, people and signs, items
on the ground and hidden ones."""
from __future__ import annotations

from gb1.maps import MapInfo, palette_of
from gb1.text import text_at


OPP_ID_OFFSET = 200  # a person's "trainer class" below this is a Pokémon, and the party byte its level
TRAINER_HEADER = 12
STAY, WALK = 0xFF, 0xFE
FACINGS = {0xD0: "down", 0xD1: "up", 0xD2: "left", 0xD3: "right"}
WALK_LOOKS = {0: ["down", "up", "left", "right"], 1: ["down", "up"], 2: ["left", "right"]}


class People:
    """Trainers with their parties and money, people and signs with what they say, items on the ground and hidden."""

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
                    t["flag"] = self.trainer_flag(h)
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
