"""What the API answers. Every function here handles /api/{rom}/{name}/... for one name.

It gets the game, the query of the URL and the rest of the path, one argument per part. It
returns a dict or list (sent as JSON) or bytes (sent as a PNG), or raises NotFound."""
from __future__ import annotations

import inspect


from web.config import MAX_ZOOM, MIN_ZOOM
from web.game import Game, NotFound
from web.images import EMPTY_PNG, png_bytes, rgb_of

ROUTES: dict[tuple[str, int], tuple] = {}  # (name, number of path parts after it) -> (function, needs)


def route(name: str, needs: str | None = None):
    """Register a function for a name. `needs` is a part of the game that must have been read."""
    def add(fn):
        ROUTES[(name, len(inspect.signature(fn).parameters) - 2)] = (fn, needs)
        return fn
    return add


def answer(game: Game, query: dict, name: str, *args: str):
    fn, needs = ROUTES.get((name, len(args)), (None, None))
    if fn is None:
        raise NotFound("not found")
    if needs and getattr(game, needs) is None:
        raise NotFound("not available for this game")
    return fn(game, query, *args)


def number(name: str) -> int:
    """25.png -> 25"""
    return int(name.removesuffix(".png"))


# ---------- maps ----------
def find_world(game: Game, wid: str):
    if wid not in game.world_by_id:
        raise NotFound("unknown world")
    return game.world_by_id[wid]


@route("world")
def world(game, query, wid):
    if wid.endswith(".png"):  # the whole world as one picture
        return png_bytes(game.world_png(find_world(game, wid[:-4])))
    return game.world_detail(find_world(game, wid))


def _tile(game, make, wid, z, x, y):
    w = find_world(game, wid)
    if not MIN_ZOOM <= int(z) <= MAX_ZOOM:
        raise NotFound("zoom out of range")
    return make(w, int(z), int(x), number(y)) or EMPTY_PNG


@route("tiles")
def tiles(game, query, wid, z, x, y):
    return _tile(game, game.tile_png, wid, z, x, y)


@route("atiles")
def animated_tiles(game, query, wid, z, x, y):
    return _tile(game, game.anim_tile_png, wid, z, x, y)


@route("door")
def door(game, query, key, x, y):
    """Closed and 3 opening frames, side by side."""
    return game.png(("door", key, int(x), number(y)), lambda: game.door_sheet(key, int(x), number(y)), "not a door")


@route("arrow.png")
def arrow(game, query):
    return game.png(("arrow",), game.arrow_sheet, "no arrow sprite")


@route("terrain")
def terrain(game, query, name):
    """Walls, water, grass and ledges."""
    key = name.removesuffix(".png")
    return game.png(("terrain", key), lambda: game.terrain_rgba(key), "no image")


@route("tileinfo")
def tileinfo(game, query, key):
    return game.tile_info(key)


# ---------- Pokémon ----------
@route("encounters")
def encounters(game, query):
    enc = game.encounters_json()
    if game.dex and game.dex.stats is not None:
        # What wild Pokémon can be holding, for the encounter tooltips.
        held = {sp: game.dex.held_items(int(sp)) for sp in enc["species"]}
        enc = {**enc, "held": {sp: items for sp, items in held.items() if items}}
    return enc


@route("encmask")
def encmask(game, query, key, name):
    """?c=rrggbb: where that kind of encounter happens, for the species heatmap."""
    group = name.removesuffix(".png")
    color = query.get("c", ["f2c94c"])[0][:6]
    return game.png(("encmask", key, group, color), lambda: game.encounter_mask(key, group, rgb_of(color)), "no image")


def _icon(game, name, frames):
    sp = number(name)
    return game.png(("icon", sp, frames), lambda: game.mon_icon(sp, frames), "no icon")


@route("icon")
def icon(game, query, name):
    return _icon(game, name, 1)


@route("iconsheet")
def iconsheet(game, query, name):
    return _icon(game, name, 2)


@route("dex", needs="dex")
def dex(game, query):
    moves = [game.dex.move_name(mv) for mv in range(getattr(game.dex, "move_count", 355))] if game.dex.move_names_base is not None else []
    names = game.item_names()
    return {"species": game.dex.index(), "moves": moves, "items": names}


@route("dex", needs="dex")
def dex_entry(game, query, species):
    detail = game.dex.detail(int(species))
    if not detail:
        raise NotFound("unknown species")
    return detail


@route("move", needs="dex")
def move(game, query, mv):
    """One move for its own window: its numbers and, where the game has them, what it does."""
    detail = game.dex.move_detail(int(mv)) if mv.isdigit() else None
    if not detail:
        raise NotFound("unknown move")
    return detail


@route("battle", needs="battle")
def battle(game, query):
    """Everything the team simulator needs: moves, type chart, species and trainer teams."""
    return game.battle.to_json()


