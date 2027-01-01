# Data analysis roadmap

Better Town Map already reads almost everything in the game and can play thousands of battles per second.
This is the plan for turning that into numbers: which starter has the easiest run, which trainer is
unfairly strong, what's worth catching, and how much is just luck.

**FireRed and LeafGreen only**, to start with. Nothing here is built yet unless it says so. *To
check* means it's from memory and needs checking against the game first.

**Where to start:** phase 1, one command that writes your game to a small database, with a first
notebook on top. It needs no simulations, answers most of the first group of questions, and
everything else builds on it.

## The questions

The last column says what's missing: **ready** (the data is read already), **sim** (needs the
batch runner of phase 2) or **find** (something still has to be found in the ROM, see below).

### The game in numbers

| Question | How | Needs |
|---|---|---|
| How rare is each Pokémon really: best spot, odds, number of areas? | Counting | ready |
| What does FireRed have that LeafGreen doesn't, and does either get the better deal? | Comparing tables | ready |
| How do wild and trainer levels rise by area, and where do they jump? | Counting, by badge | ready |
| Which types do you meet in each area, and which types cover that best? | Counting with the type chart | ready |
| Which types and Pokémon do trainers use most, and how good are their IVs and moves? | Counting | ready |
| How many steps until you find a certain Pokémon? | Probability | find: steps |
| How many balls does a catch take, and what does that cost? | Probability | find: catching |

### Difficulty

| Question | How | Needs |
|---|---|---|
| Where are the difficulty spikes? | Simulate a few standard teams against every main battle | sim |
| Which starter has the easiest run? | The same, once per starter, with the matching rival teams | sim |
| Which trainer is hardest *for their level*? | Simulate, then regression: win rate against level, team size and stats; see who stands out | sim |
| What makes a trainer hard: level, IVs, coverage, Potions? | Change one thing at a time and simulate again | sim |

### Your team

| Question | How | Needs |
|---|---|---|
| Which Pokémon are worth catching at each point? | Add each one to standard teams, measure the difference | sim |
| Which ones carry a whole run, and which fall off after two gyms? | The same, followed over all main battles | sim |
| What's the best team of six for the whole game? | Optimisation: search on one-on-one results, confirm with full battles | sim |
| What is each TM worth, and who should get the ones that exist only once? | Swap one move and simulate, then assign | sim |
| How much do nature and IVs matter in a normal playthrough? | Draw them at random, compare the spread | sim |

### Experience and money

| Question | How | Needs |
|---|---|---|
| What level are you if you beat every trainer and nothing else, with three Pokémon or six? | Adding up along the story | find: experience |
| How much grinding does each gym really ask for? | Level needed minus the level you'd have | sim, find: experience |
| How much money can you have by each badge, and what is it best spent on? | Adding up, then optimisation | find: prize money |

### Luck and Nuzlockes

| Question | How | Needs |
|---|---|---|
| How much luck is in one battle: crits, misses, damage rolls? | Switch each off in the engine and compare | sim, small engine option |
| What are the odds of finishing a Nuzlocke, and where do runs end? | Simulate whole runs: first encounter per area, catch, battle, bury | sim, find: catching |
| Which battle costs the most Pokémon? | Share of battles each one survives | sim |

## What we have, and what's missing

**Read from the ROM today:** base stats, types, abilities, growth rates, catch rates, experience
yields, learnsets, TM/HM and egg moves, evolutions, the type chart, wild tables with every slot and
encounter rate, held items, all trainer teams with IVs, natures, items and AI flags, VS Seeker
rematches, items on the ground, shops with prices, gifts, trades and roamers.

**The engine gives** per matchup: wins, turns, draws, how many are left, and for each of your
Pokémon the damage, knockouts and how often it survived.

**Still to find or write:**

- *Prize money:* what each trainer class pays. It's a table in the ROM (to check).
- *Experience:* yields are read, and `save.js` has the growth curves, but not how much a battle
  gives: the trainer bonus and sharing between Pokémon (to check).
- *Catching:* catch rates are read. The formula, ball bonuses and the Safari Zone's own rules aren't.
- *Steps:* encounter rates are read. The chance per step isn't; [ROADMAP.md](ROADMAP.md) has it too.
- *Move tutors:* not read, although the simulator's move list has a "TMs, tutors and eggs" heading.
- *Trainer Tower:* its floors are on the map, its teams aren't read.
- *The order of the story:* see the pitfalls.

## How it would work

```
your ROM ──> tables ──> jobs ──> battles ──> results ──> Stats page
        export     question    engine      summary       notebooks
```

1. **Export:** Python writes the game to tables, with the classes the website already uses. The
   numbers can't disagree with the map.
