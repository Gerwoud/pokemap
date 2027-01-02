# pokemap-rs: Better Town Map's engine in Rust

It reads your own Pokémon ROM and answers Better Town Map's API with **the same JSON and pictures** as the
Python backend. Built to WebAssembly it is the whole engine of the static site, which has no
Python; built as a native library it serves the server. It reads Red to Emerald and the DS games
(Platinum, HeartGold, SoulSilver, Black, White, Black 2, White 2).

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
| Ruby, Sapphire, Emerald, FireRed, LeafGreen: the map | Done: worlds (FireRed's two Saffron Cities joined), building names (Gym, Poké Mart, Silph Co. 3F), doors and their animations, Dive spots, weather areas, Escape Rope, wild Pokémon drawn on the map, tiles with the tile animations |
| Ruby, Sapphire, Emerald, FireRed, LeafGreen: what's on the map | Done: encounter tables (Mirage Island, Feebas), trainers (rival variants, VS Seeker rematches, how far they see), people and signs (the script walker), items and hidden items, HM obstacles with their badge, trades, gifts, shops, prizes, Fly spots, roamers |
| Ruby, Sapphire, Emerald, FireRed, LeafGreen: the rest | Done: Pokédex (egg moves, TMs, held items), pictures with shinies, menu icons, sprites and walking sheets, the battle simulator's data and trainer AI scripts, battle and summary screen art, the secret bases, walls & ledges, encounter masks |
| Platinum, HeartGold, SoulSilver, Black, White: the map (`ds/`) | Done: the cartridge's file system and NARC archives (the main program unpacked from its backwards LZ), map headers and matrices, worlds (Platinum's Great Marsh in areas), the 3D models and their textures (every Nitro texture format, the 4×4 compressed ones too) drawn by a port of the Python reader's software rasterizer, seen from the south at the games' angle; doors, the Escape Rope, how high the ground is under each marker |
| Platinum, HeartGold, SoulSilver, Black, White: what's on the map | Done: encounter tables (time of day, radio, swarms, Poké Radar, the GBA slot, Black and White's seasons, dark grass, rustling grass, dust clouds and flying shadows, Turnback Cave's deeper rooms), wild Pokémon drawn on the map, encounter masks and menu icons; in Platinum, HeartGold and SoulSilver the trainers (script battles, the rival by your starter, rematches, how far they see), items and hidden items, overworld sprites, trainer portraits and item icons |
| Platinum, HeartGold, SoulSilver: people and signs (`ds/people4.rs`, `script4.rs`, `gifts4.rs`) | Not in the Python backend: what everyone says and gives, the gift Pokémon, eggs, prizes, fossils and trades (the same kind of walker; command lengths checked by walking every script of the games), walking sheets, trees, rocks and boulders with the HM, the badge and the leader who gives it |
| Platinum, HeartGold, SoulSilver: the Pokédex (`ds/dex.rs`, `dex4.rs`) | Not in the Python backend: all 493 with portraits and shinies. Stats, types, sizes, egg groups, gender and growth were compared with what's read from Emerald and Black: they agree, except where the games themselves changed |
| Platinum, HeartGold, SoulSilver, Black, White, Black 2, White 2: shops (`ds/shops.rs`) | Not in the Python backend: every clerk's stock and prices, and from how many badges the shop every town has sells each item. The script says which shop it is; the stock tables are found by their shape, so a randomized stock is read too |
| Black, White: people, trainers, items and the Pokédex (`ds/people5.rs`, `things5.rs`, `script5.rs`, `dex.rs`) | Not in the Python backend: people and signs with what they say and give (a walker for the games' scripts, whose command lengths were read from the code that runs them and checked by walking all 4,711 scripts of both versions to their end), walking sheets, item icons, the Pokédex with portraits and shinies; trainers with their teams, pictures and sight, the battles scripts start (each followed for the version and every starter), items and hidden items, legendaries and gift Pokémon |
| Black 2, White 2 (`ds/gen5.rs`, `commands5.rs`) | Not in the Python backend: everything Black and White have. `gen5.rs` lists where each pair keeps its files; `commands5.rs` has the second pair's command lengths, and the commands some maps bring themselves, read from the code that runs them and checked by walking all 2,931 map scripts of Black 2 to their end. Teams for Normal and Challenge Mode are told apart by following the scripts once for each. Checked with Black 2 only |
| Music (`music/`) | Red to Emerald, which the Python backend doesn't have: each map's song, played by a port of the game's sound engine (pokered's and pokecrystal's on an emulated Game Boy sound chip; on the GBA, m4a from pokeemerald: its sequencer, sampled instruments mixed at 13379 Hz with reverb, and the Game Boy channels), as a WAV that loops where the song starts over. `tests/music_trace.rs` checks the Game Boy notes against pret's music sources; the GBA songs' loops match the length of pokeemerald's MIDI sources |
| What a move opens (`reach.rs`) | Every game but the four Unova ones; the Python backend doesn't have it: it walks every map from the first town with a set of field moves, over ledges, floors, doors, water and dive spots, once without the new move and once with it. Each generation says what its ground is (`gb1/wild.rs`, `gbc/wild.rs`, `gba/ground.rs`, `ds/ground4.rs`) and which few story blocks decide the way round (Saffron's guards, Snorlax, Sudowoodo). On the DS it also goes by how high the ground is (the maps' BDHC surfaces), so a bridge and the path under it are two places |

The static site has only this engine.

## Proving it's the same

`tests/compare_gb1.py` loads the native library and asks it and the Python backend the same
questions for every Red, Blue and Yellow ROM in `roms/`: every world, and tiles across all zoom
levels, everything on the maps, the Pokédex, every picture and sprite, walls & ledges for every map.
JSON must be equal and pictures equal pixel for pixel. Last run: 10238 answers for Red, Blue and Yellow and 10528 for Gold, Silver and Crystal
(`tests/compare_gbc.py roms --all`), 0 differ. `tests/compare_gba.py` does the same for the five
GBA games: tiles at every zoom, every world, door, map's terrain and encounter mask, the Pokédex,
battle data and art, every route; 0 differ (`--only=tiles,wild,routes,worlds,maps` picks parts).
Wild Pokémon are placed with CPython's own random numbers (`pyrandom.rs`), so even they match.
`tests/compare_ds.py` does the same for Platinum, HeartGold, SoulSilver, Black and White: the
summary, tiles at every zoom, every world, the encounter tables, icons and masks, trainers, items
and every picture; 4206 answers, 0 differ. The DS rasterizer keeps numpy's arithmetic (float64 for
positions, float32 for the picture), and even the way numpy's 8-bit numbers wrap in two texture
formats, so its pictures match pixel for pixel.