@route("battleart", needs="battle_art")
def battleart(game, query, name):
    """The battle screen's graphics: bg{n}, boxme, boxfoe (pairme, pairfoe in
    double battles), textbox, bars, font, smallfont, back{species}."""
    art, name = game.battle_art, name.removesuffix(".png")
    if name == "info":
        return art.to_json()
    kind = name.rstrip("0123456789")
    n = int(name[len(kind):] or 0)
    make = {"bg": lambda: art.background(n), "back": lambda: art.back(n), "boxme": lambda: art.box(True),
            "boxfoe": lambda: art.box(False), "pairme": lambda: art.box(True, True),
            "pairfoe": lambda: art.box(False, True), "textbox": art.text_box, "bars": art.bars,
            "font": lambda: art.font("font"), "smallfont": lambda: art.font("smallfont"),
            "darkfont": lambda: art.font("darkfont")}.get(kind)
    if make is None:
        raise NotFound("unknown image")
    return game.png(("battleart", name), make, "no image")


@route("summaryart", needs="summary_art")
def summaryart(game, query, name):
    """The summary screen's graphics (FireRed and LeafGreen): info, skills, moves (pages without words), types."""
    art, name = game.summary_art, name.removesuffix(".png")
    make = {"info": lambda: art.page("info"), "skills": lambda: art.page("skills"), "moves": lambda: art.page("moves"),
            "types": art.types}.get(name)
    if make is None:
        raise NotFound("unknown image")
    return game.png(("summaryart", name), make, "no image")


@route("pokepic", needs="dex")
def pokepic(game, query, name):
    """{species}.png, or {species}-shiny.png with the shiny palette."""
    name = name.removesuffix(".png")
    shiny, species = name.endswith("-shiny"), int(name.removesuffix("-shiny"))
    return game.png(("poke", species, shiny), lambda: game.dex.pic_rgba(species, shiny), "no image")


# ---------- people and things ----------
@route("savelayout")
def savelayout(game, query):
    """Where the save file keeps things, so the page can read one without sending it anywhere."""
    return game.save_layout()


@route("trainers")
def trainers(game, query):
    return game.trainers_json()


@route("trainerpic")
def trainerpic(game, query, name):
    pic = number(name)
    return game.png(("pic", pic), lambda: game.trainer_pic(pic), "no image")


@route("npcs")
def npcs(game, query):
    return game.npcs_json()


@route("npc")
def npc(game, query, gfx, facing):
    facing = facing.removesuffix(".png")
    return game.png(("npc", int(gfx), facing), lambda: game.npc_sprite(int(gfx), facing), "no image")


@route("npcsheet")
def npcsheet(game, query, name):
    """Walking sheet: 4 directions × (standing, 2 steps)."""
    gfx = number(name)
    return game.png(("sheet", gfx), lambda: game.npc_sheet(gfx), "no image")


@route("events")
def events(game, query):
    return game.events_json()


# ---------- Mirage Island (Ruby, Sapphire, Emerald) ----------
@route("mirage")
def mirage(game, query):
    info = game.mirage() if hasattr(game, "mirage") else None
    if info is None:
        raise NotFound("no Mirage Island")
    return info


@route("mirage.png")
def mirage_png(game, query):
    return game.png(("mirage",), lambda: game.mirage_png() if hasattr(game, "mirage_png") else None, "no Mirage Island")


# ---------- secret bases (Emerald) ----------
@route("secretbases", needs="secret_bases")
def secretbases(game, query):
    """Where the bases are, and every decoration."""
    sb = game.secret_bases
    return {"maps": sb.by_map, "decorations": sb.decorations, "max": 16}


@route("secretbase", needs="secret_bases")
def secretbase(game, query, base):
    """{id}: the room behind that spot. {id}.png: its picture. {id}-tiles.png: the metatiles decorations are made of."""
    sb, name = game.secret_bases, base.removesuffix(".png")
    if name.endswith("-tiles"):
        n = int(name.removesuffix("-tiles"))
        return game.png(("basetiles", n // 10), lambda: sb.atlas(n), "no image")
    if base.endswith(".png"):
        m = sb.room_map(int(name))
        if m is None:
            raise NotFound("no such base")
        return game.png(("baseroom", m.key), lambda: game.renderer.render_map(m), "no image")
    room = sb.room(int(name))
    if room is None:
        raise NotFound("no such base")
    return room


@route("items")
def items(game, query):
    return game.items_json()


@route("itemball.png")
def itemball(game, query):
    return game.png(("itemball",), game.item_ball, "no image")


@route("itemicon")
def itemicon(game, query, name):
    item = number(name)
    return game.png(("item", item), lambda: game.item_icon(item), "no image")
