"""The JSON contract between the backend and the frontend: what each /api route answers, for every
game, whichever generation reads it. backend/tests/test_contract.py checks every loaded ROM
against it, so a field a game adds, drops or changes the type of shows up as a failing test.

A schema is:
- a type name: STR, INT, FLOAT, BOOL, NULL (NUM is INT or FLOAT);
- a tuple: any one of the schemas in it;
- a dict: an object with exactly these keys; a key ending in "?" may be left out. Keys that
  aren't listed are an error: a new field is added here first, with what it means;
- a list of one schema: a list whose items all match it;
- Map(schema): an object keyed by ids (map keys "3.1", species numbers...), each value matching;
- ANY: anything (for data the frontend passes through without looking inside).

Positions (x, y, w, h) are in steps (16×16 pixels) unless a comment says otherwise. Species,
items and moves are the game's own numbers. Values are checked as the browser gets them, after
a JSON round trip (so dict keys are strings)."""
from __future__ import annotations

STR, INT, FLOAT, BOOL, NULL, ANY = "str", "int", "float", "bool", "null", "any"
NUM = (INT, FLOAT)


class Map:
    """An object keyed by ids."""

    def __init__(self, value):
        self.value = value


# ----- shared pieces -----
MOVE = {"id": INT, "name": STR, "type": STR, "power": INT, "accuracy": INT, "pp": INT}
# ----- /api/{rom}/move/{id}: one move, for its window -----
MOVE_DETAIL = {
    **MOVE, "category": STR,  # "Physical", "Special" (by its type, before the DS games) or "Status"
    "description?": STR,  # what it does, in the game's words (Gold, Silver and Crystal on)
    "chance?": INT,  # its side effect's chance in percent (Gold, Silver and Crystal on)
    "priority?": INT,  # when it isn't 0: it goes before (+) or after (-) other moves (GBA)
}
PARTY_MON = {"species": INT, "name": STR, "level": INT, "item?": STR, "moves?": [STR]}
GIVE = {"item": INT, "name": STR, "qty": INT, "price?": INT, "coins?": INT}  # what a person or sign hands you
TEAM = {"class": STR, "name": STR, "pic": INT, "double": BOOL, "items": [STR], "party": [PARTY_MON],
        "trainerId": INT, "money?": INT,
        "style?": STR}  # triple or rotation: Black and White's battles with three at a time

# ----- /api/roms: the loaded games -----
ROMS = {
    "roms": [{
        "id": STR, "file": STR, "title": STR, "code": STR, "version": INT, "mapCount": INT, "game": STR,
        "counterpart": (STR, NULL),  # the other version's id, when it's loaded (Gold <-> Silver)
        "gb?": BOOL, "gbc?": BOOL, "ds?": BOOL,  # the console, when it isn't a GBA
        "people?": BOOL,  # DS: whether its trainers and items are read
        "region": STR,  # what its regional Pokédex is called (Kanto, Johto, Hoenn...)
        "secretBases": BOOL, "mirage": BOOL,  # parts only some games have (Ruby, Sapphire, Emerald)
        "battle": BOOL,  # whether the team simulator works (the GBA games)
        "worldPicture": BOOL,  # whether /world/{id}.png draws the whole world (the poster, the map picture)
        "player?": [INT],  # the player's overworld sprite: the boy's, then the girl's where there is one
        "worlds": [{"id": STR, "name": STR, "kind": STR, "width": INT, "height": INT, "base?": STR,
                    "maps": [{"key": STR, "name": STR}]}],
    }],
    "errors": [{"file": STR, "error": STR}],  # ROMs that couldn't be read, and why
}

