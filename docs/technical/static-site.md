# The static site: bring your own game

`python3 tools/build_site.py` builds `dist/`, a site of plain files that needs no Better Town Map server.
Each visitor chooses their own game file; Better Town Map reads it in their browser: with its Rust engine built to
WebAssembly, or, for what the engine doesn't answer, with the Python code the server runs. The site holds no game data, and nothing a visitor chooses is uploaded.

Red, Blue, Yellow, Gold, Silver, Crystal, Ruby, Sapphire, FireRed, LeafGreen, Emerald, Platinum, HeartGold,
SoulSilver, Black and White work. The story's writer (a language model on the server) isn't there.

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
- **`frontend/js/byo/byo.js`** shows the welcome window (what Better Town Map is, choose or drop a file,
  that it stays on the device, which games work, why your own), keeps the files in IndexedDB for
  the next visit, starts the worker and passes it the service worker's requests. "Your game
  files" in the sidebar adds or removes files.
- **`frontend/sw.js`** catches every `api/...` request of the page, asks the page, and keeps the
  pictures (tiles, sprites, icons) in Cache Storage, so each is drawn once. Changing the files
  empties that cache.
- **`frontend/js/byo/pyworker.js`** loads Pyodide, unpacks `py/pokemap.zip` (the backend's Python,
  packed by the build) and writes the files to `/roms`.
- **`backend/web/browser.py`** is the HTTP server's `api()` without HTTP.
- **`frontend/js/byo/rsworker.js`** runs Better Town Map's Rust engine (`pokemap-rs/`, built to
  `wasm/pokemap.wasm`). It reads Red to Emerald and the DS games completely, so a visitor with
  only those never downloads Python. A DS game is 128 to 256 MB: the worker hands it to the engine
  with `pk_take`, which keeps the bytes where they are instead of copying them. The page gives Python (`pyworker.js`) only the files Rust
  doesn't read, and only starts it then; the game list merges both. The Python worker writes its
  PNGs with the Rust engine too. See [pokemap-rs/README.md](../../pokemap-rs/README.md).
- **Music** (Red to Emerald) exists only in the Rust engine: `api/{rom}/music` and
  `music/{song}.wav` (a WAV with its loop in a `smpl` chunk; the worker answers it as
  `audio/wav`). `frontend/js/map/music.js` plays the song of the map in the middle of the view
  with the Web Audio API, fading between songs. A game without music answers 404 and the option
  hides, as it does on the Python server.

Because the page asks for relative addresses (`api/...`, never `/api/...`), the site works in a
subfolder, such as GitHub Pages' `user.github.io/pokemap/`.

## Speed

Red to Emerald and the DS games need no Python. A DS map is drawn as it's looked at: about 8 ms
for each 32×32-step part of it natively (the Python reader takes about 110 ms), and Platinum's
whole overworld in about 4 s. Red to Crystal's map shows under a second after the file is
chosen (measured in headless Chrome on a desktop). The Rust engine reads FireRed or Emerald in
1.2 to 1.5 s (measured running `pokemap.wasm` in Node); the parts the map doesn't need to open
(the team simulator's data and art, Fly spots and roamers, Mirage Island) are read when first
asked for.

Python, numpy, Pillow and Better Town Map's code (about 9 s the first time) load only for games the Rust
engine doesn't read. Each worker answers one request at
a time, so requests wait their turn. The first view's tiles take 2 to 3 s more on a first visit
and are instant afterwards (kept by the service worker).

A song takes 0.1 to 0.5 s to play through to its loop in `pokemap.wasm` (Node), then the
browser decodes it; the page keeps the last four decoded.

## Trying it

```
python3 tools/build_site.py
python3 -m http.server -d dist 8130
```

Then open <http://localhost:8130>. Service workers need `localhost` or HTTPS.

## Publishing it

`.github/workflows/pages.yml` builds the site on every push to `main` and publishes it to two places.
Any other static host works the same way: build, then upload `dist/`.

**Cloudflare Pages** (`bettertownmap.com`). To set it up once:

1. In Cloudflare, under **My Profile → API Tokens**, create a custom token with one permission:
   **Account → Cloudflare Pages → Edit**.
2. In the GitHub repository, under **Settings → Secrets and variables → Actions**, add two secrets:
   `CLOUDFLARE_API_TOKEN` (that token) and `CLOUDFLARE_ACCOUNT_ID` (on the account's overview page).
3. Run the Pages workflow. It makes the project `better-town-map` the first time, at a `pages.dev` address.
4. In that project, under **Custom domains**, add the domain.

Without the secrets this part skips itself. The build writes `_headers` and `404.html` for it. A file may
be at most 25 MiB there; the biggest, `pokemap.wasm`, is about 4 MB.

**GitHub Pages**, at `https://<user>.github.io/<repo>/`. Turn it on once in the repository:
**Settings → Pages → Source: GitHub Actions**.

Browsers keep saves, pins and game files per address, so they don't move along to a new one.

## Changing it

A change to `pokemap-rs/` or `backend/` reaches the static site on the next build. The Rust engine
answers first, so a fix in `backend/` alone isn't seen there. Keep
`backend/` free of what Pyodide lacks: threads (they can't start; `prewarm` isn't called),
sockets and subprocesses. Imports of numpy and Pillow are fine.
