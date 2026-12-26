"""The people on Gold, Silver and Crystal's maps: trainers and their parties (also those a script
battles, and the rival's teams by your starter), items, people and signs."""
from __future__ import annotations

from collections import Counter

from common.names import nice_name
from gbc.maps import FIRST_UNSET_SPRITE, MapInfo, hidden_at_start, variable_sprites
from gbc.text import text_at


# The rival's starter family -> the starter you picked (his is strong against yours)
STARTER_COUNTERS = {(152, 153, 154): 155, (155, 156, 157): 158, (158, 159, 160): 152}
OBJ_SCRIPT, OBJ_ITEMBALL, OBJ_TRAINER = 0, 1, 2
BG_READ, BG_ITEM = 0, 7
FACING = {6: "down", 7: "up", 8: "left", 9: "right", 5: "left"}  # movement -> the way it faces
SPINNING = {3, 10}  # looks every way


class People:
    """Trainers with their parties, items on the ground and hidden, people and signs with what they say."""

    def trainer_label(self, group: int, tid: int) -> str:
        """"Falkner", "Black Belt Kiyo": the class, then the name unless it's the same."""
        cls = self.class_names[group - 1] if 0 < group <= len(self.class_names) else ""
        try:
            name = self._trainer_party(group, tid)["name"]
        except (ValueError, IndexError):
            return cls or "a trainer"
        return cls if name.lower() == cls.lower() else f"{cls} {name}".strip()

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
                                 "sight": p["sight"], "reach": {f: p["sight"] for f in looks},
                                 "flag": rom.u16(o)})  # the trainer header starts with the flag set once you've won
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
            op = rom.op(o)[0]
            if rom.crystal and d[o] == 0x52:  # Crystal's farjumptext: the text is in another bank
                return [text_at(rom, rom.far(o + 1))]
            if op in (0x51, 0x52):  # jumptextfaceplayer, jumptext
                return [text_at(rom, rom.offset(m.scripts_bank, rom.u16(o + 1)))]
            if op == 0x4C:  # writetext
                return [text_at(rom, rom.offset(m.scripts_bank, rom.u16(o + 1)))]
            if op in (0x47, 0x6A):  # opentext, faceplayer: one byte, look further
                o += 1
                continue
            break
        return []
