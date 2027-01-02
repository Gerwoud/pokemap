# Roadmap

Ideas for what Better Town Map could do next, roughly in order of how much a Pokémon fan would miss
them. Everything here is stored in the ROM, so it can all be read from the game like the rest.

## Next

- "What opened up?" is in: what still blocks you, and the way through a cave. Ticking off items, trainers
  and gifts (Pokémon and items) is in too, and so is taking your progress to another browser in a file.
- Randomized ROMs: try a few.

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

- It's in for all five GBA games, double battles too, and it says who is likely to faint. See [SIMULATOR.md](SIMULATOR.md).

## More games

- Ruby and Sapphire: checking a save file against a real one; their layout is in, from pret.
- Ruby, Sapphire and Emerald: the HMs that story scenes give you.
- DS games: the maps, doors, wild Pokémon, trainers, items, people, signs, shops and Pokédex of Platinum,
  HG/SS, B/W and Black 2 are in (White 2 too, but not tried with a real one). Next: Black 2's Hidden Grottoes, icons for Basculin's blue stripe, Platinum's
  Great Marsh and Trophy Garden daily Pokémon, HG/SS swarms, apricorn and headbutt trees, and Rock
  Smash rocks. Also Diamond and
  Pearl (other paths and header table), drawing B/W's maps per season, and animated water.
- Non-English ROMs: some tables are found by searching for English text ("PALLET TOWN",
  "MASTER BALL", "YOUNGSTER", "POUND"); they need per-language strings or text-free anchors.

## ROM hacks

- Test against popular FireRed hacks: they often move tables, add maps and expand the
  species list. The structure scanning should mostly cope, but limits like 412 species,
  fixed table sizes and English anchor strings need to become flexible.
