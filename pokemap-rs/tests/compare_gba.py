"""The Rust engine's GBA answers against the Python backend's, and how long each takes:
python3 pokemap-rs/tests/compare_gba.py [roms folder]. Pictures must match pixel for pixel."""
import ctypes, io, re, sys, time
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "backend"))
ROMS = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "roms"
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
for gid, g in games.items():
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
for gid, g in games.items():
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
for gid, g in games.items():
    a = json.loads(ask_rs(f"{gid}/debug/wild")[1]); b = json.loads(json.dumps(g.encounters.to_json()))
    for k in set(a["maps"]) | set(b["maps"]):
        if a["maps"].get(k) != b["maps"].get(k):
            print("differ at", gid[:10], k, json.dumps(a["maps"].get(k))[:300], "|", json.dumps(b["maps"].get(k))[:300]); break
