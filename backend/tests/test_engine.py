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


GEN5 = ("IRB", "IRA", "IRE", "IRD")  # Black, White, Black 2, White 2


@pytest.mark.parametrize("route", ["encounters", "trainers", "npcs", "events", "items", "dex", "dex/25", "move/33", "music", "reach"])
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
    ds = [r["id"] for r in library.to_json()["roms"] if r["code"][:3] in GEN5]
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


def test_people_of_platinum_and_heartgold(library):
    """Everyone has a sprite and every gift an icon; the texts belong to who says them; and trees,
    rocks and boulders say which HM and badge they need."""
    ds = [r for r in library.to_json()["roms"] if r["code"] in ("CPUE", "IPKE", "IPGE")]
    if not ds:
        pytest.skip("no Platinum, HeartGold or SoulSilver")
    for rom in ds:
        rid, platinum = rom["id"], rom["code"] == "CPUE"
        maps = _json(library, f"{rid}/npcs")[1]["maps"]
        people, signs, obstacles = ([x for m in maps.values() for x in m[kind]] for kind in ("npcs", "signs", "obstacles"))
        assert len(people) > 1500 and len(signs) > 500 and len(obstacles) > 150
        gifts = {g["name"]: g["item"] for who in people + signs for g in who.get("gives", [])}
        assert len(gifts) > 70
        # the same person gives each version its own
        assert {"IPKE": "Silver Wing", "IPGE": "Rainbow Wing", "CPUE": "Old Charm"}[rom["code"]] in gifts
        asks = {f"npcsheet/{n['gfx']}.png" for n in people} | {f"npc/{o['gfx']}/down.png" for o in obstacles} | {f"itemicon/{i}.png" for i in gifts.values()}
        bad = [a for a in asks if library.engine.request(f"{rid}/{a}")[2][:4] != b"\x89PNG"]
        assert not bad, bad[:20]
        said = {t for who in people + signs for t in who["texts"]}
        assert ("Twinleaf Town Fresh and Free!" if platinum else "Wow, your Pokégear is impressive!") in said
        needs = {(o["moveName"], o["badge"], o["leader"]) for o in obstacles}
        assert needs == ({("Rock Smash", 1, "Roark"), ("Cut", 2, "Gardenia"), ("Strength", 6, "Byron")} if platinum else
                         {("Rock Smash", 1, "Falkner"), ("Cut", 2, "Bugsy"), ("Strength", 3, "Whitney")})


def test_pokedex_of_platinum_and_heartgold(library):
    """All 493 have a page, a picture and a shiny one; and what each game stores its own way is read:
    sizes, regional numbers, egg moves, and how to evolve where the place for it isn't in the game."""
    ds = [r for r in library.to_json()["roms"] if r["code"] in ("CPUE", "IPKE", "IPGE")]
    if not ds:
        pytest.skip("no Platinum, HeartGold or SoulSilver")
    for rom in ds:
        rid, platinum = rom["id"], rom["code"] == "CPUE"
        species = _json(library, f"{rid}/dex")[1]["species"]
        assert len(species) == 493
        assert sum(d["reg"] is not None for d in species) == (210 if platinum else 256)
        pages = {d["species"]: _json(library, f"{rid}/dex/{d['species']}")[1] for d in species}
        bad = [(sp, p) for sp, page in pages.items() for p in validate(page, ROUTES["dex/{species}"])]
        assert not bad, bad[:5]
        bad = [f"{sp}{kind}" for sp in pages for kind in ("", "-shiny") if library.engine.request(f"{rid}/pokepic/{sp}{kind}.png")[2][:4] != b"\x89PNG"]
        assert not bad, bad[:20]
        pikachu = pages[25]
        assert pikachu["stats"] == {"HP": 35, "Atk": 55, "Def": 30, "SpA": 50, "SpD": 40, "Spe": 90}
        assert (pikachu["height"], pikachu["weight"], pikachu["eggMoves"][0]["name"]) == (0.4, 6.0, "Reversal")
        assert pages[83]["name"] == "Farfetch’d"
        assert ("not in this game" in pages[462]["preEvolution"]["how"]) != platinum
        quick = _json(library, f"{rid}/move/98")[1]
        assert (quick["name"], quick["category"], quick["power"], quick["priority"]) == ("Quick Attack", "Physical", 40, 1)


