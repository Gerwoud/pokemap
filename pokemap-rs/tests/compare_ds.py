"""The Rust engine's DS answers against the Python backend's, and how long each takes:
python3 pokemap-rs/tests/compare_ds.py [roms folder] [--only=summary,tiles,...] [--game=platinum]
Pictures must match pixel for pixel; --tolerant also counts how many pixels differ."""
import ctypes, io, json, re, sys, time
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "backend"))
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROMS = Path(ARGS[0]) if ARGS else ROOT / "roms"
flag = lambda name: next((a.split("=", 1)[1] for a in sys.argv[1:] if a.startswith(f"--{name}=")), None)
ONLY = flag("only") and flag("only").split(",")
GAME = flag("game")
part = lambda name: ONLY is None or name in ONLY
LIB = {"win32": "pokemap.dll", "darwin": "libpokemap.dylib"}.get(sys.platform, "libpokemap.so")
lib = ctypes.CDLL(str(ROOT / "pokemap-rs" / "target" / "release" / LIB))
lib.pk_new.restype = ctypes.c_void_p
lib.pk_add.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t]
lib.pk_request.restype = ctypes.POINTER(ctypes.c_uint8)
lib.pk_request.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
lib.tiles_free.argtypes = [ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t]
from web.ds_game import DsGame  # noqa: E402
from web.routes import answer  # noqa: E402
from web.game import NotFound  # noqa: E402

rs = lib.pk_new()
games = {}
for p in sorted(ROMS.glob("*.nds")):
    if GAME and GAME.lower() not in p.name.lower():
        continue
    gid = re.sub(r"[^a-z0-9]+", "-", p.stem.lower()).strip("-")
    data = p.read_bytes()
    t = time.perf_counter()
    assert lib.pk_add(rs, p.name.encode(), len(p.name.encode()), data, len(data)) == 1, p.name
    t_rs = time.perf_counter() - t
    t = time.perf_counter()
    games[gid] = DsGame(gid, p)
    print(f"{p.name[:40]}: Rust read it in {t_rs:.2f}s, Python in {time.perf_counter() - t:.2f}s")


def ask_rs(path):
    n = ctypes.c_size_t()
    ptr = lib.pk_request(rs, path.encode(), len(path.encode()), ctypes.byref(n))
    out = ctypes.string_at(ptr, n.value)
    lib.tiles_free(ptr, n.value)
    return out[0] | out[1] << 8, out[3:]


def ask_py(gid, *parts, query=None):
    try:
        out = answer(games[gid], query or {}, *parts)
        return 200, out if isinstance(out, bytes) else json.dumps(out).encode()
    except NotFound:
        return 404, b""


# Black and White's people, trainers, items and Pokédex are read by Rust alone, and so are the people
# and signs of the other three: nothing to compare with.
# backend/tests/test_engine.py checks their shape and pictures.
RUST_ONLY = {"npcs", "npcsheet", "npc", "itemicon", "dex", "move", "pokepic", "trainers", "trainerpic", "items", "itemball.png", "events"}
rust_only = lambda gid, name: name in (RUST_ONLY if games[gid].rom.code[:3] in ("IRB", "IRA") else {"npcs", "npcsheet", "dex", "move", "pokepic"})

px = lambda b: np.asarray(Image.open(io.BytesIO(b)).convert("RGBA"))
# What a building is called ("Castelia City Gym") is worked out by Rust alone.
ROOM_NAMES = {"base", "destName"}


def unnamed(v):
    if isinstance(v, list):
        return [unnamed(x) for x in v]
    if not isinstance(v, dict):
        return v
    place = "maps" in v or "key" in v or "world" in v  # a world, a map, or where the Escape Rope goes
    return {k: unnamed(x) for k, x in v.items() if k not in ROOM_NAMES and not (place and k == "name")}


same_json = lambda a, b: unnamed(json.loads(a)) == unnamed(json.loads(b))
checked = failed = 0


def check(what, s1, a, s2, b, picture=False):
    global checked, failed
    checked += 1
    if s1 == 501:
        print(f"NOT PORTED {what}")
        failed += 1
        return
    if s1 != s2:
        ok = False
    elif s1 != 200:
        ok = True
    elif picture:
        pa, pb = px(a), px(b)
        ok = pa.shape == pb.shape and not (pa != pb).any()
        if not ok and pa.shape == pb.shape:
            n = int((pa != pb).any(-1).sum())
            print(f"  {what}: {n} pixels differ, most by {int(np.abs(pa.astype(int) - pb).max())}")
    else:
        ok = same_json(a, b)
    if not ok:
        failed += 1
        if failed < 12:
            print(f"DIFF {what}: {s1} vs {s2}", "" if picture else (a[:300], b[:300]))


if part("summary"):
    _, raw = ask_rs("roms")
    mine = {r["id"]: r for r in json.loads(raw)["roms"]}
    for gid, g in games.items():
        want = json.loads(json.dumps(g.summary(None)))
        got = dict(mine[gid], counterpart=None)
        if rust_only(gid, "trainers"):
            want["people"] = True
        check(f"{gid} summary", 200, json.dumps(got).encode(), 200, json.dumps(want).encode())