# ----- /api/{rom}/world/{id}: a world's maps, doors and drawn wild Pokémon -----
SPAWN = {
    "x": INT, "y": INT, "map": STR, "species": INT, "name": STR, "min": INT, "max": INT,
    "chance": NUM, "label": STR, "method": STR,
    "rods?": [{"label": STR, "chance": NUM, "min": INT, "max": INT}],  # fishing: each rod's odds
    "lift?": NUM,  # DS: how high the ground is there, in pixels
}
WARP = {
    "x": INT, "y": INT, "destMap": STR,
    "destWorld?": STR, "destName?": STR, "destX?": INT, "destY?": INT,  # when the other end is drawn
    "door?": INT, "doorUrl?": STR, "arrow?": STR,  # GBA: an animated door, or an exit arrow's facing
    "lift?": NUM,  # DS
    "header?": STR,  # DS: in a room many towns share, the town's header this way out belongs to
}
DIVE = {"x": INT, "y": INT, "kind": STR, "destWorld": STR, "destName": STR, "destX": INT, "destY": INT}
WORLD = {
    "id": STR, "name": STR, "kind": STR, "width": INT, "height": INT,
    "tile": INT, "minZoom": INT, "maxZoom": INT,  # tile size in pixels, Leaflet zoom range
    "top?": INT,  # DS: pixels above the first row that tall things reach into (tiles there have y < 0)
    "animStepMs": INT,  # one step of the tile animation; 0 when nothing moves
    "escape": (NULL, {"world": STR, "name": STR, "x?": INT, "y?": INT}),  # where an Escape Rope leads
    "maps": [{
        "key": STR, "name": STR, "x": INT, "y": INT, "w": INT, "h": INT,
        "mapType": INT,  # the GBA games' map types: 1 town, 3 route, 4 underground, 8 indoors...
        "weather": INT, "weatherAreas": Map([[INT]]),  # GBA: weather by area
        "spawns": [SPAWN], "warps": [WARP],
        "dives?": [DIVE],  # GBA: where to dive or come up
        "primaryTileset?": STR, "secondaryTileset?": STR,  # GBA
    }],
}

# ----- /api/{rom}/encounters: wild Pokémon by map -----
ENCOUNTERS = {
    "maps": Map({"methods": [{
        "method": STR,  # land, water, old_rod, good_rod, super_rod, rock_smash, headbutt, dark...
        "label": STR, "rate": INT,
        "note?": STR,  # shown on the table: why it's special
        "quirk?": STR,  # shown under the table: a table the game has but you can't really use
        "swarm?": BOOL,  # Gold, Silver, Crystal: only after a phone call
        "mons": [{"species": INT, "name": STR, "min": INT, "max": INT, "chance": NUM,
                  "slots?": [[NUM]]}],  # [min level, max level, chance] per slot, for the Repel odds
    }]}),
    "species": Map(STR),
    "held?": Map([{"name": STR, "chance": INT}]),  # what wild Pokémon may hold
}

# ----- /api/{rom}/trainers -----
TRAINERS = {
    "maps": Map([{
        **TEAM, "x": INT, "y": INT, "gfx": (INT, NULL), "facing": STR, "looks": [STR], "sight": INT,
        "intro": STR, "defeat": STR,
        "reach?": {"down?": INT, "up?": INT, "left?": INT, "right?": INT},  # sight in each direction it looks
        "after?": STR, "battles?": INT, "obj?": INT,
        "gives?": [GIVE],
        "rematches?": [{**TEAM, "intro?": STR, "defeat?": STR}],  # DS: what each later team says
        "variants?": [{**TEAM, "label": STR, "intro": STR, "defeat": STR}],  # teams by your starter
        "scripted?": BOOL, "trigger?": [INT],  # a battle a script starts as you step on [x, y]
        "flag?": INT,  # Game Boy: the save's flag set once you've beaten them
        "lift?": NUM,  # DS: how high the ground is there, in tiles
    }]),
}

# ----- /api/{rom}/npcs: people, signs, HM obstacles, badges, Fly spots, roaming Pokémon -----
NPCS = {
    "maps": Map({
        "npcs": [{
            "x": INT, "y": INT, "lift?": NUM,  # DS: how high the ground is there, in tiles
            "gfx": INT, "facing": STR, "hidden": BOOL, "texts": [STR],
            "looks?": [STR], "flag?": INT, "obj?": INT, "move?": STR, "when?": STR,
            "tiles?": [[INT]],  # the steps it walks between
            "gives?": [GIVE],
            "trade?": {"species": INT, "name": STR, "nickname": STR, "request": INT, "requestName": STR,
                       "ot": STR, "otGender?": STR, "otId": (INT, NULL), "item?": INT, "itemName": STR,
                       "ivs": (NULL, {"HP": INT, "Atk": INT, "Def": INT, "SpA": INT, "SpD": INT, "Spe": INT})},
        }],
        "signs": [{"x": INT, "y": INT, "lift?": NUM, "texts": [STR], "gives?": [GIVE]}],
        "obstacles": [{"x": INT, "y": INT, "lift?": NUM, "name": STR, "gfx": (INT, NULL), "hidden": BOOL, "move": INT,
                       "moveName": STR, "hm": INT, "hmItem": INT, "badge?": INT, "leader?": STR}],
    }),
    "badges": [{"flag": INT, "badge": INT, "leader": STR}],
    "fly": [{"map": STR, "name": STR, "x": INT, "y": INT}],
    "roamers": {"routes": [STR], "who": Map(STR), "level": INT, "when?": STR},
}

