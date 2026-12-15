# Roadmap

Ideas for what PokéMap could do next, roughly in order of how much a Pokémon fan would miss
them. Everything here is stored in the ROM, so it can all be read from the game like the rest.

## HM obstacles and progression

- Mark Cut trees, Strength boulders, Rock Smash rocks and Surf/Waterfall spots on the map,
  with the HM (and badge) each one needs. Trees, boulders and rocks are object events with
  their own graphics ids; water comes from the tile behaviors.
- A "what can I reach" filter: pick badges/HMs you have and grey out areas you can't get to
  yet, by flood-filling the walkable tiles and stopping at obstacles you can't pass.

## Signs and NPC dialogue

- Show what signs and people say on hover. Signs are bg events with a script; people are
  object events. Their `msgbox`/`message` commands point at text the decoder can already read.
- Hidden hints, trivia and the regular NPCs themselves (currently only trainers, item balls
  and special Pokémon are drawn).

## Rival and rematch teams

- The rival's team for each starter choice. Rival battles start from coordinate events (step
  on a tile) rather than from a person on the map, so those triggers need to be read too.
- VS Seeker rematch teams: the later trainer-table entries for each trainer.

## FireRed vs LeafGreen side by side

- Load both ROMs and highlight version exclusives in encounter tables and the Pokédex panel
  ("Ekans here in FireRed, Sandshrew in LeafGreen"). Multiple ROMs already load; they just
  need to be compared.

## Visual polish

- Animated tiles: water, flowers, waterfalls (tileset callbacks swap tile graphics).
- Regular NPCs walking around with their movement types.

## Nerdy tools

- Terrain overlay: walkable tiles, ledges with their jump direction, surfable water, elevation.
- "Sneak path": show every trainer's sight line at once, to find the route that avoids battles.
- Encounter calculator: encounter chance per step, Repel and lead-Pokémon level effects.

## More games

- Emerald, Ruby and Sapphire. The format is largely shared, but these need a per-game
  profile: 512 primary tiles and 6 palettes (not 640/7), 16-bit tile attributes without an
  encounter-type field (spawn tiles would come from behaviors like tall grass instead), a
  different map-name table, different trainer class ids, 6 Pokémon icon palettes, no bag
  icons in Ruby/Sapphire, and a different hidden-item layout.
- Non-English ROMs: some tables are found by searching for English text ("PALLET TOWN",
  "MASTER BALL", "YOUNGSTER", "POUND"); they need per-language strings or text-free anchors.

## Smaller things

- TM/HM compatibility and egg moves in the Pokédex panel.
- In-game trades (they use a `special`, so the trade table has to be read directly).
- Game Corner TM prizes, the Celadon rooftop vending machines and other item counters that
  use their own menus instead of the shop command.