times = {"rs": 0.0, "py": 0.0}
for gid, g in games.items() if part("tiles") else []:
    worlds = g.worlds[:1] + g.worlds[1::max(1, len(g.worlds) // 6)][:6]
    for w in worlds:
        for z in (0, -1, -3, 1, -6):
            span = 256 * 2.0 ** -z
            nx, ny = int(-(-w.width * 16 // span)), int(-(-w.height * 16 // span))
            for x, y in sorted({(nx // 2, ny // 2), (nx // 3, ny // 4), (nx - 1, ny - 1)} if z > -3 or w.kind != "overworld" else {(0, 0)}):
                t = time.perf_counter(); s1, a = ask_rs(f"{gid}/tiles/{w.id}/{z}/{x}/{y}.png"); times["rs"] += time.perf_counter() - t
                t = time.perf_counter(); s2, b = ask_py(gid, "tiles", w.id, str(z), str(x), f"{y}.png"); times["py"] += time.perf_counter() - t
                check(f"{gid}/tiles/{w.id}/{z}/{x}/{y}", s1, a, s2, b, picture=True)
    print(f"tiles of {gid}: Rust {times['rs']:.2f}s, Python {times['py']:.2f}s")

for gid, g in games.items() if part("worlds") else []:
    for w in g.worlds:
        s1, a = ask_rs(f"{gid}/world/{w.id}")
        s2, b = ask_py(gid, "world", w.id)
        check(f"{gid}/world/{w.id}", s1, a, s2, b)

for gid, g in games.items() if part("wild") else []:
    s1, a = ask_rs(f"{gid}/encounters")
    s2, b = ask_py(gid, "encounters")
    check(f"{gid}/encounters", s1, a, s2, b)
    for sp in list(range(0, 660, 7)) + [493, 649, 650]:
        for kind in ("icon", "iconsheet"):
            s1, a = ask_rs(f"{gid}/{kind}/{sp}.png")
            s2, b = ask_py(gid, kind, f"{sp}.png")
            check(f"{gid}/{kind}/{sp}", s1, a, s2, b, picture=True)
    keys = list(g.encounters.by_map) if g.encounters else []
    for key in keys[::max(1, len(keys) // 25)]:
        for group in ("land", "water", "fishing", "dark"):
            s1, a = ask_rs(f"{gid}/encmask/{key}/{group}.png?c=ff00aa")
            s2, b = ask_py(gid, "encmask", key, f"{group}.png", query={"c": ["ff00aa"]})
            check(f"{gid}/encmask/{key}/{group}", s1, a, s2, b, picture=True)

for gid, g in games.items() if part("people") else []:
    t = time.perf_counter(); s1, a = ask_rs(f"{gid}/trainers"); t_rs = time.perf_counter() - t
    t = time.perf_counter(); s2, b = ask_py(gid, "trainers"); t_py = time.perf_counter() - t
    print(f"{gid}: people read by Rust in {t_rs:.2f}s, Python {t_py:.2f}s")
    if not rust_only(gid, "trainers"):
        check(f"{gid}/trainers", s1, a, s2, b)
    for name in ("items", "npcs", "events"):
        if rust_only(gid, name):
            continue
        s1, a = ask_rs(f"{gid}/{name}")
        s2, b = ask_py(gid, name)
        if name == "events":  # the gifts, prizes and eggs are only in the Rust engine
            wild = {k: [e for e in l if e["kind"] == "wild"] for k, l in json.loads(a)["maps"].items()}
            a = json.dumps({"maps": {k: l for k, l in wild.items() if l}}).encode()
        check(f"{gid}/{name}", s1, a, s2, b)
    if not rust_only(gid, "itemball.png"):
        s1, a = ask_rs(f"{gid}/itemball.png")
        s2, b = ask_py(gid, "itemball.png")
        check(f"{gid}/itemball", s1, a, s2, b, picture=True)
    for n in [] if rust_only(gid, "trainerpic") else range(0, 130, 3):
        s1, a = ask_rs(f"{gid}/trainerpic/{n}.png")
        s2, b = ask_py(gid, "trainerpic", f"{n}.png")
        check(f"{gid}/trainerpic/{n}", s1, a, s2, b, picture=True)
    for n in [] if rust_only(gid, "itemicon") else range(0, 540, 9):
        s1, a = ask_rs(f"{gid}/itemicon/{n}.png")
        s2, b = ask_py(gid, "itemicon", f"{n}.png")
        check(f"{gid}/itemicon/{n}", s1, a, s2, b, picture=True)
    table = sorted(g.sprites.table) if g.sprites else list(range(0, 300, 7))
    for gfx in [] if rust_only(gid, "npc") else table[::max(1, len(table) // 40)]:
        for facing in ("down", "left"):
            s1, a = ask_rs(f"{gid}/npc/{gfx}/{facing}.png")
            s2, b = ask_py(gid, "npc", str(gfx), f"{facing}.png")
            check(f"{gid}/npc/{gfx}/{facing}", s1, a, s2, b, picture=True)
    for parts in (["npcsheet", "3.png"], ["arrow.png"], ["door", g.worlds[0].placed[0].map.key, "1", "2.png"], ["dex"], ["dex", "25"],
                  ["move", "1"], ["battle"], ["battleart", "bg0.png"], ["summaryart", "info.png"], ["pokepic", "25.png"], ["savelayout"],
                  ["secretbases"], ["secretbase", "1"], ["terrain", "h3.png"], ["tileinfo", "h3"], ["mirage"], ["mirage.png"],
                  ["world", "w0.png"], ["world", "nope"], ["tiles", "nope", "0", "0", "0.png"], ["nothing"]):
        if rust_only(gid, parts[0]):
            continue
        s1, a = ask_rs(f"{gid}/" + "/".join(parts))
        s2, b = ask_py(gid, *parts)
        check(f"{gid}/" + "/".join(parts), s1, a, s2, b)

print(f"{checked} answers compared, {failed} differ")
