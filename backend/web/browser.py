"""Better Town Map in the browser: Pyodide (Python built for WebAssembly) runs the same readers on the
visitor's own ROMs, which the page writes into Pyodide's in-memory file system. Nothing leaves
the browser. The page's service worker hands each /api request to `handle`, which answers it as
the HTTP server would."""
from __future__ import annotations

import json
from urllib.parse import parse_qs

from web.game import NotFound
from web.library import Library
from web.routes import answer

library: Library | None = None


def start() -> dict:
    """Read every ROM in POKEMAP_ROM_DIR (set before importing): what /api/roms answers."""
    global library
    library = Library()
    return library.to_json()


_warm: list | None = None


def warm_step() -> bool:
    """Do one piece of the work a game does the first time it's asked (its moving tiles, the
    roaming Pokémon, the people and signs), while the visitor isn't waiting: False when all done."""
    global _warm
    if _warm is None:
        _warm = []
        for g in library.games.values():
            anims = getattr(getattr(g, "renderer", None), "anims", None)
            if anims is not None:
                _warm.append(lambda a=anims: a.by_tileset)
            _warm.append(g.npcs_json)  # people, signs, Fly spots and the roaming Pokémon
    if _warm:
        try:
            _warm.pop(0)()
        except Exception:  # noqa: BLE001 - it's only getting ahead; the request will say what's wrong
            pass
    return bool(_warm)


def handle(path: str, query: str = "") -> tuple[int, str, bytes]:
    """(status, content type, body) for an /api request: `path` is what follows "api/"."""
    def reply(obj, status=200):
        return status, "application/json", json.dumps(obj).encode()
    parts = [p for p in path.split("/") if p]
    try:
        if parts == ["roms"]:
            return reply(library.to_json())
        if parts == ["writer"]:
            return reply({"model": None})  # the story's writer is a model on the server
        if len(parts) < 2 or parts[0] not in library.games:
            raise NotFound("unknown rom")
        out = answer(library.games[parts[0]], parse_qs(query.lstrip("?")), *parts[1:])
        return (200, "image/png", out) if isinstance(out, bytes) else reply(out)
    except NotFound as e:
        return reply({"error": str(e)}, 404)
    except Exception as e:  # noqa: BLE001 - the page shows the message, like the server's 500
        return reply({"error": f"{type(e).__name__}: {e}"}, 500)
