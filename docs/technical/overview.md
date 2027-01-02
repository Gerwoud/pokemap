# How it works

A ROM goes in, a map comes out. The layers and the rules that keep them apart are in
[ARCHITECTURE.md](../../ARCHITECTURE.md); this page says what happens inside each one.

```
backend/
  server.py        starts the library and the web server
  common/          what the generations share: spawn placement, names, picture helpers, 2bpp tiles
  gb1/             reads Red, Blue, Yellow
  gbc/             reads Gold, Silver, Crystal
  gba/             reads the Game Boy Advance games
    maps/          how maps look and fit together
    data/          what's on them: Pokémon, items, people, battle data
  ds/              reads the DS games
  web/             loads the games and answers the browser
  tests/           the contract and architecture tests
frontend/
  index.html       loads the scripts below, in order
  js/map/          drawing the map and moving around
  js/things/       wild Pokémon, items, trainers, people: their layers and tooltips
  js/panels/       sidebar, place panel, Pokédex, options
  js/player/       save files, ticking off, Nuzlocke, pins, poster, progress in a file
  js/sim/          the team simulator: battle engine, AI, team, battle screen
  css/
engine-rs/         the battle engine ported to Rust, for long simulation runs
research/          data analysis on top of the app
```

## From ROM to game

`web/library.py` looks in `roms/` when the server starts. When the Rust engine is built
(`pokemap-rs/`, loaded by `web/engine.py`), it offers each file to it first: Red to Emerald and the DS games are
read there, and their requests go straight to it (`http_server.py`). Every other file gets a `Game` class
by file type (a `.gb` file is a Gen 1 game when its checksum is one `gb1/rom.py` knows; the Rust
engine also takes changed copies, by `gb1/prints.rs`). A request
the engine answers 501 (not in Rust yet) is answered by the Python reader, made for that game when
first needed. A game that fails to load is skipped and listed in `/api/roms` with the reason.

Each `Game` builds its generation's readers once, at load: the maps and how they join into worlds,
then what's on them. Pictures and tiles are made when first asked for and cached.

### How each generation is found in the ROM

- **Game Boy and Game Boy Color** (`gb1`, `gbc`): the tables' addresses come from pret's
  disassemblies (pokered, pokeyellow, pokegold, pokecrystal), one layout per ROM, picked by the
  ROM's checksum. Everything else is read from the ROM: map headers, tilesets, the
  compressed pictures, text in the games' own encoding. The map scripts are walked command by
  command (Gen 2) or read as machine code (Gen 1) to find battles, gifts, trades and the story.
  Crystal's script commands are translated to Gold and Silver's numbers (`gbc.rom.script_ops`), so
  one walker reads all three.
- **Game Boy Advance** (`gba`): tables are found by scanning for their structure rather than by
  fixed addresses, so English revisions work without a layout each. FireRed/LeafGreen and
  Ruby/Sapphire/Emerald differ in a few places (tile counts, palettes, metatile attributes), kept
  in one profile in `gba/rom.py`. Event scripts are run by a small interpreter (`gba/scripts.py`)
  that follows branches and tracks variables.
- **DS** (`ds`): the maps are 3D. Each 32×32-tile chunk has a terrain model and buildings on top;
  `ds/nsbmd.py` decodes the models and textures, and `ds/raster.py` draws each chunk from above (in
  numpy), one pixel per model unit, leaning like the games' camera so house fronts show. The first
  start draws every overworld chunk in parallel into `cache/`.

### What a generation package holds

| Module | Gen 1 / Gen 2 | GBA | DS |
|---|---|---|---|
| ROM, layouts, compression, text | `rom.py`, `text.py` | `rom.py`, `text.py` | `nds.py`, `text5.py` |
| Maps and worlds, drawing | `maps.py`, `anim.py` (Gen 2) | `maps/render.py`, `maps/anim.py`, `maps/doors.py`… | `maps.py` (`maps5.py` for Black and White), `nsbmd.py`, `raster.py` |
| Wild Pokémon | `wild.py` | `data/encounters.py` | `encounters.py` |
| Trainers, people, items | `people.py` | `data/trainers.py`, `data/npcs.py`, `data/items.py` | `people.py` |
| Scripts: special Pokémon, gifts, story | `scripts.py` (Gen 1), `events.py` (Gen 2) | `scripts.py`, `data/events.py`, `data/trades.py` | – |
| Pictures and sprites | `sprites.py` | `maps/sprites.py`, `data/dex.py` | `people.py` |
| Pokédex | `dex.py` | `data/dex.py` | – |
| Combines the above | `things.py` | – (each is its own object) | – |

The GBA package also reads what the simulator needs (`data/battle.py`, `data/battle_ai.py`), the
battle and summary screens' graphics, HM obstacles (`data/obstacles.py`), Fly spots and roamers
(`maps/places.py`), dive spots and Mirage Island (`maps/dive.py`), weather areas
(`maps/weather.py`), building names (`maps/buildings.py`) and Emerald's secret bases.

## From game to browser

`web/routes.py` has one small function per `/api/{rom}/{name}` route. It asks the `Game` (never a
generation's reader directly) and returns a dict, sent as JSON, or PNG bytes. Every JSON answer has
the shape `web/contract.py` describes. The routes are listed in [api.md](api.md).

### Tiles

The map is a pyramid of 256×256 tiles, zoom −6 to 3, where zoom 0 is the game's own size. A game
draws tiles at zoom 0 (`Game._native_tile`). Zoomed-out tiles are made from their four children,
downsampled; zoomed-in ones are scaled up pixel for pixel so they stay sharp. Tiles are kept in
memory (`web/images.LRU`).

Animated tiles (`/atiles`) come as a vertical strip of frames; the page shows one frame at a time,
all on one clock (`animStepMs` from the world), so neighbouring tiles stay in step. Only tiles where
something moves are strips; the rest are single frames.

### The frontend

Plain JavaScript, no build step: `index.html` loads the scripts in order, and that order is the
dependency order. `js/state.js` holds the shared state and helpers; `js/boot.js` starts it up. Each
file starts with a line saying what it does. The page decides what to show from the data and the
flags in `/api/roms` (`gb`, `gbc`, `ds`, `region`, `secretBases`, `mirage`), not from the game's
name.

## The team simulator

The battle engine is `frontend/js/sim/battle.js`, with double battles on top of it in `double.js` and
the trainers' AI in `ai.js`, all following
the GBA games' own rules, with every move, trainer and team read from the ROM. `engine-rs/` is a
line-by-line Rust port of the single battles that gives the same battle for the same seed, for long runs. See
[SIMULATOR.md](../../SIMULATOR.md).
