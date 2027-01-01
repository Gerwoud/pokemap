"""What each building is: "Pewter City Gym" and "Silph Co. 3F" instead of "Pewter City (3)".

The games name a house after the town it's in. What kind of house it is shows in other data:
the gym flag and floor number in the map header, the nurse's greeting, a shop with the layout
every Poké Mart shares, the sign beside the door, and stairs up or down. A building without
any clue is a "house". Rooms that still share a name are numbered.
"""
from __future__ import annotations

import re
from collections import Counter

from gba.map_names import EMERALD_MAP_NAMES, FRLG_MAP_NAMES, RS_MAP_NAMES
from gba.maps.render import read_warps

TOWNISH = re.compile(r"(Town|City|Island|Plateau)$|^Route ")
# What a sign says (English games) -> what the building is.
SIGNS = [(re.compile(p, re.I), label) for p, label in (
    (r"DEPT\. STORE|DEPARTMENT STORE", "Dept. Store"), (r"GAME CORNER", "Game Corner"), (r"MUSEUM", "Museum"),
    (r"TRAINER FAN CLUB", "Trainer Fan Club"), (r"FAN CLUB", "Pokémon Fan Club"), (r"BIKE SHOP|RYDEL", "Bike Shop"),
    (r"FIGHTING DOJO", "Fighting Dojo"), (r"SAFARI GAME", "Safari Zone entrance"), (r"SEA COTTAGE", "Sea Cottage"),
    (r"VOLUNTEER POK.MON HOUSE", "Volunteer House"), (r"REST HOUSE", "rest house"), (r"\bMOTEL", "Motel"),
    (r"BATTLE TENT", "Battle Tent"), (r"SHIPYARD", "Shipyard"), (r"HERB SHOP", "Herb Shop"), (r"SCHOOL", "Trainers' School"),
    (r"DEWFORD HALL", "Hall"), (r"POK.MON (RESEARCH )?LAB", "Pokémon Lab"), (r"SPACE CENTER", "Space Center"),
    (r"CONTEST HALL", "Contest Hall"), (r"\w+ MANSION\b", "Mansion"), (r"HARBOR", "Harbor"))]
WHOSE = re.compile(r"((?:MR\. |PROF\. )?(?:\{\w+\}|[A-Z][A-Z. ]*?))[’']s (?:HOUSE|HOME)\b", re.I)
INSIDE = [(re.compile(p, re.I), label) for p, label in (
    (r"blackboard lists", "Trainers' School"), (r"\w+ MANSION\b", "Mansion"), (r"CONTEST STAGE", "Contest Hall"))]
GYM_SCENE, LINK_SCENE = 1, 8  # battle background in the map header
STAIRS = {0x6C: 1, 0x6D: 1, 0x6E: -1, 0x6F: -1}  # FRLG tile behaviours: stairs up, stairs down
ROOFTOP = 127


def floor_name(n: int) -> str:
    return "rooftop" if n == ROOFTOP else f"{n}F" if n > 0 else f"B{-n}F"


def sign_label(text: str) -> str | None:
    text = re.sub(r"\s+", " ", text)
    whose = WHOSE.search(text)
    if whose:
        who = re.sub(r"^(SAFARI ZONE|THE) ", "", whose.group(1).strip())
        return {"{PLAYER}": "player's house", "{RIVAL}": "rival's house"}.get(who, who.title() + "'s house")
    lab = re.match(r"([A-Z]+) POK.MON RESEARCH LAB", text, re.I)
    return f"{lab.group(1).title()}'s Lab" if lab else next((label for rx, label in SIGNS if rx.search(text)), None)


