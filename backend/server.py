"""PokéMap backend: reads the ROMs in ../roms and serves their maps.

Run:  python backend/server.py   then open http://localhost:8000

gba/ reads Game Boy Advance ROMs, ds/ reads DS ROMs, web/ turns both into the API.
"""
from __future__ import annotations

import os
import sys
import threading

from web.config import ROM_DIR
from web.http_server import serve
from web.library import Library


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else int(os.environ.get("PORT", 8000))
    # Only this machine by default; Docker sets POKEMAP_HOST=0.0.0.0 to accept connections
    # forwarded into the container.
    host = os.environ.get("POKEMAP_HOST", "127.0.0.1")
    library = Library()
    if not library.games:
        print(f"No supported ROMs found in {ROM_DIR}")
    for game in library.games.values():
        threading.Thread(target=game.prewarm, daemon=True).start()
    serve(library, host, port)


if __name__ == "__main__":
    main()
