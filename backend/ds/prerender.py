"""Draws every cell of a DS world into the disk cache ahead of time, on several processes."""
from __future__ import annotations

import os

from ds.maps import DsWorld, Gen4, open_maps
from ds.nds import NdsRom

_worker: Gen4 | None = None


def _init_worker(path: str):
    global _worker
    _worker = open_maps(NdsRom(path))


def _render_cell(args) -> bool:
    world_id, cx, cy, cache_dir = args
    w = next(w for w in _worker.worlds if w.id == world_id)
    _worker.cached_chunk(w, cx, cy, cache_dir)
    return True


def prerender(path: str, maps: Gen4, world: DsWorld, cache_dir: str, workers: int | None = None) -> int:
    """Render every cell of a world into the disk cache with a process pool; returns cells done."""
    from concurrent.futures import ProcessPoolExecutor
    todo, seen = [], set()
    for cy in range(world.matrix.height):
        for cx in range(world.matrix.width):
            sig = maps.signature(world, cx, cy)
            if sig and sig not in seen and not os.path.exists(os.path.join(cache_dir, sig + ".png")):
                seen.add(sig)
                todo.append((world.id, cx, cy, cache_dir))
    if not todo:
        return 0
    workers = workers or max(1, min(8, (os.cpu_count() or 2) - 1))
    with ProcessPoolExecutor(workers, initializer=_init_worker, initargs=(path,)) as ex:
        return sum(ex.map(_render_cell, todo, chunksize=4))
