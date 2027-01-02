# Architecture

Better Town Map reads Pokémon ROMs and shows what's in them on a map in the browser. This file says how
the code is laid out, the rules that keep it that way, and where it doesn't follow them yet. The
rules are meant to be checked: by a person, by `backend/tests` (`test_architecture.py` reads the
code for the rules a machine can check), and by the architect agent (`.claude/agents/architect.md`).

The app is called Better Town Map. Its first name, `pokemap`, stays inside the code: folders, environment
variables (`POKEMAP_…`) and the keys browsers keep saves, pins and teams under, which people would lose.

## The layers

```
your ROM file
   │  bytes
   ▼
backend/<generation>/   gb1 (Red, Blue, Yellow) · gbc (Gold, Silver, Crystal) · gba (Gen 3) · ds (Gen 4, 5)
   │  Python objects: maps, worlds, tables, pictures as numpy arrays      (backend/common/: what they share)
   ▼
backend/web/<generation>_game.py   one Game subclass per generation (gb1_game, gbc_game, gba_game, ds_game;
   │                               the two Game Boy ones share gameboy_game.py)
   │  the Game interface (web/game.py)
   ▼
backend/web/routes.py   /api/{rom}/{name}/...  →  JSON or PNG
   │  the JSON contract (web/contract.py)
   ▼
frontend/   plain scripts, Leaflet, no build step
```

The static site has no server and no Python: the Rust engine (`pokemap-rs/`, built to WebAssembly) runs
in a worker and answers the API, and a service worker (`frontend/sw.js`) hands the page's `api/...`
requests to it. The frontend
can't tell the difference. See [docs/technical/static-site.md](docs/technical/static-site.md).
`pokemap-rs/` is the same engine in Rust for Red to Emerald and the DS games (Platinum, HeartGold,
SoulSilver, Black, White, Black 2, White 2), compared answer for answer with the Python one. Python is frozen: it gets
fixes, not features. What only Rust reads (Black 2 and White 2, most of Black and White, the
people, signs, gifts and Pokédex of the other DS games, the names of DS buildings, the items
people give in the Game Boy games, the badge for waterfalls) is left out of the comparison. The server
(`web/engine.py`, when it's built) asks it first and the Python readers answer anything it doesn't (a
501); the static site has only this engine. It also has what Python
doesn't: the music of Red to Emerald, and what a field move opens (`reach.rs`).

Each layer only talks to the one right below it. The frontend never knows which generation's
reader made the data; the routes never know how a generation reads its ROM.

## Backend

### A generation package (`gb1`, `gbc`, `gba`, `ds`)

Reads one family of ROMs into plain Python data. No HTTP, no JSON encoding, no caching for the web.

| File | What it does |
|---|---|
| `rom.py` | Recognises the ROM (by checksum or game code), holds its **layout**: the bank and address of every table, per ROM. Banked addresses, decompression, the text encoding. |
| `maps.py` | Map headers, connections, warps, events; laying maps out into worlds; drawing them (`Renderer`). |
| `anim.py` | Moving tiles (Gen 2: the tileset animation scripts, run as the game runs them). |
| `text.py` | Names and dialogue in the game's own encoding. |
| `things.py` | What's on the maps, read once: combines the subject readers below into one object. |
| `wild.py` | Wild Pokémon and what each step of a map is (grass, water), which says where they're drawn. |
| `people.py` | Trainers and their parties, people, signs, items. |
| `scripts.py` (Gen 1), `events.py` (Gen 2) | What the map scripts do: special Pokémon, gifts, trades, battles a script starts, the story. |
| `sprites.py` | Overworld sprites, menu icons, trainer and Pokémon pictures, in their colours. |
| `dex.py` | The Pokédex: stats, evolutions, moves, entries, pictures. |
| `map_names.py` | Readable names for maps, from the disassembly's map labels. |

The subject readers are mixins of the `things` class: they share its state (the ROM, the maps, the
names) and keep one subject each. The GBA package is the oldest and largest and is laid out its own
way: `gba/maps/` (drawing, doors, animation, dive, weather) and `gba/data/` (encounters, trainers,
items, battle data for the simulator).

### `backend/common/`

What more than one generation uses, knowing no game: spawn placement (`spawns.py`), names
(`names.py`), picture helpers (`images.py`) and Game Boy tile decoding (`gameboy.py`). It imports no
generation and nothing from `web/`.

### `backend/web/`

| File | What it does |
|---|---|
| `game.py` | `Game`: what every loaded game offers (tiles at every zoom, the Escape Rope search) and one method per thing a route asks for (`encounters_json()`, `trainer_pic()`, `npc_sprite()`, `world_png()`…). Its defaults serve the GBA and DS readers, which share one object design; a game without a kind of data answers 404. |
| `<generation>_game.py` | Builds a generation's readers and presents them as a `Game`. The only place a generation's objects are adapted to what the routes expect. |
| `gameboy_game.py` | What the Gen 1 and Gen 2 games share: the route methods from their `things`, animated tiles, the way out. |
| `routes.py` | The API: one function per `/api/{rom}/{name}`, which asks the `Game` and returns a dict (JSON) or bytes (PNG). |
| `contract.py` | The shape of every JSON answer, field by field, with what each means. |
| `library.py` | Finds the ROMs in `roms/`, picks the `Game` class by file type, pairs versions (Gold ↔ Silver). |
| `config.py` | Paths, zoom range, game codes, version pairs, settings from the environment. |
| `http_server.py`, `images.py` | Serving: requests to routes, static files, PNG encoding and caches. |
| `writer.py` | The optional story writer (a language model on Ollama). |

## Frontend

`frontend/index.html` loads plain scripts in order, and that order is the dependency order: a file
uses only what files before it define (code that runs later, in event handlers, may use anything).

| Folder | What it does |
|---|---|
| `js/problem.js` | The windows for when something goes wrong, and errors nobody caught. Loaded first; needs no other file. |
| `js/state.js` | The shared `state`, coordinate helpers, small utilities. Loaded next. |
| `js/map/` | The Leaflet map: tiles and their animation, worlds, markers, heatmaps, sight lines, walkers, terrain. |
| `js/things/` | The layers for what's on the map: wild Pokémon, catching, events, items, people, trainers, secret bases, Mirage Island. |
| `js/panels/` | The side panel, the place panel, the Pokédex, options, keyboard. |
| `js/player/` | The player's own data: save file, what's ticked off, Nuzlocke, pins, poster, and all of it in a file (`progress.js`: a new thing to keep goes in there too). |
| `js/sim/` | The battle simulator, its AI, teams, the guide and the story. |
| `js/boot.js` | Starting up and switching games. Loaded last. |

`engine-rs/` (a Rust port of the battle engine for long simulation runs) and `research/` (data
analysis notebooks and the paper) sit outside the app and use it, not the other way round.

## Rules

1. **All game data comes from the user's ROM.** Only addresses, sizes and constants come from pret's
   disassemblies, and they live in the generation's `rom.py` layout (or as a named constant with a
   comment saying what it is). No species, maps, text or graphics are copied into the repository.
   Map names made from disassembly labels are the one allowed exception.
