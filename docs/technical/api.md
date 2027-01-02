# The API

The page talks to the backend over `/api`. JSON answers have the shape
[`backend/web/contract.py`](../../backend/web/contract.py) describes, field by field, and
`backend/tests/test_contract.py` checks every loaded game against it. PNG answers are pictures made
from the ROM.

`{rom}` is a game's id from `/api/roms` (its file name, simplified). A game that doesn't have a kind
of data answers **404** with a message ("not available for this game").

## The library

| Request | Answers |
|---|---|
| `GET /api/roms` | Every loaded game: its id, name, worlds and their maps, the flags the page uses (`gb`, `gbc`, `ds`, `region`, `secretBases`, `mirage`, `battle`, `worldPicture`, the player's sprites, the other version's id), and the files that couldn't be read |
| `GET /api/writer` | Whether the story's writer (a language model) is set up |
| `GET /api/{rom}/savelayout` | Game Boy games: where the save file keeps each thing, and the flags' numbering, so the page reads a save without sending it anywhere |
| `POST /api/write` | The story's writer: `{facts}` in, a chapter out |

## Maps

| Request | Answers |
|---|---|
| `GET /api/{rom}/world/{world}` | A world's maps with their positions, warps, dive spots and the wild Pokémon drawn on them; the tile size, zoom range, animation step and where an Escape Rope leads |
| `GET /api/{rom}/world/{world}.png` | The whole world as one picture (GBA) |
| `GET /api/{rom}/tiles/{world}/{z}/{x}/{y}.png` | A 256 px tile, zoom −6 to 3 (0 is the game's own size) |
| `GET /api/{rom}/atiles/{world}/{z}/{x}/{y}.png` | The same, with moving tiles as a vertical strip of frames |
| `GET /api/{rom}/door/{map}/{x}/{y}.png` | A door's closed frame and its 3 opening frames (GBA) |
| `GET /api/{rom}/arrow.png` | The 8 warp-arrow frames, 2 per direction (GBA) |
| `GET /api/{rom}/terrain/{map}.png` | Walls, water, grass and ledges, a pixel a step |
| `GET /api/{rom}/tileinfo/{map}` | Each step's metatile (or block), behaviour, collision and elevation |
| `GET /api/{rom}/mirage`, `/mirage.png` | Mirage Island's overlay and its Pokémon (Ruby, Sapphire, Emerald) |
| `GET /api/{rom}/music` | Each map's song (Red to Emerald; the Rust engine only: a server without it answers 404) |
| `GET /api/{rom}/reach` | The moves that clear the way, with their HM and badge (Unova's need none), in the order you get them (the Rust engine only) |
| `GET /api/{rom}/reach/{have}/{new}` | What the move `new` opens for someone who has `have` (joined by commas, or `none`): new ground, things and wild Pokémon per map, nearest first |
| `GET /api/{rom}/music/{song}.wav` | The song, played by the game's own sound engine (on the GBA with its sampled instruments and reverb, plus the Game Boy channels): 16-bit stereo at 32768 Hz, up to where it starts over; its `smpl` chunk gives the loop |

## Pokémon

| Request | Answers |
|---|---|
| `GET /api/{rom}/encounters` | Wild Pokémon by map and method (grass by time of day, surfing, rods, Rock Smash, headbutt, swarms) with levels and odds, and what wild Pokémon hold |
| `GET /api/{rom}/encmask/{map}/{group}.png?c=rrggbb` | Where one kind of encounter happens (`land`, `water`, `fishing`, `rock_smash`, `headbutt`…), in one colour |
| `GET /api/{rom}/icon/{species}.png`, `/iconsheet/{species}.png` | A menu icon, or both its frames |
| `GET /api/{rom}/dex` | The Pokédex list, move names and item names |
| `GET /api/{rom}/dex/{species}` | One Pokémon's whole entry |
| `GET /api/{rom}/move/{id}` | One move: type, power, accuracy, PP, physical/special/status, and where the game has them what it does, its effect's chance and its priority |
| `GET /api/{rom}/pokepic/{species}.png`, `/pokepic/{species}-shiny.png` | Its front picture |
| `GET /api/{rom}/events` | Special Pokémon and gifts by map: one-time battles, gifts, eggs, prizes, trades, shops; what each waits for |

## People and things

| Request | Answers |
|---|---|
| `GET /api/{rom}/trainers` | Trainers by map: team, picture, what they say, where they look and how far; rematch and rival teams |
| `GET /api/{rom}/trainerpic/{pic}.png` | A trainer class's picture |
| `GET /api/{rom}/npcs` | People and signs by map (what they say, how they move, what they give or trade), HM obstacles, gym badges, Fly spots and the roaming Pokémon's routes |
| `GET /api/{rom}/npc/{gfx}/{facing}.png` | An overworld sprite facing one way |
| `GET /api/{rom}/npcsheet/{gfx}.png` | A walking sheet: 4 directions × (standing, 2 steps) |
| `GET /api/{rom}/items` | Item balls and hidden items by map, and the Escape Rope's number |
| `GET /api/{rom}/itemball.png`, `/itemicon/{item}.png` | The item-ball sprite, and an item's bag icon |
| `GET /api/{rom}/secretbases`, `/secretbase/{id}` | Ruby, Sapphire and Emerald's secret bases: where they are, every decoration, each room and its picture |

## The team simulator (the GBA games)

| Request | Answers |
|---|---|
| `GET /api/{rom}/battle` | Moves and their effects, the type chart, species and every trainer's exact team |
| `GET /api/{rom}/battleart/info`, `/battleart/{name}.png` | The battle screen's layout and graphics (`bg0`, `boxme`, `boxfoe`, `pairme`, `pairfoe`, `textbox`, `bars`, `font`, `smallfont`, `back25`…) |
| `GET /api/{rom}/summaryart/{name}.png` | The summary screen's pages (FireRed, LeafGreen) |

## Adding a route

Add a function to `backend/web/routes.py` with `@route("name")`; its parameters after `game, query`
are the path parts. Have it call a `Game` method (add one to `web/game.py` with a default that
answers 404, and implement it where the data exists), and add the answer's shape to `ROUTES` in
`web/contract.py` with a comment for each field. Then `python3 -m pytest backend/tests`.