def test_gifts_of_platinum_and_heartgold(library):
    """Who hands you which Pokémon: the starters, eggs, prizes (each version its own), what every
    fossil turns into, and the trades with the Pokémon they want."""
    ds = [r for r in library.to_json()["roms"] if r["code"] in ("CPUE", "IPKE", "IPGE")]
    if not ds:
        pytest.skip("no Platinum, HeartGold or SoulSilver")
    for rom in ds:
        rid, platinum = rom["id"], rom["code"] == "CPUE"
        events = [e for m in _json(library, f"{rid}/events")[1]["maps"].values() for e in m if e["kind"] not in ("wild", "shop")]
        assert not validate({"maps": {"x": events}}, ROUTES["events"])
        given = {(e["kind"], tuple(m["name"] for m in e["mons"]), e["mons"][0]["level"]) for e in events}
        trades = {(n["trade"]["name"], n["trade"]["nickname"], n["trade"]["ot"], n["trade"]["requestName"])
                  for m in _json(library, f"{rid}/npcs")[1]["maps"].values() for n in m["npcs"] if "trade" in n}
        fossils = {m["needs"]: m["name"] for e in events for m in e["mons"] if "needs" in m}
        assert len(fossils) == 7 and fossils["Old Amber"] == "Aerodactyl" and fossils["Skull Fossil"] == "Cranidos"
        if platinum:
            assert {("gift", ("Turtwig", "Chimchar", "Piplup"), 5), ("egg", ("Togepi",), 1), ("egg", ("Riolu",), 1),
                    ("gift", ("Eevee",), 20), ("gift", ("Porygon",), 25)} <= given
            assert trades == {("Abra", "Kazza", "Hilary", "Machop"), ("Chatot", "Charap", "Norton", "Buizel"),
                              ("Haunter", "Gaspar", "Mindy", "Medicham"), ("Magikarp", "Foppa", "Meister", "Finneon")}
        else:
            own = "Ekans" if rom["code"] == "IPKE" else "Sandshrew"
            assert {("gift", ("Chikorita", "Cyndaquil", "Totodile"), 5), ("prize", ("Abra", own, "Dratini"), 15),
                    ("gift", ("Shuckle",), 20), ("gift", ("Spearow",), 20), ("egg", ("Togepi",), 1),
                    ("gift", ("Treecko", "Torchic", "Mudkip"), 5)} <= given
            assert len(trades) == 9 and ("Onix", "Rocky", "Rudy", "Bellsprout") in trades


# A shop of each DS game with something only it sells, and how many shops there are: (code, map, item, price, shops)
SHOPS = [("CPU", "Veilstone Store (3)", "TM15 Hyper Beam", 7500, 35), ("CPU", "Canalave City Poké Mart", "Repeat Ball", 1000, 35),
         ("IPK", "Mahogany Town House 1", "TinyMushroom", 500, 47), ("IPG", "Goldenrod City Poké Mart, room 5", "TM70 Flash", 1000, 47),
         ("IRB", "Undella Town Pokémon Center", "Dive Ball", 1000, 36), ("IRA", "Icirrus City Pokémon Center", "TM14 Blizzard", 70000, 36),
         ("IRE", "Humilau City Pokémon Center", "Dive Ball", 1000, 48), ("IRD", "Humilau City Pokémon Center", "Dive Ball", 1000, 48)]
# What the shop every town has sells from how many badges, in Generation IV and V.
STEPS = {"Poké Ball": (0, 0), "Super Potion": (1, 1), "Great Ball": (3, 1), "Hyper Potion": (5, 3), "Ultra Ball": (5, 5),
         "Max Potion": (7, 7), "Full Restore": (8, 8)}


