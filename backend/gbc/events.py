"""Special Pokémon on Gold and Silver's maps (and the people whose script starts a trainer battle:
gym leaders, the Elite Four, Red), read from the map scripts: one-time battles
(Sudowoodo, Snorlax, the Red Gyarados, Lugia, Ho-Oh, the Electrode in the Rocket hideout),
Pokémon you're given (the starters, Eevee, Dratini, Tyrogue...) and eggs (Togepi), and the three
legendary dogs that roam Johto.

The scripts are walked command by command from each person's script and each step trigger,
down every branch, so a Pokémon is only found where a script really gives or battles it."""
from __future__ import annotations

from gbc.maps import SPRITE_VARS, VARIABLESPRITE, MapInfo, read_events
from gbc.rom import GbcRom
from gbc.things import SHINY_SPRITE

# Bytes after each script command (pokegold's macros/scripts/events.asm); givepoke is longer
# when its "trainer" byte is set: a nickname and an OT name pointer follow.
ARGS = [2, 3, 2, 2, 3, 2, 3, 3, 2, 2, 3, 3, 2, 2, 3, 2, 2, 2, 3, 0, 1, 1, 1, 1, 0, 2, 2, 3, 1, 1, 2, 2,
        2, 1, 4, 4, 4, 2, 2, 2, 1, 1, 1, 1, 1, 4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 2, 3, 2, 4, 2, 1, 1,
        2, 2, 1, 3, 3, 0, 0, 0, 1, 0, 1, 3, 2, 2, 0, 2, 0, 2, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0,
        1, 1, 1, 4, 0, 0, 0, 1, 3, 2, 0, 2, 2, 1, 1, 2, 0, 3, 1, 1, 3, 2, 2, 1, 3, 3, 0, 0, 2, 1, 2, 0,
        3, 0, 0, 2, 2, 0, 0, 0, 3, 1, 1, 1, 2, 0, 2, 0, 0, 1, 0, 3, 2, 1, 1, 2, 0, 1, 1, 2, 0, 2, 2, 0,
        0, 5]
