// Records demos/tour.mp4: a tour of FireRed, Crystal, Red and Emerald (those ROMs in roms/).
// Needs Chrome and ffmpeg. Run:
//   npm install puppeteer-core@22
//   (cd backend && python3 server.py 8123) &
//   node demos/record_tour.js tour.webm
//   ffmpeg -i tour.webm -vf fps=30,format=yuv420p -c:v libx264 -crf 26 -movflags +faststart demos/tour.mp4
// The README's preview, demos/tour.gif, is five highlights of it at 1.5x speed, 640 px, 10 fps:
//   ffmpeg -i demos/tour.mp4 -filter_complex "[0:v]trim=0:12,setpts=PTS-STARTPTS[a];[0:v]trim=18:24,setpts=PTS-STARTPTS[b];
//     [0:v]trim=32:38,setpts=PTS-STARTPTS[c];[0:v]trim=42:50,setpts=PTS-STARTPTS[d];[0:v]trim=68:74,setpts=PTS-STARTPTS[e];
//     [a][b][c][d][e]concat=n=5:v=1:a=0,setpts=PTS/1.5,fps=10,scale=640:-1:flags=lanczos,split[x][y];
//     [x]palettegen=max_colors=96:stats_mode=diff[p];[y][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle"
//     -loop 0 demos/tour.gif

const puppeteer = require("puppeteer-core");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const out = process.argv[2];
(async () => {
  const b = await puppeteer.launch({ executablePath: "/usr/bin/google-chrome", headless: "new", args: ["--no-sandbox", "--window-size=1280,720"] });
  const p = await b.newPage();
  await p.setViewport({ width: 1280, height: 720, deviceScaleFactor: 1 });
  p.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  await p.goto("http://localhost:8123/", { waitUntil: "networkidle2", timeout: 120000 });
  await p.evaluate(() => { localStorage.setItem("pokemap-hint", "seen"); });
  const mouse = { x: 640, y: 360 };
  const glide = async (x, y, steps = 30) => { await p.mouse.move(x, y, { steps }); mouse.x = x; mouse.y = y; };
  const settle = () => p.evaluate(() => new Promise((r) => setTimeout(r, 400)));
  const pickGame = async (frag) => {
    const id = await p.evaluate((f) => [...document.querySelectorAll("#rom-select option")].find((o) => o.value.includes(f)).value, frag);
    await p.select("#rom-select", id);
    await wait(3500);
    await p.evaluate(() => { document.body.classList.remove("layers-open"); const h = document.querySelector("#hint"); if (h) h.hidden = true; });
  };
  // centre on a special Pokémon, from the API
  const goEvent = (species, zoom) => p.evaluate(async (species, zoom) => {
    const ev = await (await fetch(`/api/${state.rom.id}/events`)).json();
    for (const [key, list] of Object.entries(ev.maps)) for (const e of list) {
      if (!(e.mons || []).some((m) => m.species === species)) continue;
      const w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === key));
      if (!state.world || state.world.id !== w.id) await openWorld(w.id, {});
      const m = state.world.maps.find((x) => x.key === key);
      map.flyTo(ll((m.x + e.x + 0.5) * 16 - 80, (m.y + e.y + 0.5) * 16), zoom, { duration: 2.2 });
      return key;
    }
  }, species, zoom);
  const go = (world, mapName, zoom, dx, dy, fly = true) => p.evaluate(async (world, mapName, zoom, dx, dy, fly) => {
    const w = state.rom.worlds.find((x) => x.maps.some((mm) => mm.name === mapName) && (x.name === world || !world))
      || state.rom.worlds.find((x) => x.maps.some((mm) => mm.name === mapName)) || state.rom.worlds[0];
    if (!state.world || state.world.id !== w.id) await openWorld(w.id, {});
    const m = state.world.maps.find((x) => x.name === mapName) || state.world.maps[0];
    const px = (m.x + (dx ?? m.w / 2)) * 16, py = (m.y + (dy ?? m.h / 2)) * 16;
    if (fly) map.flyTo(ll(px, py), zoom, { duration: 2.2 }); else map.setView(ll(px, py), zoom);
    return m.key;
  }, world, mapName, zoom, dx, dy, fly);
  // the visible element matching sel nearest the middle of the map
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
  const hover = async (sel, hold = 2600) => {
    const t = await nearest(sel);
    if (!t) { console.log("nothing for", sel); return false; }
    await glide(t.x, t.y, 35); await wait(hold); return true;
  };
  const away = () => glide(1240, 690, 20);

  // FireRed: Kanto, then Nugget Bridge (set up before recording starts)
  await pickGame("fire-red");
  await go("Kanto", "Viridian City", -2, null, null, false); await wait(2500);
  const rec = await p.screencast({ path: out });
  await wait(1200);
  await go("Kanto", "Route 24", 1, 11, 22); await wait(2800);
  await hover(".npc:not(.event):not(.obstacle)", 3400);
  await hover(".spawn.land", 2400);
  const key = await p.evaluate(() => (state.world.maps.find((m) => m.name === "Route 24") || state.world.maps[0]).key);
  await p.evaluate((k) => selectMap(k), key); await away(); await wait(2600);
  await p.evaluate(() => openDex(25)); await wait(2400);
  await p.evaluate(() => document.querySelector(".shiny-btn")?.click()); await wait(1800);
  await p.evaluate(() => document.querySelector("#dex-close, .dex-close, [data-close]")?.click());
  // Crystal: moving water, a swarm, what a special Pokémon waits for
  await pickGame("crystal");
  await goEvent(185, 1); await wait(2800);
  await hover(".npc.event", 3400);
  await go("Johto", "Route 35", 1, 9, 16); await wait(2400);
  const r35 = await p.evaluate(() => state.world.maps.find((m) => m.name === "Route 35").key);
  await p.evaluate((k) => selectMap(k), r35); await away(); await wait(1200);
  await p.evaluate(() => document.querySelector(".enc-note")?.closest(".enc-method")?.scrollIntoView({ behavior: "smooth", block: "center" }));
  await wait(2600);
  await go("Johto", "Olivine City", 1, 10, 26); await wait(3000);
  // Red: Pallet Town and Route 1, in Super Game Boy colours
  await pickGame("red-version");
  await go("Kanto", "Route 1", 1, 10, 20); await wait(2600);
  await hover(".npc:not(.event):not(.obstacle)", 2600);
  // Emerald: Sootopolis, and diving
  await pickGame("emerald");
  await go("Sootopolis City", "Sootopolis City", 0, 30, 40); await wait(2600);
  await hover(".dive-spot", 2400);
  await go("Hoenn", "Route 119", 0, 20, 40); await wait(3200);
  await rec.stop();
  await b.close();
})();
