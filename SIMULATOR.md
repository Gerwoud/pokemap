# Team simulator roadmap

An idea, nothing is built yet. Enter your team, or load your save, and see how it holds up
against the trainers in the game: who beats you, why, and what would fix it.

Many sites calculate damage between any two Pokémon. This one would know the whole game
you're playing: every trainer, their real team, where they stand and what you can catch
before you reach them.

It starts with FireRed, LeafGreen and Emerald. The DS games need their trainers and Pokédex
read first, and later generations also change the battle rules.

## What the ROM already gives us

| Needed | Status |
|---|---|
| Base stats, types, abilities, learnsets, TMs | Read (`backend/gba/data/dex.py`) |
| Move type, power, accuracy, PP | Read |
| Trainer teams: levels, held items, custom moves, rematches | Read (`backend/gba/data/trainers.py`) |
| Your party and boxes, with IVs | Read from the save, in the browser (`frontend/js/player/save.js`) |
| What you can catch, and where | Read (`backend/gba/data/encounters.py`) |
| Trainer Pokémon's IV value | In the data we parse, but thrown away |
| Moves of trainer Pokémon without custom ones | To work out: the last four learned by that level |
| Natures and abilities of trainer Pokémon | To work out from how the game generates them |
| Move effects, priority, secondary chances and targets | To read (same move table) |
| Type chart | To read |
| Trainer AI flags | To read (same trainer table) |

## Step 1: damage calculator

- Read the missing move fields and the type chart.
- Work out full stats from level, base stats, IVs, EVs and nature.
- Apply the Gen 3 damage formula: same-type bonus, type matchups, critical hits, the random
  roll, weather, burn, and the common items and abilities. In Gen 3 a move's type decides
  whether it's physical or special.
- Show the damage range and the hits needed to knock the target out.

**Done when** a set of known cases gives exactly the same numbers as an established Gen 3
calculator.

## Step 2: "can my team beat this trainer?"

- A team editor: fill it from a save, or pick Pokémon, level and moves by hand.
- A button on every trainer in the sidebar that opens the matchup.
- A grid of your Pokémon against theirs: who moves first, and how many hits each side needs.
- Plain warnings, such as "nothing on your team resists Surge's Raichu".

This has no simulated battles yet, but it already answers most of the question.

## Step 3: battle engine

- Turn order, accuracy, status, stat changes, switching, items and end-of-turn effects.
- Start with the moves and abilities trainers really use, and list the ones that aren't
  supported instead of quietly ignoring them.
- Every battle runs from a random seed, so a result can be replayed and bugs reproduced.
- Single battles first, double battles later.

**Done when** scripted battles play out turn by turn as they do in the game.

## Step 4: win rates

- The opponent plays by the game's own AI rules, using its AI flags.
- You are played by a simple strategy: the best move by expected damage, and a switch when
  the matchup is bad.
- Run a thousand or more battles per matchup and show the win rate, the average number of
  Pokémon left, and which of yours did the work.

A win rate depends on how well the simulated player plays, so the page has to say so. It's
best for comparing teams ("this swap takes you from 40% to 70%"), not as a promise.

## Step 5: team analysis

- A run through the whole game: every gym leader, the rival and the Elite Four in order, with
  the level you'd need for each.
- Shared weaknesses, types you can't hit, and Pokémon that never help.
- Suggestions limited to what you can catch or teach before that fight, using the encounter
  tables, items and TMs on the map.
- Nuzlocke mode: the chance of losing each Pokémon, using the catches you've recorded.

## Choices to make

- **Where it runs.** In the browser fits best: saves already stay there, and thousands of
  battles won't load the server. If plain JavaScript is too slow, the engine can move to a
  web worker or WebAssembly.
- **Own engine or an existing one.** Writing it is more work but keeps it small and tied to
  the ROM's data. Reusing one is quicker, but its licence has to fit this project's.
- **ROM hacks.** Reading stats, moves and types from the ROM means many hacks could work
  without changes, but only while their battle rules stay the same.

## Before publishing it

- No ROMs in the repo or on the site, as now.
- Keep it free, and say clearly that it's a fan project not connected to Nintendo, Game Freak
  or The Pokémon Company.
- Names, sprites and map art belong to them, so there's always some risk. A version that
  shows only names and numbers has less of it.
