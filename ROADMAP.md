# Roadmap

Ideas for what PokéMap could do next, roughly in order of how much a Pokémon fan would miss
them. Everything here is stored in the ROM, so it can all be read from the game like the rest.

## Your own playthrough

- Load a save file (.sav) next to the ROM: show where you're standing, which items you've
  already picked up and which trainers you've beaten (both are event flags we already know),
  and grey them out on the map. The save never leaves the browser.
- Pokédex checklist: tick off what you've caught (or read it from the save) and highlight the
  areas that still have something you're missing.
- Nuzlocke mode: mark the first encounter of each area as caught/fainted/missed, kept in
  local storage, with a list of which areas are still open.

## Finding things

- Species heatmap: pick a Pokémon and colour every tile where it can appear by its encounter
  rate, across all worlds at once.
- Search by type, egg group or ability ("every Water type on Route 12–15"), plus trainer search
  by name, class or the Pokémon on their team.
- Roaming legendaries: which of Raikou, Entei or Suicune roams depending on the starter, and
  the routes they can show up on.
- Route planner: shortest walk between two places, following warps and connections, with
  the HMs it needs (builds on the HM obstacles below).

## HM obstacles and progression

- Mark Cut trees, Strength boulders, Rock Smash rocks and Surf/Waterfall spots on the map,
  with the HM (and badge) each one needs. Trees, boulders and rocks are object events with
  their own graphics ids; water comes from the tile behaviors.
- A "what can I reach" filter: pick badges/HMs you have and grey out areas you can't get to
  yet, by flood-filling the walkable tiles and stopping at obstacles you can't pass.

## Nerdy tools

- Terrain overlay: walkable tiles, ledges with their jump direction, surfable water, elevation.
- "Sneak path": show every trainer's sight line at once, to find the route that avoids battles.
- Encounter calculator: encounter chance per step, Repel and lead-Pokémon level effects.
- Wild held items and their chances in the encounter tooltips.
- Trainer Tower and other Sevii Island battle facilities with their teams.

## Map extras

- Fly destinations and healing spots from the heal-location table, shown on the overview.
- Weather and map type from the map header (rain, fog, ash, cave, indoors) as a light overlay.
- Tile inspector: click a tile to see its metatile id, behaviour, collision, elevation and
  tileset, handy for ROM hackers.
- Shiny toggle: swap Pokémon sprites to their shiny palettes, which are in the ROM too.
- Poster export: render a whole world at full resolution as one big PNG.

## Sharing and usability

- Links that remember the open map, tooltip and filters, so you can send a friend "look here".
- Your own pins and notes on the map, kept in local storage and exportable as JSON.
- Touch support and a narrow layout for phones (collapsible sidebar, tap instead of hover).
- Run fully in the browser: parse the ROM client-side (WebAssembly or a JS port), so it can be
  hosted as a static site and nobody's ROM is uploaded anywhere.

## More games

- Emerald, Ruby and Sapphire. The format is largely shared, but these need a per-game
  profile: 512 primary tiles and 6 palettes (not 640/7), 16-bit tile attributes without an
  encounter-type field (spawn tiles would come from behaviors like tall grass instead), a
  different map-name table, different trainer class ids, 6 Pokémon icon palettes, no bag
  icons in Ruby/Sapphire, and a different hidden-item layout.
- Non-English ROMs: some tables are found by searching for English text ("PALLET TOWN",
  "MASTER BALL", "YOUNGSTER", "POUND"); they need per-language strings or text-free anchors.

## ROM hacks

- Test against popular FireRed hacks: they often move tables, add maps and expand the
  species list. The structure scanning should mostly cope, but limits like 412 species,
  fixed table sizes and English anchor strings need to become flexible.

## Smaller things

- TM/HM compatibility and egg moves in the Pokédex panel.
- In-game trades (they use a `special`, so the trade table has to be read directly).
- Game Corner TM prizes, the Celadon rooftop vending machines and other item counters that
  use their own menus instead of the shop command.