def test_shops_of_the_ds_games(library):
    """Every clerk has their stock, with prices and icons, and the shop every town has says what it only
    sells from a number of badges."""
    ds = [r for r in library.to_json()["roms"] if r["code"][:3] in {s[0] for s in SHOPS}]
    if not ds:
        pytest.skip("no DS game")
    for rom in ds:
        rid, code = rom["id"], rom["code"][:3]
        names = {m["key"]: m["name"] for w in rom["worlds"] for m in w["maps"]}
        shops = [(names[k], e) for k, m in _json(library, f"{rid}/events")[1]["maps"].items() for e in m if e["kind"] == "shop"]
        assert not validate({"maps": {"x": [e for _, e in shops]}}, ROUTES["events"])
        for _, where, item, price, count in [s for s in SHOPS if s[0] == code]:
            assert len(shops) == count
            assert any(n == where and i["name"] == item and i["price"] == price for n, e in shops for i in e["items"]), (where, item)
        assert all(e["gfx"] is not None for _, e in shops)
        bad = [i for i in {i["id"] for _, e in shops for i in e["items"]} if library.engine.request(f"{rid}/itemicon/{i}.png")[2][:4] != b"\x89PNG"]
        assert not bad, bad
        common = [e["items"] for _, e in shops if any("badges" in i for i in e["items"])]
        assert len(common) > 10 and all(c == common[0] and len(c) == 19 for c in common)
        badges = {i["name"]: i.get("badges", 0) for i in common[0]}
        assert all(badges[name] == steps[code in GEN5] for name, steps in STEPS.items()), badges


def test_trainers_of_black_and_white(library):
    """Every trainer has a team, a picture and, standing on the map, a sprite; the first rival
    battle depends on your starter; and a class looks the same wherever it stands (a trainer
    number read one off would give a Lass the sprite of a Hiker)."""
    ds = [r for r in library.to_json()["roms"] if r["code"][:3] in GEN5]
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
        assert leader == {"Iris" if rom["code"][:3] == "IRA" else "Drayden"}
        second = rom["game"].endswith("2")
        first = next(t for t in trainers if t["name"] == ("Rival" if second else "Cheren") and t["party"][0]["level"] == 5)
        assert {v["label"]: v["party"][0]["name"] for v in first["variants"]} == {
            "If you chose Snivy": "Tepig", "If you chose Tepig": "Oshawott", "If you chose Oshawott": "Snivy"}
        if second:  # the Gym Leaders have a team for each mode, with a number of their own
            modes = [[v["label"] for v in t["variants"]] for t in trainers if t["class"] == "Leader"]
            assert modes == [["Normal Mode", "Challenge Mode"]] * 8
        sprites = {}
        for t in trainers:
            if t["sight"] and t["gfx"] is not None:
                sprites.setdefault(t["pic"], []).append(t["gfx"])
        usual = sum(max(map(g.count, g)) for g in sprites.values())
        assert usual > 0.9 * sum(map(len, sprites.values()))


def test_fallback(library):
    rid = next((r["id"] for r in library.to_json()["roms"] if r["id"] in library.rust and not r["game"].endswith(" 2")), None)
    if rid is None:
        pytest.skip("only games Python doesn't read")
    game = library.fallback(rid)
    assert game.id == rid and library.fallback(rid) is game


def test_rooms_have_their_own_name(library):
    """DS: two buildings never share a name, and a Gym can be found by it."""
    ds = [r for r in library.to_json()["roms"] if r["code"][:3] in ("CPU", "IPK", "IPG", *GEN5)]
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


def test_vending_machines_have_prices(library):
    """GBA: a drink from a machine is bought, not given, and costs what the shops ask for it."""
    gba = [r for r in library.to_json()["roms"] if r["game"] in ("FireRed", "LeafGreen", "Ruby", "Sapphire", "Emerald")]
    if not gba:
        pytest.skip("no GBA game")
    for rom in gba:
        machines = [s["gives"] for m in _json(library, f"{rom['id']}/npcs")[1]["maps"].values() for s in m["npcs"] + m["signs"]
                    if "Lemonade" in [g["name"] for g in s.get("gives", [])]]
        assert machines and all({g["name"]: g.get("price") for g in gives} == {"Fresh Water": 200, "Soda Pop": 300, "Lemonade": 350}
                                for gives in machines), rom["game"]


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


