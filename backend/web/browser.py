"""PokéMap in the browser: Pyodide (Python built for WebAssembly) runs the same readers on the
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