2. **Question:** a small Python file picks from the tables which battles it needs.
3. **Battles:** a Node script plays them with the engine we have, and knows nothing about the question.
4. **Results:** the question turns wins into a small answer: a sentence, a table and which chart fits.
5. **Showing it:** the page draws any answer, and a notebook reads the same tables.

Questions marked "ready" skip steps 2 and 3.

### Folders

| Folder | What's in it | New? |
|---|---|---|
| `backend/gba/data/` | Reading the ROM; new finds (prize money, tutors) go here | reused |
| `backend/analysis/export.py` | ROM to tables | new |
| `backend/analysis/jobs.py`, `stats.py` | Which battles still have to be played; margins and comparisons | new |
| `backend/analysis/games/kanto.py` | What's written by hand: story order, main battles, standard teams | new |
| `backend/analysis/questions/` | One small file per question | new |
| `engine/` | `battle.js`, `ai.js`, and a new `run.js` that plays jobs in Node | proposal |
| `backend/web/routes.py` | One extra endpoint that hands over the answers | small addition |
| `frontend/js/stats/` | The Stats page: a few general charts | new |
| `notebooks/` | Notebooks, without their output | new |

**About `engine/`: a proposal, not decided.** The engine has no page code: it runs in a browser
worker and in Node alike, so `frontend/js/sim/` isn't really its place. Moving it means the web
server and the Dockerfile must also hand out that folder. Without the move everything here still
works; `run.js` then loads the files from where they are. They're plain scripts without exports, so it
has to load both into one shared context.

Two things to tidy up either way. The code in `catch.js` that trains and evolves a Pokémon leans on
the page's state and should become part of the engine side. And the story table should live in one
place (`games/kanto.py`, sent along by the API), not once in JavaScript and once in Python.

A second engine in Python isn't the plan: slower, and two sets of battle rules to keep right.

### One question, one file

Adding a question should mean adding a file, not a page. Roughly:

```python
# backend/analysis/questions/starters.py
TITLE = "Which starter has the easiest run?"
CHART = "lines"            # one of the general charts
MARGIN = 0.03              # how sure we want to be

def battles(db, game):     # what to simulate; leave out when counting is enough
    for team in game.standard_teams():
        for foe in game.main_battles(team.starter):
            yield team.at(foe.badges), foe

def answer(db, results):   # tidy rows, plus one sentence saying what they show
    ...
```

`python -m analysis run starters` (from `backend/`) then does the rest: works out which battles are
missing, plays them, and saves the answer. The page finds new answers by itself.

## The data

One row per thing, plain names, and an id to join on. Every table has a `game` column, so FireRed
and LeafGreen sit side by side.

| Table | One row per | Main columns |
|---|---|---|
| `species` | Pokémon | `species_id`, `dex_no`, name, types, six base stats, catch rate, exp yield, growth |
| `moves` | move | `move_id`, name, type, power, accuracy, pp, effect, `simulated` (does the engine play it?) |
| `learnset` | Pokémon + way + move | `species_id`, `move_id`, how (level, TM, HM, egg), level |
| `evolutions` | evolution | from, to, method, level or item |
| `type_chart` | pair of types | attacking, defending, multiplier |
| `areas` | map | `map_id`, name, badges needed |
| `encounters` | wild slot | `map_id`, method, `species_id`, min and max level, chance |
| `gifts` | gift, prize or one-time Pokémon | `map_id`, `species_id`, level, kind, coins |
| `trainers` | trainer team | `trainer_id`, class, name, `map_id`, AI flags, double, rematch, starter variant, `in_game` |
| `trainer_mons` | Pokémon on a team | `trainer_id`, slot, `species_id`, level, iv, nature, item, four moves |
| `items`, `item_spots`, `shops` | item / place / shop line | `item_id`, `map_id`, price, hidden, amount |
| `sim_blocks` | 100 battles of one matchup | `key`, block, wins, draws, turns, left, and per Pokémon: survived, knockouts, damage |
| `sim_matchups` | matchup | `key`, team, `trainer_id`, badges, rules, engine version, date |

`species_id` is the game's internal number, which isn't the Pokédex number past Celebi, so
both are in there.

**Format: one SQLite file.** Python writes it without a new dependency, it keeps the tables together, and
any database viewer opens it. An option writes the same tables as CSV for spreadsheets. Parquet is
only worth it if we ever keep every single battle. Loading it:

```python
import sqlite3, pandas as pd
db = sqlite3.connect("cache/analysis/kanto.sqlite")
wild = pd.read_sql("select * from encounters join species using (game, species_id)", db)
```

pandas and Jupyter stay optional, only for notebooks. Everything generated goes into
`cache/analysis/`, because git already ignores `cache/`.

## Keeping it fast and scalable

The goal is one PC, no cluster and no extra services: a job list in SQLite and a few Node workers.

