"""Special Pokémon on Gold and Silver's maps (and the people whose script starts a trainer battle:
gym leaders, the Elite Four, Red), read from the map scripts: one-time battles
(Sudowoodo, Snorlax, the Red Gyarados, Lugia, Ho-Oh, the Electrode in the Rocket hideout),
Pokémon you're given (the starters, Eevee, Dratini, Tyrogue...) and eggs (Togepi), and the three
legendary dogs that roam Johto.

The scripts are walked command by command from each person's script and each step trigger,
down every branch, so a Pokémon is only found where a script really gives or battles it."""
from __future__ import annotations

from gbc.maps import SPRITE_VARS, VARIABLESPRITE, MapInfo, hidden_at_start, read_events
from gbc.rom import SCRIPT_ARGS, GbcRom
from gbc.sprites import SHINY_SPRITE

# Script commands by Gold and Silver's numbers; Crystal's are translated to these (GbcRom.op)
ARGS = SCRIPT_ARGS
SCALL, FARSCALL, SJUMP, FARSJUMP = 0x00, 0x01, 0x03, 0x04
IF_BYTE = {0x06, 0x07, 0x0A, 0x0B}  # byte, then a pointer
IF_FLAG = {0x08, 0x09}  # a pointer
GIVEPOKE, GIVEEGG, LOADWILDMON, LOADTRAINER, LOADVAR = 0x2D, 0x2E, 0x5C, 0x5D, 0x1E
SPECIAL, CHECKVER, CHECKCOINS, TAKECOINS, CATCHTUTORIAL = 0x0F, 0x18, 0x27, 0x26, 0x60
IFFALSE, IFTRUE = 0x08, 0x09
WRITETEXT, WINLOSSTEXT = 0x4C, 0x63
APPLYMOVEMENT, APPEAR, SETLASTTALKED, DISAPPEAR, READVAR = 0x68, 0x6E, 0x67, 0x6D, 0x1C
VAR_WEEKDAY = 0x0B
# Crystal's OddEggs: a Pokémon's data (48 bytes) and its name (11); its DVs and level in that data
ODD_EGG_SIZE, ODD_EGG_DVS, ODD_EGG_LEVEL = 59, 0x15, 0x1F
CHECKITEM, CHECKEVENT, CLEAREVENT = 0x21, 0x31, 0x32
SETVAL, GETMONNAME, SWARM = 0x15, 0x40, 0x9E
PHONE_CONTACT_SIZE = 12  # class, number, map, callee time, callee script, caller time, caller script
SPECIALPHONECALL, VAR_SPECIALPHONECALL, IFEQUAL, IFNOTEQUAL = 0x9B, 0x14, 0x06, 0x07
NO_FLAG = 0xFFFF
DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]


def _shiny_dvs(atk_def: int, spd_spc: int) -> bool:
    """Gold, Silver and Crystal's shiny: Defense, Speed and Special 10, Attack 2, 3, 6, 7, 10, 11, 14 or 15."""
    return atk_def & 0x0F == 10 and spd_spc == 0xAA and atk_def >> 4 in (2, 3, 6, 7, 10, 11, 14, 15)


def days_text(days) -> str:
    """{2, 4, 6} -> "Tuesdays, Thursdays and Saturdays only"."""
    names = [DAYS[i] + "s" for i in sorted(days)]
    return (", ".join(names[:-1]) + " and " + names[-1] if len(names) > 1 else names[0]) + " only"
READ_SIGNS = range(5)  # bg events that run a script when read (7 is a hidden item)
STOPANDSJUMP, SDEFER = 0x8E, 0x8C
ENDS = {0x05, 0x0C, 0x51, 0x52, 0x8F, 0x90, 0x91, 0x92}  # memjump, jumpstd, jumptext..., end...
VAR_BATTLETYPE, BATTLETYPE_SHINY = 3, 7
OBJECT_SCRIPT, OBJECT_TRAINER = 0, 2
MAX_STEPS = 2000


