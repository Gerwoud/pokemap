# Questions and problems

### Where do I get the games?

From your own cartridges. Better Town Map includes no game files and never will. It's a fan project, not
affiliated with or endorsed by Nintendo, Game Freak or The Pokémon Company.

### My game doesn't show up.

Open <http://localhost:8000/api/roms>: games Better Town Map couldn't read are listed under `errors` with
the reason. The usual ones:

- **Not a supported version.** Of the Game Boy and Game Boy Color games only the English releases in
  [Supported games](supported-games.md) are known: another revision, a translation or a hack that moved
  things around isn't. (Without the Rust engine it has to be the exact original file.)
- **Wrong extension.** The file must end in `.gb`, `.gbc`, `.gba` or `.nds`, not `.zip`.
- **Wrong folder.** It goes in the `roms` folder next to `backend/` (or where `POKEMAP_ROM_DIR`
  points).

Restart Better Town Map after adding a game: it looks in the folder when it starts.

### Does a randomized game work?

Usually. A randomizer writes other numbers in the same places, and Better Town Map reads what's there: the
wild Pokémon, trainers, stats and moves it shows are your copy's. We've tried it with copies changed the
way randomizers do it, not with every randomizer and setting, so something may be off. Hacks that add
maps or rebuild the game often won't work.

### A game in another language loads, but the names are missing.

Some tables are found through their English text, so other languages lose most names for now.

### The first start of a DS game takes long.

Without the Rust engine, Better Town Map draws the whole overworld once from the game's 3D models (a minute or
two per game; with the engine it draws what you look at, as you look) and keeps the
pictures in `cache/`. Later starts are quick. Deleting `cache/` makes it draw them again.

### Does the site track me?

No. It counts visits with Cloudflare's Web Analytics, which uses no cookies and doesn't follow you. Which games
you open and what you do with them never leaves your browser.

### The site used to be at gerwoud.github.io

It moved to [bettertownmap.com](https://bettertownmap.com). The old address sends you on, and your pins,
checklists, teams and saves come along. You choose your game file once more.

### Is my save file uploaded?

No. A save file is read in your browser, on your own computer. The same goes for your pins, your
Pokédex checklist, what you ticked off and your Nuzlocke: they're kept in your browser, per game.

### How do I take my progress to my phone, or keep a copy?

In Show, under More, choose "Save my progress". You get a small file. Put it on the other device, open your game there,
and choose "Load progress". Keep the file as a copy too: clearing your browser's data also clears your progress.

### Can other people use my Better Town Map?

Only on your computer, unless you share it. See
[Show it to someone else](getting-started.md#show-it-to-someone-else).

### The page says something is "not available for this game".

That game doesn't have that kind of data read yet. [Supported games](supported-games.md) says what
each game has.

### Port 8000 is taken.

Start it on another port: `PORT=8080 python backend/server.py`, or change the port mapping in
`docker-compose.yml`.

### Something looks wrong compared to the game.

Please open an issue on GitHub with the game, the place and a screenshot. Most of what Better Town Map shows
is checked against pret's disassemblies of the games, so a difference is worth knowing about.
