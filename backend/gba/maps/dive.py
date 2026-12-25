"""Dive and Mirage Island (Ruby, Sapphire, Emerald).

Dive: a map's dive connection leads to the underwater map below it, its emerge connection back
up, at the same spot. You dive from deep water (pokeemerald's MetatileBehavior_IsDiveable) and
come up anywhere the seafloor lets you (not MB_NO_SURFACING or the seaweed kind).

Mirage Island: Route 130 has a second layout with the island on it, which the game switches to on
the days the island shows (setmaplayoutindex). It is found as the other layout of the same size
and tilesets as Route 130's."""
from __future__ import annotations

import numpy as np

from gba.rom import ROM_BASE, MapInfo, Rom

CONNECTION_DIVE, CONNECTION_EMERGE = 5, 6
DIVEABLE = {0x11, 0x12, 0x14}  # interior, open and Sootopolis deep water
NO_SURFACING = {0x19, 0x2A}  # MB_NO_SURFACING, MB_SEAWEED_NO_SURFACING
SPACING = 16  # one marker in each 16×16 tiles of water


def _blocks(rom: Rom, m: MapInfo, ptr: int | None = None) -> np.ndarray:
    return np.frombuffer(rom.data, dtype="<u2", count=m.width * m.height,
                         offset=m.blocks_ptr if ptr is None else ptr).reshape(m.height, m.width)


def dive_spots(rom: Rom, m: MapInfo) -> list[dict]:
    """Where to dive or come up on this map: one spot in each 16×16 tiles that has a place to
    do it (the one nearest the middle), with the map it leads to. In map tiles."""
    out = []
    for c in m.connections:
        if c.direction not in (CONNECTION_DIVE, CONNECTION_EMERGE):
            continue
        dest = rom.maps.get(f"{c.group}.{c.num}")
        if dest is None:
            continue
        blocks = _blocks(rom, m)
        beh = rom.metatile_behaviors(m)[blocks & 0x3FF]
        if c.direction == CONNECTION_DIVE:
            ok = np.isin(beh, list(DIVEABLE))
        else:
            ok = ~np.isin(beh, list(NO_SURFACING)) & ((blocks >> 10) & 3 == 0)
        ok &= np.arange(m.width)[None, :] < dest.width
        ok &= np.arange(m.height)[:, None] < dest.height
        for by in range(0, m.height, SPACING):
            for bx in range(0, m.width, SPACING):
                ys, xs = np.nonzero(ok[by:by + SPACING, bx:bx + SPACING])
                if not len(xs):
                    continue
                k = np.argmin((xs - SPACING / 2) ** 2 + (ys - SPACING / 2) ** 2)
                out.append({"x": int(bx + xs[k]), "y": int(by + ys[k]), "dest": dest.key,
                            "kind": "dive" if c.direction == CONNECTION_DIVE else "emerge"})
    return out


def find_mirage(rom: Rom) -> tuple[MapInfo, int] | None:
    """(Route 130, the blocks of its layout with Mirage Island on it), or None."""
    if rom.frlg:
        return None
    m = next((x for x in rom.maps.values() if x.name == "Route 130"), None)
    if m is None:
        return None
    n = len(rom.data) // 4
    w = np.frombuffer(rom.data, dtype="<u4", count=n)
    hit = np.flatnonzero((w[:-5] == m.width) & (w[1:-4] == m.height)
                         & (w[4:-1] == m.primary + ROM_BASE) & (w[5:] == m.secondary + ROM_BASE))
    for i in hit.tolist():
        ptr = int(w[i + 3]) - ROM_BASE
        if ptr != m.blocks_ptr and 0 <= ptr < len(rom.data):
            return m, ptr
    return None


def mirage_parts(rom: Rom, renderer, m: MapInfo, ptr: int):
    """The island as an overlay: the bounding box of the blocks that differ (map tiles), its RGBA
    picture (unchanged blocks clear), and the island's tall grass cells."""
    cur, alt = _blocks(rom, m) & 0x3FF, _blocks(rom, m, ptr) & 0x3FF
    diff = cur != alt
    ys, xs = np.nonzero(diff)
    x0, y0, x1, y1 = int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1
    mt = renderer.metatiles(m.primary, m.secondary)
    part = alt[y0:y1, x0:x1]
    img = mt[part].transpose(0, 2, 1, 3, 4).reshape((y1 - y0) * 16, (x1 - x0) * 16, 3)
    alpha = np.repeat(np.repeat(diff[y0:y1, x0:x1], 16, 0), 16, 1).astype(np.uint8) * 255
    beh = rom.metatile_behaviors(m)[alt]
    grass = [(int(x), int(y)) for y, x in zip(*np.nonzero(diff & (beh == 0x02)))]  # MB_TALL_GRASS
    return (x0, y0, x1, y1), np.dstack([img, alpha]), grass
