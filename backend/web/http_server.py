"""The HTTP side: hands /api requests to routes.py and serves the frontend's files."""
from __future__ import annotations

import gzip
import json
import mimetypes
import socket
import sys
import threading
import traceback
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlparse

from web.config import FRONTEND_DIR
from web.game import NotFound
from web.library import Library
from web.routes import ROUTES, answer
from web import writer

mimetypes.add_type("font/woff2", ".woff2")  # not known to every Python version


class Handler(BaseHTTPRequestHandler):
    library: Library  # set by serve()
    server_version = "BetterTownMap/1.0"
    protocol_version = "HTTP/1.1"  # keep connections open: a drag asks for dozens of tiles
    disable_nagle_algorithm = True  # don't hold back the body of a reply until its header is confirmed
    timeout = 60  # seconds an unused connection stays open

    def log_message(self, fmt, *args):  # keep the console quiet for tile requests
        if "/tiles/" not in (self.path or ""):
            super().log_message(fmt, *args)

    def send(self, code: int, body: bytes, ctype: str, cache: bool = False):
        # Game data is JSON of up to half a megabyte that shrinks to a tenth: worth it over a network.
        # PNGs are compressed already.
        squeeze = len(body) > 1024 and not ctype.startswith(("image/", "font/")) and "gzip" in self.headers.get("Accept-Encoding", "")
        if squeeze:
            body = gzip.compress(body, compresslevel=5)
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        if squeeze:
            self.send_header("Content-Encoding", "gzip")
            self.send_header("Vary", "Accept-Encoding")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "public, max-age=86400" if cache else "no-cache")
        self.end_headers()
        self.wfile.write(body)

    def json(self, obj, code: int = 200):
        self.send(code, json.dumps(obj).encode(), "application/json")

    def do_GET(self):
        url = urlparse(self.path)
        path = unquote(url.path)
        try:
            parts = [p for p in path.split("/") if p]
            if parts[:1] == ["api"]:
                self.api(parts[1:], parse_qs(url.query), url)
            else:
                self.static(path)
        except ConnectionError:  # the browser went away or no longer wants this tile
            self.close_connection = True
        except NotFound as e:
            self.json({"error": str(e)}, 404)
        except Exception as e:
            traceback.print_exc()
            self.json({"error": str(e)}, 500)

    def do_POST(self):
        """Only the story's writer takes a body: POST /api/write with {facts}."""
        try:
            if urlparse(self.path).path != "/api/write":
                return self.json({"error": "not found"}, 404)
            size = int(self.headers.get("Content-Length") or 0)
            if not 0 < size <= writer.MAX_FACTS * 2:
                return self.json({"error": "bad size"}, 413)
            facts = json.loads(self.rfile.read(size)).get("facts")
            if not isinstance(facts, dict):
                return self.json({"error": "no facts"}, 400)
            self.json(writer.write(facts))
        except ConnectionError:
            self.close_connection = True
        except (ValueError, AttributeError):
            self.json({"error": "bad request"}, 400)

    def api(self, parts: list[str], query: dict, url):
        lib = self.library
        if parts == ["roms"]:
            return self.json(lib.to_json())
        if parts == ["writer"]:
            return self.json(writer.available())
        if len(parts) >= 2 and parts[0] in lib.rust:
            # the Rust engine's game: its answer as it is (the path as sent, as on the static site)
            path = url.path.split("/api/", 1)[1] + (f"?{url.query}" if url.query else "")
            status, ctype, body = lib.engine.request(path)
            if status != 501:
                return self.send(status, body, ctype, cache=status == 200 and ctype != "application/json")
            if (parts[1], len(parts) - 2) not in ROUTES:
                raise NotFound("not found")
            try:
                game = lib.fallback(parts[0])  # not in Rust yet: the Python reader answers
            except ValueError:  # a game Python doesn't read (Black 2, White 2)
                raise NotFound("not available for this game") from None
        elif len(parts) >= 2 and parts[0] in lib.games:
            game = lib.games[parts[0]]
        else:
            raise NotFound("unknown rom")
        reply = answer(game, query, *parts[1:])
        if isinstance(reply, bytes):
            self.send(200, reply, "image/png", cache=True)
        else:
            self.json(reply)

    def static(self, path: str):
        rel = path.lstrip("/") or "index.html"
        target = (FRONTEND_DIR / rel.replace("\0", "")).resolve()
        if "\0" in rel or FRONTEND_DIR.resolve() not in target.parents or not target.is_file():
            return self.send(404, b"not found", "text/plain")
        ctype = mimetypes.guess_type(target.name)[0] or "application/octet-stream"
        self.send(200, target.read_bytes(), ctype, cache=rel.startswith("vendor/"))


class _Server(ThreadingHTTPServer):
    def handle_error(self, request, client_address):
        if not isinstance(sys.exc_info()[1], ConnectionError):  # a browser closing its connection is fine
            super().handle_error(request, client_address)


class _Server6(_Server):
    address_family = socket.AF_INET6


def serve(library: Library, host: str, port: int):
    Handler.library = library
    httpd = _Server((host, port), Handler)
    if host == "127.0.0.1":
        # Browsers try localhost over IPv6 (::1) first; without a listener there, every request
        # waits about 200 ms before falling back to IPv4.
        try:
            httpd6 = _Server6(("::1", port), Handler)
            threading.Thread(target=httpd6.serve_forever, daemon=True).start()
        except OSError:
            pass
    print(f"Better Town Map running at http://localhost:{port}")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