2. **Per-version differences are data, not branches.** A table that moves between versions is a
   layout entry; a version with more of something gets a count in its layout (`TrainerClasses`,
   `OverworldSpriteCount`). A flag like `rom.crystal` is for a real difference in structure, and
   is read in one place where possible (`script_ops`, `Renderer.gfx`). Never `if game == "Gold"`.
3. **Generation packages don't import each other or `web/`.** What two generations share goes into
   a shared module (see *Known drift*), not into one generation that the others then import.
4. **Only `web/<generation>_game.py` adapts a generation to the `Game` interface**, and
   `routes.py` only talks to `Game`'s methods. Routes don't import generation packages, and no
   generation has to dress up as another one for them. The feature objects with one design across
   games (`dex`, `battle`, `battle_art`, `summary_art`, `secret_bases`) may be used directly.
5. **Every JSON answer matches `web/contract.py`.** A new field goes into the contract first, with
   a comment saying what it means; a field that means one thing has one name and one type
   everywhere. `python3 -m pytest backend/tests` checks every loaded ROM against it.
6. **The frontend decides by data, not by game name.** It checks what a field or flag says (`gb`,
   `gbc`, `ds`, `region`, `secretBases`, `mirage`, a route answering 404) rather than matching
   `state.rom.game`. Tables that are about the game itself, keyed by its name, are fine: its colour
   theme, its save file layout, its name in a sentence.
7. **One subject per file.** A file that grows past roughly 600 lines, or mixes unrelated
   subjects, is split along a subject line.
8. **Comments say what the game does and why**, in plain words, naming the game's own routine or
   table where it helps (`InitRoamMons`, `MetatileBehavior_IsDiveable`). Module docstrings say
   what the file reads and from where.
9. **Before committing:** `python3 -m pytest backend/tests` and `python3 -m pyflakes backend` pass
   (CI runs both, and checks the frontend's scripts parse).

## Adding a game

- **Same engine, another version or language** (Gold after Silver): a new layout in `rom.py`, keyed
  by checksum. Derive the addresses from pret's symbol file by name. Then write the Rust tables again
  (`pokemap-rs/tools/gen_*.py`, `gen_gb_prints.py` too) and run the tests.
- **A new generation**: a new package with the files above, a `web/<generation>_game.py`, an entry
  in `library.py`'s `KINDS`, and its answers passing the contract. Missing kinds of data stay `None`
  on the `Game`, and the routes answer 404 for them.

## Known drift

Where the code breaks the rules today, and what fixing it means. The architect agent treats these
as known: it flags new cases, not these.

| Rule | Where | The fix |
|---|---|---|
| 5 | The DS games aren't checked: no DS ROM was in `roms/` when the contract was written, so their fields come from reading `ds_game.py` | Run the tests with a DS ROM and fix what they find |
