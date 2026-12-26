# PokéMap

A "Google Maps" for Pokémon games. A small Python backend reads a `.gba` ROM, decodes
its maps, tilesets and game data, and serves a zoomable map with a Leaflet frontend.
DS games (`.nds`: Platinum, HeartGold, SoulSilver, Black, White) get their map too, drawn
from the games' 3D models seen from above at the games' camera angle, with their doors, exits
and wild Pokémon. Platinum, HeartGold and SoulSilver also have their trainers and items.
Pokémon Gold, Silver and Crystal (`.gbc`) have their maps, what's on them and their Pokédex. The rest of the list below
is Gen 3 only for now.

- **Seamless world map**: connected maps are stitched together (all of Kanto or Hoenn in one
  view), with interiors, caves and islands as separate areas.
- **Wild Pokémon**: encounter tables per map (grass, surfing, Rock Smash, each fishing rod)
  with odds and levels, and Pokémon drawn on the tiles where you can actually meet them.
- **Items**: item balls and hidden items, with the real item, bag icon and description on hover.
- **Trainers**: overworld sprites facing their real direction, line of sight on hover, and their
  full party (levels, held items, movesets) in a tooltip with the trainer portrait and what they
  say. The rival shows a team for each starter you could pick, battles that start when you step
  on a tile mark that tile, and VS Seeker rematch teams are listed too.
  Sight lines stop at walls like in the game, and a "Sight lines" toggle shows them all at once
  to sneak past.
- **People and signs**: every NPC with their dialogue, wandering and looking around like in the
  game; hover over signs, bookshelves and the like to read them.
- **HM obstacles**: Cut trees, Strength boulders, Rock Smash rocks and waterfalls, with the HM
  and the gym badge (and leader) each one needs, read from their scripts.
- **Doors and warps**: doors play their opening animation on hover, exit mats and stairs show
  the game's warp arrow, and clicking takes you to the destination.
- **Gifts and legendaries**: static encounters (Snorlax, the legendary birds, Mewtwo, Electrode
  posing as items, the ghost Marowak) and gift Pokémon (starters, Lapras, Eevee, fossils, the
  Hitmon choice, Game Corner prizes with their coin prices) where they are in the game.
- **Shops**: every Poké Mart and Celadon Dept. Store counter with its stock and prices.
- **Pokédex**: click any Pokémon for its front sprite, types, base stats, abilities, dex entry,
  evolution chain, level-up, TM/HM and egg moves (with where to get each TM) and every place
  to find it.
- **Gifts and trades from people**: what NPCs and gym leaders hand over (TMs, HMs, key items),
  and in-game trades with the nickname, OT, IVs and held item of the Pokémon you get.
- **Your save file**: load a FireRed, LeafGreen or Emerald `.sav` to see where you saved, grey out the items
  you've picked up, the trainers you've beaten and the people and Pokémon that are gone (Snorlax
  after you woke it, a starter after you chose it), and fill the Pokédex checklist. It also shows
  your party (hover for IVs and moves) and money, "Boxes & bag" lists your PC boxes and every
  bag pocket, and the Repel calculator can use your lead's level. The file is read in your browser and never uploaded.
- **Can my team win?** (Gen 3): enter your team or take it from your save, pick any trainer, and see
  your win rate over 1000 simulated battles, who beats whom one on one, and the level you'd need for
  each main battle. "What should I catch?" finds the Pokémon within reach that would help you most,
  and shows them on the map; "Which TM should I teach?" does the same for TMs. "Watch a battle" plays one out on the game's own battle screen. How it works and
  what it can't do yet: [SIMULATOR.md](SIMULATOR.md).
- **Nuzlocke mode**: record the first encounter of every area (caught, fainted or missed); the
  map colours each area by its status and shows which ones are still open.
- **Pokédex checklist**: tick off what you've caught (saved in your browser, per game), filter
  the dex to what you still need, and "Still to catch" outlines every area with a Pokémon you're
  missing.
- **Easy to start with**: a short hint on your first visit, the main toggles up front and the rest
  under "More", and "Details for nerds" for coordinates, tilesets, map numbers and encounter rates.
- **Real building names**: "Pewter City Gym", "Silph Co. 3F" or "Lorelei's house" (Gen 3), worked out
  from the gym flag, nurses, shops, door signs and stairs, and searchable ("gym", "pokemon center").
