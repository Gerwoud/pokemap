"""The server with the Rust engine (web/engine.py): it takes the games it reads, its answers fit
web/contract.py, and the Python reader stands in for a request it doesn't answer. Skipped when
pokemap-rs isn't built."""
from __future__ import annotations

import json

import pytest

from web.contract import ROUTES, validate


@pytest.fixture(scope="module")
def library():
    from web.config import ROM_DIR
    from web.engine import RustEngine
    from web.library import Library
    engine = RustEngine.load()
    if engine is None:
        pytest.skip("pokemap-rs isn't built (cargo build --release)")
    if not ROM_DIR.is_dir():
        pytest.skip(f"no ROM folder at {ROM_DIR}")
    lib = Library(engine)
    if not lib.rust:
        pytest.skip("no game the engine reads")
    return lib


def _json(lib, path):
    status, ctype, body = lib.engine.request(path)
    assert ctype == "application/json", path
    return status, json.loads(body)


def test_roms(library):
    roms = library.to_json()
    assert not validate(roms, ROUTES["roms"])
    assert [r["id"] for r in roms["roms"]] == [rid for rid in library.order if rid in library.rust or rid in library.games]


@pytest.mark.parametrize("route", ["encounters", "trainers", "npcs", "events", "items", "dex", "dex/25", "move/33", "music"])
def test_answers(library, route):
    for rid in library.rust:
        status, value = _json(library, f"{rid}/{route}")
        if status == 404:
            continue  # what this game doesn't have (music on the GBA)
        assert status == 200, (rid, route, value)
        problems = validate(value, ROUTES[{"dex/25": "dex/{species}", "move/33": "move/{id}"}.get(route, route)])
        assert not problems, f"{rid} {route}: " + "\n".join(problems[:20])


def test_people_have_pictures(library):
    """Black and White: everyone standing on a map has a sprite, every gift an icon, and the
    Pokédex a page and a portrait for each Pokémon."""
    ds = [r["id"] for r in library.to_json()["roms"] if r["code"][:3] in ("IRB", "IRA")]
    if not ds:
        pytest.skip("no Black or White")
    for rid in ds:
        picture = lambda path: library.engine.request(f"{rid}/{path}")
        maps = _json(library, f"{rid}/npcs")[1]["maps"].values()
        people = [n for m in maps for n in m["npcs"]]
        gifts = {g["item"] for m in maps for who in m["npcs"] + m["signs"] for g in who.get("gives", [])}
        assert len(people) > 900 and len(gifts) > 100
        asks = [f"npcsheet/{gfx}.png" for gfx in {n["gfx"] for n in people}] + [f"itemicon/{i}.png" for i in gifts]
        species = [d["species"] for d in _json(library, f"{rid}/dex")[1]["species"]]
        assert species == list(range(1, 650))
        for sp in species:
            assert not validate(_json(library, f"{rid}/dex/{sp}")[1], ROUTES["dex/{species}"]), sp
            asks += [f"pokepic/{sp}.png", f"pokepic/{sp}-shiny.png"]
        bad = [a for a in asks if picture(a)[2][:4] != b"\x89PNG"]
        assert not bad, bad[:20]


def test_fallback(library):
    rid = next(iter(library.rust))
    game = library.fallback(rid)
    assert game.id == rid and library.fallback(rid) is game
