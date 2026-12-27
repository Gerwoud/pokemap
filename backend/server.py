"""PokéMap backend: reads the ROMs in ../roms and serves their maps.

Run:  python backend/server.py   then open http://localhost:8000

The Rust engine (pokemap-rs/, when built) reads Red to Emerald and the DS games; Python reads
anything the engine doesn't. web/ turns them into the API.
"""
from __future__ import annotations

import os
import sys
import threading

from web.config import ROM_DIR
from web.engine import RustEngine
from web.http_server import serve
from web.library import Library


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else int(os.environ.get("PORT", 8000))
    # Only this machine by default; Docker sets POKEMAP_HOST=0.0.0.0 to accept connections
    # forwarded into the container.
    host = os.environ.get("POKEMAP_HOST", "127.0.0.1")
    engine = RustEngine.load()  # Red to Emerald and the DS games in Rust, when it's built (pokemap-rs/)
    print("Reading games with the Rust engine and Python" if engine else "Reading games with Python (no Rust engine built)")
    library = Library(engine)
    if not library.order:
        print(f"No supported ROMs found in {ROM_DIR}")
    for game in library.games.values():
        threading.Thread(target=game.prewarm, daemon=True).start()
    if engine:
        # the first people-and-signs answer is the slowest: get it out of the way
        threading.Thread(target=lambda: [engine.request(f"{rid}/npcs") for rid in library.rust], daemon=True).start()
    serve(library, host, port)


if __name__ == "__main__":
    main()
