"""The Rust engine's GBA answers against the Python backend's, and how long each takes:
python3 pokemap-rs/tests/compare_gba.py [roms folder]. Pictures must match pixel for pixel."""
import ctypes, io, re, sys, time
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "backend"))
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROMS = Path(ARGS[0]) if ARGS else ROOT / "roms"
ONLY = next((a[7:].split(",") for a in sys.argv[1:] if a.startswith("--only=")), None)  # e.g. --only=routes
part = lambda name: ONLY is None or name in ONLY
lib = ctypes.CDLL(str(ROOT / "pokemap-rs" / "target" / "release" / "libpokemap.so"))
lib.pk_new.restype = ctypes.c_void_p
lib.pk_add.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t]
lib.pk_request.restype = ctypes.POINTER(ctypes.c_uint8)
lib.pk_request.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
lib.tiles_free.argtypes = [ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t]
from web.gba_game import GbaGame  # noqa: E402
from web.routes import answer  # noqa: E402
from web.game import NotFound  # noqa: E402

rs = lib.pk_new()
games = {}
for p in sorted(ROMS.glob("*.gba")):
    gid = re.sub(r"[^a-z0-9]+", "-", p.stem.lower()).strip("-")
    data = p.read_bytes()
    t = time.perf_counter()
    assert lib.pk_add(rs, p.name.encode(), len(p.name.encode()), data, len(data)) == 1
    t_rs = time.perf_counter() - t
    t = time.perf_counter()
    games[gid] = GbaGame(gid, p)
    print(f"{p.name[:30]}: Rust read it in {t_rs:.2f}s, Python in {time.perf_counter() - t:.2f}s")

def ask_rs(path):
    n = ctypes.c_size_t()
    ptr = lib.pk_request(rs, path.encode(), len(path.encode()), ctypes.byref(n))
    out = ctypes.string_at(ptr, n.value)
    lib.tiles_free(ptr, n.value)
    return out[0] | out[1] << 8, out[3:]

def ask_py(gid, *parts):
    try:
        return 200, answer(games[gid], {}, *parts)
    except NotFound:
        return 404, b""

