// The static site: bring your own game. The visitor chooses their game files; they stay in this
// browser (IndexedDB), and a worker (rsworker.js) reads them with Better Town Map's Rust engine.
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

// ---------- a file the engine doesn't read: why ----------
let byoUnread = new Map(); // file name -> why, for the files it didn't take

const HALTED = "Reading this file stopped halfway. It may be damaged, or this device has too little memory free: close other tabs and try again.";

// What the cartridge calls itself says what it is: a game we know in another version, or another game.
function byoWhyNot(f) {
  const head = new Uint8Array(f.data, 0, Math.min(f.data.byteLength, 0x200));
  const text = (from, to) => String.fromCharCode(...head.slice(from, to));
  const kind = f.name.split(".").pop().toLowerCase();
  const code = kind === "nds" ? text(0x0C, 0x10) : text(0xAC, 0xB0);
  if (kind === "nds" && /^(CPU|IPK|IPG|IR[ABDE])/.test(code) && !/^(CPU|IPK|IPG)E|^IR[ABDE]O/.test(code)) {
    return "This is a version in another language. Better Town Map only reads the English DS games.";
  }
  if (kind === "nds" ? /^(CPU|IPK|IPG|IR[ABDE])/.test(code) : kind === "gba" && /^(BPR|BPG|BPE|AXV|AXP)/.test(code)) {
    return "This looks like the right game, but the file seems damaged or incomplete, or changed too much to read.";
  }
  if (/^gbc?$/.test(kind) && /^POKEMON|^PM_CRYSTAL/.test(text(0x134, 0x144))) {
    return "This copy is translated, another release, or changed too much to read. Better Town Map reads the English Game Boy games listed below, and most randomized copies of them.";
  }
  return "This isn't one of the games Better Town Map reads. They're listed below.";
}