# ----- /api/{rom}/events: special Pokémon and gifts -----
EVENTS = {
    "maps": Map([{
        "x": INT, "y": INT, "gfx": (INT, NULL), "facing": STR,
        "kind": STR,  # wild (a one-time battle), gift, egg, prize, trade...
        "mons?": [{"species": INT, "name": STR, "level?": INT, "item?": STR, "coins?": INT,
                   "shiny?": BOOL,
                   "needs?": STR,  # what you bring for it (a fossil)
                   "chance?": FLOAT, "shinyChance?": FLOAT}],  # one of several at random (the Odd Egg)
        "items?": [{"id": INT, "name": STR, "price": INT,  # what a shop sells
                    "badges?": INT}],  # how many badges you need before it does (DS)
        "when?": STR,  # what it waits for: the day, Surf, an item, a battle, the story
        "days?": [INT], "flag?": INT, "obj?": INT,
        "trigger?": BOOL,  # a spot you step on or read, not a person
        "lift?": NUM,  # DS: how far up the picture the ground is
    }]),
}

# ----- /api/{rom}/items -----
ITEMS = {
    "maps": Map([{"x": INT, "y": INT, "item": INT, "name": STR, "qty": INT, "hidden": BOOL, "desc": STR,
                  "flag": (INT, NULL),
                  "lift?": NUM}]),  # DS: how high the ground is there, in tiles
    "rope": (INT, NULL),  # the Escape Rope's item number
}

# ----- /api/{rom}/dex and /api/{rom}/dex/{species} -----
DEX = {
    "species": [{"species": INT, "no": INT, "name": STR, "types": [STR], "abilities": [STR],
                 "eggGroups": [STR], "growth": INT, "hp": INT, "catchRate": INT,
                 "gen?": INT, "reg?": (INT, NULL)}],  # regional dex number
    "moves": [STR],
    "items": Map(STR),
}
MON_REF = {"species": INT, "name": STR, "how": STR}
DEX_ENTRY = {
    "species": INT, "no": INT, "name": STR, "gen?": INT, "types": [STR],
    "stats": {"HP": INT, "Atk": INT, "Def": INT, "Spe": INT, "SpA?": INT, "SpD?": INT,
              "Spc?": INT},  # Gen 1 has one Special
    "abilities": [STR], "hiddenAbility?": STR,  # Black and White: one of the abilities, which no wild Pokémon there has
    "catchRate": INT, "expYield": INT,
    "evYield": {"HP?": INT, "Atk?": INT, "Def?": INT, "SpA?": INT, "SpD?": INT, "Spe?": INT},
    "items": [{"name": STR, "chance": INT}], "gender": STR, "eggCycles": INT, "friendship": INT,
    "growth": STR, "eggGroups": [STR],
    "evolutions": [MON_REF], "preEvolution": (NULL, MON_REF), "chain": [[MON_REF]],
    "learnset": [{**MOVE, "level": INT}], "tmhm": [{**MOVE, "tm": STR}], "eggMoves": [MOVE],
    "category": STR, "height": FLOAT, "weight": FLOAT,  # metres and kilograms
    "description": STR,
}

# ----- /api/{rom}/savelayout: reading a Game Boy save file in the browser -----
SAVE_LAYOUT = {
    "format": STR,  # "gb1" or "gbc": which reader
    "offsets": Map(INT),  # where each thing is in the file, by name (wPlayerName as PlayerName...)
    "flagBlocks": [[INT]],  # [offset, bytes] of each set of flags, laid end to end as the flags' numbering
    "species": [INT],  # Gen 1: the Pokédex number for each of the games' own species numbers
    "tmItems": [INT],  # Gen 2: the item number of each TM and HM, in the order the save counts them
}

