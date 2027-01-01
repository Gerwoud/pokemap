# Style rules for Better Town Map

These rules apply to `design/` for now. They are meant to govern `frontend/` too, once a direction is
picked. They describe the recommended direction, "Field menu": the windows, place signs and ▶ cursor of
the GBA games, in the colour of the game you're looking at.

Open `index.html` to see it, `components.html` for every piece, `palette.html` for the colours.

## The idea in four pieces

1. **Desk**: a striped surface in the game's colour. Behind the sidebar and in title bars. Never on the map.
2. **Window**: pale paper in a three-line stepped frame. Everything you read is in a window.
3. **Row**: a line in a list, with ▶ in front when you point at it, focus it or have it open.
4. **Speech box**: rounded, pale blue, game font. Only when a person, a sign or the site itself talks to you.

If something new doesn't fit one of these, make it fit before inventing a fifth.

## Where things go

- `css/tokens.css`: all colours, sizes and frames. A new colour goes there, with a comment saying what it's for.
- `css/icons.css`: icons.
- `css/base.css`, `map.css`, `tooltips.css`, `panels.css`, `player.css`, `sim.css`, `phones.css`: the same files and
  the same selectors as `frontend/css/`. Keep them that way, so they can be swapped in.
- `css/mock.css`, `js/mock.js`: only for the mockups. Never use them in the site.
- `directions/`: the two directions that weren't picked. Don't build on them.

## Colour

- Use the role, not the look: `var(--bad)`, never a red of your own. No raw colours outside `tokens.css`, except white
  on a desk and copies of one fixed thing from the games (speech box, ball, weather).
- `<html>` carries `data-game`, `data-time` (`day` or `night`) and optionally `data-frame`. Never write CSS for one game
  in any other file.
- Text: `--ink`. Smaller or less important text: `--ink-2`. Nothing paler than that, and no `opacity` on text.
- `--desk` has white text on it. `--tint` is for the chosen row and group heads. `--inset` is for wells and empty places.
- Good, middling and bad are `--good`, `--mid` and `--bad`, each with a `-bg`. The same three for win rates everywhere:
  70% and up, 40% and up, below.
- Encounter chance is `--odds-1` to `--odds-4`: under 10, 10, 20, 40 and up.
- **Colour never says something alone.** Put a word, number or mark next to it.
- What's drawn on the map (`--odds-*`, `--nuz-*`, `--mark-*`, `--fly`) doesn't change at night, because the map doesn't.

## Text

- `--font-body` for everything you read. `--font-game` (VT323) for names, titles, big numbers and speech, never for
  lists, tables, buttons, help text or anything longer than two short lines.
- Sizes: 12, 14, 16 for body, 24, 32, 48 for the game font (only + − × on buttons are 20). Nothing in between, nothing under 12. The game font is
  never smaller than 24.
- No all-caps, no letter-spacing (the speech box excepted), no centred paragraphs.
- Numbers in columns: `font-variant-numeric: tabular-nums`, right-aligned.

## Shape and space

- `--p` (2px) is one game pixel. Borders, steps and offsets are multiples of it.
- Frames come from `box-shadow: var(--window)` (3 lines) or `var(--line)` (1 line). They lie outside the box: leave 6px
  of room around a window, 2px around a button.
- `--window` is for things that float or stand on a desk. `--line` is for buttons, chips and signs on the map. A window
  inside a window only for the one thing that matters most on that screen (the win rate, the battle).
- Corners are square or stepped. No `border-radius`, except the speech box and the ball.
- No blurred shadows, no gradients that fade, no glass, no glow. Stripes with hard edges are fine.
- Space between things: 4, 8, 12, 16, 24, 32.
- Rows and buttons are `var(--row)` high: 32px, and 44px on touch screens. A small button in a row may be 24px with a
  mouse, and never less than 36px on touch.

## Pieces

| Piece | Do | Don't |
|---|---|---|
| Button | A verb: "Show on map". One filled (`.primary`) per group | Two filled buttons side by side; an icon alone without `aria-label` |
| Popup on the map | A window without a tail, 270 to 350px wide, fully opaque | See-through, or covering what it's about |
| Group head | `.enc-head` or `.dex-sec`: tinted, bar on the left | A new kind of heading |
| List | Whole row is the target, ▶ on hover and focus | Zebra stripes, a box around each row |
| Type label | `.type` with its word, 68px wide, `.light` where `palette.html` uses white text | A coloured dot; white text on yellow |
| HP bar | Green above half, yellow, red below a fifth, and the number | A bar without a number |
| Ball | "Caught" in the Pokédex, and the loading mark | As logo, bullet or decoration |
| Place name | `#title-chip`: a sign in the game font | Breadcrumbs |
| Icon | From `icons.css`, on a 12 by 12 grid, at 12, 24 or 36px | Emoji, symbols from a font, another icon set |
| Sprite | From the user's own game, at whole steps (1×, 2×, 3×), `image-rendering: pixelated` | Smoothed, tilted, stretched |
| Empty, busy, wrong | `.state`: what's going on, then what to do | A bare "Error", or a spinner without words |

## The map comes first

- Nothing covers the map that the user didn't open, except the place sign, the zoom buttons, "Show" and a first-visit hint.
- Around outdoor maps: `--sea` with a faint grid. Around caves and buildings: `--cave`, black as in the games.
- Markers use `--line`, not `--window`.

## Movement

- Short (under 0.3s) or in steps, like the games. No easing springs, no fading in on scroll.
- Everything stops with `prefers-reduced-motion`. The rule is at the end of `base.css`; keep it.
- Nothing moves without being asked to, except water, Pokémon on the map and the red ▼ of the speech box.

## Words

- Short and plain, as if you're helping a friend: "You're not ready for this one yet."
- Say what it does: "Load save file (.sav)", not "Import". No jargon, no exclamation marks except in a greeting.
- Sentence case everywhere. Use the names of the games: Pokémon, Poké Mart, HM, ₽200, Lv 14.
- An error says what happened and what to do next.

## Everyone can use it

- Text has a contrast of at least 4.5, lines and icons that matter at least 3, for every game, day and night.
- Everything works with the keyboard. Focus is a 3px `--focus` ring (white on a desk). Never `outline: none`.
- Buttons are `<button>`, links are `<a>`, fields have a label. A row you can click is a button or link, or has
  `tabindex="0"`, a role and works with Enter.
- Touch targets are 44px where possible. Fields have 16px text on phones, or iPhones zoom in.
- What shows on hover must also show on tap and focus.

## Never

- Put game files in the repo: sprites, tiles, fonts, logos, sounds, text from a ROM, or screenshots that show them.
- Draw or trace the Pokémon logo or official art.
- Load anything from another site: no CDN, no web fonts, no tracking.
- Add a font without its licence next to it, or a licence that doesn't allow bundling.
- Commit `js/local.js`.

## Check your work

1. Look at it at 1440, 820 and 390 pixels wide. No sideways scrolling, except inside a wide table.
2. Look at it for FireRed by day and for one other game by night.
3. Open `palette.html` for that game and time: every row must say "passes". A new pair of colours gets a row there.
4. Go through it with Tab, Enter and Escape. You can always see where you are.
5. Turn on reduced motion in your system. Nothing moves.
6. Look at it in greyscale. You can still tell caught from fainted and win from lose.
7. `grep -nE "#[0-9a-f]{3,6}" css/*.css` shows no new colours outside `tokens.css`.
8. Stop the site (or empty `js/local.js`) and open a mockup: it still makes sense with the plain drawings.
