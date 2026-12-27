# pokemap-rs: PokéMap's engine in Rust

It reads your own Pokémon ROM and answers PokéMap's API with **the same JSON and pictures** as the
Python backend. Built to WebAssembly it lets the static site skip Python (about 10 MB) for the
games it reads; built as a native library it serves the server. The plan: Red, Blue and Yellow
first, then Gold, Silver and Crystal, then the GBA games, until the static site needs no Python.

## What it does so far

| Part | Status |
|---|---|
| PNG writer (`png.rs`) | Every game: indexed PNGs, 3-4× smaller and ~40% faster than Pillow |
| Red, Blue, Yellow: the map | Done: game list, worlds, doors, Escape Rope, wild Pokémon drawn on the map, tiles at every zoom, moving water and flowers |
| Red, Blue, Yellow: what's on the map | Done: encounter tables, trainers (the rival's teams by your starter), people and signs, items and hidden items, trades, prizes, fossils, gifts and one-time battles (the map scripts, read as machine code), HM obstacles, save flags |
| Red, Blue, Yellow: the rest | Done: Pokédex, Pokémon and trainer pictures (Gen 1's own compression), menu icons (Pillow's Lanczos resize, ported), sprites and walking sheets, the save layout, walls & ledges, encounter masks |
| Gold, Silver, Crystal: the map | Done: worlds, doors, Escape Rope, wild Pokémon drawn on the map (with headbutt trees), tiles with roofs, special palettes and the tile animation scripts |
| Gold, Silver, Crystal: what's on the map | Done: trainers (script battles, the rival by your starter, rematches), people and signs, items, HM obstacles, special Pokémon with what they wait for (the map scripts walked down every branch), swarms from the phone calls, weekday people, the roaming dogs |
| Gold, Silver, Crystal: the rest | Done: Pokédex (held items, egg moves), pictures with shinies, menu icons, sprites (big ones, Pokémon drawn with their icons) and walking sheets, walls & ledges, encounter masks, save layout |
| FireRed, LeafGreen, Emerald: the map | Done: worlds (FireRed's two Saffron Cities joined), building names (Gym, Poké Mart, Silph Co. 3F), doors and their animations, Dive spots, weather areas, Escape Rope, wild Pokémon drawn on the map, tiles with the tile animations |
| FireRed, LeafGreen, Emerald: what's on the map | Done: encounter tables (Mirage Island, Feebas), trainers (rival variants, VS Seeker rematches, how far they see), people and signs (the script walker), items and hidden items, HM obstacles with their badge, trades, gifts, shops, prizes, Fly spots, roamers |
| FireRed, LeafGreen, Emerald: the rest | Done: Pokédex (egg moves, TMs, held items), pictures with shinies, menu icons, sprites and walking sheets, the battle simulator's data and trainer AI scripts, battle and summary screen art, Emerald's secret bases, walls & ledges, encounter masks |
| Music (`music/`) | Red to Emerald, which the Python backend doesn't have: each map's song, played by a port of the game's sound engine (pokered's and pokecrystal's on an emulated Game Boy sound chip; on the GBA, m4a from pokeemerald: its sequencer, sampled instruments mixed at 13379 Hz with reverb, and the Game Boy channels), as a WAV that loops where the song starts over. `tests/music_trace.rs` checks the Game Boy notes against pret's music sources; the GBA songs' loops match the length of pokeemerald's MIDI sources |

Red to Emerald are complete: the static site reads them with no Python at all. Ruby and Sapphire
go through the same code but aren't tested.

## Proving it's the same

`tests/compare_gb1.py` loads the native library and asks it and the Python backend the same
questions for every Red, Blue and Yellow ROM in `roms/`: every world, and tiles across all zoom
levels, everything on the maps, the Pokédex, every picture and sprite, walls & ledges for every map.
JSON must be equal and pictures equal pixel for pixel. Last run: 10238 answers for Red, Blue and Yellow and 10528 for Gold, Silver and Crystal
(`tests/compare_gbc.py roms --all`), 0 differ. `tests/compare_gba.py` does the same for FireRed and
Emerald: tiles at every zoom, every world, door, map's terrain and encounter mask, the Pokédex,
battle data and art, every route; 0 differ (`--only=tiles,wild,routes,worlds,maps` picks parts).
Wild Pokémon are placed with CPython's own random numbers (`pyrandom.rs`), so even they match.

```sh
cargo test --release                                   # the engine's own tests
cargo build --release && python3 tests/compare_gb1.py  # against Python (needs the ROMs)
cargo build --release --target wasm32-unknown-unknown  # for the static site
```

## How it's used

The same C functions for both (`lib.rs`): `pk_new`, `pk_add` (a game file: 1 if it reads it),
`pk_request` (an API path: status, kind and body), `tiles_encode_png`, `tiles_alloc`, `tiles_free`.

- **The static site**: `js/byo/rsworker.js` loads `wasm/pokemap.wasm`; the page sends it the
  visitor's files and asks it first for the games it took. The Python worker uses its PNG writer.
- **The server**: `backend/web/engine.py` loads `target/release/libpokemap.so` with ctypes. The
  library gives the engine every game file first and sends the requests for the games it took
  straight to it; Python reads the rest, and answers a 501 for the engine. `POKEMAP_ENGINE=python`
  turns it off. `backend/web/images.py` uses its PNG writer for Python's pictures (or Pillow
  without it). The Docker image builds it in a first stage.

`src/gb1/tables.rs` (ROM addresses, map names) is generated from the Python files by
`tools/gen_gb1_tables.py`, and likewise `src/gbc/tables.rs`, and `src/gba/tables.rs` (map names
only: the GBA readers find every table by its structure).
