# Getting started

Better Town Map runs on your own computer and reads the Pokémon games you put in a folder. Nothing is
uploaded anywhere.

## What you need

- Your own Pokémon game files (ROMs). **None come with Better Town Map.** See
  [Supported games](supported-games.md) for which ones work.
- Either [Docker](https://docs.docker.com/get-docker/), or Python 3.10 or newer.

## Run it with Docker (easiest)

1. Download Better Town Map (`git clone https://github.com/Gerwoud/pokemap`, or the ZIP from GitHub).
2. Make a folder called `roms` inside it and put your game files there (`.gb`, `.gbc`, `.gba`, `.nds`).
3. In that folder, run:

   ```
   docker compose up -d --build
   ```

4. Open <http://localhost:8000>.

The image builds Better Town Map's Rust engine too (the first build takes a few minutes longer), which
reads Red to Emerald and the DS games and plays the Game Boy games' music.

The `roms` folder is only read, never copied into the image. To update after downloading a new
version, run the same command again.

Without Compose:

```
docker build -t pokemap .
docker run -d -p 8000:8000 -v "$(pwd)/roms:/app/roms:ro" pokemap
```

## Run it with Python

1. Install the two dependencies: `pip install -r requirements.txt`
2. Make a `roms` folder next to `backend/` and put your game files in it.
3. Recommended: with [Rust](https://rustup.rs) installed, run `cargo build --release` in
   `pokemap-rs/`. The server then reads Red to Emerald and the DS games with Better Town Map's Rust engine
   (a few times faster, and with the Game Boy games' music). Without it Python reads every game, but
   Black 2 and White 2 then don't work, Black and White have only their maps and wild Pokémon, and some gifts and the names of DS
   buildings are missing.
4. Start it: `python backend/server.py` (on Windows you can double-click `start.bat`).
5. Open <http://localhost:8000>.

## The first start

Games load in a few seconds. With the Rust engine, DS games draw their maps as you look at them.
Without it, Python draws a DS game's whole overworld once on the first start (a minute or two per
game) and keeps it in `cache/`; after that they start at once.

Games Better Town Map can't read are skipped. The page lists them, and so does `/api/roms`.

## Settings

Set these as environment variables (in Docker, under `environment:` in `docker-compose.yml`):

| Setting | Default | What it does |
|---|---|---|
| `PORT` | `8000` | The port the page is served on |
| `POKEMAP_HOST` | `127.0.0.1` | Who can reach it: only this computer. Docker uses `0.0.0.0` inside the container. |
| `POKEMAP_ROM_DIR` | `./roms` | Where your games are |
| `POKEMAP_ANIMATE` | `1` | `0` turns the moving water and flowers off |
| `POKEMAP_ENGINE` | (Rust when built) | `python` reads every game with Python, even when the Rust engine is built |
| `POKEMAP_WRITER_MODEL` | (off) | A language model to write the story book, see below |
| `POKEMAP_WRITER_URL` | `http://127.0.0.1:11434` | Where that model runs |

### The story book's writer (optional)

"My story" in the team simulator can have its chapters written by a language model running on your
own computer with [Ollama](https://ollama.com). Set `POKEMAP_WRITER_MODEL` (for example
`qwen3:14b`, which needs about 10 GB of graphics memory). If Ollama isn't on this computer's port
11434, set `POKEMAP_WRITER_URL` too (from Docker: `http://host.docker.internal:11434`). The model
only gets the facts of each chapter. Without it, the book uses fixed sentences.

## Show it to someone else

Better Town Map only listens on your own computer. To share it for a while, run a free
[Cloudflare quick tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/do-more-with-tunnels/trycloudflare/)
next to it, no account needed:

```
cloudflared tunnel --url http://localhost:8000
```

It prints a `https://….trycloudflare.com` link that works until you stop it. Anyone with the link
can see the page while it runs.

Next: [Using Better Town Map](using-pokemap.md).
