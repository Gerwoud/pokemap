// Records a demo of Better Town Map frame by frame, so it plays smoothly however long a frame takes to draw:
// the camera moves a fixed step, every tile finishes loading, the moving tiles step on a virtual
// clock, then the frame is saved. Needs Chrome, ffmpeg and puppeteer-core:
//
//   npm install puppeteer-core@22
//   (cd backend && python3 server.py 8123) &
//   node demos/record.js firered          # or any other scene: writes demos/<name>.mp4 and .gif
//
// The ROMs the scenes use must be in roms/. Scenes are at the bottom of this file.
const fs = require("fs");
const os = require("os");
const path = require("path");
const { execFileSync } = require("child_process");
const puppeteer = require("puppeteer-core");

const FPS = 30;
const W = 1280, H = 720;
const name = process.argv[2] || "firered";
const outDir = path.join(__dirname);
const frames = fs.mkdtempSync(path.join(os.tmpdir(), `pokemap-${name}-`));

(async () => {
  const browser = await puppeteer.launch({ executablePath: "/usr/bin/google-chrome", headless: "new", args: ["--no-sandbox"] });
  const p = await browser.newPage();
  await p.setViewport({ width: W, height: H, deviceScaleFactor: 1 });
  p.on("pageerror", (e) => console.log("page error:", e.message));
  await p.goto("http://localhost:8123/", { waitUntil: "networkidle2", timeout: 120000 });
  await p.evaluate(() => { try { localStorage.setItem("pokemap-hint", "seen"); } catch {} });
  // the page snaps zoom to half levels (right for a mouse wheel); a smooth zoom needs every level between
  await p.evaluate(() => { map.options.zoomSnap = 0; });

  let n = 0, t = 0;               // frames written, virtual seconds
  let mouse = { x: W - 40, y: H - 40 };
  const ease = (k) => (k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2);

  // every tile layer done loading, and the moving tiles on the frame for virtual time t
  const settle = () => p.evaluate(async (t) => {
    const layers = Object.values(map._layers).filter((l) => l instanceof L.GridLayer);
    for (let i = 0; i < 60 && !layers.every((l) => l._noTilesToLoad()); i++) await new Promise((r) => setTimeout(r, 50));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    if (typeof animTiles !== "undefined" && state.world) {
      clearInterval(animTimer);
      animStep = Math.floor(t * 1000 / (state.world.animStepMs || 267));
      for (const c of animTiles) drawTileFrame(c);
    }
  }, t);
  const shot = async () => {
    await settle();
    await p.screenshot({ path: path.join(frames, `${String(n).padStart(5, "0")}.png`) });
    n++; t += 1 / FPS;
  };
  const hold = async (sec) => { for (let i = 0; i < Math.round(sec * FPS); i++) await shot(); };
  const tidy = () => p.evaluate(() => {
    document.body.classList.remove("layers-open");
    const h = document.querySelector("#hint"); if (h) h.hidden = true;
  });
  const pickGame = async (frag) => {
    const id = await p.evaluate((f) => [...document.querySelectorAll("#rom-select option")].find((o) => o.value.includes(f)).value, frag);
    await p.select("#rom-select", id);
    await new Promise((r) => setTimeout(r, 3500));
    await p.evaluate(() => { map._fadeAnimated = false; }); // tiles fade in by the real clock, which runs on between frames
    await tidy();
  };
  // the world holding a map, and a point in it (steps from the map's corner) in world pixels
  const where = (mapName, dx, dy) => p.evaluate(async (mapName, dx, dy) => {
    const w = state.rom.worlds.find((x) => x.maps.some((m) => m.name === mapName)) || state.rom.worlds[0];
    const changed = !state.world || state.world.id !== w.id;
    if (changed) await openWorld(w.id, {});
    const m = state.world.maps.find((x) => x.name === mapName) || state.world.maps[0];
    return { key: m.key, changed, x: (m.x + (dx ?? m.w / 2)) * 16, y: (m.y + (dy ?? m.h / 2)) * 16 };
  }, mapName, dx, dy);
  const jump = async (mapName, zoom, dx, dy) => {
    const at = await where(mapName, dx, dy);
    await p.evaluate((at, zoom) => map.setView(ll(at.x, at.y), zoom, { animate: false }), at, zoom);
    return at;
  };
  // fly the camera: zoom out a little on the way, like Leaflet's flyTo, one step a frame
  const fly = async (mapName, zoom, dx, dy, sec = 2.4) => {
    const at = await where(mapName, dx, dy);
    if (at.changed) {  // another area: cut to it, there's no flying between worlds
      await p.evaluate((at, zoom) => map.setView(ll(at.x, at.y), zoom, { animate: false }), at, zoom);
      await hold(sec / 2);
      return at;
    }
    const from = await p.evaluate(() => { const c = map.getCenter(); return { x: c.lng, y: -c.lat, z: map.getZoom() }; });
    const steps = Math.round(sec * FPS), dip = Math.min(1.5, Math.hypot(at.x - from.x, at.y - from.y) / 2000);
    for (let i = 1; i <= steps; i++) {
      const k = ease(i / steps);
      const z = from.z + (zoom - from.z) * k - dip * Math.sin(Math.PI * k);
      await p.evaluate((x, y, z) => map.setView(ll(x, y), z, { animate: false }), from.x + (at.x - from.x) * k, from.y + (at.y - from.y) * k, z);
      await shot();
    }
    return at;
  };
  const glide = async (x, y, sec = 0.9) => {
    const steps = Math.round(sec * FPS), a = { ...mouse };
    for (let i = 1; i <= steps; i++) {
      const k = ease(i / steps);
      await p.mouse.move(a.x + (x - a.x) * k, a.y + (y - a.y) * k);
      await shot();
    }
    mouse = { x, y };
  };
  // the visible marker matching sel nearest the middle of the map
  const nearest = (sel) => p.evaluate((sel) => {
    const box = document.querySelector("#map").getBoundingClientRect();
    const cx = box.left + box.width * 0.55, cy = box.top + box.height / 2;
    let best = null;
    for (const el of document.querySelectorAll(sel)) {
      const r = (el.firstElementChild || el).getBoundingClientRect();
      if (!r.width || r.left < box.left + 40 || r.right > box.right - 40 || r.top < box.top + 120 || r.bottom > box.bottom - 40) continue;
      const x = r.left + r.width / 2, y = r.top + r.height / 2, d = (x - cx) ** 2 + (y - cy) ** 2;
      if (!best || d < best.d) best = { x, y, d };
    }
    return best;
  }, sel);
  const hover = async (sel, sec = 2.6) => {
    const at = await nearest(sel);
    if (!at) { console.log("nothing to hover for", sel); return; }
    await glide(at.x, at.y); await hold(sec);
  };
  const away = () => glide(W - 30, H - 30, 0.6);
  // glide to a button and click it, as a person would
  const click = async (sel, sec = 1.6) => {
    const at = await p.evaluate((sel) => {
      const el = document.querySelector(sel); if (!el) return null;
      const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }, sel);
    if (!at) { console.log("nothing to click for", sel); return; }
    await glide(at.x, at.y, 0.8); await p.mouse.click(at.x, at.y); await hold(sec);
  };
  const panel = async (key, sec = 2.4) => { await p.evaluate((k) => selectMap(k), key); await away(); await hold(sec); };
  // centre on a special Pokémon, from the API
  const event = async (species, zoom, sec = 2.4) => {
    const found = await p.evaluate(async (species) => {
      const ev = await (await fetch(`/api/${state.rom.id}/events`)).json();
      for (const [key, list] of Object.entries(ev.maps)) for (const e of list)
        if ((e.mons || []).some((m) => m.species === species)) {
          const w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === key));
          return { key, name: w.maps.find((m) => m.key === key).name, x: e.x, y: e.y };
        }
    }, species);
    if (found) await fly(found.name, zoom, found.x + 4, found.y + 0.5, sec);
    return found;
  };
  const js = (fn, ...args) => p.evaluate(fn, ...args);
  const api = { pickGame, jump, fly, hold, hover, glide, away, click, panel, event, js };

  await SCENES[name](api);
  await browser.close();

  const mp4 = path.join(outDir, `${name}.mp4`), gif = path.join(outDir, `${name}.gif`);
  execFileSync("ffmpeg", ["-v", "error", "-y", "-framerate", String(FPS), "-i", path.join(frames, "%05d.png"),
    "-c:v", "libx264", "-preset", "slow", "-crf", "24", "-pix_fmt", "yuv420p", "-movflags", "+faststart", mp4]);
  execFileSync("ffmpeg", ["-v", "error", "-y", "-i", mp4, "-filter_complex",
    "fps=12,scale=560:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
    "-loop", "0", gif]);
  fs.rmSync(frames, { recursive: true });
  console.log(`${n} frames, ${(n / FPS).toFixed(1)} s -> ${mp4}, ${gif}`);
})();