- **Search**: maps, Pokémon, items and trainers, plus a type ("water") for every Pokémon of that
  type you can find, and a Pokémon's name also lists the trainers who use it. `ability:levitate`
  and `egg:monster` do the same for abilities and egg groups (or click one in the Pokédex).
- **Escape Rope**: in a cave or building, one click (or the R key) brings you back outside, to
  the door you came in through or else the nearest way out.
- **Repel calculator**: enter your lead's level above a map's encounter table to see which wild
  Pokémon still appear with a Repel on, how often, and what share of encounters are left.
- **Catch odds**: pick a ball (Poké, Great, Ultra, Net, Nest, Repeat), the Pokémon's HP and status above
  an encounter table, and every Pokémon shows its chance to be caught with one ball and how many
  balls that takes on average, with the Gen 3 formula (four shake checks) over its levels there.
- **Prizes and vending machines**: the Game Corner prize counters list their TMs and items with
  coin prices, the rooftop vending machines show what they sell, and item search finds them.
- **Poster export**: "Poster with names" saves the whole world as one PNG with the map names, Fly
  tags and your pins drawn in, at up to twice the game's size.
- **Your own pins**: right-click (or long-press) the map to drop a coloured pin with a note.
  Pins stay in your browser per game, and the layers panel exports and imports them as JSON.
- **Works on phones**: the sidebar becomes a drawer, layers fold behind a button, and tapping
  anything shows its tooltip, placed where it fits on screen.
- **Shareable links**: the address bar (or "Copy link to this view") keeps the map, the open
  Pokédex entry, the heatmap and your layer toggles, so a friend sees exactly what you see.
- **Species heatmap**: "Show on map" in the Pokédex or search colours every tile where a Pokémon
  can appear by its encounter chance, darkens the rest of the map and puts the odds on every area
  (click one to zoom in). "Next" hops to the caves and forests it also lives in.
- **Terrain and tile inspector**: the "Walls & ledges" toggle tints walls, water and tall grass and
  draws every ledge's jump direction; hovering a tile shows its metatile, behavior, collision
  and elevation. Wild Pokémon also show the items they can be holding.
- **Fly destinations and shinies**: FLY tags mark where Fly lands in every town, and the Pokédex
  sprite has a ✦ button for its shiny colours.
- **Roaming legendaries**: Raikou, Entei and Suicune say which starter makes them roam, and
  "Show on map" lights up the 25 routes they move between.
- **Animated tiles and weather**: water, shorelines, waterfalls and fountains move like in the
  game, fog drifts through Pokémon Tower and the forests are in shade. In Emerald, weather that
  covers only part of a route (ash on Route 113, the Route 111 desert sandstorm, rain on Routes
  119 and 120) is worked out from the trigger tiles that switch it on.
- **FireRed vs LeafGreen**: with both games in `roms/`, version exclusives are tagged in the
  encounter tables, and the Pokédex shows where the other version has a Pokémon.
- **Search** across maps, Pokémon, trainers and items (including where items are sold).


https://github.com/user-attachments/assets/c0a80f7c-5cac-42ba-9d3e-79aaa642a314

A short tour of every supported game is in [demos/](demos/):
[FireRed](demos/firered.mp4) · [LeafGreen](demos/leafgreen.mp4) · [Emerald](demos/emerald.mp4) ·
[Platinum](demos/platinum.mp4) · [HeartGold](demos/heartgold.mp4) · [SoulSilver](demos/soulsilver.mp4) ·
[Black](demos/black.mp4) · [White](demos/white.mp4)

Everything (graphics, names, data) is read from the ROM at runtime; the tables are found by
scanning for their structure rather than by hardcoded offsets.

> **No game files are included.** You need your own legally obtained ROM. PokéMap is a fan
> project and is not affiliated with or endorsed by Nintendo, Game Freak or The Pokémon Company.

## Run

### With Docker (easiest)

1. Clone this repository and create a `roms/` folder in it with your `.gba` file.
2. Run `docker compose up -d --build`
3. Open http://localhost:8000.

The ROM folder is mounted read-only into the container; no ROM is ever copied into the image.
Without Compose:

```
docker build -t pokemap .
docker run -d -p 8000:8000 -v "$(pwd)/roms:/app/roms:ro" pokemap
```

