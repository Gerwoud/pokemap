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
        fighters = [t for m in _json(library, f"{rid}/trainers")[1]["maps"].values() for t in m]
        givers = [who for m in maps for who in m["npcs"] + m["signs"]] + fighters
        gifts = {g["item"] for who in givers for g in who.get("gives", [])}
        assert len(people) > 900 and len(gifts) > 100
        asks = [f"npcsheet/{gfx}.png" for gfx in {n["gfx"] for n in people}] + [f"itemicon/{i}.png" for i in gifts]
        species = [d["species"] for d in _json(library, f"{rid}/dex")[1]["species"]]
        assert species == list(range(1, 650))
        for sp in species:
            assert not validate(_json(library, f"{rid}/dex/{sp}")[1], ROUTES["dex/{species}"]), sp
            asks += [f"pokepic/{sp}.png", f"pokepic/{sp}-shiny.png"]
        bad = [a for a in asks if picture(a)[2][:4] != b"\x89PNG"]
        assert not bad, bad[:20]


def test_trainers_of_black_and_white(library):
    """Every trainer has a team, a picture and, standing on the map, a sprite; the first rival
    battle depends on your starter; and a class looks the same wherever it stands (a trainer
    number read one off would give a Lass the sprite of a Hiker)."""
    ds = [r for r in library.to_json()["roms"] if r["code"][:3] in ("IRB", "IRA")]
    if not ds:
        pytest.skip("no Black or White")
    for rom in ds:
        rid = rom["id"]
        read = lambda name: [t for m in _json(library, f"{rid}/{name}")[1]["maps"].values() for t in m]
        trainers, items = read("trainers"), read("items")
        assert len(trainers) > 400 and len(items) > 400 and all(t["party"] for t in trainers)
        asks = {f"trainerpic/{t['pic']}.png" for t in trainers} | {f"itemicon/{i['item']}.png" for i in items} | {"itemball.png"}
        asks |= {f"npc/{t['gfx']}/down.png" for t in trainers if t["gfx"] is not None}
        bad = [a for a in asks if library.engine.request(f"{rid}/{a}")[2][:4] != b"\x89PNG"]
        assert not bad, bad[:20]
        leader = {t["name"] for t in trainers if t["class"] == "Leader"} & {"Drayden", "Iris"}
        assert leader == {"Drayden" if rom["code"][:3] == "IRB" else "Iris"}
        first = next(t for t in trainers if t["name"] == "Cheren" and t["party"][0]["level"] == 5)
        assert {v["label"]: v["party"][0]["name"] for v in first["variants"]} == {
            "If you chose Snivy": "Tepig", "If you chose Tepig": "Oshawott", "If you chose Oshawott": "Snivy"}
        sprites = {}
        for t in trainers:
            if t["sight"] and t["gfx"] is not None:
                sprites.setdefault(t["pic"], []).append(t["gfx"])
        usual = sum(max(map(g.count, g)) for g in sprites.values())
        assert usual > 0.9 * sum(map(len, sprites.values()))


def test_fallback(library):
    rid = next(iter(library.rust))
    game = library.fallback(rid)
    assert game.id == rid and library.fallback(rid) is game


def test_rooms_have_their_own_name(library):
    """DS: two buildings never share a name, and a Gym can be found by it."""
    ds = [r for r in library.to_json()["roms"] if r["code"][:3] in ("CPU", "IPK", "IPG", "IRB", "IRA")]
    if not ds:
        pytest.skip("no DS game")
    for rom in ds:
        names = [w["name"] for w in rom["worlds"]]
        assert len(names) == len(set(names)), sorted(n for n in set(names) if names.count(n) > 1)
        assert sum(n.endswith(" Gym") for n in names) >= 8, rom["id"]


def test_people_give_the_hms(library):
    """Game Boy: each HM is on the ground or with someone (Gold's Whirlpool comes from a scene)."""
    gb = [r for r in library.to_json()["roms"] if r["code"] and r["game"] in ("Red", "Blue", "Yellow", "Gold", "Silver", "Crystal")]
    if not gb:
        pytest.skip("no Game Boy game")
    for rom in gb:
        maps = lambda name: _json(library, f"{rom['id']}/{name}")[1]["maps"].values()
        names = [g["name"] for m in maps("npcs") for who in m["npcs"] + m["signs"] for g in who.get("gives", [])]
        names += [it["name"] for m in maps("items") for it in m]
        wanted = range(1, 6) if rom["game"] in ("Red", "Blue", "Yellow") else (1, 2, 3, 4, 7)
        assert not [n for n in wanted if not any(x.startswith(f"HM0{n}") for x in names)], rom["game"]


def test_damaged_games(library, tmp_path):
    """A file cut short or full of rubbish is refused or answered; the engine goes on."""
    from web.engine import RustEngine
    path = next((p for p in library.rust.values() if p.stat().st_size <= 32 << 20), None)
    if path is None:
        pytest.skip("no small game")
    good = path.read_bytes()
    for k, hurt in enumerate((b"", good[:100], good[:len(good) // 2], good[:0x1000] + bytes(range(256)) * 64 + good[0x5000:])):
        engine, copy = RustEngine.load(), tmp_path / f"hurt {k}{path.suffix}"
        copy.write_bytes(hurt)
        if engine.add("hurt", copy):
            for what in ("encounters", "trainers", "npcs", "items", "dex/25"):
                assert engine.request(f"hurt/{what}")[0] in (200, 404, 500, 501), what
