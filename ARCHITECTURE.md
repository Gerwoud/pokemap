# Architecture

PokéMap reads Pokémon ROMs and shows what's in them on a map in the browser. This file says how
the code is laid out, the rules that keep it that way, and where it doesn't follow them yet. The
rules are meant to be checked: by a person, by `backend/tests`, and by the architect agent
(`.claude/agents/architect.md`).

## The layers

```
your ROM file
   │  bytes
   ▼
backend/<generation>/   gb1 (Red, Blue, Yellow) · gbc (Gold, Silver, Crystal) · gba (Gen 3) · ds (Gen 4, 5)
   │  Python objects: maps, worlds, tables, pictures as numpy arrays
   ▼
backend/web/<generation>_game.py   one Game subclass per generation (gb1_game, gbc_game, gba_game, ds_game)
   │  the Game interface (web/game.py)
   ▼
backend/web/routes.py   /api/{rom}/{name}/...  →  JSON or PNG
   │  the JSON contract (web/contract.py)
   ▼
frontend/   plain scripts, Leaflet, no build step
```

Each layer only talks to the one right below it. The frontend never knows which generation's
reader made the data; the routes never know how a generation reads its ROM.

## Backend

### A generation package (`gb1`, `gbc`, `gba`, `ds`)

Reads one family of ROMs into plain Python data. No HTTP, no JSON encoding, no caching for the web.

| File | What it does |
|---|---|
| `rom.py` | Recognises the ROM (by checksum or game code), holds its **layout**: the bank and address of every table, per ROM. Banked addresses, decompression, the text encoding. |
| `maps.py` | Map headers, connections, warps, events; laying maps out into worlds; drawing them (`Renderer`). |
| `things.py`, or `data/` for the GBA | What's on the maps: wild Pokémon, trainers, items, people, signs, sprites. |
| `events.py` | Special Pokémon, gifts and the story, read by walking the map scripts. |
| `dex.py` | The Pokédex: stats, evolutions, moves, entries, pictures. |
| `map_names.py` | Readable names for maps, from the disassembly's map labels. |

The GBA package is the oldest and largest, and is split further: `gba/maps/` (drawing, doors,
animation, dive, weather) and `gba/data/` (encounters, trainers, items, battle data for the
simulator).

### `backend/web/`

| File | What it does |
|---|---|
| `game.py` | `Game`: what every loaded game offers (tiles at every zoom, the Escape Rope search) and the attributes routes look for (`encounters`, `trainers`, `dex`… or `None`). |
| `<generation>_game.py` | Builds a generation's readers and presents them as a `Game`. The only place a generation's objects are adapted to what the routes expect. |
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
| `js/state.js` | The shared `state`, coordinate helpers, small utilities. Loaded first. |
| `js/map/` | The Leaflet map: tiles and their animation, worlds, markers, heatmaps, sight lines, walkers, terrain. |
| `js/things/` | The layers for what's on the map: wild Pokémon, catching, events, items, people, trainers, secret bases, Mirage Island. |
| `js/panels/` | The side panel, the place panel, the Pokédex, options, keyboard. |
| `js/player/` | The player's own data: save file, Nuzlocke, pins, poster. |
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
   `routes.py` only talks to `Game`. Routes don't import generation packages.
5. **Every JSON answer matches `web/contract.py`.** A new field goes into the contract first, with
   a comment saying what it means; a field that means one thing has one name and one type
   everywhere. `python3 -m pytest backend/tests` checks every loaded ROM against it.
6. **The frontend decides by data, not by game name.** It checks what a field or flag says (`gb`,
   `gbc`, `ds`, a route answering 404) rather than matching `state.rom.game`.
7. **One subject per file.** A file that grows past roughly 600 lines, or mixes unrelated
   subjects, is split along a subject line.
8. **Comments say what the game does and why**, in plain words, naming the game's own routine or
   table where it helps (`InitRoamMons`, `MetatileBehavior_IsDiveable`). Module docstrings say
   what the file reads and from where.
9. **Before committing:** `python3 -m pytest backend/tests` passes.

## Adding a game

- **Same engine, another version or language** (Gold after Silver): a new layout in `rom.py`, keyed
  by checksum. Derive the addresses from pret's symbol file by name. Then run the tests.
- **A new generation**: a new package with the files above, a `web/<generation>_game.py`, an entry
  in `library.py`'s `KINDS`, and its answers passing the contract. Missing kinds of data stay `None`
  on the `Game`, and the routes answer 404 for them.

## Known drift

Where the code breaks the rules today, and what fixing it means. The architect agent treats these
as known: it flags new cases, not these.

| Rule | Where | The fix |
|---|---|---|
| 3 | `gb1/dex.py`, `gb1/things.py` import `nice_name`, `outside` from `gbc.things`; `gb1`, `gbc` and `ds` import `Encounters.place_spawns` from `gba.data.encounters` | A shared module (`backend/common/`) for the helpers more than one generation uses |
| 4 | `routes.py` imports `gba.maps.render` and `gba.maps.terrain`; `ds_game.py` imports `gba.maps.anim` | Move those calls behind `Game` methods |
| 4 | `gbc_game.py` and `gb1_game.py` wrap their readers in small classes that copy GBA names (`_Encounters`, `_Trainers`…, `field_effects = sprites`) | Name what routes need on `Game` itself, so no generation has to look like the GBA one |
| 7 | `gb1/things.py` (≈1000 lines), `gbc/things.py` (≈700): wild Pokémon, trainers, people, sprites, pictures and swarms in one file | Split by subject: `wild.py`, `trainers.py`, `people.py`, `sprites.py` |
| 7 | `anim_tile_png`, `world_tile` and `animates` are nearly the same in `gb1` and `gbc` | One Game Boy base for both |
| 6 | `panels/dex.js` (the region by game name), `things/mirage.js` and `things/secretbases.js` (Emerald, Ruby, Sapphire by name) | Flags in `/api/roms` (`region`, `mirage`, `secretBases`) |
| 5 | The DS games aren't checked: no DS ROM was in `roms/` when the contract was written, so their fields come from reading `ds_game.py` | Run the tests with a DS ROM and fix what they find |
