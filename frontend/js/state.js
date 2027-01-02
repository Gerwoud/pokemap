// What the page knows, and small helpers every other file uses.
"use strict";

// World pixel (px, py) <-> Leaflet LatLng in CRS.Simple: zoom 0 means 1 unit = 1 pixel.
const ll = (px, py) => L.latLng(-py, px);
const MT = 16; // metatile size in pixels

const $ = (sel) => document.querySelector(sel);
// A colour from css/tokens.css, for what Leaflet draws itself: tok("odds-1") -> "#ffd0ee".
const tok = (name) => getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

// The project's form for problems (.github/ISSUE_TEMPLATE/problem.yml).
const VIDEO_URL = "https://github.com/Gerwoud/pokemap/blob/main/demos/firered.mp4";
const REPORT_URL = "https://github.com/Gerwoud/pokemap/issues/new?template=problem.yml";

const state = {
  roms: [],
  rom: null,          // rom summary
  world: null,        // world detail
  header: null,       // DS: the map header the last door led to (which town's Pokémon Center)
  worldName: null,    // the world's name as shown: a shared room is named after that town
  save: null,         // what we read from a loaded save file (save.js)
  detailCache: new Map(),
  selected: null,     // selected map key
  enc: { maps: {}, species: {} }, // wild encounters of the current ROM
  items: { maps: {} },             // ground and hidden items of the current ROM
  trainers: { maps: {} },          // trainers standing on maps
  events: { maps: {} },            // static/gift Pokémon and shops on maps
  npcs: { maps: {} },              // regular people and signs on maps
  otherEnc: null,                  // the other version's encounters (FireRed <-> LeafGreen), if loaded
  dex: [],                         // Pokédex index: [{species, no, name, types}]
  dexCache: new Map(),             // species -> full Pokédex entry
  dexOpen: null,                   // species shown in the Pokédex panel
  heat: null,                      // species shown by the heatmap
};

// The loading chip at the bottom of the map: busy("Loading Platinum…") shows it, the function it
// returns hides it again. Several at once show the newest text; the chip stays while any is open.
const busyJobs = [];
function busy(text) {
  const job = { text };
  busyJobs.push(job);
  showBusy();
  let open = true;
  return () => {
    if (!open) return;
    open = false;
    busyJobs.splice(busyJobs.indexOf(job), 1);
    showBusy();
  };
}
function showBusy() {
  const chip = $("#loading");
  if (!chip) return;
  chip.hidden = !busyJobs.length;
  if (busyJobs.length) $("#loading-text").textContent = busyJobs[busyJobs.length - 1].text;
}

// Keeps something in this browser. Without room (or in a private window) the page goes on with what
// it has in memory, and says so once.
let keepFailed = false;
function keep(key, value) {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch {
    if (!keepFailed) setTimeout(busy("This browser has no room to keep this: it lasts until you close the page."), 6000);
    keepFailed = true;
    return false;
  }
}

// ---------- data ----------
// The browser restarts the static site's service worker when it likes (often 2 seconds into a first
// visit), and what was being asked then is lost: ask again.
const ASK_AGAIN = window.POKEMAP_STATIC ? [200, 600, 1500] : []; // ms to wait before each new try
async function ask(path) {
  for (let i = 0; ; i++) {
    try { return await fetch(path); } catch (err) {
      if (i >= ASK_AGAIN.length) throw err;
      await new Promise((ok) => setTimeout(ok, ASK_AGAIN[i]));
    }
  }
}
async function api(path) {
  const r = await ask(path);
  if (!r.ok) throw Object.assign(new Error(`${path}: ${r.status}`), { status: r.status });
  return r.json();
}

async function getWorld(id) {
  const rom = state.rom.id, key = `${rom}/${id}`;
  if (!state.detailCache.has(key)) {
    state.detailCache.set(key, await api(`api/${rom}/world/${encodeURIComponent(id)}`));
  }
  return state.detailCache.get(key);
}
