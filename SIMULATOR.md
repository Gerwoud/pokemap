# Team simulator

"My team" puts your team against any trainer in FireRed, LeafGreen or Emerald and shows how it
would go. Many sites calculate damage between any two Pokémon; this one knows the whole game
you're playing, because every trainer, team, move and stat comes from your ROM.

## What it does

- **Your team**: pick Pokémon, level, moves, nature, item and ability by hand, or take the party
  from your save (with its IVs and EVs). It's kept in your browser, per game.
- **Any opponent**: the main battles in order (rival, gym leaders, Elite Four, Champion), or the
  "Battle" button on any trainer in the sidebar.
- **Win rate**: 1000 battles in a second or so, with how many of yours are left and who did
  most of the work.
- **One on one**: a grid of your Pokémon against theirs, with who moves first and the hits each needs.
- **Warnings**, such as "Nothing you have can hurt Gengar".
- **Watch a battle**: one battle played out on the game's own battle screen. Backgrounds, health
  boxes, sprites and the font are read from the ROM like everything else.
- **What should I catch?** Tries every Pokémon you can get by then in your team and lists the five
  that help most: where they live, the odds, their moves and your win rate before and after. When nothing wins at your
  team's level, it finds the lowest level that does, up to the trainer's own, with your whole team
  trained along: a Mankey only beats Brock once it knows Low Kick.
- **Which TM should I teach?** Tries every attacking TM you can get by then on each of your Pokémon
  that can learn it, in place of the move it can best do without, and lists the five that help most:
  where to get the TM (a gym leader's only once you've beaten them), whether there's only one, and
  your win rate before and after. "Teach it" puts it in your team.
  "My battle plan" uses them too: when a battle needs training, it teaches up to two TMs you can get
  by then if that saves at least two levels, and gives each TM that exists once to only one Pokémon.
- **Check the whole game**: the win rate against every main battle, and the level you'd need.

## How it works

- `backend/gba/data/battle.py` reads move effects, the type chart, base stats and learnsets, and
  builds each trainer's team as the game does: IVs, natures (which follow from the letters of their
  names), abilities, moves and AI flags.
- `backend/gba/data/battle_art.py` finds the battle screen's graphics.
- `frontend/js/sim/battle.js` plays the battles, in a web worker so the page never freezes. Every
  battle runs from a seed, so it can be replayed.
- The opponent thinks like the real trainer: `backend/gba/data/battle_ai.py` reads the game's own trainer AI
  scripts from the ROM, and `frontend/js/sim/ai.js` runs them, with the game's quirks (what the AI remembers
  of your moves, when it switches or uses an item). You're played by a simple rule: the move that
  hurts most, and a switch out of bad matchups. So the win rate is best for comparing teams, not a
  promise.

- `frontend/js/sim/catch.js` suggests catches. Species, odds, levels and evolutions come from the ROM,
  but which areas are open at each badge is a small table written by hand, because boats, guards and
  a sleeping Snorlax aren't walls the map can show. Suggestions are trained to your team's level (or further, when that isn't enough), evolve
  only by leveling, and know only moves they learn by themselves plus the HMs you'd have by then (no TMs). In Nuzlocke mode, areas you've
  already used are left out.

**Why not Pokémon Showdown's engine?** It's far more tested, and its licence (MIT) would fit. But
it's made for players against players: it has no in-game trainer AI, badge boosts or trainers using
Potions, and it brings its own Pokémon data instead of reading your ROM. The page only asks the
engine for a win rate, a replay and a level, so it could still be swapped.

**What's been checked.** Damage was compared with Smogon's Gen 3 calculator over 95,665 random hits:
94,644 were identical. Most of the rest come from the order in which the game applies the type
chart, or from a few abilities and Weather Ball that the two handle in different places. 12,000
random battles ran without errors.

Then against the game itself, by running the ROM's own battle code:
- Trainer teams: every trainer's team built the same as in the game.
- AI decisions: 877 (FireRed) and 594 (Emerald) moments with fixed random values: move scores, switching,
  items and the replacement after a faint were the same every time.
- Every move on its own, 4 turns, 1,500 times each: 340 of 353 behave the same. Of the rest, 7 are moves the
  engine leaves out on purpose (Beat Up, Nature Power, Psych Up, Mirror Move, Magic Coat, Bide, Mimic). Still
  different: Milk Drink and Softboiled heal more than in the game, Secret Power's effect depends on the ground,
  and Body Slam paralyses more often.
- Whole battles, 60 FireRed trainers: the game won 60.8% of them, this engine 61.8%.
- Speed: about 5,700 battles a second on one core, against about 200 for Pokémon Showdown.

## Still to do

- Double battles: they're played one on one for now, and the page says so.
- The moves it leaves out; the page names them when a team uses one.
- Castform's forms.
- Suggestions for Pokémon that evolve by trading.
- Nuzlocke mode: the chance of losing each Pokémon, using the catches you've recorded.
- The DS games. They need their Pokédex read first, and Gen 4 and 5 change the battle rules.