def name_worlds(rom, worlds, world_of_map, npcs, events, trainers) -> None:
    """Give every world its `base` (the place it belongs to) and a clearer `name`."""
    d = rom.data
    maps = rom.maps
    people = lambda k: (npcs.by_map.get(k) or {}).get("npcs", []) if npcs else []
    signs = lambda k: (npcs.by_map.get(k) or {}).get("signs", []) if npcs else []
    says = lambda k: [t for n in people(k) for t in n["texts"]]
    reads = lambda k: [t for s in signs(k) for t in s["texts"]]
    kinds = lambda k: {e["kind"] for e in events.by_map.get(k, [])} if events else set()
    scene = lambda m: d[m.header_offset + 27]
    layouts = Counter(m.blocks_ptr for m in maps.values())
    warps = {k: read_warps(rom, maps[k]) for k in world_of_map}
    rooms = {w.id: w for w in worlds if w.kind == "interior"}

    ways_in: dict[str, list[tuple]] = {}  # room -> [(map outside it, warp)]
    for k, wps in warps.items():
        for wp in wps:
            dest = world_of_map.get(wp["dest"])
            if dest and dest[0].id != world_of_map[k][0].id:
                ways_in.setdefault(dest[0].id, []).append((k, wp))

    # The sign beside a door belongs to the nearest door only.
    door_sign: dict[str, str] = {}
    for k, wps in warps.items():
        for s in signs(k):
            label = next(filter(None, map(sign_label, s["texts"])), None)
            near = [(abs(s["x"] - wp["x"]) + abs(s["y"] - wp["y"]), wp["dest"]) for wp in wps
                    if abs(s["x"] - wp["x"]) <= 6 and -1 <= s["y"] - wp["y"] <= 3]
            if label and near and world_of_map[k][0].kind == "overworld":
                door_sign.setdefault(min(near)[1], label)

    labels: dict[str, str] = {}
    for k, w in rooms.items():
        m = maps[k]
        w.base = m.name
        if not TOWNISH.search(m.name):
            if k in door_sign and door_sign[k] == "rest house":
                labels[k] = "rest house"
            elif m.name.startswith("S.S.") and layouts[m.blocks_ptr] >= 5:
                labels[k] = "cabin"
            elite = next((t["name"] for t in (trainers.by_map.get(k, []) if trainers else [])
                          if re.search(r"elite", t.get("class") or "", re.I)), None)
            if elite:
                labels[k] = f"{elite}'s room"
            continue
        outside = [(world_of_map[o][0], world_of_map[o][1] + wp["x"], world_of_map[o][2] + wp["y"])
                   for o, wp in ways_in.get(k, []) if world_of_map[o][0].kind == "overworld"]
        apart = any(a[0] is not b[0] or abs(a[1] - b[1]) + abs(a[2] - b[2]) > 4 for a in outside for b in outside)
        inside = next((label for t in reads(k) for rx, label in INSIDE if rx.search(t)), None)
        if scene(m) == GYM_SCENE and any("GYM" in t for t in reads(k)):
            labels[k] = "Gym"
        elif any("elcome" in t and "CENTER" in t for t in says(k)):
            labels[k] = "Pokémon Center"
        elif "shop" in kinds(k) and layouts[m.blocks_ptr] >= 5:
            labels[k] = "Poké Mart"
        elif "prize" in kinds(k):
            labels[k] = "Prize Corner"
        elif k in door_sign:
            labels[k] = door_sign[k]
        elif inside:
            labels[k] = inside
        elif any(re.search(r"SEAGALLOP|ferry", t) for t in says(k)) and outside and layouts[m.blocks_ptr] >= 5:
            labels[k] = "Harbor"
        elif m.name.startswith("Route ") and apart:
            labels[k] = "gate"
        elif "shop" in kinds(k):
            labels[k] = "shop"

    # Rooms of one building: joined by warps and named after the same place.
    floors: dict[str, int] = {}
    done: set[str] = set()
    for k in rooms:
        if k in done:
            continue
        group, todo = [k], [k]
        done.add(k)
        while todo:
            at = todo.pop()
            for wp in warps[at]:
                n = wp["dest"]
                if n in rooms and n not in done and maps[n].name == maps[at].name:
                    done.add(n)
                    group.append(n)
                    todo.append(n)
        group.sort(key=list(rooms).index)
        found = [labels[g] for g in group if g in labels and labels[g] != "cabin"]
        label = next((f for f in found if f != "shop"), found[0] if found else None)
        if TOWNISH.search(maps[k].name):
            league = label == "Pokémon Center" and len(group) > 3  # Ever Grande City's front hall
            for g in group:
                if labels.get(g) == "shop" and label:
                    labels[g] = label
                labels.setdefault(g, "" if league else label or "house")
        if any(re.search(r"Which floor do you want", t) for g in group for t in reads(g)):
            for g in group:
                if any("Which floor do you want" in t for t in reads(g)):
                    labels[g] = f"{label} elevator" if label else "elevator"
        if rom.frlg:
            _floors(rom, group, warps, rooms, ways_in, world_of_map, floors)
        if label == "Pokémon Center" and len(group) == 2:  # an escalator up, not stairs
            upstairs = [g for g in group if not any(world_of_map[o][0].kind == "overworld" for o, _ in ways_in.get(g, []))]
            if len(upstairs) == 1 and not any(g in floors for g in group):
                floors[upstairs[0]] = 2

    links = {k.split(".")[0] for k, m in maps.items() if rom.frlg and scene(m) == LINK_SCENE}
    for w in worlds:
        k = w.id
        if w.kind != "interior":
            w.name = w.base = re.sub(r" area( \(\d+\))?$", "", w.name)
            area = next((mt for t in reads(k) if len(w.placed) == 1 and (mt := re.match(r"(CENTER AREA|AREA \d)\b", t))), None)
            if area:
                w.name += f" {area.group(1).lower()}"
            continue
        if k.split(".")[0] in links:  # the ROM files these under Celadon's store
            w.base = w.name = "Link room"
            continue
        floor = floor_name(floors[k]) if k in floors and "elevator" not in labels.get(k, "") else ""
        w.name = " ".join(filter(None, (w.base, labels.get(k), floor)))

    # Rooms that still share a name take the disassembly's name for the map ("Mt. Moon B1F"); the
    # place itself outdoors keeps the bare name, and what's left is numbered from 1.
    known = FRLG_MAP_NAMES if rom.frlg else EMERALD_MAP_NAMES if rom.emerald else RS_MAP_NAMES
    counts = Counter(w.name for w in worlds)
    outdoors = Counter(w.name for w in worlds if w.kind != "interior")
    for w in worlds:
        if w.id in known and (known[w.id].endswith("(unused)")
                              or counts[w.name] > 1 and (w.kind == "interior" or outdoors[w.name] > 1)):
            w.name = known[w.id]
    counts, idx = Counter(w.name for w in worlds), Counter()
    for w in sorted(worlds, key=lambda w: w.kind == "interior"):
        name = w.name
        if counts[name] > 1 and (w.kind == "interior" or outdoors[name] > 1):
            idx[name] += 1
            w.name = f"{name} ({idx[name]})"


