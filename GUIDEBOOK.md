# Personal guidebook

You say which Pokémon you want to play with, and Better Town Map makes you a guidebook for exactly that run:
maps, who to catch, how to win every hard battle, with pictures from your own game. This is the plan
for it, for **FireRed and LeafGreen** first. Nothing here is built yet. *To check* means it's from
memory and needs checking against the game first.

## The verdict

**Very doable, and it looks good.** A trial chapter from Pallet Town up to Brock was made from a ROM
with the code we have, in two styles. Reading the game and drawing all its pictures took about 3 seconds.

- **Easy:** the pictures, maps, items, trainers, wild Pokémon, evolutions, moves, and the chance to
  win a battle. All of that is read or simulated already.
- **Some work:** choosing a team for the whole game, and a page layout that copes with long and short chapters.
- **Hard:** the way *between* the battles. The ROM doesn't contain a story order. We can work out a good
  part of it, but people have to write and check the rest: about 65 short notes for the main story.

**Recommended:** make the illustrated walkthrough (A) as a page in the app that also prints to PDF. The
hard battles in order are its backbone. The story version (B) uses the same plan and pictures, so it
can follow later at a fraction of the work.

## What you'd fill in

| Question | Used for |
|---|---|
| Which game, and which starter? | Version exclusives, your rival's teams |
| Pokémon you want, and ones you refuse | The team; the rest is filled in around your wishes |
| Style: casual, no grinding, Nuzlocke, one type only | Which levels and detours the plan may ask for |
| Goal: the Champion, or the whole Pokédex too | Whether there are chapters after the League and catching lists |
| How much detail: just the battles, normal, every item | Number of pages |
| Nicknames (optional) | The battle pictures, and the story version |

A save file could fill in the team and the badges you have, so the guide starts where you are. `save.js`
reads those already.

### Wishes that don't fit

Say so right away, before making anything. From the data of the two games:

- **Not in FireRed** without trading with another game: Sandshrew, Vulpix, Bellsprout, Slowpoke, Staryu,
  Magmar, Pinsir and their families.
- **Not in LeafGreen:** Ekans, Oddish, Psyduck, Growlithe, Shellder, Scyther, Electabuzz and their families.
- **Mew** is in neither, and **Alakazam** and a few others only evolve by trading. Offer Kadabra instead.
- **Only one of a set:** one starter, one Mt. Moon fossil, Hitmonlee or Hitmonchan (*to check*).
- **Late:** Lapras only joins at Silph Co., so the guide needs a plan until then.
- **Nuzlocke:** Pikachu is 5% in Viridian Forest, so as your one catch there it's a 1 in 20 wish.
- **One type only:** possible to ask, but simulate first. Some gyms may need far higher levels.

A warning always comes with a way out: another Pokémon, a later moment, or "do it anyway, this is what it costs".

## The backbone: hard battles in order

The simulator's main battles are 22 in total: seven rival battles, two against Giovanni as Rocket boss,
eight gyms, the Elite Four and the Champion. Every one gets a page. A stretch leads up to it.

**Is the simulator's order good enough?** Almost. `mainBattles()` in `team.js` sorts by the highest level:

- Giovanni in the Rocket Hideout and Erika are both 29, Koga and Sabrina both 43. A tie is decided by
  how the maps happen to be stored.
- The Champion isn't on a map, so his team is picked by a rule written by hand.
- The badge count follows from this order, and badges change the battles.

So write one small list: 22 lines with the battle, the place and the badges you have by then. It belongs
in the hand-written game file that [ANALYSIS.md](ANALYSIS.md) proposes (`games/kanto.py`), which needs the same order.

**Hard ordinary trainers** join the list by themselves: simulate the trainers on a stretch with the team
you'd have there, and show the ones below about 8 in 10. A trainer you can't walk around gets a
mention too. In the trial that was Sammy in Viridian Forest: every path crosses his view.

## Option A: the illustrated walkthrough

The main option: a real guidebook, but yours. You read it next to the game.

**A chapter**

1. **Opening:** a wide scene with your team, the road as one long map, the battles of this chapter with
   your level and chance, who joins, what to buy.
