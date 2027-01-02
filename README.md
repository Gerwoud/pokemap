<p align="center"><img src="docs/logo.png" width="96" height="96" alt="Better Town Map logo: a folded pixel map with a red pin"></p>

# Better Town Map

[![CI](https://github.com/Gerwoud/pokemap/actions/workflows/ci.yml/badge.svg)](https://github.com/Gerwoud/pokemap/actions/workflows/ci.yml)
[![Python](https://img.shields.io/badge/python-3.10%20%7C%203.12-3776AB?logo=python&logoColor=white)](docs/user/getting-started.md)
[![Games](https://img.shields.io/badge/games-Gen%201%E2%80%935-ef5350)](docs/user/supported-games.md)
[![Docker](https://img.shields.io/badge/docker-compose%20up-2496ED?logo=docker&logoColor=white)](docs/user/getting-started.md#run-it-with-docker-easiest)
[![Frontend](https://img.shields.io/badge/frontend-no%20build%20step-f7df1e?logo=javascript&logoColor=black)](docs/technical/overview.md#the-frontend)
[![ROMs](https://img.shields.io/badge/ROMs-bring%20your%20own-555)](#legal)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A "Google Maps" for Pokémon games. Point it at your own game files and it reads their maps,
graphics and data, and serves the whole world as one zoomable map in your browser: every route,
building and cave, with the wild Pokémon, trainers, items and people where they really are.

**Try it at [bettertownmap.com](https://bettertownmap.com)**: pick your own game files and they stay on your device.

[![Better Town Map in FireRed: Kanto, a trainer's team, wild Pokémon and the Pokédex](demos/firered.gif)](demos/firered.mp4)

*FireRed: from all of Kanto down to Nugget Bridge, a trainer's team, Route 24's wild Pokémon and
Pikachu's Pokédex page. [Watch the video](demos/firered.mp4), or see every generation [below](#games).*

## What it does

- **The whole world on one map.** Connected maps are joined; buildings, caves and floors open as
  their own areas, and doors take you through. Water, flowers and waterfalls move like in the game.
- **Wild Pokémon** for every place: by method and time of day, with levels and odds, drawn where you
  can really meet them. Plus swarms, a Repel calculator, catch odds and a heatmap for any Pokémon.
- **Trainers** with their whole team, picture, line of sight and what they say; every team the rival
  can have; rematches.
- **Everything else on the maps**: items (hidden ones too), people and signs, shops, gifts, trades,
  legendaries and what they wait for.
- **A Pokédex** from the game itself: stats, moves, evolutions, entries, pictures, where to find each.
- **Your own run**: load your save file (Red to Emerald, not the DS games) to see what you've done, or tick off
  items, trainers and gifts yourself in any game; keep a Nuzlocke or a checklist and drop pins; in the Game Boy Advance
  games, see whether your team can beat any trainer.

Everything is read from your ROM while it runs. More in [Using Better Town Map](docs/user/using-pokemap.md).

## Games

Click a generation to see it in action.

<details>
<summary><b>Generation 1</b> · Red, Blue, Yellow (Game Boy)</summary>
<br>

[![Better Town Map in Red: Kanto in Super Game Boy colours, Route 1 and Oak's Lab](demos/red.gif)](demos/red.mp4)

Kanto in each game's own colours, every trainer and their teams, items, people, the starters, the
Game Corner, fossils and trades, the Pokédex, HM obstacles, ledges and your save file. [Video](demos/red.mp4)
</details>

<details>
<summary><b>Generation 2</b> · Gold, Silver, Crystal (Game Boy Color)</summary>
<br>

[![Better Town Map in Crystal: moving water, Sudowoodo and what it waits for, a swarm](demos/crystal.gif)](demos/crystal.mp4)

Johto and Kanto, wild Pokémon by morning, day and night, swarms and the phone call that starts each,
and the special Pokémon with what they wait for (here: Sudowoodo needs the SquirtBottle).
[Video](demos/crystal.mp4)
</details>

<details>
<summary><b>Generation 3</b> · FireRed, LeafGreen, Emerald (Game Boy Advance)</summary>
<br>

[![Better Town Map in Emerald: ash on Route 113, diving at Sootopolis](demos/emerald.gif)](demos/emerald.mp4)

Everything Better Town Map does, including your save file and the team simulator. Here Emerald: the ash on
Route 113 and diving into Sootopolis. Videos: [FireRed](demos/firered.mp4) ·
[Emerald](demos/emerald.mp4) · [LeafGreen](demos/leafgreen.mp4)
</details>

<details>
<summary><b>Generation 4</b> · Platinum, HeartGold, SoulSilver (DS)</summary>
<br>

[![Better Town Map in Platinum: Sinnoh drawn from the game's 3D models](demos/platinum.gif)](demos/platinum.mp4)

The whole map drawn from the games' 3D models at their own camera angle, wild Pokémon, trainers,
items, people and what they say, gifts and trades, and the Pokédex. Videos: [Platinum](demos/platinum.mp4) · [HeartGold](demos/heartgold.mp4) ·
[SoulSilver](demos/soulsilver.mp4)
</details>

<details>
<summary><b>Generation 5</b> · Black, White, Black 2, White 2 (DS)</summary>
<br>

[![Better Town Map in Black: Unova](demos/black.gif)](demos/black.mp4)

Unova's map, people, trainers, shops, the Pokédex and wild Pokémon, by season where they differ. Black 2 and White 2 show the teams of Normal and Challenge Mode. Videos: [Black](demos/black.mp4) ·
[White](demos/white.mp4)
</details>

Ruby and Sapphire work like Emerald. What works in each game:
[Supported games](docs/user/supported-games.md).

## Quick start

```
git clone https://github.com/Gerwoud/pokemap && cd pokemap
mkdir roms            # put your own .gb, .gbc, .gba or .nds files here
docker compose up -d --build
```

Then open <http://localhost:8000>. Without Docker: `pip install -r requirements.txt` and
`python backend/server.py`. Settings, sharing and more: [Getting started](docs/user/getting-started.md).

**No server at all:** `python3 tools/build_site.py` builds a static site in `dist/` where each
visitor chooses their own game file and Better Town Map reads it in their browser (Red to Emerald, Platinum, HeartGold, SoulSilver, Black, White, Black 2 and White 2). Serve
it with any static host, or try it with `python3 -m http.server -d dist`.

## Documentation

| For players | For developers |
|---|---|
| [Getting started](docs/user/getting-started.md) | [How it works](docs/technical/overview.md) |
| [Using Better Town Map](docs/user/using-pokemap.md) | [Architecture](ARCHITECTURE.md) |
| [Supported games](docs/user/supported-games.md) | [The API](docs/technical/api.md) |
| [Questions and problems](docs/user/faq.md) | [Adding a game](docs/technical/adding-a-game.md) |
| [Team simulator](SIMULATOR.md) | [Testing](docs/technical/testing.md) |
| | [The static site (bring your own game)](docs/technical/static-site.md) |
| [Roadmap](ROADMAP.md) | [Working with agents](docs/technical/agents.md) |

Everything in one list: [docs/](docs/README.md).

## Contributing

```
pip install -r requirements.txt -r requirements-dev.txt
python3 -m pytest backend/tests     # architecture rules, and the API contract for every ROM in roms/
python3 -m pyflakes backend
```

The code follows the layers and rules in [ARCHITECTURE.md](ARCHITECTURE.md), and every JSON answer
has the shape [`backend/web/contract.py`](backend/web/contract.py) gives. CI checks both on every
push. How the Claude Code agents fit into the work: [Working with agents](docs/technical/agents.md).

## Legal

**No game files are included**, and none ever will be: you need your own legally obtained ROMs.
Better Town Map is a fan project, not affiliated with or endorsed by Nintendo, Game Freak or The Pokémon
Company.

The code is under the [MIT License](LICENSE). That covers Better Town Map's source only; the games and all
graphics and data read from them belong to their owners. `frontend/vendor/` holds two things made by
others, under their own licences (included there): [Leaflet](https://leafletjs.com) (BSD 2-Clause)
and the VT323 font (SIL Open Font License).
