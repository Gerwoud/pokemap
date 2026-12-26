"""Drawing wild Pokémon on the map: an area's species spread over its grass, water and shore
cells by their encounter odds, the same way for every generation. Seeded by the map, so the same
map always gets the same picture."""
from __future__ import annotations

import random


def allocate(mons: list[dict], n: int) -> list[dict]:
    """Split n spawns across species by chance (largest remainder), at least one each."""
    n = max(n, len(mons))
    counts = [1] * len(mons)
    rest = n - len(mons)
    shares = [m["chance"] / 100 * rest for m in mons]
    for i, sh in enumerate(shares):
        counts[i] += int(sh)
    left = n - sum(counts)
    for i in sorted(range(len(mons)), key=lambda i: -(shares[i] % 1))[:left]:
        counts[i] += 1
    return [m for m, c in zip(mons, counts) for _ in range(c)]

def pick(cells: list[tuple[int, int]], n: int, rng: random.Random) -> list[tuple[int, int]]:
    """Pick up to n cells, spread out: prefer cells at least `gap` tiles from each other."""
    cells = cells[:]
    rng.shuffle(cells)
    for gap in (4, 3, 2, 1):
        chosen: list[tuple[int, int]] = []
        for x, y in cells:
            if all(max(abs(x - cx), abs(y - cy)) >= gap for cx, cy in chosen):
                chosen.append((x, y))
                if len(chosen) == n:
                    return chosen
        if len(chosen) >= min(n, len(cells)) or gap == 1:
            return chosen
    return []




def place_spawns(key: str, e: dict, land: list, water: list, shore: list, dark: list = ()) -> list[dict]:
    """Spread an area's species over its grass, dark grass (Black/White), water and shore cells,
    by encounter odds."""
    methods: dict[str, dict] = {}
    for meth in e["methods"]:
        methods.setdefault(meth["method"], meth)  # the first table of a kind (daytime grass)
    fishing = [meth for k in ("old_rod", "good_rod", "super_rod") if (meth := methods.get(k))]
    plan = []  # (group, cells, mons, density)
    if "land" in methods:
        plan.append(("land", land, methods["land"], 18))
    if "dark" in methods:
        plan.append(("dark", dark, methods["dark"], 18))
    if "water" in methods:
        plan.append(("water", water, methods["water"], 45))
    if fishing:
        # Merge rods into one list to decide how many of each to draw (each rod counts
        # equally), but keep every rod's real odds for display.
        merged: dict[int, dict] = {}
        for meth in fishing:
            for mon in meth["mons"]:
                x = merged.setdefault(mon["species"], {**mon, "chance": 0, "rods": []})
                x["chance"] += mon["chance"] / len(fishing)
                x["min"], x["max"] = min(x["min"], mon["min"]), max(x["max"], mon["max"])
                x["rods"].append({"label": meth["label"], "chance": mon["chance"],
                                  "min": mon["min"], "max": mon["max"]})
        mons = sorted(merged.values(), key=lambda x: -x["chance"])
        plan.append(("fishing", shore or water, {"label": "Fishing", "mons": mons}, 120))

    out, taken = [], set()
    for group, cells, meth, density in plan:
        cells = [c for c in cells if c not in taken]
        if not cells:
            continue
        rng = random.Random(f"{key}/{group}")
        n = max(1, min(24, len(cells) // density))
        mons = allocate(meth["mons"], n)
        rng.shuffle(mons)
        for (x, y), mon in zip(pick(cells, len(mons), rng), mons):
            taken.add((x, y))
            spawn = {"x": x, "y": y, "species": mon["species"], "name": mon["name"],
                     "min": mon["min"], "max": mon["max"],
                     "chance": round(mon["chance"], 1), "method": group,
                     "label": meth["label"]}
            if "rods" in mon:
                spawn["rods"] = mon["rods"]
            out.append(spawn)
    return out
