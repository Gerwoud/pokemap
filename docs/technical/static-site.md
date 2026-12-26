# The static site: bring your own game

`python3 tools/build_site.py` builds `dist/`, a site of plain files that needs no PokéMap server.
Each visitor chooses their own game file; PokéMap reads it in their browser with the same Python
code the server runs. The site holds no game data, and nothing a visitor chooses is uploaded.

Red, Blue, Yellow, Gold, Silver, Crystal, FireRed, LeafGreen and Emerald work. DS games don't
(their files are large and their 3D maps slow), and the story's writer (a language model on the
server) isn't there.

## How it works

```
the page ── api/roms, api/{rom}/tiles/... ──▶ sw.js (service worker)
                                                │  postMessage, with a port to answer on
                                                ▼
                         the page ──▶ js/byo/pyworker.js (Web Worker)
                                        │  Pyodide: Python 3.12 + numpy + Pillow (from jsDelivr)
                                        ▼
                         backend/web/browser.py: handle(path, query) → (status, type, bytes)
                                        │  the same Library, routes and readers as the server
                                        ▼
                         /roms in Pyodide's memory: the visitor's files
```

- **`frontend/js/mode.js`** says which kind of site this is. The repository's copy says server;
  the build writes `POKEMAP_STATIC = true`.
- **`frontend/js/byo/byo.js`** shows the welcome window (what PokéMap is, choose or drop a file,
  that it stays on the device, which games work, why your own), keeps the files in IndexedDB for
  the next visit, starts the worker and passes it the service worker's requests. "Your game
  files" in the sidebar adds or removes files.
- **`frontend/sw.js`** catches every `api/...` request of the page, asks the page, and keeps the
  pictures (tiles, sprites, icons) in Cache Storage, so each is drawn once. Changing the files
  empties that cache.
- **`frontend/js/byo/pyworker.js`** loads Pyodide, unpacks `py/pokemap.zip` (the backend's Python,
  packed by the build) and writes the files to `/roms`.
- **`backend/web/browser.py`** is the HTTP server's `api()` without HTTP.

Because the page asks for relative addresses (`api/...`, never `/api/...`), the site works in a
subfolder, such as GitHub Pages' `user.github.io/pokemap/`.

## Speed

Measured in headless Chrome on a desktop:

| | First visit | Next visits |
|---|---|---|
| Python loads | about 7 s (10 MB, then cached by the browser) | about 4 s |
| Crystal read | about 4 s | the same |
| FireRed read | about 10 s | the same |
| The first view's map (zoomed out) | 2 to 3 s | instant once drawn |
| A screen at the game's own size | 1 to 2.5 s | instant once drawn |

Everything runs in one worker, so requests wait their turn: the first look at a big map is the
slow part.

## Trying it

```
python3 tools/build_site.py
python3 -m http.server -d dist 8130
```

Then open <http://localhost:8130>. Service workers need `localhost` or HTTPS.

## Changing it

Any change to `backend/` reaches the static site on the next build: there's nothing to port. Keep
`backend/` free of what Pyodide lacks: threads (they can't start; `prewarm` isn't called),
sockets and subprocesses. Imports of numpy and Pillow are fine.
