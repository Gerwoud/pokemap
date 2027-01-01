# Adding a game

Most new games are another version of an engine Better Town Map already reads. That's mostly a new
**layout**: where each table sits in that ROM. A new generation is a new package.

The `rom-researcher` agent does the finding-out part of both (see [agents.md](agents.md)).

## Rule one

Only **addresses, sizes and constants** go into Better Town Map. Every species, map, text and picture is
read from the user's ROM while it runs. pret's disassemblies and symbol files are where the
addresses come from; download them to a scratch folder, never into the repository.

## Another version of a game Better Town Map knows

Gold after Silver, Crystal after Gold, Yellow after Red. The steps, with Gold as the example:

1. **Find the exact ROM.** `sha1sum` your file and look for it in the disassembly's `roms.sha1`
   (`pret/pokegold` lists `pokegold.gbc` and `pokesilver.gbc`). If it isn't there, that revision
   isn't rebuilt by pret, and the addresses must be found another way.
2. **Get the symbol file** from the disassembly's `symbols` branch, for example
   `https://raw.githubusercontent.com/pret/pokegold/symbols/pokegold.sym`.
3. **Map the known layout to labels.** The layout in `backend/gbc/rom.py` uses the disassembly's
   label names. For each entry, find the label at that address in the known version's symbol file,
   then the same label's address in the new one. Most tables don't move between versions of one
   game; Gold has five that do.
4. **Add the layout**, keyed by the new ROM's SHA-1. Start from the known one
   (`{**LAYOUTS[silver], ...}`) and override what differs: `game`, `code`, `Version` (what the
   game's `checkver` gives), the moved addresses.
5. **Look for what isn't a table**: things the game does in code, which differ between versions
   (Gold's Ho-Oh is Lv 40 and Silver's Lv 70, chosen by a `checkver` branch in the map script).
6. **Pair the versions** in `backend/web/config.py` (`COUNTERPART`, by game code) so each marks the
   other's exclusives.
7. **Check it**: load it, compare its data with the disassembly's source (the `data-verifier`
   agent), look at it in the page, and run `python3 -m pytest backend/tests`.

### When the engine changed a little (Crystal)

Crystal is Gold and Silver's engine grown, so it shares the package. Its differences are kept as
data where they're data, and read in one place where they're structure:

- **Script commands** shift by one after `farjumptext` was added: `script_ops()` in `gbc/rom.py`
  translates Crystal's to Gold and Silver's numbers, so the one script walker reads all three.
- **Tilesets** fill both video banks: `Renderer.gfx` lays the tiles out by number.
- **Counts and tileset numbers** that differ are layout entries (`TrainerClasses`,
  `OverworldSpriteCount`, `RoofTilesets`, `CaveTilesets`…), never `if game == "Crystal"`.
- **Map names** come from pokecrystal's labels (`CRYSTAL_MAP_NAMES` in `gbc/map_names.py`).

## A new generation

1. A package `backend/<gen>/` with the files ARCHITECTURE.md lists (`rom.py`, `maps.py`, and the
   subject readers you can do so far). Shared helpers live in `backend/common/`: use them, and move
   anything a second generation needs there rather than importing it from another generation.
2. `backend/web/<gen>_game.py`: a `Game` subclass that builds the readers and implements the `Game`
   methods for what it can read (`world_detail`, `_native_tile`, the way-out hooks, and
   `encounters_json()`, `trainers_json()`… as far as you go). Anything it can't do yet stays at the
   default, which answers 404.
3. Register the file type in `backend/web/library.py` (`KINDS`).
4. Make its answers pass the contract: `python3 -m pytest backend/tests`. A field it needs that
   doesn't exist yet goes into `backend/web/contract.py` first, with what it means.
5. Add the game to [Supported games](../user/supported-games.md) and the README.