# ----- /api/{rom}/tileinfo/{map}: what each step is, for the tile inspector -----
TILEINFO = {
    "w": INT, "h": INT,  # in steps; each list below has w × h entries, row by row
    "metatile": [INT],  # the step's metatile (GBA) or block (Game Boy)
    "collision": [INT],  # 0 you can walk there, else blocked
    "elevation": [INT],  # GBA; 0 on the Game Boy
    "behavior": [INT], "behaviorNames": Map(STR),  # what the step is, and a name for each value
    "encounter": [INT],  # 1 land encounters, 2 water, 0 none
}

# ----- /api/{rom}/music: the song each map plays (the Rust engine, Red to Emerald; 404 elsewhere) -----
# /api/{rom}/music/{song}.wav is the song itself, looping from the "smpl" chunk's loop
MUSIC = {"maps": Map(STR)}  # map key -> song (a map without music is left out)

# ----- /api/{rom}/reach: the moves that clear the way, in the order you get them (the Rust engine) -----
REACH = {"moves": [{"id": STR, "moveName": STR, "hm?": INT, "hmItem?": INT, "badge?": INT, "leader?": STR}]}
# /api/{rom}/reach/{have}/{new}: what the move `new` opens for someone who has `have` (ids joined by commas, or
# "none"). Places are in the order you'd get to them.
REACH_OPENED = {
    "opened": [{
        "map": STR, "new": BOOL,  # new: nothing of this map was reachable before
        "rows": [[INT]],  # the new ground, as [y, first x, last x]; on the DS also how many pixels up it's drawn, if any
        "things": [[INT]],  # [x, y] of each item, person, trainer and special Pokémon now within reach
        "land": BOOL, "water": BOOL,  # its first ground or water where wild Pokémon can appear
    }],
    "round": [{"map": STR, "x": INT, "y": INT}],  # obstacles it clears where another way round already led
}

# Route name (as in routes.py, with its path parts) -> schema
ROUTES = {
    "roms": ROMS, "world": WORLD, "encounters": ENCOUNTERS, "trainers": TRAINERS, "npcs": NPCS,
    "events": EVENTS, "items": ITEMS, "dex": DEX, "dex/{species}": DEX_ENTRY, "tileinfo/{map}": TILEINFO, "savelayout": SAVE_LAYOUT,
    "music": MUSIC, "reach": REACH, "reach/{have}/{new}": REACH_OPENED, "move/{id}": MOVE_DETAIL,
}


def validate(value, schema, path: str = "$") -> list[str]:
    """Every way `value` breaks `schema`, as "path: problem" lines; empty when it fits."""
    if schema == ANY:
        return []
    if isinstance(schema, tuple):
        fails = [validate(value, s, path) for s in schema]
        if any(not f for f in fails):
            return []
        return [f"{path}: fits none of {len(schema)} choices: " + " / ".join(f[0] for f in fails if f)]
    if isinstance(schema, str):
        ok = {STR: isinstance(value, str), BOOL: isinstance(value, bool), NULL: value is None,
              INT: isinstance(value, int) and not isinstance(value, bool),
              FLOAT: isinstance(value, float)}[schema]
        return [] if ok else [f"{path}: expected {schema}, got {type(value).__name__} {value!r:.40}"]
    if isinstance(schema, list):
        if not isinstance(value, list):
            return [f"{path}: expected a list, got {type(value).__name__}"]
        out = []
        for i, v in enumerate(value):
            out += validate(v, schema[0], f"{path}[{i}]")
            if len(out) > 20:
                break
        return out
    if isinstance(schema, Map):
        if not isinstance(value, dict):
            return [f"{path}: expected an object of ids, got {type(value).__name__}"]
        out = []
        for k, v in value.items():
            out += validate(v, schema.value, f"{path}[{k!r}]")
            if len(out) > 20:
                break
        return out
    if isinstance(schema, dict):
        if not isinstance(value, dict):
            return [f"{path}: expected an object, got {type(value).__name__}"]
        keys = {k.rstrip("?"): k.endswith("?") for k in schema}
        out = [f"{path}.{k}: not in the contract (add it to web/contract.py)" for k in value if k not in keys]
        for k, optional in keys.items():
            if k in value:
                out += validate(value[k], schema[k + "?" if optional else k], f"{path}.{k}")
            elif not optional:
                out.append(f"{path}.{k}: missing")
        return out
    raise ValueError(f"bad schema at {path}: {schema!r}")