### With Python

1. Install Python 3.10+ and the dependencies: `pip install -r requirements.txt`
2. Create a `roms/` folder next to `backend/` and put your `.gba` file in it.
3. Start the server: `python backend/server.py` (or double-click `start.bat` on Windows).
4. Open http://localhost:8000.

Settings (environment variables): `PORT` (default `8000`), `POKEMAP_HOST` (default `127.0.0.1`,
only this machine; the Docker image uses `0.0.0.0`), `POKEMAP_ROM_DIR` (default `./roms`) and
`POKEMAP_ANIMATE` (`0` turns tile animations off).

The story book ("My story" in the team simulator) can have its chapters written by a language model running
on your own machine with [Ollama](https://ollama.com): set `POKEMAP_WRITER_MODEL` (for example `qwen3:14b`,
which needs about 10 GB of graphics memory) and, if Ollama isn't on this machine's port 11434,
`POKEMAP_WRITER_URL` (from Docker: `http://host.docker.internal:11434`). The model only gets the facts of each
chapter; without it the book uses fixed sentences.

### Show it to someone else

The server only listens on your own machine. To share it temporarily, run a free
[Cloudflare quick tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/do-more-with-tunnels/trycloudflare/)
next to it, no account needed:

```
cloudflared tunnel --url http://localhost:8000
```

It prints a `https://….trycloudflare.com` link that works until you stop it. Anyone with the
link can view the site while it runs.

## Supported ROMs

FireRed, LeafGreen and Emerald, English. Tested on FireRed (US), LeafGreen (US) v1.1 and
Emerald (US); other English revisions use the same engine and should work. Ruby and Sapphire
share Emerald's engine and are recognised, but haven't been tested. Other languages load the
maps but lose most names (some tables are located through English text). Unsupported ROMs
are skipped and listed in `/api/roms`.

DS games, US versions: Platinum, HeartGold, SoulSilver, Black and White show their whole
overworld (Sinnoh, Johto with Kanto, Unova) and every indoor map, with map names.
All five also have their wild Pokémon, drawn on the grass, cave floor and water. In Platinum and
HG/SS grass is split by morning, day and night, next to surfing and the three rods. HG/SS add
the radio's Hoenn and Sinnoh Sound slots and Rock Smash, with each version's exclusives
tagged; Platinum adds swarms, the Poké Radar and the Pokémon a GBA game in the DS's slot
brings. Black and White have dark grass, rustling grass, dust clouds, bridge shadows and
rippling water, and a table per season where those differ.

Platinum and HG/SS show their trainers, with teams, moves, portraits, what they say before the
fight, how far they see, rematch teams and the TM a gym leader gives, and their item balls and
hidden items. People, signs, shops and the Pokédex aren't read from DS games yet, and
Black/White have no trainers or items yet. Diamond and Pearl
(same engine as Platinum, other file paths) and Black 2/White 2 aren't recognised yet.

Game Boy: Pokémon Red, Blue and Yellow (USA, Europe) show their maps: Kanto joined from the maps'
connections, every building, cave and floor, and the doors between them, in the colours the
games give each place (the Super Game Boy palettes in Red and Blue, the Game Boy Color ones in
Yellow). Doors that go back "to the last map" are followed to the right door on the right side,
elevators lead to their floors, and the three warps the games can never reach are left out.
Every map's size, connections, warps, signs and people were checked against pret's pokered and
pokeyellow.

What's on them: wild Pokémon in grass, caves and water and on the three rods (Yellow's Super Rod
has its own table and odds), every trainer with their party, sight and what they say, items on
the ground and hidden (and the Game Corner's coins), people and signs in the colours of where
they stand, and the special Pokémon: the birds, Mewtwo, both Snorlax, the Power Plant's Voltorb
and Electrode, Eevee, Lapras, the Magikarp salesman, and Yellow's Bulbasaur, Charmander and
Squirtle. The rival's battles come with each team he can have: by your starter in Red and Blue,
by what his Eevee becomes in Yellow; Yellow's Jessie and James are there too. Pictures are
decompressed from the games' own format. Wild slots, all trainer parties, trainers and items on
every map and the hidden items were compared with pret's sources and match.

Also there: the three starters in Oak's Lab (Yellow's Pikachu from Oak), Hitmonlee and Hitmonchan
at the Dojo, the fossils the Cinnabar lab revives, the Game Corner's prize Pokémon and TMs with
their coin prices and levels, and every in-game trade (what they want, the nickname, what they
say; the game makes the OT "TRAINER" with a random ID and DVs). TMs carry their move's name. Water
and flowers move as in the games: the water tile turns a pixel every 20 frames (21 with flowers),
eight steps a round.

