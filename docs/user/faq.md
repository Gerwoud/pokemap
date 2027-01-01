# Questions and problems

### Where do I get the games?

From your own cartridges. Better Town Map includes no game files and never will. It's a fan project, not
affiliated with or endorsed by Nintendo, Game Freak or The Pokémon Company.

### My game doesn't show up.

Open <http://localhost:8000/api/roms>: games Better Town Map couldn't read are listed under `errors` with
the reason. The usual ones:

- **Not a supported version.** The Game Boy and Game Boy Color games are recognised by their exact file
  (checksum), so a different revision, a hack or a translation isn't known yet. See
  [Supported games](supported-games.md).
- **Wrong extension.** The file must end in `.gb`, `.gbc`, `.gba` or `.nds`, not `.zip`.
- **Wrong folder.** It goes in the `roms` folder next to `backend/` (or where `POKEMAP_ROM_DIR`
  points).

Restart Better Town Map after adding a game: it looks in the folder when it starts.

### A game in another language loads, but the names are missing.

Some tables are found through their English text, so other languages lose most names for now.

### The first start of a DS game takes long.

Without the Rust engine, Better Town Map draws the whole overworld once from the game's 3D models (a minute or
two per game; with the engine it draws what you look at, as you look) and keeps the
pictures in `cache/`. Later starts are quick. Deleting `cache/` makes it draw them again.

### Is my save file uploaded?

No. A save file is read in your browser, on your own computer. The same goes for your pins, your
Pokédex checklist and your Nuzlocke: they're kept in your browser, per game.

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
