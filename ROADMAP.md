# Roadmap

Ideas for what PokéMap could do next, roughly in order of how much a Pokémon fan would miss
them. Everything here is stored in the ROM, so it can all be read from the game like the rest.

## Finding things

- Route planner: shortest walk between two places, following warps and connections, with
  the HMs it needs (builds on the HM obstacles below).

## HM obstacles and progression

- A "what can I reach" filter: pick badges/HMs you have and grey out areas you can't get to
  yet, by flood-filling the walkable tiles and stopping at obstacles you can't pass.

## Nerdy tools

- Encounter chance per step (FRLG's step counter differs from Ruby/Sapphire's, so it needs
  checking against the game first), and lead abilities like Intimidate or Static.
- Trainer Tower and other Sevii Island battle facilities with their teams.

## Team simulator

- Enter a team or load a save and see how it does against the game's trainers, from a damage
  calculator up to simulated win rates. It has its own plan: [SIMULATOR.md](SIMULATOR.md).

## Sharing and usability

- Run fully in the browser: parse the ROM client-side (WebAssembly or a JS port), so it can be
  hosted as a static site and nobody's ROM is uploaded anywhere.

## More games

- Ruby and Sapphire: recognised (they share Emerald's engine) but untested; their Pokédex
  text has two pages and their save files have no encryption key.
- DS games: the maps, doors and wild Pokémon of Platinum, HG/SS and B/W are in. Next is the
  rest of their data, game by game: the other rooms of B/W's Relic Castle (ten encounter tables
  that share one map grid), icons for Basculin's blue stripe, Platinum's Great Marsh and Trophy Garden daily Pokémon, HG/SS swarms, Rock Smash rocks and headbutt trees, map events (warps are in;
  next people, items and signs), trainers, the Pokédex and Pokémon sprites. Also Diamond and
  Pearl (other paths and header table), Black 2/White 2, drawing B/W's maps per season, and animated water.
- Non-English ROMs: some tables are found by searching for English text ("PALLET TOWN",
  "MASTER BALL", "YOUNGSTER", "POUND"); they need per-language strings or text-free anchors.

## ROM hacks

- Test against popular FireRed hacks: they often move tables, add maps and expand the
  species list. The structure scanning should mostly cope, but limits like 412 species,
  fixed table sizes and English anchor strings need to become flexible.
