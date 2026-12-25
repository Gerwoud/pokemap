"""What the API answers. Every function here handles /api/{rom}/{name}/... for one name.

It gets the game, the query of the URL and the rest of the path, one argument per part. It
returns a dict or list (sent as JSON) or bytes (sent as a PNG), or raises NotFound."""
from __future__ import annotations

import inspect

import numpy as np

from gba.maps.render import render_world
from gba.maps.terrain import terrain_rgba, tile_info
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
    if wid.endswith(".png") and game.renderer is not None:
        return png_bytes(render_world(game.renderer, find_world(game, wid[:-4])))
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


@route("door", needs="doors")
def door(game, query, key, x, y):
    """Closed and 3 opening frames, side by side."""
    m = game.map_or_404(key)
    return game.png(("door", key, int(x), number(y)), lambda: game.doors.sheet(m, int(x), number(y)), "not a door")


@route("arrow.png", needs="field_effects")
def arrow(game, query):
    return game.png(("arrow",), game.field_effects.arrow_sheet, "no arrow sprite")


def _terrain(game, key):
    m = game.map_or_404(key)
    return m, (game.encounters.map_grids(m)[0] if game.encounters else np.zeros((m.height, m.width), dtype=np.uint8))


@route("terrain", needs="renderer")
def terrain(game, query, name):
    """Walls, water, grass and ledges."""
    m, enc = _terrain(game, name.removesuffix(".png"))
    return game.png(("terrain", m.key), lambda: terrain_rgba(game.rom, m, enc), "no image")


@route("tileinfo", needs="renderer")
def tileinfo(game, query, key):
    return tile_info(game.rom, *_terrain(game, key))


# ---------- Pokémon ----------
@route("encounters")
def encounters(game, query):
    enc = game.encounters.to_json() if game.encounters else {"maps": {}, "species": {}}
    if game.dex and game.dex.stats is not None:
        # What wild Pokémon can be holding, for the encounter tooltips.
        held = {sp: game.dex.held_items(int(sp)) for sp in enc["species"]}
        enc = {**enc, "held": {sp: items for sp, items in held.items() if items}}
    return enc


@route("encmask", needs="encounters")
def encmask(game, query, key, name):
    """?c=rrggbb: where that kind of encounter happens, for the species heatmap."""
    group = name.removesuffix(".png")
    color = query.get("c", ["f2c94c"])[0][:6]
    return game.png(("encmask", key, group, color), lambda: game.encounter_mask(key, group, rgb_of(color)), "no image")


def _icon(game, name, frames):
    sp = number(name)
    return game.png(("icon", sp, frames), lambda: game.encounters.icon_rgba(sp, frames), "no icon")


@route("icon", needs="encounters")
def icon(game, query, name):
    return _icon(game, name, 1)


@route("iconsheet", needs="encounters")
def iconsheet(game, query, name):
    return _icon(game, name, 2)


@route("dex", needs="dex")
def dex(game, query):
    moves = [game.dex.move_name(mv) for mv in range(getattr(game.dex, "move_count", 355))] if game.dex.move_names_base is not None else []
    names = {i: v["name"] for i, v in game.items.items.items()} if game.items else {}
    return {"species": game.dex.index(), "moves": moves, "items": names}


@route("dex", needs="dex")
def dex_entry(game, query, species):
    detail = game.dex.detail(int(species))
    if not detail:
        raise NotFound("unknown species")
    return detail


@route("battle", needs="battle")
def battle(game, query):
    """Everything the team simulator needs: moves, type chart, species and trainer teams."""
    return game.battle.to_json()


@route("battleart", needs="battle_art")
def battleart(game, query, name):
    """The battle screen's graphics: bg{n}, boxme, boxfoe, textbox, bars, font, smallfont, back{species}."""
    art, name = game.battle_art, name.removesuffix(".png")
    if name == "info":
        return art.to_json()
    kind = name.rstrip("0123456789")
    n = int(name[len(kind):] or 0)
    make = {"bg": lambda: art.background(n), "back": lambda: art.back(n), "boxme": lambda: art.box(True),
            "boxfoe": lambda: art.box(False), "textbox": art.text_box, "bars": art.bars,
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
@route("trainers")
def trainers(game, query):
    return {"maps": game.trainers.by_map if game.trainers else {}}


@route("trainerpic", needs="trainers")
def trainerpic(game, query, name):
    pic = number(name)
    return game.png(("pic", pic), lambda: game.trainers.pic_rgba(pic), "no image")


@route("npcs")
def npcs(game, query):
    badges = []
    if game.npcs and game.npcs.badges:
        for flag, b in sorted(game.npcs.badges.by_flag.items()):
            leader = game.trainers.trainer(b["leader"])["name"] if game.trainers else ""
            badges.append({"flag": flag, "badge": b["badge"], "leader": leader})
    return {"maps": game.npcs.by_map if game.npcs else {}, "badges": badges, "fly": game.fly, "roamers": game.roamers}


@route("npc", needs="sprites")
def npc(game, query, gfx, facing):
    facing = facing.removesuffix(".png")
    return game.png(("npc", int(gfx), facing), lambda: game.sprites.render(int(gfx), facing), "no image")


@route("npcsheet", needs="field_effects")
def npcsheet(game, query, name):
    """Walking sheet: 4 directions × (standing, 2 steps)."""
    gfx = number(name)
    return game.png(("sheet", gfx), lambda: game.sprites.sheet(gfx), "no image")


@route("events")
def events(game, query):
    return {"maps": game.events.by_map if game.events else {}}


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
    rope = next((i for i, it in game.items.items.items() if it["name"] == "Escape Rope"), None) if game.items else None
    return {"maps": game.items.by_map if game.items else {}, "rope": rope}


@route("itemball.png", needs="items")
def itemball(game, query):
    gfx = game.items.ball_gfx_id
    return game.png(("itemball",), lambda: None if gfx is None else game.sprites.render(gfx), "no image")


@route("itemicon", needs="items")
def itemicon(game, query, name):
    item = number(name)
    return game.png(("item", item), lambda: game.items.icon_rgba(item), "no image")
