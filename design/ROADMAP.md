# A new look for Better Town Map

Open [index.html](index.html) first. This file says why, and how to get there.

To see real maps and sprites in the mockups, copy `js/local.example.js` to `js/local.js`, fill in your game ids and keep the
site running. Without that you see plain drawings.

## What's wrong now

The site has a few very good game-true things: the speech box, the battle screen, the ball you tick when you caught
something, the doors that open. They sit in an interface that could belong to any dashboard:

- **The colours say nothing.** Everything is one dark blue-grey (`#12151c`, `#1b2029`, `#232a35`) with one yellow accent.
  FireRed, Emerald and Platinum look exactly the same.
- **Yellow does everything**: links, headings, buttons, prices, the chosen row, "open" in Nuzlocke, "10%" on the map. So it
  no longer tells you what you can click.
- **Every box is the same box**: a 1px grey line and rounded corners, in many slightly different sizes (3 to 18px), partly
  see-through with a blur. Tooltips are see-through too, so the map shows behind the text.
- **Small grey text.** There are labels of 9, 10, 10.5 and 11px, and small capitals with wide spacing: the standard
  recipe of a generated dashboard.
- **System font, text symbols as icons** (☰ ◧ ✦ ➶ ×), and white zoom buttons that came with the map library.
- **Bright pixel art next to near-black.** The empty space around the map is a black hole, and the eye keeps adjusting.
- **Colour alone** tells you who wins one on one, and red and green are hard to tell apart for some people.
- **Small targets**: the caught ball is 18px, also on a phone.

## Three directions

| | A. Field menu | B. Pokédex | C. Touch screen |
|---|---|---|---|
| Comes from | Windows, Start menu, place signs and speech box of the GBA games | The red device | The bottom screen of the DS games |
| Good | Fits the GBA maps, one colour per game, needs little change to the page | You recognise it at once | Best on phones, most room for the map |
| Less good | Bright by day, so it needs night colours | The casing takes room from the map, and the joke wears off. Every game looks the same | Asks for a new layout and navigation. Dark blue again, and closest to the look you want to leave |

**Recommended: A, Field menu.** You read these windows for hours in the games themselves, so they work for long sessions. Each
game gets its own colour while everything stays in the same place. The user of the site can even pick a window frame, like in the
games' own Options.

It is also the smallest step. The mockup's CSS uses the ids and classes of the real page. I tried it on the running site,
without touching any files: the map, a trainer, the Pokédex, the simulator and the phone sidebar already work with it.

From C, two ideas are worth taking later: tabs in the place panel, and big tabs at the bottom on phones.

## Fonts

- **VT323** (SIL Open Font License) is already in `frontend/vendor/`. It's used for names, titles and speech, from 24px.
- **Body text** uses Trebuchet MS where the system has it (Windows, Mac), and the system font elsewhere, so it looks
  different on Android. To make it the same everywhere, bundle one of these, both under the SIL Open Font License:
  **M PLUS Rounded 1c** (round, close to the DS games) or **Atkinson Hyperlegible** (made to be easy to read). Neither is
  in the mockups.

## Getting it into the site

**Status (December 2026):** direction A is in the site. Steps 1 to 7 are done, and from step 9 the night colours (following the
system until you choose) and the window frame, both under Show > More > Display. Still to do: the rest of step 8 and step 9.

Every step leaves the site working and can go live on its own. Check each one with the list at the end of
[CLAUDE.md](CLAUDE.md).

**1. Colours and frames, nothing visible yet.**
Add `tokens.css` and `icons.css` to `frontend/css/` and load them before `base.css`. Set `data-game` on `<html>` where the game is
chosen (`js/boot.js`), from the game's name. The old variables (`--panel`, `--muted`, `--accent` and so on) stay until step 8.

**2. The shell.** `base.css`, and the shell parts of `phones.css`.
Sidebar, buttons, fields, the Show menu, the place sign, zoom buttons, the hint. Give indoor maps the class `indoors`, so they stay black
(`js/map/world.js`). Until the panels follow, keep a few lines that map the old variables to the new ones, so nothing becomes unreadable.

**3. The place panel and search.** `panels.css`, first half.
Encounter tables, Repel, trainers, items, search results.

**4. Popups.** `tooltips.css`.
Trainers, rival, shops, trades, items. The speech box stays as it is, only the text gets a bit darker. Popups become wider: check
the code that keeps them on screen.

**5. The map.** `map.css`, and small changes in JavaScript, because these colours are set there:
- `js/map/heatmap.js`: the four chance colours, their legend, and the words "and up".
- `js/player/nuzlocke.js`: the state colours, and the word next to the Pokémon on the map.
- `js/panels/dex.js` and `js/panels/place.js`: the blue "still to catch" outline and the yellow one around the chosen place.
Leaflet draws these outlines in SVG, so they can read the colour from `tokens.css` with `getComputedStyle`.

**6. The Pokédex and your save.** `panels.css` second half, `player.css`.
Type labels get their colour as `--c` and a `light` class instead of a fixed background (`typeTag` in `js/panels/dex.js`). Stat bars use the
HP colours instead of a computed one.

**7. The simulator.** `sim.css`.
CSS only, plus "✓ you win it, ✕ they do" in the key under the table (`js/sim/panel.js`). The battle screen itself stays untouched:
it is already the real thing. Do this when the work on the battle engine is finished, because both touch these files.

**8. Clean up.** Remove the old variables and rules nobody uses. Move `CLAUDE.md` from `design/` to `frontend/`.

**9. Extras, each on its own.**
- Night colours, with a switch under Show > Display. Start with what the system prefers.
- Pick your window frame, in the same place. Remember both in the browser.
- Rows in lists that work with the keyboard (now they are `div`s with a click).
- Tabs in the place panel, and big tabs at the bottom on phones.
- One bundled body font.
- The poster export in the new style (`js/player/poster.js` draws its own labels).

## Things to watch

- Frames are drawn outside a box. A parent with `overflow: hidden` cuts them off.
- Rows are 32px instead of about 24px. Text is easier to read, but you see fewer rows at once.
- The sidebar goes from 300 to 320px.
- `:has()` needs a browser from 2023 or newer. The current site already uses it.

## To decide

1. Direction A, B or C, or A with something from the others.
2. Start by day, by night, or with what the system prefers. The site is dark now, so day is the bigger change.
3. A colour per game, or one colour for all of them.
4. Which body font to bundle, or none.
