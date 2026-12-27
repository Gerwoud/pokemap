"""Every loaded game answers the API in the shape web/contract.py describes.

One test per game and route; a failure lists each field that's missing, extra or of another type,
with its path. A new field goes into the contract first (with what it means), so the frontend and
every generation's backend agree on it."""
from __future__ import annotations

import json

import pytest

from web.contract import ROUTES, validate
from web.game import NotFound
from web.routes import answer

SAMPLE_SPECIES = (1, 25, 133, 150, 151, 201, 249, 386, 493, 649)  # those a game has


@pytest.fixture(scope="session")
def library():
    from web.config import ROM_DIR
    if not ROM_DIR.is_dir():
        pytest.skip(f"no ROM folder at {ROM_DIR}")
    from web.library import Library
    lib = Library()
    if not lib.games:
        pytest.skip("no ROMs to check")
    return lib


def _games():
    """Game ids, for the test names; read without loading the games."""
    import re
    from web.config import ROM_DIR
    from web.library import KINDS
    if not ROM_DIR.is_dir():
        return []
    return sorted({re.sub(r"[^a-z0-9]+", "-", p.stem.lower()).strip("-")
                   for p in ROM_DIR.iterdir() if p.suffix.lower() in KINDS})


def _check(value, route):
    value = json.loads(json.dumps(value))  # as the browser gets it
    problems = validate(value, ROUTES[route])
    assert not problems, f"{route}: {len(problems)} problems\n" + "\n".join(problems[:40])


def _call(game, *args):
    try:
        return answer(game, {}, *args)
    except NotFound:
        return None


def test_roms(library):
    _check(library.to_json(), "roms")


@pytest.mark.parametrize("gid", _games())
@pytest.mark.parametrize("route", ["encounters", "trainers", "npcs", "events", "items", "dex"])
def test_route(library, gid, route):
    game = library.games.get(gid) or pytest.skip("not loaded")
    value = _call(game, route)
    if value is None:
        pytest.skip(f"{route} not available for {game.name}")
    _check(value, route)


@pytest.mark.parametrize("gid", _games())
def test_worlds(library, gid):
    game = library.games.get(gid) or pytest.skip("not loaded")
    for w in game.worlds:
        _check(_call(game, "world", w.id), "world")


@pytest.mark.parametrize("gid", _games())
def test_dex_entries(library, gid):
    game = library.games.get(gid) or pytest.skip("not loaded")
    if game.dex is None:
        pytest.skip("no Pokédex")
    for sp in SAMPLE_SPECIES:
        value = _call(game, "dex", str(sp))
        if value is not None:
            _check(value, "dex/{species}")


@pytest.mark.parametrize("gid", _games())
def test_moves(library, gid):
    game = library.games.get(gid) or pytest.skip("not loaded")
    if game.dex is None:
        pytest.skip("no Pokédex")
    for mv in (1, 33, 85, 98, 165, 251, 354):
        value = _call(game, "move", str(mv))
        if value is not None:
            _check(value, "move/{id}")


@pytest.mark.parametrize("gid", _games())
def test_save_layout(library, gid):
    game = library.games.get(gid) or pytest.skip("not loaded")
    value = _call(game, "savelayout")
    if value is None:
        pytest.skip("its save layout is in the page")
    _check(value, "savelayout")


@pytest.mark.parametrize("gid", _games())
def test_terrain(library, gid):
    """The tile inspector's data, and the terrain overlay, for the first maps of the main world."""
    game = library.games.get(gid) or pytest.skip("not loaded")
    keys = [p.map.key for p in game.worlds[0].placed[:5]]
    for key in keys:
        info = _call(game, "tileinfo", key)
        if info is None:
            pytest.skip("no terrain for this game")
        _check(info, "tileinfo/{map}")
        assert all(len(info[k]) == info["w"] * info["h"] for k in ("metatile", "collision", "behavior", "encounter"))
        png = _call(game, "terrain", f"{key}.png")
        assert isinstance(png, bytes) and png[:8] == b"\x89PNG\r\n\x1a\n", f"terrain {key}: not a PNG"


@pytest.mark.parametrize("gid", _games())
def test_images(library, gid):
    """The pictures the page asks for every game are PNGs."""
    game = library.games.get(gid) or pytest.skip("not loaded")
    w = game.worlds[0]
    asks = [("tiles", w.id, "0", "0", "0"), ("atiles", w.id, "0", "0", "0")]
    if game.encounters:
        asks.append(("icon", "25.png"))
    if game.dex:
        asks.append(("pokepic", "25.png"))
    for ask in asks:
        data = _call(game, *ask)
        assert isinstance(data, bytes) and data[:8] == b"\x89PNG\r\n\x1a\n", f"{ask}: not a PNG"
