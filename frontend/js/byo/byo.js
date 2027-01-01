// The static site: bring your own game. The visitor chooses their game files; they stay in this
// browser (IndexedDB), and a Python worker (pyworker.js) reads them with Better Town Map's own readers.
// A service worker (sw.js) hands the page's api/... requests to it. Nothing is uploaded.
"use strict";

const BYO_KINDS = /\.(nds|gba|gbc|gb)$/i;
const BYO_MAX = 512 * 1024 * 1024; // the biggest DS cartridge

// ---------- the files, kept in this browser ----------
function byoDb() {
  return new Promise((ok, fail) => {
    const req = indexedDB.open("pokemap", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("roms", { keyPath: "name" });
    req.onsuccess = () => ok(req.result);
    req.onerror = () => fail(req.error);
  });
}
async function byoStore(mode, run) {
  const db = await byoDb();
  return new Promise((ok, fail) => {
    const tx = db.transaction("roms", mode);
    const out = run(tx.objectStore("roms"));
    tx.oncomplete = () => ok(out && out.result);
    tx.onerror = () => fail(tx.error);
  });
}
const byoFiles = () => byoStore("readonly", (s) => s.getAll()).catch(() => []);
const byoSave = (files) => byoStore("readwrite", (s) => files.forEach((f) => s.put(f)));
// The pictures the service worker kept (sw.js), drawn from the old files.
const byoForgetPictures = () => caches.keys()
  .then((keys) => Promise.all(keys.filter((k) => k.startsWith("pokemap-pictures")).map((k) => caches.delete(k))))
  .catch(() => {});
const byoRemove = (name) => byoStore("readwrite", (s) => s.delete(name));

// ---------- the welcome window: what this is, and choosing your files ----------
function byoWelcome(stored = []) {
  return new Promise((resolve) => {
    const box = document.createElement("div");
    box.id = "byo";
    box.innerHTML = `<div class="state byo-box" role="dialog" aria-labelledby="byo-title">
      <img src="logo.svg" alt="" width="48" height="48">
      <b id="byo-title">Better Town Map</b>
      <p>The whole world of your Pokémon game as one map: every route, cave and building, with its
        wild Pokémon, trainers, items and people.</p>
      <label class="byo-pick"><input type="file" multiple accept=".gb,.gbc,.gba,.nds" hidden>Choose your game file</label>
      <small class="byo-drop">or drop it here</small>
      ${stored.length ? `<div class="byo-list"><small>Your games in this browser</small>${stored.map((f) => `
        <div><span>${esc(f.name)}</span><button type="button" data-remove="${esc(f.name)}" title="Forget this file">Remove</button></div>`).join("")}
        <button type="button" class="byo-go">Open Better Town Map</button></div>` : ""}
      <p class="byo-note"><b>Your file stays on your device.</b> Better Town Map reads it right here in your
        browser and never uploads it. It's kept in this browser for next time; remove it whenever you like.</p>
      <p class="byo-note">Works with the English <b>Red, Blue, Yellow</b> (.gb), <b>Gold, Silver,
        Crystal</b> (.gbc), <b>Ruby, Sapphire, Emerald, FireRed, LeafGreen</b> (.gba), <b>Platinum, HeartGold, SoulSilver,
        Black</b> and <b>White</b> (.nds). Unzip it first if
        it's a .zip. On a phone, your emulator keeps its games in a folder (often "ROMs"): pick it from there.</p>
      <p class="byo-note">Why your own? The games belong to Nintendo, Game Freak and The Pokémon
        Company. Better Town Map contains none of them, so it can only show a game you have.</p>
      <span class="busy" aria-hidden="true"></span>
      <p class="byo-status" aria-live="polite"></p>
    </div>`;
    document.body.appendChild(box);
    const status = box.querySelector(".byo-status");
    const take = async (list) => {
      const files = [...list].filter((f) => BYO_KINDS.test(f.name) && f.size <= BYO_MAX);
      const skipped = [...list].length - files.length;
      if (!files.length) { status.textContent = "That isn't a game file Better Town Map reads: choose a .gb, .gbc, .gba or .nds file."; return; }
      box.firstElementChild.classList.add("working");
      status.textContent = "Keeping your file in this browser…";
      const read = await Promise.all(files.map(async (f) => ({ name: f.name, data: await f.arrayBuffer() })));
      byoForgetPictures(); // pictures drawn from the old files
      try { await byoSave(read); } catch { status.textContent = "This browser won't keep the file (private window?): it works until you close the page."; }
      if (skipped) status.textContent = `${skipped} file${skipped > 1 ? "s" : ""} skipped: not a .gb, .gbc, .gba or .nds game.`;
      resolve({ box, files: [...stored.filter((s) => !read.some((r) => r.name === s.name)), ...read] });
    };
    box.querySelector("input").addEventListener("change", (e) => take(e.target.files));
    box.addEventListener("dragover", (e) => { e.preventDefault(); box.classList.add("dragging"); });
    box.addEventListener("dragleave", () => box.classList.remove("dragging"));
    box.addEventListener("drop", (e) => { e.preventDefault(); box.classList.remove("dragging"); take(e.dataTransfer.files); });
    box.addEventListener("click", async (e) => {
      const rm = e.target.closest("[data-remove]");
      if (rm) {
        await byoRemove(rm.dataset.remove);
        byoForgetPictures();
        stored = stored.filter((f) => f.name !== rm.dataset.remove);
        rm.parentNode.remove();
        if (!stored.length) box.querySelector(".byo-list")?.remove();
      }
      if (e.target.closest(".byo-go")) resolve({ box, files: stored });
    });
  });
}

// ---------- starting: files, the Python worker, the service worker ----------
let byoWorker = null;

// A page the service worker doesn't control yet: a first visit, before the new worker takes over,
// or a hard reload (Ctrl+Shift+R), which loads the page past an active worker that won't claim it
// by itself. Ask it to; should that not happen, a normal reload always comes back controlled.
async function byoClaim() {
  const claimed = new Promise((ok) => navigator.serviceWorker.addEventListener("controllerchange", ok, { once: true }));
  const reg = await navigator.serviceWorker.ready;
  if (navigator.serviceWorker.controller) return;
  reg.active.postMessage("claim");
  const late = new Promise((ok) => setTimeout(() => ok("late"), 4000));
  if ((await Promise.race([claimed, late])) === "late" && !navigator.serviceWorker.controller) {
    location.reload();
    await new Promise(() => {}); // the page is going away
  }
}

async function byoStart() {
  if (!("serviceWorker" in navigator)) {
    showEmpty("This browser can't run Better Town Map", "It needs a browser that supports service workers: a recent Chrome, Edge, Firefox or Safari, outside a private window.");
    return false;
  }
  const sw = navigator.serviceWorker.register("sw.js");
  // The Rust engine (about 1 MB compressed) reads Red to Emerald and the DS games itself; Python (about 10 MB) is
  // only fetched for the games it doesn't read yet.
  const rsWorker = new Worker("js/byo/rsworker.js");
  let files = await byoFiles();
  let box = null;
  if (!files.length) ({ box, files } = await byoWelcome());
  else box = byoLoading();
  const status = box.querySelector(".byo-status");
  status.textContent = `Reading your game${files.length > 1 ? "s" : ""}…`;
  // The service worker must control the page before the map asks for anything.
  await sw;
  if (!navigator.serviceWorker.controller) await byoClaim();
  const added = await new Promise((done) => {
    rsWorker.onmessage = (e) => { if (e.data.type === "added") done(e.data); };
    rsWorker.postMessage({ type: "add", files });
  });
  const rsIds = new Set(added.roms.map((r) => r.id));
  // Python reads what Rust didn't, and the games Rust doesn't answer in full yet (for the rest)
  const complete = new Set(added.roms.filter((r) => added.complete.includes(r.id)).map((r) => r.file));
  const rest = files.filter((f) => !complete.has(f.name));
  let ok = true;
  if (rest.length) {
    byoWorker = new Worker("js/byo/pyworker.js");
    ok = await new Promise((done) => {
      byoWorker.onmessage = (e) => {
        if (e.data.type === "progress") status.textContent = e.data.text;
        if (e.data.type === "ready") done(true);
        if (e.data.type === "error") { box.firstElementChild.classList.remove("working"); status.textContent = `Something went wrong: ${e.data.text}`; done(false); }
      };
      byoWorker.postMessage({ type: "start", files: rest });
    });
  }
  // Each request to the engine that has its game; the game list from both.
  const ask = (worker, msg) => new Promise((done) => {
    const channel = new MessageChannel();
    channel.port1.onmessage = (r) => done(r.data);
    worker.postMessage(msg, [channel.port2]);
  });
  const reply = (toSw, r) => toSw.postMessage(r, [r.body]);
  const json = (obj, status = 200) => ({ status, ctype: "application/json", body: new TextEncoder().encode(JSON.stringify(obj)).buffer });
  navigator.serviceWorker.addEventListener("message", async (e) => {
    if (!e.data || e.data.type !== "api") return;
    const toSw = e.ports[0], first = e.data.path.split("/")[0];
    if (first === "roms") {
      const lists = [ask(rsWorker, e.data), byoWorker && ask(byoWorker, e.data)].filter(Boolean);
      const parsed = (await Promise.all(lists)).map((r) => JSON.parse(new TextDecoder().decode(r.body)));
      // Rust's entry for the games it reads in full, Python's for the rest (read by both: once)
      parsed[0].roms = parsed[0].roms.filter((r) => added.complete.includes(r.id));
      const roms = parsed.flatMap((p) => p.roms).filter((r, i, all) => all.findIndex((o) => o.id === r.id) === i);
      return reply(toSw, json({ roms, errors: parsed.flatMap((p) => p.errors) }));
    }
    if (!rsIds.has(first) && first !== "writer") {
      return byoWorker ? byoWorker.postMessage(e.data, [toSw]) : reply(toSw, json({ error: "unknown rom" }, 404));
    }
    if (first === "writer" && byoWorker) return byoWorker.postMessage(e.data, [toSw]);
    const r = await ask(rsWorker, e.data);
    if (r.status === 501 && byoWorker) return byoWorker.postMessage(e.data, [toSw]);
    reply(toSw, r);
  });
  if (ok) box.remove();
  document.body.classList.add("byo");
  return ok;
}

// A small window while a returning visitor's games load.
function byoLoading() {
  const box = document.createElement("div");
  box.id = "byo";
  box.innerHTML = `<div class="state byo-box working"><img src="logo.svg" alt="" width="48" height="48"><b>Better Town Map</b>
    <span class="busy" aria-hidden="true"></span><p class="byo-status" aria-live="polite">Starting…</p></div>`;
  document.body.appendChild(box);
  return box;
}

// "Your game files": add or remove games, then start again with them.
async function byoManage() {
  const { box } = await byoWelcome(await byoFiles());
  box.firstElementChild.classList.add("working");
  box.querySelector(".byo-status").textContent = "Opening…";
  location.reload();
}
$("#byo-files").addEventListener("click", () => byoManage());
