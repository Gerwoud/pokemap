<p align="center"><img src="docs/logo.png" width="96" height="96" alt="PokéMap logo: a brass pixel compass"></p>

# PokéMap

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

[![A tour of PokéMap: FireRed, Crystal, Red and Emerald](demos/tour.gif)](demos/tour.mp4)

*A tour of FireRed, Crystal, Red and Emerald. [Watch the full video](demos/tour.mp4).*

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
- **Your own run**: keep a Nuzlocke or a checklist and drop pins; in FireRed, LeafGreen and Emerald,
  load your save file and see whether your team can beat any trainer.

Everything is read from your ROM while it runs. More in [Using PokéMap](docs/user/using-pokemap.md).

## Games

| Console | Games |
|---|---|
| Game Boy | Red, Blue, Yellow |
| Game Boy Color | Gold, Silver, Crystal |
| Game Boy Advance | FireRed, LeafGreen, Emerald (Ruby and Sapphire recognised, untested) |
| DS | Platinum, HeartGold, SoulSilver, Black, White (maps, wild Pokémon; trainers and items in Gen 4) |

What works in each: [Supported games](docs/user/supported-games.md). Short tours of each game:
[FireRed](demos/firered.mp4) · [LeafGreen](demos/leafgreen.mp4) · [Emerald](demos/emerald.mp4) ·
[Platinum](demos/platinum.mp4) · [HeartGold](demos/heartgold.mp4) ·
[SoulSilver](demos/soulsilver.mp4) · [Black](demos/black.mp4) · [White](demos/white.mp4)

## Quick start

```
git clone https://github.com/Gerwoud/pokemap && cd pokemap
mkdir roms            # put your own .gb, .gbc, .gba or .nds files here
docker compose up -d --build
```

Then open <http://localhost:8000>. Without Docker: `pip install -r requirements.txt` and
`python backend/server.py`. Settings, sharing and more: [Getting started](docs/user/getting-started.md).

## Documentation

| For players | For developers |
|---|---|
| [Getting started](docs/user/getting-started.md) | [How it works](docs/technical/overview.md) |
| [Using PokéMap](docs/user/using-pokemap.md) | [Architecture](ARCHITECTURE.md) |
| [Supported games](docs/user/supported-games.md) | [The API](docs/technical/api.md) |
| [Questions and problems](docs/user/faq.md) | [Adding a game](docs/technical/adding-a-game.md) |
| [Team simulator](SIMULATOR.md) | [Testing](docs/technical/testing.md) |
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
PokéMap is a fan project, not affiliated with or endorsed by Nintendo, Game Freak or The Pokémon
Company.

The code is under the [MIT License](LICENSE). That covers PokéMap's source only; the games and all
graphics and data read from them belong to their owners. `frontend/vendor/` holds two things made by
others, under their own licences (included there): [Leaflet](https://leafletjs.com) (BSD 2-Clause)
and the VT323 font (SIL Open Font License).
