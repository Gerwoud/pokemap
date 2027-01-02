# The static site: bring your own game

`python3 tools/build_site.py` builds `dist/`, a site of plain files that needs no Better Town Map server.
Each visitor chooses their own game file; Better Town Map reads it in their browser: with its Rust engine built to
WebAssembly. The site holds no game data, and nothing a visitor chooses is uploaded.

Red, Blue, Yellow, Gold, Silver, Crystal, Ruby, Sapphire, FireRed, LeafGreen, Emerald, Platinum, HeartGold,
SoulSilver, Black, White, Black 2 and White 2 work. The story's writer (a language model on the server) isn't there.

## How it works

```
the page ── api/roms, api/{rom}/tiles/... ──▶ sw.js (service worker)
                                                │  postMessage, with a port to answer on
                                                ▼
                         the page ──▶ js/byo/rsworker.js (Web Worker)
                                        │  wasm/pokemap.wasm: the Rust engine, holding the visitor's files
                                        ▼
                         (status, type, bytes), straight back to sw.js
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
- **`frontend/js/byo/rsworker.js`** runs Better Town Map's Rust engine (`pokemap-rs/`, built to
  `wasm/pokemap.wasm`), the only one here: nothing is fetched from another site. A DS game is 128 to
  256 MB: the worker hands it to the engine with `pk_take`, which keeps the bytes where they are
  instead of copying them. See [pokemap-rs/README.md](../../pokemap-rs/README.md).
- **A file it doesn't read** stays in the list with the reason (`byoWhyNot` in `byo.js`, from the
  cartridge's own name or code): another game, another language, a changed Game Boy game, or a
  damaged file. With no readable game the welcome window comes back; otherwise the map opens and
  the "Your game files" button says how many it couldn't read.
- **Music** (Red to Emerald) exists only in the Rust engine: `api/{rom}/music` and
  `music/{song}.wav` (a WAV with its loop in a `smpl` chunk; the worker answers it as
  `audio/wav`). `frontend/js/map/music.js` plays the song of the map in the middle of the view
  with the Web Audio API, fading between songs. A game without music answers 404 and the option
  hides, as it does on the Python server.

Because the page asks for relative addresses (`api/...`, never `/api/...`), the site works in a
subfolder, such as GitHub Pages' `user.github.io/pokemap/`.

Browsers and Cloudflare keep scripts for hours. The build puts a version behind their addresses
(`js/boot.js?v=...`, `POKEMAP_VERSION` for the workers), so nobody runs half an old site with half a new one.

The browser may restart the service worker while the page is asking for something, often about 2 seconds
into a first visit. The request is lost then, so `ask` (`state.js`) and the map tiles try again.

## When something goes wrong

- **A page that doesn't exist** gets `frontend/404.html`: Cloudflare and GitHub Pages serve it for any address that
  isn't a file. Its links start from `/`, since that address can be any folder deep.
- **`frontend/js/problem.js`**, loaded first, has the two windows: `showEmpty` in place of the map (no game, no
  engine, a script that didn't load) and `showProblem` over it, for an error nobody caught: reload, or report it with
  the message filled in. It leaves out what isn't ours: browser extensions, a blocked visitor counter, requests
  stopped because you left. It shows once per visit, and sends nothing by itself.
- **The engine stops on a damaged game**: `rsworker.js` starts it afresh with the games that were fine. The request
  gets a 500, and `boot.js` says which part of the game is missing. If even a fresh engine can't start (mostly for
  lack of memory), the page says that and offers to reload.

## Speed

A DS map is drawn as it's looked at. The whole overworld takes `pokemap.wasm` 6 to 11 s (Node), so
the page first asks for a far tile with `?quick`: the same models drawn 4 or 8 times smaller, all of it
in about 1 s. The exact tile replaces it when it's done. `rsworker.js` draws far tiles in steps, so a closer
view asked for meanwhile goes first. Red to Crystal's map shows under a second after the file is
chosen (measured in headless Chrome on a desktop). The Rust engine reads FireRed or Emerald in
1.2 to 1.5 s (measured running `pokemap.wasm` in Node); the parts the map doesn't need to open
(the team simulator's data and art, Fly spots and roamers, Mirage Island) are read when first
asked for.

The worker answers one request at a time, so requests wait their turn. Pictures are instant after the
first time (kept by the service worker).

A song takes 0.1 to 0.5 s to play through to its loop in `pokemap.wasm` (Node), then the
browser decodes it; the page keeps the last four decoded.

## Trying it

```
python3 tools/build_site.py    # needs Rust with the wasm32-unknown-unknown target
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

Without the secrets this part skips itself. The build writes `_headers` for it. A file may
be at most 25 MiB there; the biggest, `pokemap.wasm`, is about 4 MB.

**GitHub Pages**, at `https://<user>.github.io/<repo>/`. Turn it on once in the repository:
**Settings → Pages → Source: GitHub Actions**.

Browsers keep saves, pins and game files per address. `frontend/js/byo/moved.js` sends visitors of the first
address (`OLD_HOME`) on to `NEW_HOME` and takes everything but the game files along, packed behind the `#` of the
link, which never reaches a server. The new address takes it only when the browser says the visitor comes from the
old one. A copy of the site at any other address stays where it is.

**Counting visits.** In Cloudflare, under **Workers & Pages → better-town-map → Metrics → Web Analytics**, press
Enable: Cloudflare adds its cookie-free counter from the next deploy on. There's nothing to add to the code.

## Being found

`frontend/index.html` has the title, the description, the address that counts as the real one (`canonical`, so the copy on
GitHub Pages doesn't compete with it) and what a shared link shows, with `frontend/card.png` as its picture.
`robots.txt` and `sitemap.xml` are for search engines. If the address ever changes, change it in all three.

## Changing it

A change to `pokemap-rs/` or `frontend/` reaches the static site on the next build. A fix in `backend/`
alone doesn't: that is the server's.