def _floors(rom, group, warps, rooms, ways_in, world_of_map, floors) -> None:
    """Floors of a building: from the map header, else by following stairs from the front door."""
    if len(group) < 2:
        return
    for g in group:
        n = rom.data[rom.maps[g].header_offset + 26]
        if n:
            floors[g] = n - 256 if n > 127 else n
    if any(g in floors for g in group):
        return
    steps = {}
    for g in group:
        m = rom.maps[g]
        beh, blocks = rom.metatile_behaviors(m), rom.map_blocks(m)
        for wp in warps[g]:
            if wp["dest"] in group and 0 <= wp["x"] < m.width and 0 <= wp["y"] < m.height:
                up = STAIRS.get(int(beh[blocks[wp["y"] * m.width + wp["x"]] & 0x3FF]))
                if up:
                    steps.setdefault(g, []).append((wp["dest"], up))
    front = [g for g in group if any(world_of_map[o][0].kind == "overworld" for o, _ in ways_in.get(g, []))]
    if not steps or not front:
        return
    todo, found = [front[0]], {front[0]: 1}
    while todo:
        g = todo.pop(0)
        for n, up in steps.get(g, []):
            if n not in found:
                found[n] = found[g] + up or up  # there's no floor 0
                todo.append(n)
    if len(found) * 2 >= len(group):  # else the stairs are only part of it (the S.S. Anne)
        floors.update(found)
