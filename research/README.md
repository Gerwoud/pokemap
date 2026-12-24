# Research

Questions about FireRed, LeafGreen and Emerald answered by simulating many battles with
PokéMap's own battle engine. The app's simulator files (`frontend/js/sim/`) run here unchanged,
so the numbers match what the app shows. The analysis lives in notebooks, away from the app.

## Running a study

```sh
python research/export.py               # once per ROM: game data to research/data/
node research/studies/starters.js       # a study: results to research/results/*.csv
node research/studies/tiers.js          # needs the starter study's solo results first
jupyter lab research/notebooks          # the analysis
```

Studies use every core. `data/` and `results/` come from your ROM and stay out of git; the
notebooks are kept with their charts.

## The studies

| # | Question | Study | Notebook |
|---|---|---|---|
| 1 | Which Pokémon helps most in a playthrough? (a measured tier list) | `studies/tiers.js` | `notebooks/01_tiers.ipynb` |
| 2 | How hard is each main battle, per starter? | `studies/starters.js` | `notebooks/02_starters.ipynb` |
| 3 | What's a level worth next to IVs, natures and badges? | `studies/worth.js` | `notebooks/03_worth.ipynb` |
| 4 | Who can beat the game alone? | `studies/solo.js` | `notebooks/04_solo.ipynb` |
| 5 | Which TMs are worth the most, and on whom? | to do | |

## How it works

- `lib/engine.js` loads the sim files with the exported data and small stand-ins for the page
  (no DOM, no worker): `g.BT`, `g.mainBattles()`, `g.planGuide()` and the rest are the app's own.
- `lib/pool.js` runs a study's tasks on every core. A study exports `work(g, task)`.
- `lib/csv.js` writes the results.

## What to keep in mind

Your side plays a simple rule: the move that hurts most, no items, few switches. The trainers play
with their real AI. So the numbers are good for comparing teams, levels and choices, and pessimistic
as absolute win rates. Double battles are played one on one.