def test_changed_copies_are_read(library, tmp_path):
    """A randomized Game Boy game (other numbers here and there) is recognised as the game it was;
    one where everything has moved isn't."""
    from web.engine import RustEngine
    games = [(rid, path) for rid, path in library.rust.items() if path.suffix in (".gb", ".gbc")]
    if not games:
        pytest.skip("no Game Boy games")
    for rid, path in games:
        data = bytearray(path.read_bytes())
        moved = data[:0x200] + data[0x210:] + bytes(16)
        for at in range(0x8000, len(data), 0x4000):
            data[at + 0x3FF0:at + 0x4000] = bytes(16)  # the end of each bank
        for name, content, known in (("changed", data, True), ("moved", moved, False)):
            copy = tmp_path / f"{name}{path.suffix}"
            copy.write_bytes(content)
            assert RustEngine.load().add("copy", copy) == known, (rid, name)


# What a move opens, as the games' own walkthroughs have it: (have, new, maps that must open, maps that mustn't,
# items that must be there), by the game's region.
OPENS = {
    "Kanto": [("none", "cut", ["Rock Tunnel", "Lavender Town", "Saffron City"], ["Cinnabar Island"], []),
              ("cut,strength", "surf", ["Cinnabar Island", "Power Plant", "Seafoam Islands"], ["Lavender Town"], [])],
    "Johto": [("none", "cut", ["Goldenrod City", "Ecruteak City"], ["Cianwood City", "Saffron City"], []),
              ("cut,strength", "surf", ["Cianwood City", "Route 27"], ["Goldenrod City", "Whirl Islands"], []),
              ("cut,strength,surf", "whirlpool", ["Whirl Islands"], ["Cianwood City"], []),
              ("cut,rocksmash,strength,surf,whirlpool", "waterfall", ["Victory Road", "Saffron City"], ["Blackthorn City"], []),
              ("cut,rocksmash,strength,surf,whirlpool,waterfall", "rockclimb", ["Embedded Tower"], ["Mt. Moon"], [("National Park", "Shiny Stone")])],
    "Sinnoh": [("none", "rocksmash", ["Oreburgh Gate"], ["Eterna City", "Hearthome City"], [("Oreburgh Gate (2)", "TM70 Flash")]),
               ("rocksmash", "cut", ["Old Chateau"], ["Canalave City", "Celestic Town"], [("Route 212", "Zinc")]),
               ("rocksmash,cut", "surf", ["Canalave City", "Iron Island"], ["Snowpoint City", "Victory Road"], []),
               ("rocksmash,cut,surf", "strength", ["Snowpoint City"], ["Lake Acuity", "Spear Pillar"], [("Route 217", "HM08 Rock Climb")]),
               ("rocksmash,cut,surf,strength", "rockclimb", ["Lake Acuity", "Spear Pillar"], ["Victory Road"], []),
               ("rocksmash,cut,surf,strength,rockclimb", "waterfall", ["Victory Road", "Fight Area", "Stark Mountain"], [], [])],
    "Hoenn": [("none", "cut", [], ["Dewford Town", "Mauville City", "Fortree City"], []),
              ("cut,rocksmash,strength", "surf", ["Fortree City", "Mossdeep City"], ["Sootopolis City", "Mauville City"], []),
              ("cut,rocksmash,strength,surf", "dive", ["Sootopolis City", "Underwater"], ["Fortree City"], []),
              ("cut,rocksmash,strength,surf,dive", "waterfall", ["Victory Road"], ["Sootopolis City"], [("Route 119", "Rare Candy")])],
    "Unova": [("none", "cut", [], ["Mistralton Cave", "Route 17", "Abundant Shrine"], []),
              ("cut,strength", "surf", ["Route 17", "Route 18", "Wellspring Cave (2)"], ["Abundant Shrine", "Abyssal Ruins", "Nimbasa City"], []),
              ("cut,strength,surf", "waterfall", ["Abundant Shrine"], ["Route 18", "Abyssal Ruins"], []),
              ("cut,strength,surf,waterfall", "dive", ["Abyssal Ruins"], ["Abundant Shrine"], [])],
}