2. **Stretches:** maps with your route, items, trainers and grass marked, and numbered steps beside them.
3. **Catches and changes:** where, how rare, who evolves, which move to learn or skip.
4. **The battle:** the leader with their own words, their team, the plan in three or four lines, pictures
   of the turns that matter, and the chance at each level.

Also a cover, contents, and a team page that says who carries which HM.

**What it needs**

| Part | State |
|---|---|
| Maps with trainers, items (hidden too), wild Pokémon with odds | Ready |
| Your route as a line on the map | Works in the trial, inside one map; between maps and across water is new |
| Leader pages: portrait, words, team, moves, gym picture, reward TM | Ready |
| Your level and chance, and who to catch | Ready per battle: "What should I catch?" |
| Shops and prices | Ready; how much money you have isn't |
| Level-up moves and evolutions by level, stone or trade | Ready |
| Which TM on whom | Data ready, choosing isn't: `catch.js` leaves TMs out |
| "Beat every trainer and you're level 21" | Missing: experience and prize money, phase 5 of ANALYSIS.md |
| Cave puzzles: boulders, switches, Lt. Surge's bins, spinning floors | By hand |
| The order and the reasons ("you can't pass until...") | Partly found, partly by hand, see below |

**What's hard:** correct directions (one wrong sentence, and you're lost in Silph Co.) and layout:
Viridian Forest fills a page, a gatehouse needs a stamp-sized picture.

**Hand-writing:** the 22-line list, plus about 65 short notes (roughly 50 steps for the main story and
15 detours worth it). Another 15 or so for the Sevii Islands after the League. The full kind, with every
room of every building, would be 150 to 200. These are estimates from walking through the story, not counts.

### Example

*An example of what the page would say. Its facts come from the FireRed data and the simulations.*

> **Stop 2 · Route 22: the detour that wins the gym**
>
> You picked Charmander and asked for a Pikachu. Together they beat Brock about 1 time in 10, even at
> level 14. So before you go north, leave Viridian City to the west.
>
> **Catch a Mankey** in the first patch of grass. It's 45 of every 100 wild Pokémon here, level 2 to 5.
> At level 6 it learns Low Kick, and that's your key to Brock.
>
> **Your rival waits further on**, with Pidgey and Squirtle, both level 9. At level 9 you win about
> 19 in 20, at level 8 about 7 in 10. Not ready? Stay in the grass. He only stops you when you walk past.
>
> **Brock, with Mankey in front:** level 9 about 6 in 10, **level 10 about 9 in 10**, level 11 almost always.

## Option B: the story version

The same run as a visual novel, with your team as the cast. You read it before or after playing, or
give it to someone.

**A chapter**

1. **A full-page scene** with the title, and one line that says what's at stake.
2. **Joining:** each new Pokémon gets a panel and a reason to be there. "One in twenty" is a story by itself.
3. **The battle, in panels:** the leader's real words in a text box, then only the turns that change something.
4. **The payoff:** one big picture, the badge, a last line.
5. **A small fact strip** on each page, "For your game", so you can still play from it.

**Where the drama comes from:** the engine played the Brock battle 3,000 times. In no. 961 Mankey falls
to a critical hit, Pikachu holds out for nine turns and paralyses Onix when it's touched, and Charmander
wins with 1 HP left. Nobody made that up. Other real moments: a late evolution, the first win against a
rival, a Pokémon that carried three gyms and sits out the fourth.

| Part | State |
|---|---|
| Pictures, words, teams | Ready, the same as in A |
| Finding the turns that matter | New: compare the chance to win before and after each turn |
| Choosing a battle that makes a good story | Easy: play a few thousand and pick by rules |
| Who's the hero of which chapter, over the whole game | New; needs the run plan of A |
| Sentences that don't repeat after chapter three | The hard part |