// ---------- the welcome window: what this is, and choosing your files ----------
// `open`: a game is on the map behind it, so the window can be closed again (it answers null).
function byoWelcome(stored = [], open = false, moved = "") {
  return new Promise((resolve) => {
    const box = document.createElement("div");
    box.id = "byo";
    box.innerHTML = `<div class="state byo-box" role="dialog" aria-labelledby="byo-title">
      ${open ? '<button type="button" class="byo-close" aria-label="Close" title="Close">×</button>' : ""}
      <img src="logo.svg" alt="" width="48" height="48">
      <b id="byo-title">Better Town Map</b>
      <p>The whole world of your Pokémon game as one map: every route, cave and building, with its
        wild Pokémon, trainers, items and people.</p>
      ${moved ? `<p class="byo-moved"><b>You're at our new address.</b> ${moved === "came" ? "Your pins, checklists, teams and saves came along. " : ""}Choose your game file once more: that stays behind.</p>` : ""}
      <label class="byo-pick"><input type="file" multiple accept=".gb,.gbc,.gba,.nds" hidden>Choose your game file</label>
      <small class="byo-drop">or drop it here</small>
      ${stored.length ? "" : `<small><a href="${VIDEO_URL}" target="_blank" rel="noopener">See it first in a 20-second video</a> (on GitHub)</small>`}
      ${stored.length ? `<div class="byo-list"><small>Your games in this browser</small>${stored.map((f) => `
        <div><span>${esc(f.name)}</span><button type="button" data-remove="${esc(f.name)}" title="Forget this file">Remove</button>
          ${byoUnread.has(f.name) ? `<small class="byo-why" role="alert"><b>Can't read this file.</b> ${esc(byoUnread.get(f.name))}</small>` : ""}</div>`).join("")}
        ${stored.every((f) => byoUnread.has(f.name)) ? "" : `<button type="button" class="byo-go">${open ? "Back to the map" : "Open Better Town Map"}</button>`}</div>` : ""}
      <p class="byo-note"><b>Your file stays on your device.</b> Better Town Map reads it right here in your
        browser and never uploads it. It's kept in this browser for next time; remove it whenever you like.
        We count visits, without cookies, and nothing about you or your games.</p>
      <p class="byo-note">Works with the English <b>Red, Blue, Yellow</b> (.gb), <b>Gold, Silver,
        Crystal</b> (.gbc), <b>Ruby, Sapphire, Emerald, FireRed, LeafGreen</b> (.gba), <b>Platinum, HeartGold, SoulSilver,
        Black, White, Black 2</b> and <b>White 2</b> (.nds). Unzip it first if
        it's a .zip. On a phone, your emulator keeps its games in a folder (often "ROMs"): pick it from there.</p>
      <p class="byo-note">A free, unofficial fan project, not made or endorsed by Nintendo, Game Freak, Creatures or
        The Pokémon Company, who own Pokémon and its games. Better Town Map contains none of the games, which is
        why it asks for your own copy, and it can't help you find one.</p>
      <p class="byo-note">Something wrong or missing? <a href="${REPORT_URL}" target="_blank" rel="noopener">Report a problem</a>
        on GitHub. Describe it in words: please never attach a game file.</p>
      <span class="busy" aria-hidden="true"></span>
      <p class="byo-status" aria-live="polite"></p>
    </div>`;
    document.body.appendChild(box);
    const status = box.querySelector(".byo-status");
    let changed = false; // a file was removed: the map behind may show that game
    const close = () => {
      document.removeEventListener("keydown", onKey);
      if (changed) { resolve({ box, files: stored }); return; }
      box.remove();
      resolve(null);
    };
    const onKey = (e) => { if (e.key === "Escape") close(); };
    if (open) {
      document.addEventListener("keydown", onKey);
      box.querySelector(".byo-close").focus();
    }
    const take = async (list) => {
      const files = [...list].filter((f) => BYO_KINDS.test(f.name) && f.size <= BYO_MAX);
      const skipped = [...list].length - files.length;
      if (!files.length) { status.textContent = "That isn't a game file Better Town Map reads: choose a .gb, .gbc, .gba or .nds file."; return; }
      box.firstElementChild.classList.add("working");
      status.textContent = "Keeping your file in this browser…";
      let read;
      try { read = await Promise.all(files.map(async (f) => ({ name: f.name, data: await f.arrayBuffer() }))); } catch {
        box.firstElementChild.classList.remove("working");
        status.textContent = "This device couldn't open that file. If it's in a cloud folder, download it first, then choose it again.";
        return;
      }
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
        changed = true;
        rm.parentNode.remove();
        if (stored.every((f) => byoUnread.has(f.name))) box.querySelector(".byo-go")?.remove();
        if (!stored.length) box.querySelector(".byo-list")?.remove();
      }
      if (open && e.target.closest(".byo-close, .byo-go")) close();
      else if (e.target.closest(".byo-go")) resolve({ box, files: stored });
    });
  });
}

// ---------- starting: files, the engine's worker, the service worker ----------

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
  const moved = await window.POKEMAP_MOVED; // never answers at the old address: the page is going away (moved.js)
  if (!("serviceWorker" in navigator)) {
    showEmpty("This browser can't run Better Town Map", "It needs a browser that supports service workers: a recent Chrome, Edge, Firefox or Safari, outside a private window.");
    return false;
  }
  const sw = navigator.serviceWorker.register("sw.js");
  const engine = new Worker(`js/byo/rsworker.js${window.POKEMAP_VERSION}`); // about 1 MB compressed
  const noEngine = new Promise((ok) => { engine.onerror = () => ok({ started: false }); }); // its own file didn't load
  let files = await byoFiles();
  let box = null;
  if (!files.length) ({ box, files } = await byoWelcome([], false, moved));
  else box = byoLoading();
  for (;;) {
    box.querySelector(".byo-status").textContent = `Reading your game${files.length > 1 ? "s" : ""}…`;
    const added = await Promise.race([noEngine, new Promise((done) => {
      engine.onmessage = (e) => done(e.data);
      engine.postMessage({ type: "add", files });
    })]);
    if (!added.started) {
      box.remove();
      if (added.stopped) engineStopped();
      else showEmpty("Better Town Map couldn't start", "A part of the site didn't load, or this browser is too old for it. Check your connection and reload the page, or try a recent Chrome, Edge, Firefox or Safari.", true);
      return false;
    }
    byoUnread = new Map(files.filter((f) => !added.taken.includes(f.name)).map((f) => [f.name, added.halted.includes(f.name) ? HALTED : byoWhyNot(f)]));
    if (added.taken.length) break;
    // Nothing to show: say why, and let them choose another file
    box.remove();
    ({ box, files } = await byoWelcome(files));
  }
  engine.onmessage = (e) => { if (e.data.stopped) engineStopped(); };
  // The service worker must control the page before the map asks for anything.
  await sw;
  if (!navigator.serviceWorker.controller) await byoClaim();
  navigator.serviceWorker.addEventListener("message", (e) => {
    if (e.data && e.data.type === "api") engine.postMessage(e.data, [e.ports[0]]);
  });
  box.remove();
  document.body.classList.add("byo");
  if (byoUnread.size) $("#byo-files").textContent += ` (${byoUnread.size} can't be read)`; // the window says why
  return true;
}

// The engine can't go on, even after starting afresh.
function engineStopped() {
  pageBroken = true; // what goes wrong after this comes from this
  $("#problem")?.remove();
  showEmpty("The map stopped", "Your browser probably ran out of memory: DS games need a lot of it. Close other tabs and reload the page, or open it on a computer. Your games, pins and saves are kept.", true);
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
  const chosen = await byoWelcome(await byoFiles(), true);
  if (!chosen) return; // closed without changing anything
  const { box } = chosen;
  box.firstElementChild.classList.add("working");
  box.querySelector(".byo-status").textContent = "Opening…";
  location.reload();
}
$("#byo-files").addEventListener("click", () => byoManage());
