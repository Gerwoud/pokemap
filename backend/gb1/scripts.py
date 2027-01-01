"""Red, Blue and Yellow's map scripts, which are machine code: the battles they start (the rival's
teams by your starter), the Pokémon they give, trades, Game Corner prizes and fossils."""
from __future__ import annotations

from gb1.maps import MapInfo
from gb1.people import OPP_ID_OFFSET
from gb1.text import chars, text_at


SPRITE_BLUE = 2  # the rival
SPRITE_OAK = 3
# The rival takes the starter strong against yours: his family -> the one you chose
STARTER_COUNTERS = {(7, 8, 9): 4, (1, 2, 3): 7, (4, 5, 6): 1}
EEVEELUTIONS = (134, 135, 136)  # Yellow's rival: which one depends on your first battles
TRADE_SIZE = 3 + 11  # give, get, dialogue set, nickname
TX_SCRIPT_PRIZE_VENDOR = 0xF7


class Scripts:
    """What the maps' code does: battles a script starts (the rival, by your starter), gifts, trades, Game Corner prizes, fossils, the starters."""

    def _code_regions(self) -> dict[str, tuple[int, int]]:
        """Each map's script and texts, from its script up to the next thing of another map in
        the same bank (scripts/*.asm hold the script, the text pointers, trainer headers, texts)."""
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
        opp = rom.addr("wCurOpponent")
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
        things = self.ball_sprite or 256  # from the item ball on, sprites are things (fossils)
        plain = [(i, p) for i, p in enumerate(m.people) if p["kind"] == "person" and p["sprite"] < things]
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