**Hand-writing:** few facts, more writing talent. About 60 to 80 short moments ("falls to a critical
hit", "wins with a bad type"), each in several versions. They work for every game, so Emerald gets them for free.

**The honest rule:** an exciting battle is usually a rare one. Of those 3,000 battles only 6 were won by
Charmander alone on 1 HP. The page says so, and gives the normal chance beside it.

## Side by side

| | A: walkthrough | B: story |
|---|---|---|
| You read it | While playing | Before, after, or for fun |
| Strong point | Useful on every page | You want to know how it ends |
| Can disappoint by | A wrong direction, or being dry | Repeating itself, or feeling fake |
| Battle it shows | A typical one | An exciting one, labelled as such |
| Hand-writing | About 65 notes per game | 60 to 80 moments, once |
| Pages for the main story | About 80 to 110 | About 70 to 90 |

**What they share:** the plan for your run (who, where, when, at which level, with which chance), the
scenes, the page parts (panels, text boxes, fact strips, fonts, printing), and the hand-written list.
B only adds choosing moments and the sentences. Starting with B wouldn't save that much: it needs the plan too.

## The pictures

All of these were made in the trial from the ROM, without an emulator. They're **composed scenes, not
screenshots**: we place the game's own pictures the way the game does. The guide should say that.

| Scene | From | Works? |
|---|---|---|
| Battle screen with your Pokémon, nicknames, HP and text | `battle_art.py`, `screen.js` | Yes, any turn of any simulated battle |
| "Leader Brock would like to battle!" | The same, with the trainer portrait | Yes |
| You on the map, with trainers, people and items | `render.py`, `sprites.py` | Yes, any spot, any size |
| A whole route or forest as a page | `render.py` | Yes |
| What people really say, in a text box with the game's letters | `npcs.py`, `trainers.py`, the fonts in `battle_art.py` | Yes; the box itself is ours, the game's own speech box isn't read yet |
| Portraits, Pokémon, menu icons, item icons | `trainers.py`, `dex.py`, `items.py` | Yes |
| Buildings, and doors opening | `buildings.py`, `doors.py` | In the code, not tried here |

**Small flaws:** your feet show in tall grass, and you'd stand in front of a roof instead of behind it.
People who only appear during a story scene, like Oak in his lab, have to be placed by hand.

**Real emulator screenshots?** Not worth it for now. They'd add attack effects, menus and exact story
scenes. But you'd need an emulator, a script that plays to each spot, and saves for each team. That's a
second big project for pictures that mostly look the same.

## How to know the way

Three ways to get the steps between two battles:

| | Good | Bad |
|---|---|---|
| **1. All by hand** | Reads best, always sensible | Work for each game, mistakes creep in, no ROM hacks |
| **2. All from the ROM** | New games almost for free | Doesn't know *why*, or what's sensible |
| **3. Mix** | Short notes by hand, the rest filled in and checked by data | Both have to exist |

**Recommended: the mix.** A note is one line: the place, what you do there, what it opens. Everything
countable (items, trainers, odds, levels, prices, maps) is filled in.

### What the ROM gave away in the trial

A read-only experiment went through 2,915 scripts and walked the maps from your bedroom. It assumed you
win every battle, and used every flag, item and guard it found. It needed two hand-written facts: which
HM and which badge let you surf. Both games gave the same result, in seven rounds:

1. Pallet Town to Mt. Moon, with Oak's Parcel, the closed road at Viridian, and Brock before Route 3
2. Cerulean and Vermilion, then the S.S. Ticket (round 3) and HM01 Cut on the S.S. Anne (round 4)
3. Lavender and Celadon, and the Tea that opens Saffron (round 5)
4. Saffron, Fuchsia and Surf (round 6), then Cinnabar (round 7)

That's the real skeleton of the story, and it wasn't written by anyone. But it's not a walkthrough:

- It reached 245 of the 425 maps and 5 of the 8 badges. Lt. Surge, Blaine, Giovanni, Victory Road and the
  Sevii Islands are missing. Those hang on puzzles, boats and other things that aren't in the map scripts.
- Rounds 5 and 6 are big heaps without an order inside.
- It got one thing plainly wrong: the Poké Flute before the Silph Scope. It only asks what *could* happen.

So: use it to **check** the hand-written notes ("this step needs an item you don't have yet"), and as a
first draft for a new game. The website's own script reader stops at some commands and doesn't report flags
being cleared; that would need a small extension.

## Good enough, and honest

It doesn't have to be the best run possible. "About right" is fine, as long as the guide says how sure it is.

- **The computer can work out:** the level where a team wins, which catch helps most, who can learn an HM,
  who's weak against a leader. Later: TMs, and which detours pay off.
- **Judgement calls:** how much training is still fun, whether a 5% Pokémon is worth the wait, what's
  exciting. The style you picked decides, and your wishes always win from the numbers.

**Choosing a team** goes battle by battle: keep the wishes, let "What should I catch?" fill a gap when a
battle goes badly, and prefer someone who also helps in the next ones. That's a rough method, and good enough.

**Testing the plan**

- Play all 22 battles with the planned team. That's 22,000 battles in about 10 seconds in a browser.
- Use the team *at that moment*. The trial first had this wrong: Pikachu was counted at Route 22, before
  you can catch it. Corrected, level 8 went from "almost always" to 7 in 10.
- Later: whole runs with damage, Potions and experience carried over. See phase 6 of ANALYSIS.md.
- Check the notes with the walking experiment, and with one person who really plays along.

**In plain words:** "almost always", "about 9 in 10", "a coin flip", with a bar beside it. No decimals.
Once per guide: "Played by a simple rule, starting at full health, without Potions. You'll do better."
Moves and double battles that the engine doesn't play yet are named.

## Who writes the sentences?

**Templates.** Sentences with gaps, a few versions of each, chosen by the facts. Always correct, free,
offline, the same every time, and nothing about you leaves your computer. They can get stiff, so
the hand-written notes have to bring the fun.

**A language model** writes more freely, which would help B most. But it also "remembers" Pokémon facts
from other games and gets them wrong, costs money or a strong computer, and sends your team to a
company unless it runs at home. For a free site you host yourself, that can't be a requirement.

**Recommended:** templates. Maybe later an optional switch for people with their own model. It would only
get facts we computed, rewrite one paragraph at a time, and be thrown out when a number or name in
its text isn't in those facts. That check doesn't catch everything, so never let it write directions.

## From page to PDF

| | Good | Bad |
|---|---|---|
| **Print from the browser** | No new dependency, no build step, same page on screen and paper, links stay | You press "Save as PDF"; browsers differ a little |
| **Headless browser on the server** | One click, always the same | Makes the small Docker image much bigger, slow start |
| **Python PDF library** | Small, one click | Design everything twice, layout by hand |

**Recommended: print from the browser.** The trial used the same route, with Chrome doing the printing by command.

**And a reader in the browser?** Yes, as the same page. Make the guide a page in the app, with a
"Save as PDF" button. On screen it can do more: tick off steps, "Show on map", watch the battle move
(`screen.js` does that already), change a wish and see the chapter change. On paper it's a book. One source, two uses.

- **Size:** A4, with US Letter as an option. Put letters on markers, for black and white printers.
- **Weight:** the trial is 0.7 MB for four pages of A and 0.3 MB for four of B. A whole guide would be around 10 to 20 MB.
- **Sharp pictures:** enlarge the pixels four times first, or a PDF reader blurs them. A battle scene
  is then 960 dots wide: about 300 dpi at half a page's width.
- **Time:** drawing the trial's scenes took about 1 second, printing one PDF under 2. For a whole book the
  team search takes longest: 5 to 18 seconds per hard battle now, so a few minutes. Show chapters as they get ready.
- **Contents:** a page with links inside the document. Real page numbers in it need a second pass,
  so use chapter numbers first.
- **Page breaks** are the fiddly part. Give each kind of page a fixed layout, and test the longest names and maps.

## Where it would go in the code

| Part | Place |
|---|---|
| The battle list and notes, once for the whole project | `games/kanto.py`, as proposed in ANALYSIS.md, sent along by the API |
| The plan: team, levels, catches | `frontend/js/guide/plan.js`, using the engine and `catch.js` |
| Scenes on a canvas | `frontend/js/guide/scenes.js`, on top of `screen.js` and the images the server already sends |
| The two books | `walkthrough.js` and `story.js`: the plan goes in, pages come out |
| Look | The colours and frames from the new design, plus a print stylesheet |

The team code in `catch.js` leans on the page's state. ANALYSIS.md wants to move it to the engine side;
the guide needs that too, so it can ask for a team at any point in the game.

## Whose pictures are they?

Common sense, not legal advice:

- The repo stays free of game graphics, game text and finished guides. Sample pages too.
- A guide is made on your computer, from your own ROM, for you. That's how the maps work already.
- **Sharing, publishing or selling a PDF is something else:** it's full of Nintendo's graphics and
  dialogue. Say so next to the button, and don't build a shop or gallery for guides.
- Don't copy text, maps or layout from official guidebooks or fan walkthroughs. Notes are written from
  the game itself.

## What could go wrong

- **One wrong direction** breaks trust in the rest. Fewer steps that are right beat many that aren't.
- **Every guide looks the same.** If wishes only change a table, it isn't personal. The route, the
  detours and the opening should change visibly.
- **"About 9 in 10" and you lose.** It will happen. Give a plan B on every battle page.
- **The engine isn't perfect.** Some win rates still differ from the real game, and it plays you simply.
  Round numbers and one spare level cover most of that.
- **Levels feel like homework.** Until experience is in, the guide can't promise you'll *be* level 10
  after the forest, only that you should be.

## Phases

**Status (December 2026):** phase 1 is in the site: "My battle plan" in the team simulator
(`frontend/js/sim/guide.js`, styled by `frontend/css/guide.css`). It plays every hard battle in story order with
your starter and the Pokémon in your team, trains them to the lowest level that wins 70% of the time, adds a
helper when that saves two levels or more, and opens a booklet to print or save as a PDF. The order follows
the trainers' levels, so a few battles can swap places (the S.S. Anne rival before Misty).

"My story" (`frontend/js/sim/story.js`) tells the same plan as a book: a chapter per battle with the place as
the game shows it, each catch with its spot and the wild battle, three moments of one won battle, and a Hall
of Fame drawn on the game's own summary screen (`backend/gba/data/summary_art.py`, `frontend/js/sim/summary.js`;
FireRed and LeafGreen, other games get plain cards). Its sentences are still fixed text and read the same in
every chapter. With `POKEMAP_WRITER_MODEL` set, a model on Ollama writes each chapter from its facts instead
(`backend/web/writer.py`); the facts are kept in the page as JSON. Each chapter retells the closest of 300 simulated
wins. Tried on an RTX 5070 (12 GB): qwen3:14b writes a whole book in about 2 minutes and reads well, but can
still slip (a trainer's words paraphrased, a moment out of order); qwen2.5:32b doesn't fit and takes 25 minutes.

Each one is worth having on its own.

1. **Your battle plan.** The 22-line list and the battle pages: portrait, words, team, plan, chance per
   level, who to catch and where. One page per battle, printable, no walkthrough yet.
   *Result:* a booklet of about 25 pages that's really yours, with almost no hand-writing.
2. **The illustrated walkthrough, chapter one.** Everything up to Brock, for any starter and any wish,
   with maps, routes and notes. Let someone play along with it.
   *Result:* proof that the notes and the layout work.
3. **All of Kanto.** The other notes, HM planning, contents, the check against the ROM's own order.
   *Result:* option A, complete to the Champion.
4. **The story version.** Choosing moments, the sentences, the darker pages.
   *Result:* option B, from the same plan.
5. **Sharper advice.** TMs, experience, money, Nuzlocke odds and whole runs, as ANALYSIS.md gets there.
6. **More.** The Sevii Islands, the whole Pokédex, then Emerald.

## Questions for you

1. Is phase 1, just the battle pages, a good first version? Or do you want chapter one with maps first?
2. Do you want to write the notes yourself, in your own voice, or get a draft to correct?
3. How strict are wishes: may the guide add a helper like Mankey, or should it only warn you?
4. Paper or screen first? It changes the page size and how much fits on a page.
5. Should the guide give away surprises, like who the last gym leader is?
6. Story version: nicknames and "you", or a hero with a name?