The Pokédex has all 151: base stats (one Special), types, catch rate, entries, evolutions,
level-up and TM/HM moves, checked against pret for all three games (Yellow's differ: Pikachu's
moves, the entries). Catch odds follow pokered's ItemUseBall, with its byte quirks.

Every game has its own colours on the page: the cartridge's colour for the Game Boy games.

Game Boy Color: Pokémon Gold and Silver (USA, Europe), each with the other's exclusives marked, and Crystal (USA, Europe, Rev 1). Johto and Kanto are laid out from the maps'
connections, with every interior and the doors between them, in the day colours and each town's
roofs. Wild Pokémon by morning, day and night, surfing and the three rods; trainers with their
parties and what they say; items and hidden items; people and signs. The Pokédex has base
stats, evolutions, level-up, TM/HM and egg moves, the dex entries and the front pictures, normal
and shiny, and catch odds use Gold and Silver's own formula. The tables' addresses come from
pret's pokegold disassembly, per ROM checksum; everything else is read from the ROM. Headbutt trees
(common and rare tables), Rock Smash, one-time battles (Sudowoodo, the Red Gyarados, Lugia,
Ho-Oh...), gifts, eggs and Game Corner prizes are read from the map scripts, and the legendary
dogs roam Johto's routes. People whose sprite the story swaps (variablesprite) look as they do
when you first meet them: the start a new game gives them (Sudowoodo, Azalea's Rockets, Fuchsia
Gym's Janine look-alikes), or what another map's script makes them by the time you can get there
(Route 37's twins once Sudowoodo is gone, the Route 40 and 41 swimmers, Azalea's rival after the
Slowpoke Well). The Day Care's Pokémon and your room's decorations aren't drawn: a new game has
none. Swarms are listed with the map's other wild Pokémon: Yanma, Snubbull, Dunsparce, Marill and
the Qwilfish and Remoraid fishing swarms, each with the trainer whose phone call starts it (found
in the phone scripts). The tilesets move as the game's animation scripts move them, run step by
step from the ROM: water and its shimmer, flowers, whirlpools, cave water and waterfalls, the
Sprout Tower pillars and the lava in Blackthorn Gym. Special Pokémon and gifts say what they wait for, read from the scripts: an item
the script or the map checks (the Silver and Rainbow Wings, the SquirtBottle, the Coin Case),
Snorlax's radio, a battle first (Kiyo's Tyrogue), or, for people a new game hides, the script that
shows them, followed through special phone calls (Elm's aide with Togepi's egg appears after you
beat Falkner; Bill after the Ecruteak Pokémon Center). Gold is the same game
built from the same source: only a few tables sit elsewhere. Crystal's addresses come from pret's
pokecrystal; it is the same engine, grown: tilesets fill both of the Game Boy Color's video banks,
some tilesets have their own palettes, a few script commands are new (the rest shift up one), and
the phone contacts' scripts show which calls start its swarms (Dunsparce, Yanma, Qwilfish). It
has its own special Pokémon too: Suicune in Tin Tower, Celebi (with the GS Ball), the Dragon
Shrine's Dratini and the Odd Egg with each Pokémon's odds.

DS maps are 3D: a grid of 32×32-tile chunks, each with a terrain model, and buildings placed
on top. The backend decodes the models and their textures and rasterizes each chunk from
above (in numpy), one pixel per model unit, so 16 px per tile like the GBA games. The view
leans like the games' camera: a point moves up the image by 0.7× its height, so house fronts
and doors show while the ground stays on the same tile grid as the markers. Doors, stairs and
exits come from each map's event file and lead to the right spot in the map they open. The
first start renders every chunk of the overworld in parallel into `cache/` (a minute or two
per game); after that it starts at once.