class GbcEvents:
    def __init__(self, rom: GbcRom, maps: dict[str, MapInfo], species_names: dict[int, str], item_names: dict[int, str],
                 trainer_name=None, map_name=None):
        self.rom, self.species_names, self.item_names = rom, species_names, item_names
        self.maps = maps
        self.trainer_name = trainer_name or (lambda group, tid: "a trainer")
        self.version = rom.layout["Version"]  # what `checkver` gives: Gold 0, Silver 1
        self.specials = self._gift_specials()
        self._scripts: dict[int, tuple[int, int, object]] = {}  # id(entry) -> (bank, script, person)
        self.by_map: dict[str, list[dict]] = {}
        self.script_trainers: dict[str, list[tuple[dict, list[dict]]]] = {}  # people whose script battles
        for key, m in maps.items():
            found = self._map_events(m)
            if found:
                self.by_map[key] = found
        self._callers: dict[int, list[tuple]] = {}  # special phone call -> the scripts that ask for it
        self.reveals: dict[int, list[tuple]] = {}  # flag -> how the story clears it: ("beat", trainer) / ("visit", map)
        self.sprite_sets = self._sprite_sets(maps)
        self._phone_reveals()
        self._add_story(maps)

    def _sprite_sets(self, maps: dict[str, MapInfo]) -> dict[int, list[tuple[str, int]]]:
        """{variable sprite: [(map, sprite)]} for every variablesprite in the maps' scripts: their
        scene scripts and callbacks, people, signs and the tiles that start a script."""
        rom, d = self.rom, self.rom.data
        out: dict[int, list] = {}
        for key, m in maps.items():
            bank, starts = m.scripts_bank, []  # (where, what running it means, is it a callback)
            visit = ("visit", key)
            if m.scripts and d[m.scripts] <= 15:
                n = d[m.scripts]
                starts += [(rom.offset(bank, rom.u16(m.scripts + 1 + 4 * i)), visit, False) for i in range(n)]
                o = m.scripts + 1 + 4 * n
                starts += [(rom.offset(bank, rom.u16(o + 2 + 3 * i)), visit, True) for i in range(min(d[o], 8))]
            ev = read_events(rom, m)
            people = ev["people"]
            starts += [(p["script"], ("talk", key), False) for p in people if p["type"] == OBJECT_SCRIPT]
            # a trainer's header: flag, class, number, three texts, then the script after the battle
            starts += [(rom.offset(bank, rom.u16(p["script"] + 10)), ("beat", (d[p["script"] + 2], d[p["script"] + 3])), False)
                       for p in people if p["type"] == OBJECT_TRAINER]
            starts += [(s["script"], visit, False) for s in ev["signs"] if s["kind"] in READ_SIGNS]
            starts += [(rom.offset(bank, c["script"]), visit, False) for c in ev["coords"]]
            for start, ctx, callback in starts:
                walked = self.walk(bank, start)
                if ctx[0] == "talk":  # a person who battles you first: after you beat them
                    tr = next((f for f in walked if f["kind"] == "trainer"), None)
                    ctx = ("beat", (tr["group"], tr["id"])) if tr else visit
                for f in walked:
                    if f["kind"] == "varsprite" and (key, f["sprite"]) not in out.get(f["var"], []):
                        out.setdefault(f["var"], []).append((key, f["sprite"]))
                    elif f["kind"] == "call":
                        self._callers.setdefault(f["id"], []).append(ctx)
                    elif callback:  # a callback's appear depends on what it checks: not the story
                        continue
                    elif f["kind"] == "clearevent":
                        self.reveals.setdefault(f["flag"], []).append(ctx)
                    elif f["kind"] == "appear" and 2 <= f["id"] < len(people) + 2:
                        self.reveals.setdefault(people[f["id"] - 2]["flag"], []).append(ctx)
        return out

    def _phone_reveals(self):
        """Flags cleared by a special phone call (Elm calling about his aide): the call script
        (SpecialPhoneCallList: condition, contact, script) is followed down the branch for its
        own number, and the flags it clears are revealed by whatever script asks for the call."""
        rom, d = self.rom, self.rom.data
        if "SpecialPhoneCallList" not in rom.layout:
            return
        base = rom.at("SpecialPhoneCallList")
        for n in range(1, rom.layout["SpecialPhoneCalls"] + 1):
            o = rom.far(base + 6 * (n - 1) + 3)
            bank = d[base + 6 * (n - 1) + 3]
            for _ in range(16):  # readvar VAR_SPECIALPHONECALL, then ifequal / ifnotequal on it
                op = rom.op(o)[0]
                if op == READVAR and d[o + 1] == VAR_SPECIALPHONECALL:
                    o += 2
                elif op in (IFEQUAL, IFNOTEQUAL):
                    if (d[o + 1] == n) == (op == IFEQUAL):
                        o = rom.offset(bank, rom.u16(o + 2))
                    else:
                        o += 4
                else:
                    break
            for f in self.walk(bank, o):
                if f["kind"] == "clearevent":
                    self.reveals.setdefault(f["flag"], []).extend(self._callers.get(n, []))

    def swarm_calls(self) -> list[dict]:
        """The phone calls that start a swarm, from every contact's scripts (PhoneContacts): who
        calls (trainer class and number, their map), the Pokémon (the getmonname before), and
        where: `swarm map`, or a fishing swarm (`setval n`, then special ActivateFishingSwarm)."""
        rom, d = self.rom, self.rom.data
        fish = self._special_number("ActivateFishingSwarm")
        out, seen = [], set()
        base = rom.at("PhoneContacts")
        for i in range(rom.layout["PhoneContactCount"]):
            o = base + PHONE_CONTACT_SIZE * i
            caller, home = (d[o], d[o + 1]), f"{d[o + 2]}.{d[o + 3]}"
            for at in (o + 5, o + 9):
                mon, value = 0, 0
                for f in self.walk(d[at], rom.far(at)):
                    if f["kind"] == "monname":
                        mon = f["species"]
                    elif f["kind"] == "setval":
                        value = f["value"]
                    elif f["kind"] == "swarm" or (f["kind"] == "special" and f["id"] == fish and fish is not None):
                        call = {"caller": caller, "home": home, "species": mon,
                                **({"map": f["map"]} if f["kind"] == "swarm" else {"fish": value})}
                        sig = tuple(sorted(call.items()))
                        if sig not in seen:
                            seen.add(sig)
                            out.append(call)
        return out

    def _context_text(self, ctx: tuple) -> str:
        kind, what = ctx
        if kind == "beat":
            return f"after you beat {self.trainer_name(*what)}"
        m = self.maps.get(what)
        return f"after you've been to {m.name}" if m and m.name else ""

    def _add_story(self, maps: dict[str, MapInfo]):
        """What each special Pokémon or gift waits for: an item its script or the map's callback
        checks (the wings, the SquirtBottle), the radio for Snorlax, a battle its script starts
        first (Kiyo), or, for people hidden when a new game starts, the script that shows them."""
        rom = self.rom
        hidden = hidden_at_start(rom)
        snorlax = self._special_number("SnorlaxAwake")
        for key, found in self.by_map.items():
            m = maps[key]
            ev = read_events(rom, m)
            gated = self._callback_items(m)
            for e in found:
                bank, script, p = self._scripts.get(id(e), (m.scripts_bank, None, None))
                if script is None:
                    continue
                k = ev["people"].index(p) if p is not None and p in ev["people"] else None
                walked = self.walk(bank, script)
                notes = []
                items = [f["item"] for f in walked if f["kind"] == "checkitem"] + (gated.get(k + 2, []) if k is not None else [])
                for it in dict.fromkeys(items):
                    notes.append(f"Needs the {self.item_names.get(it, f'item {it}')}")
                if snorlax is not None and any(f["kind"] == "special" and f["id"] == snorlax for f in walked):
                    notes.append("Wakes up to the Poké Flute channel on the radio (Expansion Card)")
                tr = next((f for f in walked if f["kind"] == "trainer"), None)
                if tr and e["kind"] != "wild":
                    notes.append(f"After you beat {self.trainer_name(tr['group'], tr['id'])}")
                if p is not None and p["flag"] != NO_FLAG and p["flag"] in hidden and not gated.get(k + 2):
                    texts = [t for t in dict.fromkeys(self._context_text(c) for c in self.reveals.get(p["flag"], [])) if t]
                    if texts:
                        notes.append("Appears " + " or ".join(texts[:2]))
                if notes:
                    e["when"] = " · ".join(([e["when"]] if e.get("when") else []) + notes)

    def _callback_items(self, m: MapInfo) -> dict[int, list[int]]:
        """{object: items} for objects a map's callbacks show or hide after checking an item."""
        rom, d = self.rom, self.rom.data
        if not m.scripts or d[m.scripts] > 15:
            return {}
        o = m.scripts + 1 + 4 * d[m.scripts]
        out: dict[int, list[int]] = {}
        for i in range(min(d[o], 8)):
            walked = self.walk(m.scripts_bank, rom.offset(m.scripts_bank, rom.u16(o + 2 + 3 * i)))
            items = [f["item"] for f in walked if f["kind"] == "checkitem"]
            for f in walked:
                if items and f["kind"] in ("appear", "hide"):
                    out.setdefault(f["id"], []).extend(x for x in items if x not in out.get(f["id"], []))
        return out

    def _special_number(self, name: str) -> int | None:
        rom, d = self.rom, self.rom.data
        if name not in rom.layout:
            return None
        bank, addr = rom.layout[name]
        table = rom.at("SpecialsPointers")
        return next((i for i in range(256) if d[table + 3 * i] == bank and rom.u16(table + 3 * i + 1) == addr), None)

    def _gift_specials(self) -> dict[int, list[dict]]:
        """Specials that give a Pokémon in code: {special number: the gifts}. Kirk's Shuckle: the
        species and level from the routine's `ld a, n` loads. Crystal's Odd Egg: one of the eggs in
        OddEggs (a Pokémon's whole data and a name each), by the odds in OddEggProbabilities."""
        rom, d = self.rom, self.rom.data
        out = {}
        table = rom.at("SpecialsPointers")
        number = {(d[table + 3 * i], rom.u16(table + 3 * i + 1)): i for i in range(256)}
        i = number.get(rom.layout["GiveShuckle"])
        if i is not None:
            o = rom.at("GiveShuckle")
            loads = [d[j + 1] for j in range(o, o + 24) if d[j] == 0x3E and d[j + 2] == 0xEA]
            if len(loads) >= 2:
                out[i] = [{"kind": "gift", "species": loads[0], "level": loads[1]}]
        i = number.get(rom.layout.get("GiveOddEgg"))
        if i is not None:
            eggs, prev = {}, 0
            for k in range(rom.layout["OddEggCount"]):
                cum = rom.u16(rom.at("OddEggProbabilities") + 2 * k)
                o = rom.at("OddEggs") + ODD_EGG_SIZE * k
                sp, level = d[o], d[o + ODD_EGG_LEVEL]
                pct = round((cum - prev) * 100 / 0xFFFF, 1)
                prev = cum
                e = eggs.setdefault(sp, {"kind": "egg", "species": sp, "level": level, "chance": 0, "shinyChance": 0})
                e["chance"] = round(e["chance"] + pct, 1)
                if _shiny_dvs(d[o + ODD_EGG_DVS], d[o + ODD_EGG_DVS + 1]):
                    e["shinyChance"] = round(e["shinyChance"] + pct, 1)
            out[i] = list(eggs.values())
        return out

    # ----- walking a script -----
    def walk(self, bank: int, start: int) -> list[dict]:
        rom, d = self.rom, self.rom.data
        out, seen, todo = [], set(), [(bank, start)]
        steps, coins = 0, None
        while todo and steps < MAX_STEPS:
            b, o = todo.pop()
            version_check = False  # the last command was `checkver`: its iftrue/iffalse is known
            while steps < MAX_STEPS:
                steps += 1
                if (b, o) in seen or not 0 <= o < len(d):
                    break
                seen.add((b, o))
                op, size = rom.op(o)
                if op == 0xFF:
                    break
                if version_check and op in (IFTRUE, IFFALSE):
                    if (op == IFTRUE) == bool(self.version):
                        todo.append((b, rom.offset(b, rom.u16(o + 1))))
                        break
                    o += 1 + size
                    version_check = False
                    continue
                version_check = op == CHECKVER
                if op in (CHECKCOINS, TAKECOINS):
                    coins = rom.u16(o + 1)
                elif op == SPECIAL and rom.u16(o + 1) in self.specials:
                    out.extend(dict(g) for g in self.specials[rom.u16(o + 1)])
                elif op == CATCHTUTORIAL:
                    out.append({"kind": "tutorial"})
                elif op == GIVEPOKE:
                    out.append({"kind": "gift", "species": d[o + 1], "level": d[o + 2], "item": d[o + 3],
                                **({"coins": coins} if coins is not None else {})})
                    size += 4 if d[o + 4] else 0
                elif op == GIVEEGG:
                    out.append({"kind": "egg", "species": d[o + 1], "level": d[o + 2]})
                elif op == LOADWILDMON:
                    out.append({"kind": "wild", "species": d[o + 1], "level": d[o + 2]})
                elif op == LOADTRAINER:
                    out.append({"kind": "trainer", "group": d[o + 1], "id": d[o + 2]})
                elif op == WRITETEXT:
                    out.append({"kind": "text", "at": rom.offset(b, rom.u16(o + 1))})
                elif op in (APPEAR, APPLYMOVEMENT):
                    out.append({"kind": "actor", "id": d[o + 1]})
                    if op == APPEAR:
                        out.append({"kind": "appear", "id": d[o + 1]})
                elif op == DISAPPEAR:
                    out.append({"kind": "hide", "id": d[o + 1]})
                elif op == SETLASTTALKED:  # who the battle is with, set just before it
                    out.append({"kind": "talked", "id": d[o + 1]})
                elif op == WINLOSSTEXT:
                    out.append({"kind": "win", "at": rom.offset(b, rom.u16(o + 1))})
                elif op == LOADVAR and d[o + 1] == VAR_BATTLETYPE and d[o + 2] == BATTLETYPE_SHINY:
                    out.append({"kind": "shiny"})
                elif op == CHECKITEM:
                    out.append({"kind": "checkitem", "item": d[o + 1]})
                elif op == CLEAREVENT:
                    out.append({"kind": "clearevent", "flag": rom.u16(o + 1)})
                elif op == SPECIAL:
                    out.append({"kind": "special", "id": rom.u16(o + 1)})
                elif op == GETMONNAME:
                    out.append({"kind": "monname", "species": d[o + 1]})
                elif op == SETVAL:
                    out.append({"kind": "setval", "value": d[o + 1]})
                elif op == SWARM:  # the map is its last two bytes (Crystal puts a flag first)
                    out.append({"kind": "swarm", "map": f"{d[o + size - 1]}.{d[o + size]}"})
                elif op == SPECIALPHONECALL:
                    out.append({"kind": "call", "id": rom.u16(o + 1)})
                elif op == VARIABLESPRITE:
                    out.append({"kind": "varsprite", "var": SPRITE_VARS + d[o + 1], "sprite": d[o + 2]})
                nxt = o + 1 + size
                if op == SDEFER:  # runs the script once the map is drawn
                    todo.append((b, rom.offset(b, rom.u16(o + 1))))
                elif op in (SCALL, SJUMP, STOPANDSJUMP):
                    target = (b, rom.offset(b, rom.u16(o + 1)))
                    if op == SCALL:
                        todo.append(target)
                    else:
                        todo.append(target)
                        break
                elif op in (FARSCALL, FARSJUMP):
                    target = (d[o + 1], rom.offset(d[o + 1], rom.u16(o + 2)))
                    todo.append(target)
                    if op == FARSJUMP:
                        break
                elif op in IF_FLAG:
                    todo.append((b, rom.offset(b, rom.u16(o + 1))))
                elif op in IF_BYTE:
                    todo.append((b, rom.offset(b, rom.u16(o + 2))))
                elif op in ENDS:
                    break
                o = nxt
        return out

    # ----- one map -----
    def _mon(self, f: dict) -> dict:
        out = {"species": f["species"], "name": self.species_names.get(f["species"], f"#{f['species']}"), "level": f["level"]}
        if f.get("item"):
            out["item"] = self.item_names.get(f["item"], f"Item {f['item']}")
        if f.get("shiny"):
            out["shiny"] = True
        if "coins" in f:
            out["coins"] = f["coins"]
        for k in ("chance", "shinyChance"):  # one of several at random (the Odd Egg)
            if f.get(k):
                out[k] = f[k]
        return out

    def _entry(self, found: list[dict]) -> dict | None:
        mons = [f for f in found if f["kind"] in ("wild", "gift", "egg") and 1 <= f["species"] <= 251 and 1 <= f["level"] <= 100]
        kinds = {f["kind"] for f in found}
        if "trainer" in kinds or "tutorial" in kinds:  # a trainer's own team, or the catching demonstration
            mons = [f for f in mons if f["kind"] != "wild"]  # what they give you after still counts
        if not mons:
            return None
        if any(f["kind"] == "shiny" for f in found):
            mons = [{**f, "shiny": True} if f["kind"] == "wild" else f for f in mons]
        kinds = [f["kind"] for f in mons]
        kind = "wild" if "wild" in kinds else "egg" if all(k == "egg" for k in kinds) else "gift"
        if kind == "gift" and all("coins" in f for f in mons):
            kind = "prize"
        picked = [f for f in mons if f["kind"] != "wild" or kind == "wild"]
        unique = list({(f["species"], f["level"]): f for f in picked}.values())
        return {"kind": kind, "mons": [self._mon(f) for f in unique]}

    def _sprite_species(self, sprite: int) -> int:
        """The Pokémon a Pokémon sprite (0x80 on) shows (SpriteMons), else 0."""
        if 0x80 <= sprite < 0xE0:
            return self.rom.data[self.rom.at("SpriteMons") + sprite - 0x80]
        return 0

    def weekdays(self, m: MapInfo) -> dict[int, set[int]]:
        """{object number: the days it's there} for people a map's callbacks only let appear on
        some days of the week (Lapras in Union Cave on Fridays). Every path through each callback
        is followed with what it knows about the day: `readvar VAR_WEEKDAY` then `ifequal`."""
        rom, d = self.rom, self.rom.data
        if not m.scripts or d[m.scripts] > 15:
            return {}
        o = m.scripts + 1 + 4 * d[m.scripts]
        callbacks = [rom.offset(m.scripts_bank, rom.u16(o + 2 + 3 * i)) for i in range(min(d[o], 8))]
        shows: dict[int, set[int]] = {}  # object -> days some path makes it appear
        hides: dict[int, set[int]] = {}
        for start in callbacks:
            todo = [(start, frozenset(range(7)), False)]  # (where, days still possible, read the day)
            steps = 0
            while todo and steps < 400:
                o, days, day_var = todo.pop()
                while steps < 400 and 0 <= o < len(d):
                    steps += 1
                    op, size = rom.op(o)
                    if op == 0xFF:
                        break
                    nxt = o + 1 + size
                    if op == READVAR:
                        day_var = d[o + 1] == VAR_WEEKDAY
                    elif op in (0x06, 0x07) and day_var:  # ifequal / ifnotequal on the day
                        v, target = d[o + 1], rom.offset(m.scripts_bank, rom.u16(o + 2))
                        same, other = days & {v}, days - {v}
                        todo.append((target, same if op == 0x06 else other, day_var))
                        days = other if op == 0x06 else same
                    elif op in IF_BYTE or op in IF_FLAG:  # anything else: both ways
                        todo.append((rom.offset(m.scripts_bank, rom.u16(o + (2 if op in IF_BYTE else 1))), days, day_var))
                    elif op in (APPEAR, DISAPPEAR):
                        (shows if op == APPEAR else hides).setdefault(d[o + 1], set()).update(days)
                    elif op == SJUMP:
                        o = rom.offset(m.scripts_bank, rom.u16(o + 1))
                        continue
                    elif op in ENDS:
                        break
                    o = nxt
        out = {}
        for obj, days in shows.items():
            if obj in hides and days and days != set(range(7)):
                out[obj] = days
        return out

    def _map_events(self, m: MapInfo) -> list[dict]:
        ev = read_events(self.rom, m)
        days = self.weekdays(m)
        bank = m.scripts_bank
        out = []
        for ob in ev["people"]:
            if ob["type"] != OBJECT_SCRIPT:
                continue
            walked = self.walk(bank, ob["script"])
            if any(f["kind"] == "trainer" for f in walked):
                self.script_trainers.setdefault(m.key, []).append((ob, walked))
            entry = self._entry(walked)
            if entry:
                shiny = any(mon.get("shiny") for mon in entry["mons"])
                obj = ev["people"].index(ob) + 2  # scripts number people from 2
                if obj in days:
                    entry["days"] = sorted(days[obj])
                    entry["when"] = days_text(entry["days"])
                entry.update(x=ob["x"], y=ob["y"], gfx=ob["sprite"] + (SHINY_SPRITE if shiny else 0), facing="down")
                if ob["flag"] != NO_FLAG:  # set once it's gone: caught, beaten or given
                    entry["flag"] = ob["flag"]
                self._scripts[id(entry)] = (bank, ob["script"], ob)
                out.append(entry)
        for sg in ev["signs"]:
            if sg["kind"] in READ_SIGNS:
                entry = self._entry(self.walk(bank, sg["script"]))
                if entry:
                    entry.update(x=sg["x"], y=sg["y"], gfx=None, facing="down", trigger=True)
                    self._scripts[id(entry)] = (bank, sg["script"], None)
                    out.append(entry)
        seen, battles = set(), set()
        d = self.rom.data
        scenes = [{"script": self.rom.u16(m.scripts + 1 + 4 * i), "x": None, "y": None}
                  for i in range(d[m.scripts] if m.scripts and d[m.scripts] < 16 else 0)]
        for c in scenes + ev["coords"]:  # scene scripts run when you come in, step triggers where you step
            walked = self.walk(bank, self.rom.offset(bank, c["script"]))
            sig = tuple(sorted({(f["group"], f["id"]) for f in walked if f["kind"] == "trainer"}))
            if sig and sig not in battles:  # the rival steps in: drawn where the person the script brings in stands
                battles.add(sig)
                people = ev["people"]
                ids = [f["id"] for f in walked if f["kind"] == "talked"] + [f["id"] for f in walked if f["kind"] == "actor"]
                actor = next((people[i - 2] for i in ids if 2 <= i < len(people) + 2), None)  # 0 is you, 1 the camera
                if actor is not None:
                    tile = [c["x"], c["y"]] if c["x"] is not None else None  # scene scripts start as you come in
                    self.script_trainers.setdefault(m.key, []).append(({**actor, "scripted": True, "trigger": tile}, walked))
            entry = self._entry(walked)
            standing = None
            if entry and c["x"] is None:  # a scene script: drawn on the Pokémon standing there (Suicune)
                standing = next((p for p in ev["people"] if entry["kind"] == "wild" and
                                 self._sprite_species(p["sprite"]) == entry["mons"][0]["species"]), None)
                if standing is None and entry["kind"] == "wild":  # else whoever moves just before the battle
                    first = next(i for i, f in enumerate(walked) if f["kind"] == "wild")
                    ids = [f["id"] for f in walked[:first] if f["kind"] == "actor"]
                    if ids and 2 <= ids[-1] < len(ev["people"]) + 2:
                        standing = ev["people"][ids[-1] - 2]
                if standing is None:
                    continue
            if not entry:
                continue
            sig = tuple(mon["species"] for mon in entry["mons"])
            if sig in seen:
                continue
            seen.add(sig)
            if standing is not None:
                entry.update(x=standing["x"], y=standing["y"], gfx=standing["sprite"], facing="down")
            else:
                entry.update(x=c["x"], y=c["y"], gfx=None, facing="down", trigger=True)
            self._scripts[id(entry)] = (bank, self.rom.offset(bank, c["script"]), standing)
            out.append(entry)
        return out


def read_roamers(rom: GbcRom, maps: dict[str, MapInfo], species_names: dict[int, str]) -> dict:
    """The dogs that roam after the Burned Tower: who (from InitRoamMons: `ld a, species`), their
    level, and the routes they move between (RoamMaps: map, count, neighbours; -1 ends)."""
    d = rom.data
    o = rom.at("InitRoamMons")
    who, level = [], 40
    for i in range(o, o + 64):  # ld a, n / ld [nn], a: the species, then the level stored for each
        if d[i] == 0x3E and d[i + 2] == 0xEA:
            if d[i + 5] == 0xEA:  # stored twice or more: the level (Crystal has two dogs, Gold and Silver three)
                level = d[i + 1]
                break
            who.append(d[i + 1])
    routes, o = [], rom.at("RoamMaps")
    while d[o] != 0xFF and len(routes) < 64:
        key = f"{d[o]}.{d[o + 1]}"
        if key in maps:
            routes.append(key)
        o += 4 + 2 * d[o + 2]  # the map, how many neighbours, them, and a 0
    return {"routes": routes, "who": {sp: "" for sp in who if 1 <= sp <= 251}, "level": level,
            "when": "after you meet them in the Burned Tower's basement"}
