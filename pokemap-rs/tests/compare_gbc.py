"""Every answer the Rust engine gives for Gold, Silver and Crystal, against the Python backend's:
python3 pokemap-rs/tests/compare_gbc.py [roms folder]. JSON must be equal, pictures pixel for pixel.
Needs the native library (cargo build --release) and the ROMs (never in the repository)."""
import ctypes, io, json, sys, time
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

rs = lib.pk_new()
from gbc.rom import LAYOUTS  # noqa: E402
from web.gbc_game import GbcGame as Gb1Game  # noqa: E402
import hashlib  # noqa: E402
known = lambda p: hashlib.sha1(p.read_bytes()).hexdigest() in LAYOUTS
from web.library import Library  # noqa: E402
from web.routes import answer  # noqa: E402
from web.game import NotFound  # noqa: E402
from web.config import COUNTERPART  # noqa: E402

files = sorted(p for p in ROMS.iterdir() if p.suffix.lower() in (".gb", ".gbc") and known(p))
py = {}
t = time.perf_counter()
for p in files:
    name = p.name.encode()
    data = p.read_bytes()
    assert lib.pk_add(rs, name, len(name), data, len(data)) == 1, p.name
print(f"Rust read {len(files)} games in {time.perf_counter() - t:.2f}s")
t = time.perf_counter()
games = {}
import re  # noqa: E402
for p in files:
    rid = re.sub(r"[^a-z0-9]+", "-", p.stem.lower()).strip("-")
    games[rid] = Gb1Game(rid, p)
lib_py = Library.of(games)
print(f"Python read them in {time.perf_counter() - t:.2f}s")


def ask_rs(path):
    n = ctypes.c_size_t()
    raw = path.encode()
    ptr = lib.pk_request(rs, raw, len(raw), ctypes.byref(n))
    out = ctypes.string_at(ptr, n.value)
    lib.tiles_free(ptr, n.value)
    status, kind, body = out[0] | out[1] << 8, out[2], out[3:]
    return status, (json.loads(body) if kind == 0 else body)


def ask_py(path):
    path, _, qs = path.partition("?")
    from urllib.parse import parse_qs
    parts = [x for x in path.split("/") if x]
    if parts == ["roms"]:
        return 200, json.loads(json.dumps(lib_py.to_json()))
    g = lib_py.games[parts[0]]
    try:
        out = answer(g, parse_qs(qs), *parts[1:])
    except NotFound as e:
        return 404, {"error": str(e)}
    return 200, (out if isinstance(out, bytes) else json.loads(json.dumps(out)))


def pixels(png):
    return np.asarray(Image.open(io.BytesIO(png)).convert("RGBA"))


def shared(v):
    """Without what Rust alone reads: the items people hand over."""
    if isinstance(v, list):
        return [shared(x) for x in v]
    if not isinstance(v, dict):
        return v
    return {k: shared(x) for k, x in v.items() if k != "gives"}


def diff(a, b, at=""):
    """Where two JSON values differ first, or None."""
    if isinstance(a, dict) and isinstance(b, dict):
        if list(a) != list(b) and set(a) != set(b):
            return f"{at}: keys {sorted(set(a) ^ set(b))}"
        for k in a:
            d = diff(a[k], b[k], f"{at}.{k}")
            if d:
                return d
        return None
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return f"{at}: {len(a)} items vs {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            d = diff(x, y, f"{at}[{i}]")
            if d:
                return d
        return None
    return None if a == b else f"{at}: {a!r} vs {b!r}"


checked = failed = 0
def check(path):
    global checked, failed
    rs_status, rs_out = ask_rs(path)
    if rs_status == 501:
        return
    py_status, py_out = ask_py(path)
    checked += 1
    if rs_status != py_status:
        failed += 1
        print(f"DIFF {path}: status {rs_status} vs {py_status}")
        return
    if isinstance(rs_out, bytes):
        a, b = pixels(rs_out), pixels(py_out)
        if a.shape != b.shape or (a != b).any():
            failed += 1
            print(f"DIFF {path}: pixels {a.shape} vs {b.shape}, {int((a != b).any(axis=-1).sum()) if a.shape == b.shape else '?'} differ")
        return
    d = diff(shared(rs_out), shared(py_out))
    if d:
        failed += 1
        print(f"DIFF {path}: {d[:300]}")


check("roms")
for gid, g in lib_py.games.items():
    if '--all' in sys.argv:
        for name in ("encounters", "trainers", "npcs", "events", "items", "dex", "savelayout", "itemball.png", "itemicon/4.png"):
            check(f"{gid}/{name}")
        for sp in range(0, 253):
            check(f"{gid}/dex/{sp}")
            for k in ("pokepic", "icon", "iconsheet"):
                check(f"{gid}/{k}/{sp}.png")
            check(f"{gid}/pokepic/{sp}-shiny.png")
        for pic in range(0, 70):
            check(f"{gid}/trainerpic/{pic}.png")
        gfxs = set()
        for name in ("trainers", "npcs", "events"):
            for lst in ask_py(f"{gid}/{name}")[1]["maps"].values():
                for x in (lst.get("npcs", []) + lst.get("obstacles", []) if isinstance(lst, dict) else lst):
                    if x.get("gfx") is not None:
                        gfxs.add(x["gfx"])
        for gfx in sorted(gfxs):
            for facing in ("down", "up", "left", "right"):
                check(f"{gid}/npc/{gfx}/{facing}.png")
            check(f"{gid}/npcsheet/{gfx}.png")
        for key in g.maps:
            check(f"{gid}/terrain/{key}.png")
            check(f"{gid}/tileinfo/{key}")
        for key in list(g.maps)[:40]:
            for group in ("land", "water", "fishing", "rock_smash", "headbutt"):
                check(f"{gid}/encmask/{key}/{group}.png?c=3366ff")
        check(f"{gid}/encmask/1.1/land.png")
        for path in ("door/1.1/1/1.png", "arrow.png", "battle", "battleart/bg0.png", "summaryart/info.png", "mirage", "mirage.png",
                     "secretbases", "secretbase/1"):
            check(f"{gid}/{path}")
        for path in ("door/12/1/1.png", "arrow.png", "battle", "battleart/bg0.png", "summaryart/info.png", "mirage", "mirage.png",
                     "secretbases", "secretbase/1"):
            check(f"{gid}/{path}")
    for w in g.worlds:
        check(f"{gid}/world/{w.id}")
    check(f"{gid}/world/{g.worlds[0].id}.png")
    for w in g.worlds[:4] + g.worlds[-3:]:
        for z in range(-6, 4):
            span = 256 * 2.0 ** -z
            nx, ny = int(-(-w.width * 16 // span)), int(-(-w.height * 16 // span))
            for (x, y) in {(0, 0), (nx // 2, ny // 2), (nx - 1, ny - 1), (nx, 0)}:
                check(f"{gid}/tiles/{w.id}/{z}/{x}/{y}.png")
                check(f"{gid}/atiles/{w.id}/{z}/{x}/{y}.png")
print(f"{checked} answers compared, {failed} differ")

if len(sys.argv) > 2 and sys.argv[2] != '--all':  # show where a picture differs: compare_gb1.py roms path
    a, b = pixels(ask_rs(sys.argv[2])[1]), pixels(ask_py(sys.argv[2])[1])
    for y, x in zip(*np.nonzero((a != b).any(axis=-1))):
        print(f"({x},{y}) rust {a[y, x]} python {b[y, x]}")