The two Gen 3 engines differ in a few places, kept in one profile in `backend/gba/rom.py`:
FireRed/LeafGreen have 640 primary tiles and 7 primary palettes with 32-bit metatile
attributes that include an encounter type; Ruby/Sapphire/Emerald have 512 tiles, 6 palettes
and 16-bit attributes, so which tiles have encounters comes from the game's per-behavior flag
table instead. Map names, Pokédex entries, hidden items, Fly spots, roamers and save files
also have per-game layouts.

## How it works

[ARCHITECTURE.md](ARCHITECTURE.md) has the layers and the rules that keep the code in shape, and
`backend/web/contract.py` the shape of every JSON answer. `python3 -m pytest backend/tests`
(install with `pip install -r requirements-dev.txt`) checks every ROM in `roms/` against it.

```
backend/
  server.py        starts everything
  gba/             reads Game Boy Advance ROMs
    maps/          how maps look and fit together
    data/          what's on them: Pokémon, items, people
  ds/              reads DS ROMs
  web/             loads the games and answers the browser
frontend/
  js/map/          drawing the map and moving around
  js/things/       wild Pokémon, items, trainers, people: their tables and tooltips
  js/panels/       sidebar, place panel, Pokédex, options
  js/player/       save files, Nuzlocke, pins, poster
  js/sim/          the team simulator: battle engine, team, battle screen
  css/
```

**`backend/gba/`**

- `rom.py`: ROM parsing: map group table, map headers, layouts, connections, tileset structs,
  LZ77 decompression, map-section names.
- `text.py`: Dialogue decoding: the full charset, line breaks and placeholders.
- `scripts.py`: A small event-script interpreter: steps through scripts, follows branches, tracks
  constants in variables and evaluates compares on them, and reports wild battles, gifts, eggs,
  shops and trainer battles.

**`backend/gba/maps/`**

- `render.py`: Decodes 4bpp tiles and BGR555 palettes into 16×16 metatiles (numpy), renders maps,
  places connected maps into worlds via BFS over map connections, reads warps.
- `anim.py`: Tile animations, found as tables of frame graphics matched against the tilesets' own
  tiles.
- `doors.py`: Door opening animations, tile behaviors, arrow warps, and filtering of leftover warp
  events that can never fire.
- `sprites.py`: Overworld object sprites (any graphics id, any facing, walking sheets), palettes
  and field-effect sprites (the warp arrow).