- **Small jobs.** One job is 100 battles of one matchup. Battle number *n* always gets the same
  seed, so job 7 is the same 100 battles on any computer. The engine can already do this: `winRate` takes a
  starting seed.
- **Stop and continue.** Finished jobs are saved right away. After a stop, only the missing ones are played.
- **Never play the same battle twice.** Results are stored under a key made from the engine files, the
  battle data, both teams, the badges and the settings. Change the engine and the key changes, so old
  numbers never mix with new ones. Using the *battle data* instead of the whole ROM lets the two games
  share results: in the two ROMs we tried, all trainers were equal and only two learnsets weren't.
- **All cores.** One worker per core, minus one so the PC stays usable. Workers print results and a single
  Python process writes them, so nothing fights over the database.
- **Stop early.** Play until the margin is narrow enough. A 95% win rate is known to ± 3 points
  after about 200 battles, a 50% one needs about 1,100. Stop on the *margin*, never at
  the moment one team happens to be ahead.
- **Sift first.** Try everything with few battles and only play the best ones out.
- **Save sums, not battles.** 30 million battles is 300,000 rows of 100, tens of megabytes. Every
  battle on its own row would be closer to a gigabyte. A single one can always be replayed from its seed.

### How many battles does it take?

| Battles per matchup | Margin at 50% (95% sure) | Margin on the difference of two teams | Good for |
|---|---|---|---|
| 100 | ± 10 points | ± 14 | a first sift |
| 1,000 | ± 3 | ± 4.4 | most charts |
| 10,000 | ± 1 | ± 1.4 | settling a close call |

The difference column assumes separate seeds. Comparing on the same seeds can make it narrower, if we
compare job by job.

What that means per question, on **one core** at the 9,000 battles per second measured with the old
trainer AI. The new AI, which runs the ROM's own scripts, is slower: measure it before believing the last column.

| Question | Matchups × battles | Total | Computer time |
|---|---|---|---|
| Difficulty curve and starters | 12 teams × 22 main battles × 10,000 | 2.6 million | 5 minutes |
| Hardest trainer | 12 teams × 560 trainers × 1,000 | 6.7 million | 12 minutes |
| Worth catching, sift | 150 Pokémon × 22 × 3 teams × 100 | 1 million | 2 minutes |
| Worth catching, finals | best 20 × 22 × 3 teams × 10,000 | 13 million | 24 minutes |
| TMs | 50 × 5 users × 22 × 1,000 | 5.5 million | 10 minutes |
| Nuzlocke | 10,000 runs × about 200 battles (a guess) | 2 million | 4 minutes |

Repeating a question at five levels costs five times as much. Every possible team of six is out of
reach at any speed, so that question searches on one-on-one results first.

### Beforehand or on demand

- **Beforehand, by command:** the export and everything in the table above.
- **On demand, in the browser:** anything about *your* team, as the simulator does now.
- **Never at startup:** the site has to open as quickly as it does today.

### More games without a rewrite

- What differs per game is data: `games/kanto.py` gets a neighbour `games/hoenn.py`, and questions
  ask the game for its main battles instead of naming Brock.
- Every matchup stores which rules it was played with (`gen3`). Gen 4 gets its own engine file
  that takes the same input and gives the same output, so jobs, tables and charts stay as they are.
- We don't build any of that in advance. Just two habits now: no game names in the shared code, and
  the rules stored with each result.

## Showing it

**For a Pokémon fan, in the app.** One new page, "Stats", in the style of the rest. Every answer starts
with a sentence and then the chart: "Misty is the first real wall", not "logit coefficients". (An
example, not a result.)

| Page part | Chart | Answers | A click goes to |
|---|---|---|---|
| Your road through Kanto | Lines, main battles in order, one per starter | spikes, easiest starter | the simulator, with that battle |
| Worth catching | Sortable table per badge, bar with margin | what to catch, who carries | "Show on map" for that Pokémon |
| Hardest trainers | Dots: level against win rate, stand-outs named | hardest for their level | the trainer on the map |
| Area by area | Level ranges and types per area, in story order | level jumps, coverage | the area |
| FireRed or LeafGreen | Two lists side by side | exclusives, better deal | the Pokédex |

Four general charts (lines, bars, dots, table) in plain SVG are enough, without a chart library.
Linking to the map needs nothing new: every row carries its `map_id`, `species_id` or `trainer_id`.
On the map itself, one extra layer could later colour areas by difficulty.

**For a data scientist, in a notebook.** The same database, all rows, and a few example notebooks:
"Kanto in numbers", "The difficulty curve", "How sure are we?". Regression and other
specialised things stay here; only their conclusion goes to the page.

**Being honest in plain words:**