// ----- the scenes -----
const SCENES = {
  async firered({ pickGame, jump, fly, hold, hover, panel, click, js }) {
    await pickGame("fire-red");
    await jump("Viridian City", -2);
    await hold(1.2);
    const bridge = await fly("Route 24", 1, 11, 22, 2.8);
    await hold(0.6);
    await hover(".npc:not(.event):not(.obstacle)", 3);
    await hover(".spawn.land", 2.2);
    await panel(bridge.key, 2.4);
    await js(() => openDex(25)); await hold(2.6);
    await click(".shiny-btn", 1.8);
  },
  async red({ pickGame, jump, fly, hold, hover, event }) {
    await pickGame("red-version");
    await jump("Pallet Town", -1);
    await hold(1.2);
    await fly("Route 1", 1, 10, 22, 2.4);
    await hover(".npc:not(.event):not(.obstacle)", 2.6);
    await event(1, 1, 2.4);            // the starters in Oak's Lab
    await hover(".npc.event", 2.8);
  },
  async crystal({ pickGame, jump, fly, hold, hover, panel, event, js }) {
    await pickGame("crystal");
    await jump("New Bark Town", -1);
    await hold(1.2);
    await fly("Olivine City", 1, 10, 26, 4.4);
    await hold(1.6);
    await event(185, 1, 2.6);          // Sudowoodo, and what it waits for
    await hover(".npc.event", 3);
    const r35 = await fly("Route 35", 1, 9, 16, 1.8);
    await panel(r35.key, 1);
    await js(() => document.querySelector(".enc-note")?.closest(".enc-method")?.scrollIntoView({ block: "center" }));
    await hold(2.6);
  },
  async emerald({ pickGame, jump, fly, hold, hover }) {
    await pickGame("emerald");
    await jump("Lilycove City", -1);
    await hold(1.2);
    await fly("Route 113", 0, 30, 8, 2.6);
    await hold(1.8);
    await fly("Sootopolis City", 0, 30, 40, 2.6);
    await hover(".dive-spot", 2.6);
  },
  async platinum({ pickGame, jump, fly, hold, hover, panel }) {
    await pickGame("platinum");
    await jump("Jubilife City", -2);
    await hold(1.2);
    await fly("Twinleaf Town", 1, 16, 18, 3);
    await hold(0.8);
    await hover(".npc.person", 3.4);   // what people say
    const r = await fly("Route 203", 1, 30, 14, 3);
    await hover(".npc:not(.event):not(.obstacle):not(.person)", 2.8); // a trainer
    await panel(r.key, 2.4);
  },
  // HeartGold and SoulSilver: the same places, each with its own starter's page
  async johto({ pickGame, jump, fly, hold, hover, click, js }, game, starter) {
    await pickGame(game);
    await jump("New Bark Town", -2);
    await hold(1.2);
    await fly("New Bark Town", 1, 16, 16, 2);
    await hover(".npc.person", 3.4);
    await fly("Ecruteak City", 0, 32, 32, 4);
    await hold(1.6);
    await js((sp) => openDex(sp), starter); await hold(3);
    await click(".shiny-btn", 1.8);
  },
  heartgold: (api) => SCENES.johto(api, "heartgold", 155), // Cyndaquil
  soulsilver: (api) => SCENES.johto(api, "soulsilver", 158), // Totodile
  async unova({ pickGame, jump, fly, hold, hover, click, js }, game, legendary) {
    await pickGame(game);
    await jump("Castelia City", -2);
    await hold(1.2);
    await fly("Nuvema Town", 0, 16, 16, 3);
    await hover(".npc.person", 3);
    const r = await fly("Route 3", 0, 30, 20, 3);
    await hover(".npc:not(.event):not(.obstacle):not(.person)", 2.8);
    await js((key) => selectMap(key), r.key); await hold(2);
    await js((sp) => openDex(sp), legendary); await hold(3);
    await click(".shiny-btn", 1.8);
  },
  black: (api) => SCENES.unova(api, "black", 643), // Reshiram
  white: (api) => SCENES.unova(api, "white", 644), // Zekrom
  async leafgreen({ pickGame, jump, fly, hold, hover, event, js }) {
    await pickGame("leaf");
    await jump("Pallet Town", -1);
    await hold(1.2);
    await fly("Cerulean City", 0, 24, 20, 3);
    await hover(".npc.person", 3);
    await event(150, 0, 2.6);          // Mewtwo in Cerulean Cave
    await js(() => openDex(150)); await hold(3);
  },
};