- `terrain.py`: Terrain overlay and per-tile data for the inspector.
- `weather.py`: Weather areas from trigger tiles (Emerald's ash, sandstorm and rain).
- `buildings.py`: What each building is (gym, Poké Mart, whose house) and which floor.
- `places.py`: Fly destinations (the heal location table) and the roamer route table.

**`backend/gba/data/`**

- `encounters.py`: Wild encounter tables (slot odds merged per species), species names and menu
  icons.
- `items.py`: Item balls (object events with a `finditem` script), hidden items (bg events), item
  names/descriptions, TM moves, bag icons and the item-ball sprite.
- `trainers.py`: Trainers (object events whose script reaches `trainerbattle`, following goto/call
  branches), the trainer table, class names, parties and portraits.
- `events.py`: Static and gift Pokémon and shops on each map, found with `scripts.py`.
- `npcs.py`: Regular people (dialogue, movement, where wanderers can walk), signs and HM obstacles.
- `obstacles.py`: Gym badge flags, the TM/HM move table and waterfall spots.
- `trades.py`: The in-game trade table.
- `dex.py`: Pokédex data: base stats, types, abilities, evolutions, learnsets, TM/HM compatibility,
  egg moves, move data, dex entries and front sprites.
- `battle.py`: What the team simulator needs: move effects, the type chart and every trainer's exact
  team (IVs, natures, AI flags).
- `battle_art.py`: The battle screen: backgrounds, health boxes, HP bars, text box, back sprites and
  the game's fonts.

**`backend/ds/`**

- `nds.py`: The DS file system (FNT/FAT), NARC archives and BLZ (the packed main program of HG/SS
  and B/W).
- `nsbmd.py`: Nitro 3D models (display lists, materials, nodes) and textures (all seven DS texture
  formats, including 4×4-compressed).
- `raster.py`: A software rasterizer with a height buffer, translucency and an optional camera tilt.
- `maps.py`: Map headers, matrices, chunks, buildings, warps, texture sets and text for Platinum and
  HG/SS, and the Black/White variant (WB map files, AB building packs, seasons).
- `text5.py`: Black/White text decoding.
- `encounters.py`: Wild encounters, species names and menu icons; spawns go on tiles picked from
  each chunk's tile behaviours (tall grass, cave floor, water).
- `people.py`: Platinum and HG/SS trainers, item balls and hidden items from the maps' event files
  and scripts, with overworld sprites, portraits (encrypted) and item icons.

**`backend/web/`**

- `game.py`: What every loaded game can do: tiles at any zoom, and the way back outside.
  `gba_game.py` and `ds_game.py` fill in the rest for each console.
- `library.py`: Finds and loads the ROMs.
- `routes.py`: One small function per API endpoint.
- `http_server.py`: The web server (stdlib), which also sends the frontend's files.
- `config.py`, `images.py`: Paths and settings, and PNG encoding.

The frontend is plain JavaScript without a build step: `index.html` loads the files in order, and
each starts with a line saying what it does.

| Endpoint | Returns |
|---|---|
| `GET /api/roms` | Loaded ROMs and their worlds |
| `GET /api/{rom}/world/{world}` | Maps in a world with positions and warps |
| `GET /api/{rom}/tiles/{world}/{z}/{x}/{y}.png` | 256 px tile, zoom -6…3 (0 = 1:1) |
| `GET /api/{rom}/world/{world}.png` | Full-resolution image of a world |
| `GET /api/{rom}/encounters` | Wild encounters per map (grass, surf, Rock Smash, rods) with % and levels |
| `GET /api/{rom}/icon/{species}.png` | 32 px Pokémon menu icon, decoded from the ROM |
| `GET /api/{rom}/items` | Item balls and hidden items per map (item, amount, description) |
| `GET /api/{rom}/itemball.png`, `/itemicon/{item}.png` | Overworld item-ball sprite and bag icons |
| `GET /api/{rom}/trainers` | Trainers per map: class, name, party (levels, held items, moves), facing, sight range |
| `GET /api/{rom}/npc/{gfx}/{facing}.png`, `/trainerpic/{pic}.png` | Overworld NPC sprites and trainer portraits |
| `GET /api/{rom}/atiles/{world}/{z}/{x}/{y}.png` | Like `tiles`, but animated tiles come as a vertical strip of frames |
| `GET /api/{rom}/npcs` | People (dialogue, movement) and signs per map |
| `GET /api/{rom}/npcsheet/{gfx}.png` | Walking sheet: 4 directions × (standing, 2 steps) |
| `GET /api/{rom}/events` | Static/gift Pokémon and shops per map |
| `GET /api/{rom}/dex`, `/dex/{species}` | Pokédex list, and one species' full entry |
| `GET /api/{rom}/battle` | Moves, type chart, species and trainer teams for the team simulator |
| `GET /api/{rom}/battleart/info`, `/battleart/{name}.png` | Battle screen layout data, and its graphics (`bg0`, `boxme`, `boxfoe`, `textbox`, `bars`, `font`, `smallfont`, `back25`) |
| `GET /api/{rom}/encmask/{map}/{group}.png?c=rrggbb` | Tiles where land, dark grass, water, fishing or Rock Smash encounters happen |
| `GET /api/{rom}/terrain/{map}.png`, `/tileinfo/{map}` | Terrain overlay, and each tile's metatile, behavior, collision and elevation |
| `GET /api/{rom}/pokepic/{species}.png` | 64 px Pokémon front sprite |
| `GET /api/{rom}/door/{map}/{x}/{y}.png` | A door's closed frame plus its 3 opening frames |
| `GET /api/{rom}/arrow.png` | The 8 warp-arrow frames (2 per direction) |

Zoomed-out tiles are built by downsampling four child tiles; zoomed-in tiles are
nearest-neighbour upscaled so pixels stay crisp. Tiles are cached in memory.

## Not yet

- People, signs, shops and the Pokédex of DS games, and Black/White's trainers and items
- Non-English ROMs (text-based table lookups)

See [ROADMAP.md](ROADMAP.md) for more.

## License

The code is available under the [MIT License](LICENSE). This covers the PokéMap source code
only; the games and all graphics and data read from them belong to their respective owners.

`frontend/vendor/` holds two things made by others, under their own licences (included there):
[Leaflet](https://leafletjs.com) (BSD 2-Clause) and the VT323 font (SIL Open Font License).
