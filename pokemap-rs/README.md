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
| Red, Blue, Yellow: the rest | To do: Pokédex, pictures and sprites, save layout, walls & ledges |

What it doesn't answer yet comes back as 501, and the page asks Python instead.

## Proving it's the same

`tests/compare_gb1.py` loads the native library and asks it and the Python backend the same
questions for every Red, Blue and Yellow ROM in `roms/`: every world, and tiles across all zoom
levels, and everything on the maps. JSON must be equal and pictures equal pixel for pixel. Last run:
1655 answers, 0 differ.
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
- **The server**: `backend/web/images.py` loads `target/release/libpokemap.so` with ctypes for
  the PNG writer (or Pillow without it).

`src/gb1/tables.rs` (ROM addresses, map names) is generated from the Python files by
`tools/gen_gb1_tables.py`.