px = lambda b: np.asarray(Image.open(io.BytesIO(b)).convert("RGBA"))
checked = failed = 0
times = {"rs": 0.0, "py": 0.0}
for gid, g in games.items() if part("tiles") else []:
    g.renderer.anims.by_tileset  # both find the animations before timing
    ask_rs(f"{gid}/atiles/{g.worlds[0].id}/0/0/0.png")
    for w in g.worlds[:6] + g.worlds[-4:]:
        for z in range(-6, 4):
            span = 256 * 2.0 ** -z
            nx, ny = int(-(-w.width * 16 // span)), int(-(-w.height * 16 // span))
            for x, y in sorted({(0, 0), (nx // 2, ny // 2), (nx - 1, ny - 1), (nx // 3, ny // 4), (nx, 0)}):
                for kind in ("tiles", "atiles"):
                    t = time.perf_counter(); s1, a = ask_rs(f"{gid}/{kind}/{w.id}/{z}/{x}/{y}.png"); times["rs"] += time.perf_counter() - t
                    t = time.perf_counter(); s2, b = ask_py(gid, kind, w.id, str(z), str(x), f"{y}.png"); times["py"] += time.perf_counter() - t
                    checked += 1
                    if s1 != s2 or (s1 == 200 and (px(a).shape != px(b).shape or (px(a) != px(b)).any())):
                        failed += 1
                        if failed < 8:
                            print(f"DIFF {gid}/{kind}/{w.id}/{z}/{x}/{y}: {s1} vs {s2}", px(a).shape if s1 == 200 else "", px(b).shape if s2 == 200 else "")
print(f"{checked} answers compared, {failed} differ; tiles took Rust {times['rs']:.2f}s, Python {times['py']:.2f}s")

# encounter tables, icons and where wild Pokémon are drawn
import json  # noqa: E402
for gid, g in games.items() if part("wild") else []:
    s, raw = ask_rs(f"{gid}/debug/wild")
    want = json.loads(json.dumps(g.encounters.to_json()))
    print("wild tables:", "same" if json.loads(raw) == want else "DIFFER")
    bad = [k for k, m in g.rom.maps.items() if json.loads(ask_rs(f"{gid}/debug/spawns/{k}")[1]) != json.loads(json.dumps(g.encounters.spawns(m)))]
    print("spawns:", len(g.rom.maps) - len(bad), "maps same,", len(bad), "differ", bad[:5])
    bad = 0
    for sp in range(0, 440):
        for kind in ("icon", "iconsheet"):
            s1, a = ask_rs(f"{gid}/{kind}/{sp}.png"); s2, b = ask_py(gid, kind, f"{sp}.png")
            if s1 != s2 or (s1 == 200 and (px(a) != px(b)).any()):
                bad += 1
    print("icons:", bad, "differ")
for gid, g in games.items() if part("wild") else []:
    a = json.loads(ask_rs(f"{gid}/debug/wild")[1]); b = json.loads(json.dumps(g.encounters.to_json()))
    for k in set(a["maps"]) | set(b["maps"]):
        if a["maps"].get(k) != b["maps"].get(k):
            print("differ at", gid[:10], k, json.dumps(a["maps"].get(k))[:300], "|", json.dumps(b["maps"].get(k))[:300]); break

# routes answered the same: JSON equal, pictures pixel-equal
def first_diff(a, b, path=""):
    if type(a) != type(b):
        return f"{path}: {json.dumps(a)[:200]} | {json.dumps(b)[:200]}"
    if isinstance(a, dict):
        for k in list(a) + [k for k in b if k not in a]:
            if a.get(k, "<missing>") != b.get(k, "<missing>"):
                return first_diff(a.get(k, "<missing>"), b.get(k, "<missing>"), f"{path}.{k}")
    if isinstance(a, list):
        if len(a) != len(b):
            return f"{path}: {len(a)} vs {len(b)} items: {json.dumps(a)[:300]} | {json.dumps(b)[:300]}"
        for i, (x, y) in enumerate(zip(a, b)):
            if x != y:
                return first_diff(x, y, f"{path}[{i}]")
    return f"{path}: {json.dumps(a)[:200]} | {json.dumps(b)[:200]}"

JSON_ROUTES = ["secretbases"] + [f"secretbase/{n}" for n in range(0, 250, 7)] + ["battleart/info", "battle", "trainers", "items", "events", "npcs", "encounters", "dex"] + [f"dex/{sp}" for sp in range(0, 420)]
PNG_ROUTES = [("trainerpic", range(0, 160)), ("itemicon", range(0, 400)), ("npcsheet", range(0, 260)), ("pokepic", range(0, 420))]
PNG_SHINY = [f"pokepic/{sp}-shiny.png" for sp in range(0, 420, 3)]
PNG_ONE = PNG_SHINY + [f"secretbase/{n}.png" for n in range(0, 250, 9)] + [f"secretbase/{n}-tiles.png" for n in range(0, 250, 30)] + [f"battleart/{n}.png" for n in ["bg0", "bg5", "bg11", "bg19", "bg25", "boxme", "boxfoe", "pairme", "pairfoe", "textbox", "bars", "font", "smallfont", "darkfont", "nope"] + [f"bg{n}" for n in range(30)] + [f"back{n}" for n in range(0, 420, 5)]] + [f"summaryart/{n}.png" for n in ("info", "skills", "moves", "types", "x")] + ["arrow.png", "itemball.png"] + [f"npc/{g}/{f}.png" for g in range(0, 260, 7) for f in ("down", "up", "left", "right")]


def no_falls(npcs):
    """Without the badge a waterfall needs, which Rust alone looks up."""
    for m in (npcs or {"maps": {}})["maps"].values():
        for o in m["obstacles"]:
            if o["name"] == "Waterfall":
                o.pop("badge", None), o.pop("leader", None)
    return npcs


roms = {r["id"]: r for r in json.loads(ask_rs("roms")[1])["roms"]} if part("routes") else {}
for gid, g in games.items() if part("routes") else []:
    a, b = roms[gid], json.loads(json.dumps(g.summary(None)))
    print(f"{gid[:10]} summary: {'same' if a == b else 'DIFFER ' + first_diff(a, b)}")
    for r in JSON_ROUTES:
        t = time.perf_counter(); s1, a = ask_rs(f"{gid}/{r}"); t1 = time.perf_counter() - t
        t = time.perf_counter(); s2, b = ask_py(gid, *r.split("/")); t2 = time.perf_counter() - t
        b = json.loads(json.dumps(b)) if s2 == 200 else None
        a = json.loads(a) if s1 == 200 else None
        if r == "npcs":
            a = no_falls(a)
        print(f"{gid[:10]} {r}: {'same' if (s1, a) == (s2, b) else 'DIFFER ' + str((s1, s2)) + ' ' + (first_diff(a, b) if s1 == s2 == 200 else '')}"
              f" (Rust {t1 * 1000:.0f} ms, Python {t2 * 1000:.0f} ms)")
    # npcs without fly spots and roamers, and before a copied town's people move onto the joined map
    a = no_falls(json.loads(ask_rs(f"{gid}/debug/npcs")[1]))
    b = json.loads(json.dumps({"maps": g.npcs.by_map, "badges": super(GbaGame, g).npcs_json()["badges"]}))
    print(f"{gid[:10]} npcs (debug): {'same' if a == b else 'DIFFER ' + first_diff(a, b)}")
    for r, ids in PNG_ROUTES:
        bad = []
        for i in ids:
            s1, a = ask_rs(f"{gid}/{r}/{i}.png"); s2, b = ask_py(gid, r, f"{i}.png")
            if s1 != s2 or (s1 == 200 and (px(a).shape != px(b).shape or (px(a) != px(b)).any())):
                bad.append((i, s1, s2))
        print(f"{gid[:10]} {r}: {len(ids) - len(bad)} same, {len(bad)} differ {bad[:5]}")
    bad = []
    for u in PNG_ONE:
        s1, a = ask_rs(f"{gid}/{u}"); s2, b = ask_py(gid, *u.split("/"))
        if s1 != s2 or (s1 == 200 and (px(a).shape != px(b).shape or (px(a) != px(b)).any())):
            bad.append((u, s1, s2))
    print(f"{gid[:10]} other pictures: {len(PNG_ONE) - len(bad)} same, {len(bad)} differ {bad[:5]}")

# every world's detail, and every door's frames
for gid, g in games.items() if part("worlds") else []:
    bad, t1, t2 = [], 0.0, 0.0
    for w in g.worlds:
        t = time.perf_counter(); s1, a = ask_rs(f"{gid}/world/{w.id}"); t1 += time.perf_counter() - t
        t = time.perf_counter(); s2, b = ask_py(gid, "world", w.id); t2 += time.perf_counter() - t
        a, b = json.loads(a) if s1 == 200 else None, json.loads(json.dumps(b)) if s2 == 200 else None
        if (s1, a) != (s2, b):
            bad.append(w.id)
            if len(bad) <= 3:
                print("  world", w.id, s1, s2, first_diff(a, b) if a and b else "")
    print(f"{gid[:10]} worlds: {len(g.worlds) - len(bad)} same, {len(bad)} differ (Rust {t1:.2f}s, Python {t2:.2f}s)")
    doors = {(d["doorUrl"]) for w in g.worlds for m in json.loads(ask_rs(f"{gid}/world/{w.id}")[1])["maps"] for d in m["warps"] if "doorUrl" in d}
    bad = 0
    for u in sorted(doors):
        s1, a = ask_rs(f"{gid}/{u}"); s2, b = ask_py(gid, *u.split("/"))
        if s1 != s2 or (s1 == 200 and (px(a).shape != px(b).shape or (px(a) != px(b)).any())):
            bad += 1
    print(f"{gid[:10]} doors: {len(doors) - bad} same, {bad} differ")

# per-map pictures and tables, Mirage Island, whole-world pictures
def same_png(gid, path, *parts):
    s1, a = ask_rs(f"{gid}/{path}"); s2, b = ask_py(gid, *parts)
    return s1 == s2 and (s1 != 200 or (px(a).shape == px(b).shape and not (px(a) != px(b)).any()))

for gid, g in games.items() if part("maps") else []:
    bad = []
    for k in g.rom.maps:
        if not same_png(gid, f"terrain/{k}.png", "terrain", f"{k}.png"):
            bad.append(("terrain", k))
        s1, a = ask_rs(f"{gid}/tileinfo/{k}")
        if json.loads(a) != json.loads(json.dumps(ask_py(gid, "tileinfo", k)[1])):
            bad.append(("tileinfo", k))
        for grp in ("land", "water", "fishing", "rock_smash", "nope"):
            s1, a = ask_rs(f"{gid}/encmask/{k}/{grp}.png?c=3366ff")
            try:
                b = answer(g, {"c": ["3366ff"]}, "encmask", k, f"{grp}.png"); s2 = 200
            except NotFound:
                s2 = 404
            if s1 != s2 or (s1 == 200 and (px(a) != px(b)).any()):
                bad.append((grp, k))
    print(f"{gid[:10]} terrain, tileinfo, encmask: {len(bad)} differ {bad[:5]}")
    s1, a = ask_rs(f"{gid}/mirage"); s2, b = ask_py(gid, "mirage")
    print(f"{gid[:10]} mirage: {'same' if s1 == s2 and (s1 != 200 or json.loads(a) == json.loads(json.dumps(b))) else 'DIFFER'}, picture {'same' if same_png(gid, 'mirage.png', 'mirage.png') else 'DIFFER'}")
    ws = g.worlds[:3] + g.worlds[-3:]
    print(f"{gid[:10]} world pictures: {sum(not same_png(gid, f'world/{w.id}.png', 'world', f'{w.id}.png') for w in ws)} of {len(ws)} differ")