- "Wins about 7 in 10", with the margin as a light band, and the exact numbers on hover.
- Two that are too close to call are shown as *a tie*, not as places 3 and 4.
- Under each simulated chart: how many battles, which standard team, and "played by a simple rule, a
  good player does better". Moves that aren't simulated are named, as the simulator does now.
- No export yet? Then the page explains the one command that makes it.

**What can be public.** The code, the method, notebooks without output, and our own conclusions and
charts of win rates. What stays on your computer: ROMs, the database, CSV exports, full tables of
game data, and notebook output (it contains those tables). When in doubt: publish what we worked
out, not what we read.

## Pitfalls

- **"You" aren't you.** Your side follows a simple rule: hit hard, switch out of bad matchups, never
  use the bag. That changes every win rate, and not equally: Pokémon that win by status or setup look
  worse than they are. So report *differences* between teams, and repeat the main results with a
  random player and a smarter one. A ranking that flips isn't a result.
- **Moves the engine skips.** 23 move effects do nothing (`LEFT_OUT` in `battle.js`: Disable, Mimic,
  Mirror Move, Bide...). In both games 143 of the 742 trainer teams have such a move. Mark those
  results, and add the moves that show up most first.
- **Double battles** are played one on one. 33 teams are doubles; leave them out of rankings.
- **Every battle starts at full health.** In the game you walk into the Elite Four's next room as
  you are. Whole runs need health, PP and items to carry over, which isn't there yet.
- **Not every trainer exists.** Of the 742 teams, 593 are found on a map. Most of the other 149 are
  leftovers: 101 are placeholders with only level 5 Ekans, under names like Roxanne and Team
  Aqua. But the Champion's six teams are among them too, and a few others may be real battles our
  script reader misses (the level 38 Bikers, Selphy; to check). Hence the `in_game` column.
- **The story table is written by hand** (`STORY` in `catch.js`), only uses 0, 1, 2, 5, 7 and 8
  badges, and was made for catching. For trainers it's wrong: Viridian Gym would open with zero
  badges, because the city does. Trainers need their own order. The simulator sorts main battles
  by level, which leaves ties such as Koga and Sabrina (both 43).
- **Standard Pokémon are a choice.** The simulator gives new ones 15 IVs everywhere, no EVs and a
  neutral nature. Real ones have trained; say what was assumed.
- **Best of 150 is partly the luckiest of 150.** Test the finalists again on *new* seeds. "What should I
  catch?" replays its finalists on seeds that include the ones they were picked on, a small flaw
  to fix along the way.
- **More battles don't fix a wrong rule.** The margin only covers luck. And 1,000 battles against
  Brock say nothing about gym leaders in general.

### Checking against the real game

- **Damage:** 94,644 of 95,665 hits equal Smogon's Gen 3 calculator.
- **Trainer teams:** no differences with the ROM's own code for all 742 FireRed teams.
- **Whole battles:** 60 trainers × 40 battles in the ROM's own engine gave 60.8% wins against our
  59.8%, before the current AI work. Per trainer the difference was about 6 points on average, but 40
  battles can give that much from luck alone. So it can't tell yet whether some trainers are off.
  Repeat it with the new AI and more battles, up to 1,000 per trainer if the ROM's engine is quick enough.
- **Every new formula** (experience, money, catching, steps) gets compared with the ROM's own code,
  as the teams were. Until then its charts say "not checked".
- These checks aren't in the repo as scripts. Adding them, without game data, means they can be rerun
  after every engine change.

## Phases

In order of value for effort. Each one is useful on its own.

1. **Your game as a database.** The export, a few sanity checks (odds add up to 100, every id
   exists), and the notebook "Kanto in numbers".
   *Result:* rarity, exclusives, level curves and types by area, for both games.
2. **The difficulty curve.** The batch runner with jobs and saved results, the bigger whole-battle
   check, four written-down standard teams per starter, and a proper order for the trainers.
   *Result:* the easiest starter, the spikes and the hardest trainers, with margins.
3. **The Stats page.** The four charts, filled with the answers of phases 1 and 2.
   *Result:* anyone who runs the command on their ROM can look around, no notebook needed.
4. **What's worth it.** Pokémon by badge, who carries a run, TMs, nature and IVs, best teams.
   *Result:* a list per badge, and better suggestions in "What should I catch?".
5. **Experience and money.** Find the missing tables and formulas, check them, add them up along the story.
   *Result:* the level and money you'd have at every gym, next to what you need.
6. **Whole runs.** Catching, health that carries over, items and healing; then luck and Nuzlockes.
   *Result:* the odds of finishing, and where runs end. The hardest phase, and it leans on most others.

If the bigger check in phase 2 shows that some trainers really are off, fix the engine before going on.

## Later

Emerald can use the same tables and engine, but needs its own story order and has many more
double battles (to check). The DS games come after that: their Pokédex isn't read yet, and Gen 4
and 5 have other battle rules.