def test_what_a_move_opens(library):
    """/reach: walking every map with a move and without it gives the places the real games open."""
    done = 0
    for rom in library.to_json()["roms"]:
        rid = rom["id"]
        if rid not in library.rust or _json(library, f"{rid}/reach")[0] == 404:
            continue
        done += 1
        names = {m["key"]: m["name"] for w in rom["worlds"] for m in w["maps"]}
        items = _json(library, f"{rid}/items")[1]["maps"]
        ids = [m["id"] for m in _json(library, f"{rid}/reach")[1]["moves"]]
        assert {"cut", "strength", "surf"} <= set(ids), (rid, ids)
        if rom["region"] == "Unova":
            assert ids == ["cut", "strength", "surf", "waterfall", "dive"], rid  # no badges: the order you get them
            blocks = [o for m in _json(library, f"{rid}/npcs")[1]["maps"].values() for o in m["obstacles"]]
            assert {(o["name"], o["moveName"], "badge" in o) for o in blocks} == {("Small tree", "Cut", False), ("Boulder", "Strength", False)}
            assert all(library.engine.request(f"{rid}/npc/{o['gfx']}/down.png")[2][:4] == b"\x89PNG" for o in blocks if o["gfx"] is not None)
        for have, new, opens, closed, finds in OPENS[rom["region"]]:
            if new == "rockclimb" and new not in ids:
                continue  # not in Gold, Silver and Crystal
            status, got = _json(library, f"{rid}/reach/{have}/{new}")
            assert status == 200 and not validate(got, ROUTES["reach/{have}/{new}"]), (rid, new)
            fresh = [names[o["map"]] for o in got["opened"] if o["new"]]
            for name in opens:
                assert any(n.startswith(name) for n in fresh), f"{rid}: {new} should open {name}"
            for name in closed:
                assert not any(n.startswith(name) for n in fresh), f"{rid}: {new} shouldn't open {name}"
            for name, item in finds:
                spots = [(o["map"], x, y) for o in got["opened"] if names[o["map"]] == name for x, y in o["things"]]
                assert any(i["name"] == item and (key, i["x"], i["y"]) in spots for key in items for i in items[key]), (rid, name, item)
        assert _json(library, f"{rid}/reach/none/nothing")[0] == 404
    if not done:
        pytest.skip("no game that can tell")


def test_every_menu_icon(library):
    """Every Pokémon a DS game knows has its icon: Black 2's archive starts a file later than Black's."""
    ds = [r for r in library.to_json()["roms"] if r["region"] in ("Sinnoh", "Johto", "Unova") and r["id"] in library.rust and not r.get("gb")]
    if not ds:
        pytest.skip("no DS game")
    for rom in ds:
        rid = rom["id"]
        bad = [d["species"] for d in _json(library, f"{rid}/dex")[1]["species"] for kind in ("icon", "iconsheet")
               if library.engine.request(f"{rid}/{kind}/{d['species']}.png")[2][:4] != b"\x89PNG"]
        assert not bad, (rid, len(bad), bad[:10])


def test_walls_are_walls(library):
    """Yellow keeps its lists of walkable tiles in another bank than Red: every game's first town has walls."""
    for rom in library.to_json()["roms"]:
        if rom.get("gb") and rom["id"] in library.rust:
            steps = _json(library, f"{rom['id']}/tileinfo/0")[1]["collision"]
            assert 0.25 < sum(steps) / len(steps) < 0.5, rom["id"]