SCALL, FARSCALL, SJUMP, FARSJUMP = 0x00, 0x01, 0x03, 0x04
IF_BYTE = {0x06, 0x07, 0x0A, 0x0B}  # byte, then a pointer
IF_FLAG = {0x08, 0x09}  # a pointer
GIVEPOKE, GIVEEGG, LOADWILDMON, LOADTRAINER, LOADVAR = 0x2D, 0x2E, 0x5C, 0x5D, 0x1E
SPECIAL, CHECKVER, CHECKCOINS, TAKECOINS, CATCHTUTORIAL = 0x0F, 0x18, 0x27, 0x26, 0x60
IFFALSE, IFTRUE = 0x08, 0x09
WRITETEXT, WINLOSSTEXT = 0x4C, 0x63
APPLYMOVEMENT, APPEAR, SETLASTTALKED, DISAPPEAR, READVAR = 0x68, 0x6E, 0x67, 0x6D, 0x1C
VAR_WEEKDAY = 0x0B
DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]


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
    def __init__(self, rom: GbcRom, maps: dict[str, MapInfo], species_names: dict[int, str], item_names: dict[int, str]):
        self.rom, self.species_names, self.item_names = rom, species_names, item_names
        self.version = rom.layout["Version"]  # what `checkver` gives: Gold 0, Silver 1
        self.specials = self._gift_specials()
        self.by_map: dict[str, list[dict]] = {}
        self.script_trainers: dict[str, list[tuple[dict, list[dict]]]] = {}  # people whose script battles
        for key, m in maps.items():
            found = self._map_events(m)
            if found:
                self.by_map[key] = found
        self.sprite_sets = self._sprite_sets(maps)

    def _sprite_sets(self, maps: dict[str, MapInfo]) -> dict[int, list[tuple[str, int]]]:
        """{variable sprite: [(map, sprite)]} for every variablesprite in the maps' scripts: their
        scene scripts and callbacks, people, signs and the tiles that start a script."""
        rom, d = self.rom, self.rom.data
        out: dict[int, list] = {}
        for key, m in maps.items():
            bank, starts = m.scripts_bank, []
            if m.scripts and d[m.scripts] <= 15:
                n = d[m.scripts]
                starts += [rom.offset(bank, rom.u16(m.scripts + 1 + 4 * i)) for i in range(n)]
                o = m.scripts + 1 + 4 * n
                starts += [rom.offset(bank, rom.u16(o + 2 + 3 * i)) for i in range(min(d[o], 8))]
            ev = read_events(rom, m)
            starts += [p["script"] for p in ev["people"] if p["type"] == OBJECT_SCRIPT]
            # a trainer's header: flag, class, number, three texts, then the script after the battle
            starts += [rom.offset(bank, rom.u16(p["script"] + 10)) for p in ev["people"] if p["type"] == OBJECT_TRAINER]
            starts += [s["script"] for s in ev["signs"] if s["kind"] in READ_SIGNS]
            starts += [rom.offset(bank, c["script"]) for c in ev["coords"]]
            for start in starts:
                for f in self.walk(bank, start):
                    if f["kind"] == "varsprite" and (key, f["sprite"]) not in out.get(f["var"], []):
                        out.setdefault(f["var"], []).append((key, f["sprite"]))
        return out

    def _gift_specials(self) -> dict[int, dict]:
        """Specials that give a Pokémon in code (Kirk's Shuckle): {special number: the gift}, the
        species and level read from the routine's `ld a, n` loads."""
        rom, d = self.rom, self.rom.data
        out = {}
        bank, addr = rom.layout["GiveShuckle"]
        table = rom.at("SpecialsPointers")
        for i in range(256):
            if d[table + 3 * i] == bank and rom.u16(table + 3 * i + 1) == addr:
                o = rom.offset(bank, addr)
                loads = [d[j + 1] for j in range(o, o + 24) if d[j] == 0x3E and d[j + 2] == 0xEA]
                if len(loads) >= 2:
                    out[i] = {"kind": "gift", "species": loads[0], "level": loads[1]}
                break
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
                op = d[o]
                if op >= len(ARGS):
                    break
                size = ARGS[op]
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
                    out.append(dict(self.specials[rom.u16(o + 1)]))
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
                elif op == SETLASTTALKED:  # who the battle is with, set just before it
                    out.append({"kind": "talked", "id": d[o + 1]})
                elif op == WINLOSSTEXT:
                    out.append({"kind": "win", "at": rom.offset(b, rom.u16(o + 1))})
                elif op == LOADVAR and d[o + 1] == VAR_BATTLETYPE and d[o + 2] == BATTLETYPE_SHINY:
                    out.append({"kind": "shiny"})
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
                    op = d[o]
                    if op >= len(ARGS):
                        break
                    nxt = o + 1 + ARGS[op]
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
                out.append(entry)
        for sg in ev["signs"]:
            if sg["kind"] in READ_SIGNS:
                entry = self._entry(self.walk(bank, sg["script"]))
                if entry:
                    entry.update(x=sg["x"], y=sg["y"], gfx=None, facing="down", trigger=True)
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
            entry = self._entry(walked) if c["x"] is not None else None
            if not entry:
                continue
            sig = tuple(mon["species"] for mon in entry["mons"])
            if sig in seen:
                continue
            seen.add(sig)
            entry.update(x=c["x"], y=c["y"], gfx=None, facing="down", trigger=True)
            out.append(entry)
        return out


def read_roamers(rom: GbcRom, maps: dict[str, MapInfo], species_names: dict[int, str]) -> dict:
    """The dogs that roam after the Burned Tower: who (from InitRoamMons: `ld a, species`), their
    level, and the routes they move between (RoamMaps: map, count, neighbours; -1 ends)."""
    d = rom.data
    o = rom.at("InitRoamMons")
    loads = []
    for i in range(o, o + 64):
        if d[i] == 0x3E and d[i + 2] == 0xEA:  # ld a, n / ld [nn], a
            loads.append(d[i + 1])
    who, level = loads[:3], loads[3] if len(loads) > 3 else 40
    routes, o = [], rom.at("RoamMaps")
    while d[o] != 0xFF and len(routes) < 64:
        key = f"{d[o]}.{d[o + 1]}"
        if key in maps:
            routes.append(key)
        o += 4 + 2 * d[o + 2]  # the map, how many neighbours, them, and a 0
    return {"routes": routes, "who": {sp: "" for sp in who if 1 <= sp <= 251}, "level": level,
            "when": "after you meet them in the Burned Tower's basement"}