```sh
cargo test --release                                   # the engine's own tests
cargo build --release && python3 tests/compare_gb1.py  # against Python (needs the ROMs)
cargo build --release --target wasm32-unknown-unknown  # for the static site
```

## How it's used

The same C functions for both (`lib.rs`): `pk_new`, `pk_add` (a game file: 1 if it reads it),
`pk_take` (the same, keeping bytes put in room from `tiles_alloc`: the static site's DS games),
`pk_request` (an API path: status, kind and body), `tiles_encode_png`, `tiles_alloc`, `tiles_free`.

- **The static site**: `js/byo/rsworker.js` loads `wasm/pokemap.wasm`; the page sends it the
  visitor's files and then every API request.
- **The server**: `backend/web/engine.py` loads `target/release/libpokemap.so` with ctypes. The
  library gives the engine every game file first and sends the requests for the games it took
  straight to it; Python reads the rest, and answers a 501 for the engine. `POKEMAP_ENGINE=python`
  turns it off. `backend/web/images.py` uses its PNG writer for Python's pictures (or Pillow
  without it). The Docker image builds it in a first stage.

`src/gb1/tables.rs` (ROM addresses, map names) is generated from the Python files by
`tools/gen_gb1_tables.py`, and likewise `src/gbc/tables.rs`, and `src/gba/tables.rs` (map names
only: the GBA readers find every table by its structure).
