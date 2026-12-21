"use strict";

// World pixel (px, py) <-> Leaflet LatLng in CRS.Simple: zoom 0 means 1 unit = 1 pixel.
const ll = (px, py) => L.latLng(-py, px);
const MT = 16; // metatile size in pixels

const $ = (sel) => document.querySelector(sel);
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

const state = {
  roms: [],
  rom: null,          // rom summary
  world: null,        // world detail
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

const map = L.map("map", {
  crs: L.CRS.Simple,
  minZoom: -6,
  maxZoom: 3,
  zoomSnap: 0.5,
  zoomDelta: 0.5,
  wheelPxPerZoomLevel: 90,
  attributionControl: false,
});

let tileLayer = null;
// A layer group that keeps only the markers near the view in the page. A whole region has
// thousands of Pokémon, people, items and doors, each animating; off-screen ones cost frames.
const culledGroups = [];
let cullBounds = null;
const CulledGroup = L.LayerGroup.extend({
  initialize(layers, options) {
    this._all = new Set();
    L.LayerGroup.prototype.initialize.call(this, layers, options);
    culledGroups.push(this);
  },
  _near(l) {
    if (!cullBounds) return true;
    if (l.getLatLng) return cullBounds.contains(l.getLatLng());
    if (l.getBounds) return cullBounds.intersects(l.getBounds());
    return true;
  },
  addLayer(l) {
    this._all.add(l);
    return this._near(l) ? L.LayerGroup.prototype.addLayer.call(this, l) : this;
  },
  removeLayer(l) {
    this._all.delete(l);
    return L.LayerGroup.prototype.removeLayer.call(this, l);
  },
  clearLayers() {
    this._all.clear();
    for (const l of Object.values(this._layers)) L.LayerGroup.prototype.removeLayer.call(this, l);
    return this;
  },
  getLayers() { return [...this._all]; },
  // Put in what came near, take out what went far.
  recull() {
    for (const l of this._all) {
      const shown = this.hasLayer(l), near = this._near(l);
      if (near && !shown) L.LayerGroup.prototype.addLayer.call(this, l);
      else if (!near && shown) L.LayerGroup.prototype.removeLayer.call(this, l);
    }
  },
});
const culled = () => new CulledGroup();
function recullAll() {
  cullBounds = map.getBounds().pad(0.5);
  for (const g of culledGroups) g.recull();
}
map.on("moveend", recullAll);
map.on("drag", L.Util.throttle(recullAll, 200)); // a long drag leaves the margin before it ends

const bordersLayer = L.layerGroup().addTo(map);
const weatherLayer = L.layerGroup().addTo(map);
const labelsLayer = culled().addTo(map);
const warpsLayer = culled();
const spawnsLayer = culled();
const itemsLayer = culled();
const hiddenItemsLayer = culled();
const trainersLayer = culled();
const specialsLayer = culled();
const npcsLayer = culled();
const signsLayer = culled();
const obstaclesLayer = culled();
const shopsLayer = culled();
const sightLayer = L.layerGroup().addTo(map);
const highlightLayer = L.layerGroup().addTo(map);
const heatLayer = L.layerGroup().addTo(map);
const allSightLayer = L.layerGroup().addTo(map);
const missingLayer = culled().addTo(map);
const terrainLayer = L.layerGroup().addTo(map);

const GridLayer = L.GridLayer.extend({
  createTile(coords) {
    const c = document.createElement("canvas");
    const size = this.getTileSize();
    c.width = size.x; c.height = size.y;
    const step = MT * Math.pow(2, coords.z);
    if (step >= 8) {
      const g = c.getContext("2d");
      g.strokeStyle = "rgba(0,0,0,.25)";
      g.lineWidth = 1;
      g.beginPath();
      for (let p = 0; p <= size.x; p += step) {
        g.moveTo(p + 0.5, 0); g.lineTo(p + 0.5, size.y);
        g.moveTo(0, p + 0.5); g.lineTo(size.x, p + 0.5);
      }
      g.stroke();
    }
    return c;
  },
});
const gridLayer = new GridLayer({ minZoom: -6, maxZoom: 3, zIndex: 5 });

// ---------- map tiles ----------
// Tiles are drawn on canvases. At zoom 0 and closer the server sends animated tiles (water,
// waterfalls, ...) as a vertical strip of frames; one shared clock picks the frame for all of
// them, so neighbouring tiles stay in step.
const animTiles = new Set();
let animStep = 0;

function drawTileFrame(c) {
  const g = c.getContext("2d");
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, 256, 256);
  g.drawImage(c._img, 0, (animStep % c._frames) * 256, 256, 256, 0, 0, 256, 256);
}

const PRELOAD = 384; // pixels around the view to load before they're dragged into it
const MapTileLayer = L.GridLayer.extend({
  options: { updateWhenIdle: false, updateInterval: 60, className: "map-tiles" },
  _getTiledPixelBounds(center) {
    const b = L.GridLayer.prototype._getTiledPixelBounds.call(this, center);
    const pad = L.point(PRELOAD, PRELOAD);
    return L.bounds(b.min.subtract(pad), b.max.add(pad));
  },
  createTile(coords, done) {
    const c = document.createElement("canvas");
    c.width = c.height = 256;
    const animate = $("#opt-anim").checked && coords.z >= 0;
    const img = new Image();
    img.onload = () => {
      c._img = img;
      c._frames = Math.max(1, Math.round(img.naturalHeight / 256));
      drawTileFrame(c);
      if (c._frames > 1) animTiles.add(c);
      done(null, c);
    };
    img.onerror = () => done(null, c);
    img.src = `/api/${state.rom.id}/${animate ? "atiles" : "tiles"}/${encodeURIComponent(this.options.world)}/${coords.z}/${coords.x}/${coords.y}.png`;
    return c;
  },
});

let animTimer = null;
function startAnimClock(ms) {
  clearInterval(animTimer);
  animTimer = setInterval(() => {
    if (document.hidden || !animTiles.size) return;
    animStep++;
    for (const c of animTiles) drawTileFrame(c);
  }, ms);
}

// ---------- data ----------
async function api(path) {
  const r = await fetch(path);
  if (!r.ok) throw new Error(`${path}: ${r.status}`);
  return r.json();
}

async function getWorld(id) {
  const key = `${state.rom.id}/${id}`;
  if (!state.detailCache.has(key)) {
    state.detailCache.set(key, await api(`/api/${state.rom.id}/world/${encodeURIComponent(id)}`));
  }
  return state.detailCache.get(key);
}

// A gift giver's speech bubble: every Pokémon they offer (Birch's bag holds three starters).
function bubbleHtml(mons) {
  const species = [...new Set(mons.map((p) => p.species))].slice(0, 4);
  return `<div class="ev-bubble${species.length > 1 ? " multi" : ""}" style="--n:${species.length}">${species
    .map((sp) => `<img src="${iconUrl(sp)}" alt="">`).join("")}</div>`;
}

// ---------- world display ----------
async function openWorld(id, view = {}) {
  const w = await getWorld(id);
  // The door you left the outside world through, for as long as you keep walking through doors.
  const from = view.through;
  if (!from) state.entrance = null;
  else if (from.world && !from.world.escape) {
    state.entrance = { world: from.world.id, name: mapNameAt(from.world, from.x, from.y), x: from.x, y: from.y };
  }
  state.world = w;
  $("#cursor-info").innerHTML = "";
  state.selected = null;
  $("#details").hidden = true;

  const W = w.width * MT, H = w.height * MT;
  const bounds = L.latLngBounds(ll(0, H), ll(W, 0));

  if (tileLayer) map.removeLayer(tileLayer);
  animTiles.clear();
  tileLayer = new MapTileLayer({
    world: w.id, tileSize: 256, minZoom: -6, maxZoom: 3, minNativeZoom: w.minZoom, maxNativeZoom: w.maxZoom,
    noWrap: true, bounds, keepBuffer: 4,
  }).addTo(map);
  tileLayer.on("tileunload", (e) => animTiles.delete(e.tile));
  startAnimClock(w.animStepMs || 267);

  map.setMaxBounds(null); // set again below: moving there mustn't be held back by the old limits
  const fit = map.getBoundsZoom(bounds, false, L.point(40, 40));
  map.setMinZoom(Math.max(-6, Math.floor(fit) - 1));

  drawOverlays(w);
  $("#title-text").textContent = w.name;
  updateEscape();
  $("#download").href = `/api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`;
  $("#download").download = `${w.name}.png`;
  renderList();

  if (view.x !== undefined) {
    map.setView(ll(view.x * MT + MT / 2, view.y * MT + MT / 2), view.zoom ?? 1, { animate: false });
  } else {
    map.fitBounds(bounds, { padding: [40, 40], animate: false });
  }
  map.setMaxBounds(bounds.pad(0.5));
  if (view.select) selectMap(view.select);
  else if (w.maps.length === 1) selectMap(w.maps[0].key);
  updateZoomClasses();
  writeHash();
}

// ---------- Escape Rope: back outside ----------
function mapNameAt(w, x, y) {
  const m = w.maps.find((p) => x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h);
  return m ? m.name : w.name;
}
const escapeSpot = () => state.world && state.world.escape && (state.entrance || state.world.escape);
function updateEscape() {
  const to = escapeSpot(), b = $("#escape");
  b.hidden = !to;
  if (!to) return;
  b.title = `Back outside: ${to.name} (R)`;
  // The game's own item icon; DS item icons aren't read yet, so those get a drawn rope.
  const { rope } = state.items;
  b.querySelector("i").style.backgroundImage = rope ? `url(${itemIconUrl(rope)})` : "";
  b.classList.toggle("drawn", !rope);
}
function useEscapeRope() {
  const to = escapeSpot();
  if (to) openWorld(to.world, to.x === undefined ? {} : { x: to.x, y: to.y, zoom: 1 });
}
$("#escape").addEventListener("click", useEscapeRope);
document.addEventListener("keydown", (e) => {
  if (e.key.toLowerCase() !== "r" || e.ctrlKey || e.metaKey || e.altKey || e.target.closest("input, textarea, select")) return;
  useEscapeRope();
});

// Map header weather (FRLG ids) worth showing: what it is, and the overlay it gets.
const WEATHER_NAMES = { 1: "Sunny with clouds", 2: "Sunny", 3: "Rain", 4: "Snow", 5: "Thunderstorm", 6: "Fog", 7: "Volcanic ash",
  8: "Sandstorm", 9: "Fog", 10: "Underwater", 11: "Shade", 13: "Downpour" };
const WEATHER_FX = { 3: "wx-rain", 5: "wx-rain", 6: "wx-fog", 7: "wx-ash", 8: "wx-sand", 9: "wx-fog", 11: "wx-shade", 13: "wx-rain" };

function drawOverlays(w) {
  bordersLayer.clearLayers();
  weatherLayer.clearLayers();
  labelsLayer.clearLayers();
  warpsLayer.clearLayers();
  spawnsLayer.clearLayers();
  itemsLayer.clearLayers();
  hiddenItemsLayer.clearLayers();
  trainersLayer.clearLayers();
  specialsLayer.clearLayers();
  shopsLayer.clearLayers();
  npcsLayer.clearLayers();
  signsLayer.clearLayers();
  obstaclesLayer.clearLayers();
  walkers.length = 0;
  occupied.clear();
  sightLayer.clearLayers();
  highlightLayer.clearLayers();
  const multi = w.maps.length > 1;

  for (const m of w.maps) {
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    if (multi) {
      L.rectangle(b, { color: "#fff", weight: 1, opacity: 0.35, fill: false, interactive: false })
        .addTo(bordersLayer);
      const major = m.mapType === 1 || m.mapType === 2;
      const fly = major && (state.npcs.fly || []).some((f) => f.map === m.key || f.name === m.name);
      L.marker(b.getCenter(), {
        interactive: false,
        icon: L.divIcon({ className: `map-label ${major ? "major" : "minor"}`, html: `<span${fly ? ` class="fly" title="You can Fly here"` : ""}>${esc(m.name).replace(/ (City|Town|Island|Plateau)$/, "<em>$&</em>")}</span>`, iconSize: [0, 0] }),
      }).addTo(labelsLayer);
    }
    if (WEATHER_FX[m.weather]) {
      // Fog drifts over Pokémon Tower; forests are in shade.
      const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
      L.rectangle(b, { stroke: false, fillOpacity: 1, interactive: false, className: `wx ${WEATHER_FX[m.weather]}` }).addTo(weatherLayer);
    }
    for (const [wx, runs] of Object.entries(m.weatherAreas || {})) {
      // Weather on part of a map (Emerald's ash, desert sandstorm, rain): one shape of tile runs.
      if (!WEATHER_FX[wx]) continue;
      const rings = runs.map(([x, y, n]) => [[
        ll((m.x + x) * MT, (m.y + y) * MT), ll((m.x + x + n) * MT, (m.y + y) * MT),
        ll((m.x + x + n) * MT, (m.y + y + 1) * MT), ll((m.x + x) * MT, (m.y + y + 1) * MT)]]);
      L.polygon(rings, { stroke: false, fillOpacity: 1, interactive: false, className: `wx ${WEATHER_FX[wx]}` }).addTo(weatherLayer);
    }
    for (const f of (state.npcs.fly || []).filter((ff) => ff.map === m.key)) {
      // Where Fly takes you (outside the Pokémon Center).
      L.marker(ll((m.x + f.x) * MT + MT / 2, (m.y + f.y) * MT + MT / 2), {
        icon: L.divIcon({ className: "fly-spot", html: `<div title="Fly lands here">FLY</div>`, iconSize: [0, 0] }),
        interactive: false,
      }).addTo(labelsLayer);
    }
    for (const wp of m.warps) {
      // An invisible hotspot on the warp tile. Doors play their real opening animation on
      // hover (tall doors also cover the tile above); other warps light up.
      const h = wp.door || 1;
      const top = wp.y - (h - 1);
      const html = wp.door
        ? `<div class="warp door" style="--h:${h};background-image:url(/api/${state.rom.id}/${wp.doorUrl})"></div>`
        : `<div class="warp spot">${wp.arrow ? `<div class="warp-arrow ${wp.arrow}" style="background-image:url(/api/${state.rom.id}/arrow.png)"></div>` : ""}</div>`;
      const mk = L.marker(ll(wp.x * MT + MT / 2, (top - (wp.lift || 0)) * MT), {
        icon: L.divIcon({ className: "warp-icon", html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(wp.destName ? `→ ${esc(wp.destName)}` : `→ map ${wp.destMap}`, { direction: "top", offset: [0, -2] });
      mk.on("mouseover", (e) => animateDoor(e.target, true));
      mk.on("mouseout", (e) => animateDoor(e.target, false));
      if (wp.destWorld) {
        mk.on("click", () => openWorld(wp.destWorld, { x: wp.destX, y: wp.destY, zoom: 1, through: { world: w, x: wp.x, y: wp.y } }));
      }
      mk.addTo(warpsLayer);
    }
    // On the DS maps `lift` moves markers with the ground: the camera angle draws hills higher up.
    for (const sp of m.spawns || []) {
      // Anchor at the bottom-centre of the tile so the Pokémon stands on it.
      const mk = L.marker(ll(sp.x * MT + MT / 2, (sp.y - (sp.lift || 0)) * MT + MT * 0.8), {
        icon: L.divIcon({
          className: `spawn ${sp.method}`,
          html: `<div class="spawn-shadow"></div><div class="spawn-sprite" style="background-image:url(${iconSheetUrl(sp.species)});animation-delay:-${(sp.x * 7 + sp.y * 13) % 10 / 10}s"></div>`,
          iconSize: [0, 0],
        }),
        riseOnHover: true,
      });
      // Fishing spawns list each rod's real odds; others show their single method.
      const odds = sp.rods
        ? sp.rods.map((r) => `${esc(r.label)} · ${r.chance}% · ${lv(r)}`).join("<br>")
        : `${esc(sp.label)} · ${sp.chance}% · ${lv(sp)}`;
      mk.bindTooltip(`<b>${esc(sp.name)}</b><br>${odds}${heldLine(sp.species)}`, { direction: "top", offset: [0, -28] });
      mk.on("click", () => { selectMap(sp.map); openDex(sp.species); });
      mk.addTo(spawnsLayer);
    }
    for (const it of state.items.maps[m.key] || []) {
      const mk = L.marker(ll((m.x + it.x) * MT + MT / 2, (m.y + it.y - (it.lift || 0)) * MT + MT / 2), {
        icon: L.divIcon({
          className: `item-ball${it.hidden ? " hidden" : ""}${saveFlag(it.flag) ? " taken" : ""}`,
          html: `<div class="ball" style="background-image:url(/api/${state.rom.id}/itemball.png)"></div>`,
          iconSize: [0, 0],
        }),
        riseOnHover: true,
      });
      mk.bindTooltip(itemTooltip(it) + (saveFlag(it.flag) ? `<div class="save-note">Already picked up</div>` : ""),
        { direction: "top", offset: [0, -10], className: "item-tooltip" });
      mk.on("click", () => selectMap(m.key));
      mk.addTo(it.hidden ? hiddenItemsLayer : itemsLayer);
    }
    for (const t of state.trainers.maps[m.key] || []) {
      const tx = m.x + t.x, ty = m.y + t.y - (t.lift || 0);
      // Feet on the tile: anchor the sprite's bottom-centre at the tile's bottom edge. A battle
      // started by a trigger tile with nobody to show gets a "!" on that tile.
      const html = t.gfx === null
        ? `<div class="trigger-mark">!</div>`
        : `<img src="/api/${state.rom.id}/npc/${t.gfx}/${t.facing}.png" alt="">`;
      const mk = L.marker(ll(tx * MT + MT / 2, (ty + 1) * MT), {
        icon: L.divIcon({ className: `npc${trainerBeaten(t) ? " beaten" : ""}`, html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      // Several teams make a tall tooltip: open it beside the trainer so it stays on screen.
      const tall = (t.variants && t.variants.length > 2) || (t.rematches && t.rematches.length > 1);
      mk.bindTooltip(trainerTooltip(t), tall
        ? { direction: "right", offset: [14, -16], className: "trainer-tooltip" }
        : { direction: "top", offset: [0, -30], className: "trainer-tooltip" });
      mk.on("mouseover", () => showSight(t, tx, ty, m));
      mk.on("mouseout", () => sightLayer.clearLayers());
      mk.on("click", () => selectMap(m.key));
      mk.addTo(trainersLayer);
    }
    for (const ev of state.events.maps[m.key] || []) {
      const ex = m.x + ev.x, ey = m.y + ev.y;
      const shop = ev.kind === "shop";
      // People and overworld Pokémon stand on their tile like trainers. Gift givers carry a
      // bubble with the Pokémon they hand out; a battle trigger with no sprite shows the icon.
      const bubble = shop ? `<div class="ev-bubble shop">₽</div>`
        : ev.kind !== "wild" ? bubbleHtml(ev.mons) : "";
      const html = ev.gfx === null
        ? `<div class="spawn-sprite ghost" style="background-image:url(${iconSheetUrl(ev.mons[0].species)})"></div>`
        : `<img src="/api/${state.rom.id}/npc/${ev.gfx}/${ev.facing}.png" alt="" onload="this.parentNode.style.setProperty('--h',this.naturalHeight)">${bubble}`;
      const mk = L.marker(ll(ex * MT + MT / 2, (ey + 1) * MT), {
        icon: L.divIcon({ className: `npc event ${ev.kind}${saveFlag(ev.flag) ? " gone" : ""}`, html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip((shop ? shopTooltip(ev) : eventTooltip(ev)) + (saveFlag(ev.flag) ? `<div class="save-note">Not there in your save</div>` : ""), {
        direction: "top", offset: [0, -30], className: shop ? "item-tooltip shop-tooltip" : "trainer-tooltip",
      });
      mk.on("click", () => { selectMap(m.key); if (!shop) openDex(ev.mons[0].species); });
      mk.addTo(shop ? shopsLayer : specialsLayer);
    }
    const people = state.npcs.maps[m.key] || { npcs: [], signs: [] };
    for (const ob of people.obstacles || []) {
      // Trees, boulders and rocks stand on their tile like people; a waterfall gets a tag.
      const html = ob.gfx === null
        ? `<div class="hm-tag">HM${String(ob.hm || "").padStart(2, "0")}</div>`
        : `<img src="/api/${state.rom.id}/npc/${ob.gfx}/down.png" alt="">`;
      const mk = L.marker(ll((m.x + ob.x) * MT + MT / 2, (m.y + ob.y + 1) * MT), {
        icon: L.divIcon({ className: `npc obstacle${ob.gfx === null ? " waterfall" : ""}`, html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(obstacleTooltip(ob), { direction: "top", offset: [0, -20], className: "item-tooltip" });
      mk.on("click", () => selectMap(m.key));
      mk.addTo(obstaclesLayer);
    }
    for (const n of people.npcs) addWalker(m, n);
    for (const sg of people.signs) {
      const mk = L.marker(ll((m.x + sg.x) * MT + MT / 2, (m.y + sg.y) * MT), {
        icon: L.divIcon({ className: "sign-icon", html: `<div class="sign-spot"></div>`, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(talkHtml(sg.texts) + givesHtml(sg.gives), { direction: "top", offset: [0, -2], className: "talk-tooltip" });
      mk.on("click", () => selectMap(m.key));
      mk.addTo(signsLayer);
    }
  }
  drawHeat(w);
  drawAllSight(w);
  drawMissing(w);
  drawTerrain(w);
  if (typeof drawNuzlocke === "function") drawNuzlocke(w);
  if (typeof drawPins === "function") drawPins(w);
  drawPlayer(w);
}

// ---------- species heatmap ----------
// Colour every tile where the chosen Pokémon can appear, by its encounter chance.
const HEAT_GROUP = { land: "land", water: "water", rock_smash: "rock_smash", old_rod: "fishing", good_rod: "fishing", super_rod: "fishing",
  dark: "dark", shaking: "shaking", ripple: "water", fish_ripple: "fishing" };
const heatColor = (c) => (c >= 40 ? "ff4d3a" : c >= 20 ? "ff9f2e" : c >= 10 ? "ffd23f" : "d58bff");  // no green: it disappears on grass
function heatPlaces(sp) {
  const out = new Map(); // map key -> Map(group -> {chance, labels})
  for (const [key, e] of Object.entries(state.enc.maps)) {
    for (const meth of e.methods) {
      for (const mon of meth.mons) {
        if (mon.species !== sp) continue;
        const group = HEAT_GROUP[meth.method] || "land";
        if (!out.has(key)) out.set(key, new Map());
        const g = out.get(key).get(group) || { chance: 0, lines: [] };
        g.chance = Math.max(g.chance, mon.chance);
        g.lines.push(`${meth.label} · ${mon.chance}% · ${lv(mon)}`);
        out.get(key).set(group, g);
      }
    }
  }
  // A roaming legendary can turn up in the grass of any route it roams.
  const roam = roamerInfo(sp);
  if (roam) {
    for (const key of roam.routes) {
      if (!out.has(key)) out.set(key, new Map());
      const g = out.get(key).get("land") || { chance: 0, lines: [] };
      g.lines.push(`Roaming · Lv ${roam.level} · ${roam.note}`);
      out.get(key).set("land", g);
    }
  }
  return out;
}

// A roaming legendary (Raikou, Entei or Suicune in Kanto; Latios or Latias in Hoenn): when it's
// the one that roams, its level, and the routes it moves between.
function roamerInfo(sp) {
  const r = state.npcs.roamers;
  if (!r || !r.routes.length || !r.who || !(sp in r.who)) return null;
  return { routes: r.routes, note: r.who[sp], level: r.level };
}

function drawHeat(w) {
  heatLayer.clearLayers();
  const chip = $("#heat-chip");
  if (!state.heat || !w) { chip.hidden = true; map.getContainer().classList.remove("heat-on"); return; }
  const places = heatPlaces(state.heat);
  const name = (state.dex.find((d) => d.species === state.heat) || {}).name || state.enc.species[state.heat] || `#${state.heat}`;
  let here = 0;
  // Darken the rest of a region, so the areas with this Pokémon stand out.
  const ring = (x, y, x2, y2) => [ll(x * MT, y * MT), ll(x2 * MT, y * MT), ll(x2 * MT, y2 * MT), ll(x * MT, y2 * MT)];
  const holes = w.maps.filter((m) => places.has(m.key)).map((m) => ring(m.x, m.y, m.x + m.w, m.y + m.h));
  if (holes.length && w.maps.length > 1) {
    L.polygon([ring(-w.width, -w.height, 2 * w.width, 2 * w.height), ...holes],
      { stroke: false, fillColor: "#05070b", fillOpacity: 0.62, interactive: false }).addTo(heatLayer);
  }
  for (const m of w.maps) {
    const groups = places.get(m.key);
    if (!groups) continue;
    here++;
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    const best = Math.max(...[...groups.values()].map((g) => g.chance));
    L.rectangle(b, { color: `#${heatColor(best)}`, weight: 3, opacity: 0.95, fill: false, interactive: false, className: "heat-outline" })
      .addTo(heatLayer);
    if (w.maps.length > 1) {
      L.marker(b.getCenter(), {
        icon: L.divIcon({ className: "heat-badge", iconSize: [0, 0],
          html: `<div style="--c:#${heatColor(best)}" title="${esc(m.name)}"><img src="${iconUrl(state.heat)}" alt="" width="32" height="32"><b>${best ? `${best}%` : "roams"}</b></div>` }),
        zIndexOffset: 2000,
      }).on("click", () => map.fitBounds(b, { ...heatPadding(), maxZoom: 1 })).addTo(heatLayer);
    }
    for (const [group, g] of groups) {
      const url = `/api/${state.rom.id}/encmask/${encodeURIComponent(m.key)}/${group}.png?c=${heatColor(g.chance)}`;
      L.imageOverlay(url, b, { className: "heat-mask", interactive: true })
        .bindTooltip(`<b>${esc(name)}</b> in ${esc(m.name)}<br>${g.lines.map(esc).join("<br>")}`, { sticky: true })
        .addTo(heatLayer);
    }
  }
  map.getContainer().classList.add("heat-on");
  const worlds = heatWorlds(state.heat), at = worlds.findIndex((x) => x.world.id === w.id);
  const next = worlds.length > 1 || at < 0 ? worlds[(at + 1) % worlds.length] : null;
  const where = here ? (w.maps.length > 1 ? `${here} area${here === 1 ? "" : "s"} on this map` : `<b>${esc(w.name)}</b>`) : "not on this map";
  chip.innerHTML = `<img src="${iconUrl(state.heat)}" alt="" width="32" height="32"><span><b>${esc(name)}</b>: ${where}</span>
    ${next ? `<button type="button" class="heat-next" title="Go to the next place with ${esc(name)}">Next: ${esc(next.world.name)} ›</button>` : ""}
    <span class="heat-legend"><i style="background:#d58bff"></i>&lt;10% <i style="background:#ffd23f"></i>10% <i style="background:#ff9f2e"></i>20% <i style="background:#ff4d3a"></i>40%+</span>
    <button type="button" title="Stop showing">×</button>`;
  chip.hidden = false;
}

// The worlds a Pokémon lives in, best odds first: [{world, keys, chance}].
function heatWorlds(sp) {
  const places = heatPlaces(sp), out = [];
  for (const w of state.rom.worlds) {
    const keys = w.maps.map((m) => m.key).filter((k) => places.has(k));
    const chances = keys.flatMap((k) => [...places.get(k).values()].map((g) => g.chance));
    if (keys.length) out.push({ world: w, keys, chance: Math.max(...chances) });
  }
  return out.sort((a, b) => b.chance - a.chance);
}

// Show every spot of a species on the current map, or go to the best place that has it.
async function showHeat(sp) {
  state.heat = sp;
  if (sp) { // nothing in front of the map
    if (narrow()) document.body.classList.remove("sidebar-open", "layers-open");
    $("#dex").hidden = true;
    state.dexOpen = null;
  }
  const worlds = sp ? heatWorlds(sp) : [];
  if (worlds.length && !worlds.some((x) => x.world.id === state.world.id)) return openHeatWorld(worlds[0]);
  drawHeat(state.world);
  const here = worlds.find((x) => x.world.id === state.world.id);
  if (here) fitHeat(here);
  writeHash();
}
async function openHeatWorld(at) {
  await openWorld(at.world.id);
  fitHeat(at);
}
// Room for the bars at the top and the panel on the right.
function heatPadding() {
  const panel = $("#layers").offsetWidth;
  return { paddingTopLeft: [30, 100], paddingBottomRight: [panel && !narrow() ? panel + 30 : 30, 30] };
}
// Bring all its areas into view.
function fitHeat({ keys }) {
  const boxes = state.world.maps.filter((m) => keys.includes(m.key))
    .map((m) => L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT)));
  if (!boxes.length) return;
  const all = boxes.reduce((a, b) => a.extend(b), L.latLngBounds(boxes[0].getSouthWest(), boxes[0].getNorthEast()));
  map.fitBounds(all, { ...heatPadding(), maxZoom: 1 });
}
$("#heat-chip").addEventListener("click", (e) => {
  if (e.target.closest(".heat-next")) {
    const worlds = heatWorlds(state.heat);
    return openHeatWorld(worlds[(worlds.findIndex((x) => x.world.id === state.world.id) + 1) % worlds.length]);
  }
  if (e.target.closest("button")) showHeat(null);
});

function animateDoor(marker, open) {
  const el = marker.getElement() && marker.getElement().querySelector(".door");
  if (!el) return;
  el.classList.toggle("open", open);
  el.classList.toggle("closing", !open);
}

// Tiles a trainer can spot you on, for each direction they look in.
const STEP = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
function showSight(t, tx, ty, m) {
  sightLayer.clearLayers();
  if (t.trigger && m) {
    const [gx, gy] = [m.x + t.trigger[0], m.y + t.trigger[1] - (t.lift || 0)];
    L.rectangle(L.latLngBounds(ll(gx * MT, (gy + 1) * MT), ll((gx + 1) * MT, gy * MT)), {
      color: "#f2c94c", weight: 2, dashArray: "3 3", fillColor: "#f2c94c", fillOpacity: 0.25, interactive: false,
    }).addTo(sightLayer);
  }
  drawSight(t, tx, ty, sightLayer, 0.25);
}

// A trainer's line of sight in every direction they look, cut short by walls (t.reach).
function drawSight(t, tx, ty, layer, fill) {
  if (!t.sight) return;
  for (const dir of t.looks) {
    const n = t.reach ? t.reach[dir] ?? t.sight : t.sight;
    if (!n) continue;
    const [dx, dy] = STEP[dir];
    const x0 = Math.min(tx + dx, tx + dx * n), y0 = Math.min(ty + dy, ty + dy * n);
    const w = dx ? n : 1, h = dy ? n : 1;
    L.rectangle(L.latLngBounds(ll(x0 * MT, (y0 + h) * MT), ll((x0 + w) * MT, y0 * MT)), {
      color: "#ff6b6b", weight: 1, fillColor: "#ff6b6b", fillOpacity: fill, interactive: false,
    }).addTo(layer);
  }
}

// Every trainer's sight at once, to plan a route that avoids battles.
function drawAllSight(w) {
  allSightLayer.clearLayers();
  if (!w || !$("#opt-sight").checked) return;
  for (const m of w.maps) {
    for (const t of state.trainers.maps[m.key] || []) drawSight(t, m.x + t.x, m.y + t.y - (t.lift || 0), allSightLayer, 0.3);
  }
}

function mapAt(px, py) {
  const w = state.world;
  if (!w) return null;
  const mx = Math.floor(px / MT), my = Math.floor(py / MT);
  // Smaller maps win overlaps, matching the renderer.
  let best = null;
  for (const m of w.maps) {
    if (mx >= m.x && mx < m.x + m.w && my >= m.y && my < m.y + m.h) {
      if (!best || m.w * m.h < best.w * best.h) best = m;
    }
  }
  return best && { m: best, lx: mx - best.x, ly: my - best.y };
}

function selectMap(key) {
  const w = state.world;
  const m = w.maps.find((mm) => mm.key === key);
  if (!m) return;
  state.selected = key;
  highlightLayer.clearLayers();
  const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
  if (w.maps.length > 1) {
    L.rectangle(b, { color: "#f2c94c", weight: 3, fill: false, interactive: false }).addTo(highlightLayer);
  }

  const dests = new Map();
  for (const wp of m.warps) {
    if (!wp.destWorld) continue;
    const k = wp.destWorld;
    if (!dests.has(k)) dests.set(k, wp);
  }
  const typeNames = { 1: "Town", 2: "City", 3: "Route", 4: "Underground", 5: "Underwater", 8: "Indoor", 9: "Secret base" };
  $("#details").innerHTML = `
    <h3>${esc(state.world.maps.length > 1 ? m.name : state.world.name)}</h3>
    <div class="meta">${typeNames[m.mapType] || ""}${WEATHER_NAMES[m.weather] ? ` · ${WEATHER_NAMES[m.weather]}` : ""}${Object.keys(m.weatherAreas || {}).map((wx) => WEATHER_NAMES[wx] ? ` · ${WEATHER_NAMES[wx]} in parts` : "").join("")}<span class="nerd-only"><br>Map ${m.key} · ${m.w}×${m.h} tiles</span>${m.primaryTileset !== undefined ? `<span class="nerd-only"><br>
      Tilesets ${m.primaryTileset} / ${m.secondaryTileset}</span>` : ""}</div>
    ${dests.size ? `<div class="meta">Leads to</div><ul>${[...dests.values()].map((wp) =>
      `<li><a data-world="${esc(wp.destWorld)}" data-x="${wp.destX}" data-y="${wp.destY}" data-from-x="${wp.x}" data-from-y="${wp.y}">${esc(wp.destName)}</a></li>`).join("")}</ul>` : ""}
    ${typeof nuzlockeHtml === "function" ? nuzlockeHtml(m) : ""}
    ${encounterHtml(m.key)}
    ${eventsHtml(m)}
    ${trainersHtml(m)}
    ${itemsHtml(m)}
    ${shopsHtml(m)}`;
  $("#details").hidden = false;
  writeHash();
}

$("#details").addEventListener("click", (e) => {
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const sp = e.target.closest("[data-species]");
  if (sp) return openDex(+sp.dataset.species);
  const a = e.target.closest("a[data-world]");
  if (a) openWorld(a.dataset.world, { x: +a.dataset.x, y: +a.dataset.y, zoom: 1, through: { world: state.world, x: +a.dataset.fromX, y: +a.dataset.fromY } });
});

// ---------- wild encounters ----------
const iconUrl = (sp) => `/api/${state.rom.id}/icon/${sp}.png`;
const iconSheetUrl = (sp) => `/api/${state.rom.id}/iconsheet/${sp}.png`;
// "Holds Stick (50%)" for wild Pokémon that can carry an item.
function heldLine(sp, small = false) {
  const held = state.enc.held && state.enc.held[sp];
  if (!held) return "";
  const text = `Holds ${held.map((h) => `${h.name} (${h.chance}%)`).join(", ")}`;
  return small ? `<small class="held">${esc(text)}</small>` : `<br><small>${esc(text)}</small>`;
}

const lv = (m) => (m.min === m.max ? `Lv ${m.min}` : `Lv ${m.min}–${m.max}`);

// ---------- Repel calculator ----------
// With a Repel on, a wild Pokémon whose level is below your lead's level doesn't appear: the
// slot and its level are rolled first, and a blocked roll means no encounter at all. Each
// slot's level is uniform between its min and max. Fishing ignores Repel.
const REPEL_KEY = "pokemap:repel";
const repelLevel = () => { const n = parseInt(localStorage.getItem(REPEL_KEY), 10); return n >= 1 && n <= 100 ? n : 0; };
const repelApplies = (meth) => meth.method === "land" || meth.method === "dark" || meth.method === "water" || meth.method === "rock_smash";

// Share (0..1) of a Pokémon's encounters left with the lead at `lead`, as a percentage of all
// rolls on this method.
function repelPass(m, lead) {
  return (m.slots || [[m.min, m.max, m.chance]]).reduce((sum, [lo, hi, pct]) => {
    const ok = Math.max(0, hi - Math.max(lo, lead) + 1) / (hi - lo + 1);
    return sum + pct * ok;
  }, 0);
}

function repelHtml(e) {
  if (!e.methods.some(repelApplies)) return "";
  const lead = repelLevel();
  return `<div class="repel"><label title="Wild Pokémon below your first Pokémon's level don't appear while a Repel is on">Repel, lead at Lv
    <input type="number" id="repel-level" min="1" max="100" value="${lead || ""}" placeholder="off"></label>
    ${lead ? `<button type="button" id="repel-off">Off</button>` : ""}${(() => {
      const mine = typeof saveLead === "function" && saveLead();
      return mine && mine.level !== lead ? `<button type="button" id="repel-lead" data-level="${mine.level}" title="The first Pokémon in your saved party">Your lead: Lv ${mine.level}</button>` : "";
    })()}</div>`;
}

function encounterHtml(key) {
  const e = state.enc.maps[key];
  if (!e) return "";
  const caught = caughtSet();
  const lead = repelLevel();
  return `<div class="enc">${repelHtml(e)}${e.methods.map((meth) => {
    const repel = lead && repelApplies(meth);
    const pass = repel ? meth.mons.map((m) => repelPass(m, lead)) : null;
    const left = repel ? pass.reduce((a, b) => a + b, 0) : 100;
    const pct = (m, i) => (repel ? (left ? Math.round((pass[i] / left) * 1000) / 10 : 0) : m.chance);
    return `
    <div class="enc-method">
      <div class="enc-head"><span${meth.note ? ` title="${esc(meth.note)}"` : ""}>${esc(meth.label)}</span>${repel
        ? `<small class="repel-left" title="Share of the usual encounters that still happen with the Repel on">${left ? `${Math.round(left)}% still appear` : "all blocked"}</small>`
        : `<small class="nerd-only" title="Base encounter rate">rate ${meth.rate}</small>`}</div>
      ${meth.mons.map((m, i) => `
        <div class="mon${caught.has(m.species) ? " caught" : ""}${repel && !pass[i] ? " blocked" : ""}" data-species="${m.species}" title="Find every place with ${esc(m.name)}">
          <img src="${iconUrl(m.species)}" alt="" width="32" height="32">
          <span class="mon-name">${esc(m.name)}${exclusiveTag(m.species)}${heldLine(m.species, true)}</span>
          <span class="mon-lv">${repel && pass[i] && m.min < lead ? lv({ min: lead, max: m.max }) : lv(m)}</span>
          <span class="mon-pct"><i style="width:${pct(m, i)}%"></i><b>${repel && !pass[i] ? "—" : `${pct(m, i)}%`}</b></span>
        </div>`).join("")}
    </div>`;
  }).join("")}</div>`;
}

function setRepel(n) {
  if (n >= 1 && n <= 100) localStorage.setItem(REPEL_KEY, String(n));
  else localStorage.removeItem(REPEL_KEY);
  if (state.selected) selectMap(state.selected);
}
document.addEventListener("change", (e) => { if (e.target.id === "repel-level") setRepel(parseInt(e.target.value, 10)); });
document.addEventListener("click", (e) => {
  if (e.target.id === "repel-off") setRepel(0);
  if (e.target.id === "repel-lead") setRepel(+e.target.dataset.level);
});

// Every place a species appears: [{key, method label, chance, min, max}]
function findSpecies(sp) {
  const out = [];
  for (const [key, e] of Object.entries(state.enc.maps)) {
    for (const meth of e.methods) {
      for (const m of meth.mons) if (m.species === sp) out.push({ key, label: meth.label, ...m });
    }
  }
  return out.sort((a, b) => b.chance - a.chance);
}

function mapName(key) {
  for (const w of state.rom.worlds) {
    const m = w.maps.find((mm) => mm.key === key);
    if (m) return w.maps.length > 1 ? m.name : w.name;
  }
  return key;
}

function pokemonSearchHtml(q) {
  const names = state.dex.length ? state.dex.map((d) => [d.species, d.name])
    : Object.entries(state.enc.species).map(([sp, n]) => [+sp, n]);
  const species = names.filter(([, n]) => n.toLowerCase().includes(q)).slice(0, 12);
  if (!species.length) return "";
  let html = `<h2>Pokémon</h2>`;
  for (const [sp, name] of species) {
    const places = findSpecies(sp), specials = findSpecials(sp);
    const n = places.length + specials.length;
    html += `<div class="mon-result"><div class="mon-title" data-dex="${sp}" title="Open in the Pokédex"><img src="${iconUrl(sp)}" alt="" width="32" height="32"><b>${esc(name)}</b><small>${n ? `${n} place${n === 1 ? "" : "s"}` : exclusive.theirs.has(sp) ? `only in ${esc(exclusive.other.game)}` : "not in the wild"}</small>${places.length ? `<button type="button" class="heat-btn" data-heat="${sp}">Show on map</button>` : ""}</div>`;
    for (const s of specials) html += specialRow(s);
    for (const p of places) {
      html += `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`;
    }
    html += `</div>`;
  }
  return html;
}

// ---------- static & gift Pokémon, shops ----------
const EVENT_LABEL = { wild: "Static encounter", gift: "Gift Pokémon", prize: "Game Corner prize", egg: "Gift egg" };
const money = (n) => `₽${n.toLocaleString("en-US")}`;
const pokePicUrl = (sp) => `/api/${state.rom.id}/pokepic/${sp}.png`;

function eventMonLine(p) {
  return [p.level ? `Lv ${p.level}` : "Egg", p.item ? `@ ${p.item}` : "", p.coins ? `${p.coins.toLocaleString("en-US")} coins` : ""]
    .filter(Boolean).join(" · ");
}

function eventTooltip(ev) {
  const label = EVENT_LABEL[ev.kind] || ev.kind;
  if (ev.mons.length === 1) {
    const p = ev.mons[0];
    return `<div class="tr-tip"><div class="tr-head"><img src="${pokePicUrl(p.species)}" alt="" width="64" height="64">
      <div><small>${label}</small><b>${esc(p.name)}</b><small>${esc(eventMonLine(p))}</small></div></div></div>`;
  }
  const choose = ev.kind === "prize" ? "Buy one with coins" : "Choose one";
  return `<div class="tr-tip"><div class="tr-head ev-head"><div><small>${label}</small><b>${choose}</b></div></div>
    <div class="tr-party">${ev.mons.map((p) => `
      <div class="tr-mon"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><span><b>${esc(p.name)}</b></span>
        <span class="lv">${esc(eventMonLine(p))}</span></div>`).join("")}</div></div>`;
}

function shopTooltip(ev) {
  return `<div class="item-tip"><div class="item-tip-head"><b>Shop</b><span class="tag">${ev.items.length} items</span></div>
    <div class="shop-list">${ev.items.map((it) => `
      <div><img src="${itemIconUrl(it.id)}" alt="" width="24" height="24"><span>${esc(it.name)}</span><small>${money(it.price)}</small></div>`).join("")}</div></div>`;
}

// Every static/gift event with a species: [{key, ev, mon}]
function findSpecials(sp) {
  const out = [];
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) {
      if (ev.kind === "shop") continue;
      for (const mon of ev.mons) if (mon.species === sp) out.push({ key, ev, mon });
    }
  }
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) if (n.trade && n.trade.species === sp) out.push({ key, ev: { ...n, kind: "trade" }, mon: n.trade });
  }
  return out;
}

function specialRow({ key, ev, mon }) {
  if (ev.kind === "trade") {
    return `<div class="item place" data-item-map="${esc(key)}" data-x="${ev.x}" data-y="${ev.y}"><span>${esc(mapName(key))}</span><small>Trade for ${esc(mon.requestName)} · “${esc(mon.nickname)}”</small></div>`;
  }
  return `<div class="item place" data-item-map="${esc(key)}" data-x="${ev.x}" data-y="${ev.y}"><span>${esc(mapName(key))}</span><small>${EVENT_LABEL[ev.kind]} · ${esc(eventMonLine(mon))}</small></div>`;
}

function eventsHtml(m) {
  const list = (state.events.maps[m.key] || []).filter((ev) => ev.kind !== "shop");
  if (!list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Special Pokémon</span><small>${list.length}</small></div>
    ${list.flatMap((ev) => ev.mons.map((p) => `
      <div class="mon ev" data-species="${p.species}" title="Open ${esc(p.name)} in the Pokédex">
        <img src="${iconUrl(p.species)}" alt="" width="32" height="32">
        <span class="mon-name">${esc(p.name)}<small>${EVENT_LABEL[ev.kind]}</small></span>
        <span class="mon-lv">${esc(eventMonLine(p))}</span>
      </div>`)).join("")}</div></div>`;
}

function shopsHtml(m) {
  const list = (state.events.maps[m.key] || []).filter((ev) => ev.kind === "shop");
  return list.map((ev, i) => `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Shop${list.length > 1 ? ` ${i + 1}` : ""}</span><small>${ev.items.length} items</small></div>
    ${ev.items.map((it) => `<div class="item-row" data-item-map="${esc(m.key)}" data-x="${ev.x}" data-y="${ev.y}">
      <img src="${itemIconUrl(it.id)}" alt="" width="24" height="24"><span>${esc(it.name)}</span><small class="price">${money(it.price)}</small></div>`).join("")}
    </div></div>`).join("");
}

async function goToMap(key) {
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === key));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === key);
  if (d.maps.length > 1) {
    await openWorld(w.id, { x: m.x + m.w / 2, y: m.y + m.h / 2, zoom: -1, select: key });
  } else {
    await openWorld(w.id);
  }
}

// ---------- items ----------
const itemIconUrl = (id) => `/api/${state.rom.id}/itemicon/${id}.png`;
const qty = (it) => (it.qty > 1 ? ` ×${it.qty}` : "");

function itemTooltip(it) {
  return `<div class="item-tip">
    <div class="item-tip-head"><img src="${itemIconUrl(it.item)}" alt="" width="24" height="24">
      <b>${esc(it.name)}${qty(it)}</b>${it.hidden ? `<span class="tag">Hidden</span>` : ""}</div>
    ${it.desc ? `<p>${esc(it.desc)}</p>` : ""}</div>`;
}

// What it takes to get past an HM obstacle.
function obstacleTooltip(ob) {
  const hm = ob.hm ? `HM${String(ob.hm).padStart(2, "0")} ` : "";
  const icon = ob.hmItem ? `<img src="${itemIconUrl(ob.hmItem)}" alt="" width="24" height="24">` : "";
  const badge = ob.badge ? ` and badge ${ob.badge}${ob.leader ? ` (from ${esc(ob.leader)})` : ""}` : "";
  return `<div class="item-tip">
    <div class="item-tip-head">${icon}<b>${esc(ob.name)}</b></div>
    <p>Needs ${esc(hm)}<b>${esc(ob.moveName || "")}</b>${badge}.</p></div>`;
}

function itemRow(key, it, place) {
  return `<div class="item-row" data-item-map="${esc(key)}" data-x="${it.x}" data-y="${it.y}" title="${esc(it.desc)}">
    <img src="${itemIconUrl(it.item)}" alt="" width="24" height="24">
    <span>${esc(place || it.name)}${place ? "" : qty(it)}</span>
    ${it.hidden ? `<small class="tag">Hidden</small>` : ""}</div>`;
}

// ---------- people and signs ----------
// What someone says, as the game's text boxes.
// The Pokémon someone trades you, with what they want for it.
function tradeHtml(t) {
  if (!t) return "";
  const ivs = Object.entries(t.ivs).map(([k, v]) => `${v} ${k}`).join(" · ");
  return `<div class="gives trade">
    <div class="trade-mons"><img src="${iconUrl(t.request)}" alt="" width="32" height="32"><span>${esc(t.requestName)}</span>
      <b>⇄</b><img src="${iconUrl(t.species)}" alt="" width="32" height="32"><span>“${esc(t.nickname)}” <small>${esc(t.name)}</small></span></div>
    <small>OT ${esc(t.ot)} · ID ${String(t.otId).padStart(5, "0")}${t.itemName ? ` · holds ${esc(t.itemName)}` : ""}</small>
    <small>IVs ${esc(ivs)}</small></div>`;
}

// Items someone hands over, as a strip under their text box or tooltip.
// What an item costs when a script sells it: Game Corner coins or money (vending machines).
const givePrice = (g) => (g.coins ? `${g.coins.toLocaleString("en")} coins` : g.price ? money(g.price) : "");

function givesHtml(gives) {
  if (!gives || !gives.length) return "";
  const head = gives.every((g) => g.coins) ? "Prizes" : gives.every((g) => g.price) ? "Sells" : "Gives";
  return `<div class="gives"><small>${head}</small>${gives.map((g) =>
    `<span><img src="${itemIconUrl(g.item)}" alt="" width="24" height="24">${esc(g.name)}${g.qty > 1 ? ` ×${g.qty}` : ""}${givePrice(g) ? `<em>${esc(givePrice(g))}</em>` : ""}</span>`).join("")}</div>`;
}

function talkHtml(texts, extra = "") {
  const boxes = texts.length
    ? texts.map((t) => `<div class="talk-box">${esc(t).replace(/\n\n/g, "<br><br>")}</div>`).join("")
    : `<div class="talk-box muted">…</div>`;
  return `<div class="talk">${extra}${boxes}</div>`;
}

const sheetUrl = (gfx) => `/api/${state.rom.id}/npcsheet/${gfx}.png`;
const sheetSizes = new Map(); // gfx -> Promise<{w, h}> of one frame
function sheetSize(gfx) {
  if (!sheetSizes.has(gfx)) {
    sheetSizes.set(gfx, new Promise((resolve) => {
      const img = new Image();
      img.onload = () => resolve({ w: img.naturalWidth / 3, h: img.naturalHeight / 4 });
      img.onerror = () => resolve(null);
      img.src = sheetUrl(gfx);
    }));
  }
  return sheetSizes.get(gfx);
}

const ROW = { down: 0, up: 1, left: 2, right: 3 };
const DIRS = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
const walkers = []; // people on the current world: {mk, el, n, m, x, y, facing, busy, alt}
const occupied = new Set(); // "x,y" world tiles taken by people

function setFrame(wk, col) {
  if (!wk.size) return;
  wk.el.style.backgroundPosition = `-${col * wk.size.w}px -${ROW[wk.facing] * wk.size.h}px`;
}

function addWalker(m, n) {
  const x = m.x + n.x, y = m.y + n.y;
  const mk = L.marker(ll(x * MT + MT / 2, (y + 1) * MT), {
    icon: L.divIcon({ className: `npc person${n.hidden && !state.save ? " maybe" : ""}${saveFlag(n.flag) ? " gone" : ""}`, html: `<div class="walker"></div>`, iconSize: [0, 0] }),
    riseOnHover: true,
  });
  const note = !n.hidden ? "" : state.save
    ? (saveFlag(n.flag) ? `<div class="talk-note">Not there in your save</div>` : `<div class="talk-note">There in your save, but not at every point in the story</div>`)
    : `<div class="talk-note">Only here at some points in the story</div>`;
  mk.bindTooltip(talkHtml(n.texts, note) + givesHtml(n.gives) + tradeHtml(n.trade), { direction: "top", offset: [0, -30], className: "talk-tooltip" });
  mk.on("click", () => selectMap(m.key));
  const wk = { mk, n, m, x, y, facing: n.facing, busy: false, alt: false, size: null,
    tiles: n.tiles ? new Set(n.tiles.map(([tx, ty]) => `${m.x + tx},${m.y + ty}`)) : null };
  mk.on("add", () => {
    wk.el = mk.getElement().querySelector(".walker");
    sheetSize(n.gfx).then((size) => {
      if (!size || !wk.el) return;
      wk.size = size;
      Object.assign(wk.el.style, { width: `${size.w}px`, height: `${size.h}px`, backgroundImage: `url(${sheetUrl(n.gfx)})` });
      setFrame(wk, 0);
    });
  });
  occupied.add(`${x},${y}`);
  walkers.push(wk);
  mk.addTo(npcsLayer);
}

// People wander and look around like in the game: one step is 16 frames (~267 ms).
const STEP_MS = 267;
function stepWalker(wk) {
  const options = Object.entries(DIRS).filter(([, [dx, dy]]) => {
    const k = `${wk.x + dx},${wk.y + dy}`;
    return wk.tiles.has(k) && !occupied.has(k);
  });
  if (!options.length) return;
  const [dir, [dx, dy]] = options[Math.floor(Math.random() * options.length)];
  wk.facing = dir;
  occupied.delete(`${wk.x},${wk.y}`);
  wk.x += dx; wk.y += dy;
  occupied.add(`${wk.x},${wk.y}`);
  wk.busy = true;
  wk.alt = !wk.alt;
  setFrame(wk, wk.alt ? 1 : 2);
  const icon = wk.mk.getElement();
  icon.classList.add("walking");
  wk.mk.setLatLng(ll(wk.x * MT + MT / 2, (wk.y + 1) * MT));
  setTimeout(() => setFrame(wk, 0), STEP_MS / 2);
  setTimeout(() => { icon.classList.remove("walking"); wk.busy = false; }, STEP_MS);
}

setInterval(() => {
  if (document.hidden || !$("#opt-anim").checked || !map.hasLayer(npcsLayer)) return;
  const view = map.getBounds().pad(0.2);
  for (const wk of walkers) {
    if (wk.busy || !wk.el || !view.contains(wk.mk.getLatLng())) continue;
    if (wk.n.move === "wander" && Math.random() < 0.08) stepWalker(wk);
    else if (wk.n.move === "look" && Math.random() < 0.04) {
      const looks = wk.n.looks;
      wk.facing = looks[Math.floor(Math.random() * looks.length)];
      setFrame(wk, 0);
    } else if (wk.n.move === "wander" && Math.random() < 0.03) {
      wk.facing = Object.keys(DIRS)[Math.floor(Math.random() * 4)];
      setFrame(wk, 0);
    }
  }
}, 250);

// ---------- FireRed vs LeafGreen ----------
// Species met in the wild anywhere in an encounter set.
function wildSpecies(enc) {
  const out = new Set();
  for (const e of Object.values(enc.maps)) for (const meth of e.methods) for (const m of meth.mons) out.add(m.species);
  return out;
}

let exclusive = { mine: new Set(), theirs: new Set(), other: null };
function computeExclusives() {
  exclusive = { mine: new Set(), theirs: new Set(), other: null };
  if (!state.otherEnc) return;
  const mine = wildSpecies(state.enc), theirs = wildSpecies(state.otherEnc);
  for (const sp of mine) if (!theirs.has(sp)) exclusive.mine.add(sp);
  for (const sp of theirs) if (!mine.has(sp)) exclusive.theirs.add(sp);
  exclusive.other = state.roms.find((r) => r.id === state.rom.counterpart);
}
const exclusiveTag = (sp) => (exclusive.mine.has(sp) ? `<span class="tag excl" title="Not in the wild in ${esc(exclusive.other.game)}">${esc(state.rom.game)} only</span>` : "");

// ---------- trainers ----------
const trainerTitle = (t) => (t.class && t.class !== t.name ? `${t.class} ${t.name}` : t.name);

function partyHtml(party) {
  return party.map((p) => `
    <div class="tr-mon"><img src="${iconUrl(p.species)}" alt="" width="32" height="32">
      <span><b>${esc(p.name)}</b>${p.item ? ` <small>@ ${esc(p.item)}</small>` : ""}
      ${p.moves ? `<small class="moves">${p.moves.map(esc).join(" · ")}</small>` : ""}</span>
      <span class="lv">Lv ${p.level}</span></div>`).join("");
}

// One line per team: icons with levels underneath.
function teamStrip(label, party) {
  return `<div class="team"><small>${esc(label)}</small><div class="team-mons">${party.map((p) => `
    <span title="${esc(p.name)}"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><i>${p.level}</i></span>`).join("")}</div></div>`;
}

function trainerTooltip(t) {
  const teams = t.variants;
  const body = teams
    ? teams.map((v) => teamStrip(v.label, v.party)).join("")
    : partyHtml(t.party);
  const rematches = (t.rematches || []).map((r, i) => teamStrip(`${t.class === "Leader" && state.rom.ds ? "Rematch" : `${/^IP[KG]/.test(state.rom.code) ? "Phone" : "VS Seeker"} rematch`} ${i + 1}`, r.party)).join("");
  return `<div class="tr-tip">
    <div class="tr-head"><img src="/api/${state.rom.id}/trainerpic/${t.pic}.png" alt="" width="64" height="64">
      <div><small>${esc(t.class)}</small><b>${esc(t.name)}</b>
        <div>${trainerBeaten(t) ? `<span class="tag beaten">Beaten</span>` : ""}${t.double ? `<span class="tag">Double battle</span>` : ""}${t.sight ? `<span class="tag sight">Sight ${t.sight}</span>` : ""}${t.trigger ? `<span class="tag">Starts on the marked tile</span>` : ""}</div>
        ${t.items.length ? `<small>Uses ${t.items.map(esc).join(", ")}</small>` : ""}</div></div>
    ${t.intro ? `<p class="tr-quote">“${esc(t.intro)}”</p>` : ""}
    <div class="tr-party">${body}</div>
    ${rematches ? `<div class="tr-rematch">${rematches}</div>` : ""}
    ${givesHtml(t.gives)}</div>`;
}

function trainerRow(key, t, place) {
  const lvs = t.party.map((p) => p.level);
  const lv = Math.min(...lvs) === Math.max(...lvs) ? `Lv ${lvs[0]}` : `Lv ${Math.min(...lvs)}–${Math.max(...lvs)}`;
  return `<div class="item-row trainer-row" data-item-map="${esc(key)}" data-x="${t.x}" data-y="${t.y}">
    ${t.gfx === null ? `<span class="npc-mini trigger-mini">!</span>` : `<img src="/api/${state.rom.id}/npc/${t.gfx}/down.png" alt="" class="npc-mini">`}
    <span>${esc(place || trainerTitle(t))}</span>
    <small>${t.party.length}× · ${lv}</small></div>`;
}

function trainersHtml(m) {
  const list = state.trainers.maps[m.key];
  if (!list || !list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Trainers</span><small>${list.length}</small></div>
    ${list.map((t) => trainerRow(m.key, t)).join("")}</div></div>`;
}

function trainerSearchHtml(q) {
  const hits = [], withMon = [];
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) {
      if (trainerTitle(t).toLowerCase().includes(q)) { hits.push({ key, t }); continue; }
      // Trainers whose team (any variant or rematch) has a Pokémon of that name.
      const teams = [t, ...(t.variants || []), ...(t.rematches || [])];
      const mon = teams.flatMap((v) => v.party).find((p) => p.name.toLowerCase().includes(q));
      if (mon && q.length >= 3) withMon.push({ key, t, mon });
    }
  }
  if (!hits.length && !withMon.length) return "";
  let html = "";
  if (hits.length) {
    html += `<h2>Trainers</h2>`;
    for (const { key, t } of hits.slice(0, 40)) html += trainerRow(key, t, `${trainerTitle(t)} — ${mapName(key)}`);
  }
  if (withMon.length) {
    html += `<h2>Trainers with ${esc(withMon[0].mon.name)}</h2>`;
    for (const { key, t } of withMon.slice(0, 40)) html += trainerRow(key, t, `${trainerTitle(t)} — ${mapName(key)}`);
  }
  return html;
}

// Pokémon that share a type, ability or egg group: "water", "type:water", "ability:levitate",
// "egg:monster". Without a prefix the query has to match a name exactly.
const GROUP_KINDS = [
  { prefix: "type", field: "types", title: (n) => `${n}-type Pokémon` },
  { prefix: "ability", field: "abilities", title: (n) => `Pokémon with ${n}` },
  { prefix: "egg", field: "eggGroups", title: (n) => `${n} egg group` },
];

function groupSearchHtml(q) {
  const m = q.match(/^(type|ability|egg|egg group)\s*:\s*(.+)$/);
  let html = "";
  for (const kind of GROUP_KINDS) {
    if (m && !(m[1] === kind.prefix || (m[1] === "egg group" && kind.prefix === "egg"))) continue;
    const want = m ? m[2] : q;
    const mons = state.dex.filter((d) => (d[kind.field] || []).some((x) => x.toLowerCase() === want));
    if (!mons.length) continue;
    const label = mons[0][kind.field].find((x) => x.toLowerCase() === want);
    const places = (d) => findSpecies(d.species).length + findSpecials(d.species).length;
    const wild = mons.filter(places);
    html += `<h2>${esc(kind.title(label))} (${wild.length} to find${mons.length > wild.length ? `, ${mons.length - wild.length} not in the wild` : ""})</h2>`;
    for (const d of wild) {
      const n = places(d);
      html += `<div class="mon-result"><div class="mon-title" data-dex="${d.species}" title="Open in the Pokédex"><img src="${iconUrl(d.species)}" alt="" width="32" height="32"><b>${esc(d.name)}</b><small>${n} place${n === 1 ? "" : "s"}</small>${findSpecies(d.species).length ? `<button type="button" class="heat-btn" data-heat="${d.species}">Show on map</button>` : ""}</div></div>`;
    }
  }
  return html;
}

function itemsHtml(m) {
  const list = state.items.maps[m.key];
  if (!list || !list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Items</span><small>${list.length}</small></div>
    ${list.map((it) => itemRow(m.key, it)).join("")}</div></div>`;
}

function itemSearchHtml(q) {
  const byName = new Map();
  const entry = (name, item) => {
    if (!byName.has(name)) byName.set(name, { item, places: [], shops: [], gifts: [] });
    return byName.get(name);
  };
  for (const [key, list] of Object.entries(state.items.maps)) {
    for (const it of list) if (it.name.toLowerCase().includes(q)) entry(it.name, it.item).places.push({ key, it });
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) {
      if (ev.kind !== "shop") continue;
      for (const it of ev.items) if (it.name.toLowerCase().includes(q)) entry(it.name, it.id).shops.push({ key, ev, it });
    }
  }
  // Handed over by people, trainers and vending machines; one row per map and kind.
  const gift = (key, x, y, g, label) => {
    if (!g.name.toLowerCase().includes(q)) return;
    const e = entry(g.name, g.item);
    if (!e.gifts.some((o) => o.key === key && o.label === label)) e.gifts.push({ key, x, y, label });
  };
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) for (const g of n.gives || []) gift(key, n.x, n.y, g, g.coins ? `Prize · ${givePrice(g)}` : g.price ? `Sold · ${givePrice(g)}` : "Gift");
    for (const sg of ppl.signs) for (const g of sg.gives || []) gift(key, sg.x, sg.y, g, `Vending machine · ${givePrice(g)}`);
  }
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) for (const g of t.gives || []) gift(key, t.x, t.y, g, `From ${t.name}`);
  }
  if (!byName.size) return "";
  let html = `<h2>Items</h2>`;
  for (const [name, { item, places, shops, gifts }] of [...byName].sort((a, b) => a[0].localeCompare(b[0])).slice(0, 20)) {
    const n = places.length + shops.length + gifts.length;
    html += `<div class="mon-result"><div class="mon-title"><img src="${itemIconUrl(item)}" alt="" width="24" height="24"><b>${esc(name)}</b><small>${n} place${n === 1 ? "" : "s"}</small></div>`;
    for (const s of shops) {
      html += `<div class="item-row" data-item-map="${esc(s.key)}" data-x="${s.ev.x}" data-y="${s.ev.y}"><img src="${itemIconUrl(s.it.id)}" alt="" width="24" height="24"><span>${esc(mapName(s.key))}</span><small class="price">Sold · ${money(s.it.price)}</small></div>`;
    }
    for (const g of gifts) {
      html += `<div class="item-row" data-item-map="${esc(g.key)}" data-x="${g.x}" data-y="${g.y}"><img src="${itemIconUrl(item)}" alt="" width="24" height="24"><span>${esc(mapName(g.key))}</span><small class="price">${esc(g.label)}</small></div>`;
    }
    for (const p of places) html += itemRow(p.key, p.it, `${mapName(p.key)}${qty(p.it)}`);
    html += `</div>`;
  }
  return html;
}

// "TM24" -> Set of places it can be found: on the ground, hidden, or in a shop.
function tmWhere() {
  const out = new Map();
  const add = (name, where) => {
    const m = /^(TM|HM)\d\d/.exec(name || "");
    if (!m) return;
    if (!out.has(m[0])) out.set(m[0], new Set());
    out.get(m[0]).add(where);
  };
  for (const [key, list] of Object.entries(state.items.maps)) for (const it of list) add(it.name, mapName(key));
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) for (const g of t.gives || []) add(g.name, `from ${t.name}`);
  }
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) {
      for (const g of n.gives || []) add(g.name, g.coins ? `${mapName(key)} (${g.coins} coins)` : `gift in ${mapName(key)}`);
    }
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) if (ev.kind === "shop") for (const it of ev.items) add(it.name, `${mapName(key)} (shop)`);
  }
  return out;
}

async function goToItem(key, x, y) {
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === key));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === key);
  await openWorld(w.id, { x: m.x + x, y: m.y + y, zoom: 1, select: key });
}

// ---------- Pokédex ----------
const TYPE_COLORS = {
  Normal: "#9a9a7a", Fighting: "#b5392f", Flying: "#9a86e0", Poison: "#9a429a", Ground: "#d4b25e",
  Rock: "#b39c3d", Bug: "#9aad26", Ghost: "#6a5690", Steel: "#b0b0c8", "???": "#5f8f86", Fire: "#ea7a34",
  Water: "#5a88e6", Grass: "#6cb84a", Electric: "#efc534", Psychic: "#ef5784", Ice: "#8fd2d2",
  Dragon: "#6c3cf0", Dark: "#6a5446",
};
const typeTag = (t) => `<span class="type" style="background:${TYPE_COLORS[t] || "#666"}">${esc(t)}</span>`;
const STAT_MAX = 255;

async function openDex(sp) {
  if (!state.dex.length) return;
  const panel = $("#dex");
  if (!state.dexCache.has(sp)) {
    try {
      state.dexCache.set(sp, await api(`/api/${state.rom.id}/dex/${sp}`));
    } catch {
      return;
    }
  }
  panel.innerHTML = dexHtml(state.dexCache.get(sp));
  panel.hidden = false;
  panel.scrollTop = 0;
  state.dexOpen = sp;
  writeHash();
}

function closeDex() {
  $("#dex").hidden = true;
  state.dexOpen = null;
  writeHash();
}

function dexListHtml() {
  const caught = caughtSet();
  const n = state.dex.filter((d) => caught.has(d.species)).length;
  return `<div class="dex-top"><b>Pokédex</b><span class="dex-count">Caught <b>${n}</b> / ${state.dex.length}</span><button type="button" class="dex-close" title="Close">×</button></div>
    <input id="dex-filter" type="search" placeholder="Filter by name, number or type" autocomplete="off">
    <label class="dex-missing"><input type="checkbox" id="dex-missing"> Only show the ones I still need</label>
    <div class="dex-list">${state.dex.map((d) => `
      <div class="dex-row${caught.has(d.species) ? " caught" : ""}" data-dex="${d.species}" data-filter="${esc(`${d.no} ${d.name} ${d.types.join(" ")}`.toLowerCase())}">
        <small>#${String(d.no).padStart(3, "0")}</small><img src="${iconUrl(d.species)}" alt="" width="32" height="32">
        <span>${esc(d.name)}</span><span class="types">${d.types.map(typeTag).join("")}</span>${catchButton(d.species, caught)}</div>`).join("")}</div>`;
}

// ---------- Pokédex checklist ----------
// What you've caught, per game, kept in this browser.
const caughtKey = () => `pokemap:caught:${state.rom.game || state.rom.id}`;
function caughtSet() {
  try { return new Set(JSON.parse(localStorage.getItem(caughtKey()) || "[]")); } catch { return new Set(); }
}
function toggleCaught(sp) {
  const set = caughtSet();
  set.has(sp) ? set.delete(sp) : set.add(sp);
  localStorage.setItem(caughtKey(), JSON.stringify([...set]));
  for (const el of document.querySelectorAll(`[data-catch="${sp}"]`)) {
    el.classList.toggle("on", set.has(sp));
    el.closest(".dex-row")?.classList.toggle("caught", set.has(sp));
  }
  const count = $("#dex .dex-count b");
  if (count) count.textContent = state.dex.filter((d) => set.has(d.species)).length;
  filterDexList();
  drawMissing(state.world);
  if (state.selected) for (const el of document.querySelectorAll(`#details .mon[data-species="${sp}"]`)) el.classList.toggle("caught", set.has(sp));
}
const catchButton = (sp, caught) => `<button type="button" class="catch${caught.has(sp) ? " on" : ""}" data-catch="${sp}" title="Caught it"></button>`;

function filterDexList() {
  const box = $("#dex-filter");
  if (!box) return;
  const q = box.value.trim().toLowerCase();
  const missing = $("#dex-missing") && $("#dex-missing").checked;
  for (const row of $("#dex").querySelectorAll(".dex-row")) {
    row.hidden = (q && !row.dataset.filter.includes(q)) || (missing && row.classList.contains("caught"));
  }
}

// Outline every map that still has a wild Pokémon you haven't caught.
function drawMissing(w) {
  missingLayer.clearLayers();
  if (!w || !$("#opt-missing").checked) return;
  const caught = caughtSet();
  for (const m of w.maps) {
    const e = state.enc.maps[m.key];
    if (!e) continue;
    const need = new Set();
    for (const meth of e.methods) for (const mon of meth.mons) if (!caught.has(mon.species)) need.add(mon.species);
    if (!need.size) continue;
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    L.rectangle(b, { color: "#5ad1ff", weight: 2, dashArray: "6 4", fillColor: "#5ad1ff", fillOpacity: 0.08, interactive: false }).addTo(missingLayer);
    L.marker(ll(m.x * MT + 4, m.y * MT + 4), {
      interactive: false,
      icon: L.divIcon({ className: "missing-tag", html: `<div>${[...need].slice(0, 6).map((sp) => `<img src="${iconUrl(sp)}" alt="">`).join("")}${need.size > 6 ? `<b>+${need.size - 6}</b>` : ""}</div>`, iconSize: [0, 0] }),
    }).addTo(missingLayer);
  }
}

function dexHtml(d) {
  const total = Object.values(d.stats).reduce((a, b) => a + b, 0);
  const stats = Object.entries(d.stats).map(([k, v]) => `
    <div class="stat"><span>${k}</span><b>${v}</b><i><u style="width:${(v / STAT_MAX) * 100}%;background:hsl(${Math.min(v, 150) * 0.9},65%,48%)"></u></i></div>`).join("");
  const chain = d.chain.length > 1 ? `<div class="dex-sec">Evolution</div><div class="evo">${d.chain.map((stage, i) => `
    ${i ? `<div class="evo-arrow">→</div>` : ""}<div class="evo-stage">${stage.map((e) => `
      <div class="evo-mon ${e.species === d.species ? "cur" : ""}" data-dex="${e.species}">
        <img src="${iconUrl(e.species)}" alt="" width="32" height="32"><span>${esc(e.name)}</span>
        ${e.how ? `<small>${esc(e.how)}</small>` : ""}</div>`).join("")}</div>`).join("")}</div>` : "";
  const wild = findSpecies(d.species), specials = findSpecials(d.species), roam = roamerInfo(d.species);
  const roamRows = roam ? `<div class="dex-version">Roams ${esc((state.rom.worlds[0] || {}).name || "the region")}'s routes after you enter the Hall of Fame, ${esc(roam.note)}. It moves to a
    neighbouring route each time you change maps and flees from battle.</div>` +
    roam.routes.map((key) => `<div class="item place" data-map="${esc(key)}"><span>${esc(mapName(key))}</span><small>Roaming · Lv ${roam.level}</small></div>`).join("") : "";
  const where = wild.length || specials.length || roam
    ? roamRows + specials.map(specialRow).join("") + wild.map((p) => `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`).join("")
    : `<div class="muted">Not found in the wild in this game: evolve, breed or trade for it.</div>`;
  let version = "";
  if (exclusive.other && exclusive.mine.has(d.species)) {
    version = `<div class="dex-version">Only in the wild in ${esc(state.rom.game)}, not in ${esc(exclusive.other.game)}.</div>`;
  } else if (exclusive.other && exclusive.theirs.has(d.species)) {
    const there = [];
    for (const [key, e] of Object.entries(state.otherEnc.maps)) {
      for (const meth of e.methods) for (const m of meth.mons) if (m.species === d.species) there.push({ key, label: meth.label, ...m });
    }
    version = `<div class="dex-version">${esc(exclusive.other.game)} exclusive. There it's found at:</div>` +
      there.sort((a, b) => b.chance - a.chance).map((p) => `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`).join("");
  }
  const find = (prefix, n) => `<a class="dex-find" data-search="${esc(prefix)}:${esc(n.toLowerCase())}" title="Pokémon that share this">${esc(n)}</a>`;
  const facts = [
    ["Height", `${d.height ?? "?"} m`], ["Weight", `${d.weight ?? "?"} kg`],
    ["Abilities", d.abilities.map((a) => find("ability", a)).join(" / ") || "—"], ["Gender", d.gender],
    ["Catch rate", d.catchRate], ["Base EXP", d.expYield], ["Growth", d.growth],
    ["Egg groups", d.eggGroups.map((g) => find("egg", g)).join(", ") || "—"], ["Hatch", `${d.eggCycles} cycles`],
    ["EV yield", Object.entries(d.evYield).map(([k, v]) => `${v} ${k}`).join(", ") || "—"],
  ];
  if (d.items.length) facts.push(["Held items", d.items.map((i) => `${esc(i.name)} (${i.chance}%)`).join(", ")]);
  const moveRow = (first, m, note = "") => `<tr>${first === null ? "" : `<td>${first}</td>`}<td>${esc(m.name)}${note}</td><td>${typeTag(m.type)}</td>
    <td>${m.power > 1 ? m.power : "—"}</td><td>${m.accuracy ? m.accuracy : "—"}</td><td>${m.pp}</td></tr>`;
  const moveTable = (head, rows) => `<table class="moves"><thead><tr>${head === null ? "" : `<th>${head}</th>`}<th>Move</th><th>Type</th><th>Pow</th><th>Acc</th><th>PP</th></tr></thead><tbody>${rows}</tbody></table>`;
  const moves = d.learnset.map((m) => moveRow(m.level, m)).join("");
  const tmPlaces = tmWhere();
  const tmhm = (d.tmhm || []).map((m) => {
    const where = tmPlaces.get(m.tm);
    return moveRow(m.tm, m, where ? `<small class="tm-where">${esc([...where].join(" · "))}</small>` : "");
  }).join("");
  const egg = (d.eggMoves || []).map((m) => moveRow(null, m)).join("");
  return `<div class="dex-top"><button type="button" class="dex-back" title="All Pokémon">☰ All</button>
      <b>#${String(d.no).padStart(3, "0")}</b><button type="button" class="dex-close" title="Close">×</button></div>
    <div class="dex-head"><div class="dex-pic"><img src="${pokePicUrl(d.species)}" alt="" width="96" height="96" data-species="${d.species}">
      <button type="button" class="shiny-btn" title="Show the shiny colours">✦</button></div>
      <div><h3>${esc(d.name)}</h3><small>${esc(d.category || "")} Pokémon</small><div>${d.types.map(typeTag).join("")}</div></div>
      ${catchButton(d.species, caughtSet())}</div>
    ${d.description ? `<p class="dex-desc">${esc(d.description)}</p>` : ""}
    <div class="dex-sec">Base stats <small>total ${total}</small></div><div class="stats">${stats}</div>
    <dl class="facts">${facts.map(([k, v]) => `<dt>${k}</dt><dd>${typeof v === "string" && v.includes("<") ? v : esc(v)}</dd>`).join("")}</dl>
    ${chain}
    <div class="dex-sec">Where to find${wild.length || roam ? ` <button type="button" class="heat-btn" data-heat="${d.species}">Show on map</button>` : ""}</div><div class="dex-where">${where}${version}</div>
    <div class="dex-sec">Level-up moves</div>
    ${moveTable("Lv", moves)}
    ${tmhm ? `<div class="dex-sec">TM &amp; HM moves <small>${d.tmhm.length}</small></div>${moveTable("", tmhm)}` : ""}
    ${egg ? `<div class="dex-sec">Egg moves <small>bred from a parent that knows them</small></div>${moveTable(null, egg)}` : ""}`;
}

$("#dex").addEventListener("click", (e) => {
  const sh = e.target.closest(".shiny-btn");
  if (sh) {
    const img = sh.parentNode.querySelector("img");
    const on = sh.classList.toggle("on");
    img.src = `/api/${state.rom.id}/pokepic/${img.dataset.species}${on ? "-shiny" : ""}.png`;
    sh.title = on ? "Show the normal colours" : "Show the shiny colours";
    return;
  }
  const ct = e.target.closest("[data-catch]");
  if (ct) return toggleCaught(+ct.dataset.catch);
  const fs = e.target.closest("[data-search]");
  if (fs) {
    $("#search").value = fs.dataset.search;
    renderList();
    if (narrow()) document.body.classList.add("sidebar-open");
    return;
  }
  if (e.target.closest(".dex-close")) return closeDex();
  const heatBtn = e.target.closest(".heat-btn");
  if (heatBtn) return showHeat(+heatBtn.dataset.heat);
  if (e.target.closest(".dex-back")) {
    $("#dex").innerHTML = dexListHtml();
    $("#dex").scrollTop = 0;
    return;
  }
  const dx = e.target.closest("[data-dex]");
  if (dx) return openDex(+dx.dataset.dex);
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const mk = e.target.closest("[data-map]");
  if (mk) return goToMap(mk.dataset.map);
});
$("#dex").addEventListener("input", (e) => {
  if (e.target.id === "dex-filter" || e.target.id === "dex-missing") filterDexList();
});
$("#dex-open").addEventListener("click", () => {
  if (!state.dex.length) return;
  $("#dex").innerHTML = dexListHtml();
  $("#dex").hidden = false;
  $("#dex").scrollTop = 0;
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeDex(); });

// ---------- sidebar ----------
// Compare names without accents or case, so "pokemon center" finds "Pokémon Center".
const fold = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[’']/g, "").toLowerCase();
function mapSearch(worlds, q) {
  const want = fold(q).replace(/\bpoke ?cent(er|re)s?\b/, "pokemon center").replace(/\bpokemarts?\b/, "poke mart");
  const words = want.split(/\s+/).filter(Boolean);
  const hits = [];
  for (const w of worlds) {
    const names = w.maps.length > 1 ? [...new Set(w.maps.map((m) => m.name))] : [w.name];
    if (w.maps.length > 1 && fold(w.name).includes(want) && !names.some((n) => fold(n).includes(want))) names.push(w.name);
    for (const n of names) if (words.every((x) => fold(n).includes(x))) hits.push({ w, n });
  }
  // The exact name, then names starting with it, then outdoors before indoors, then 2 before 10.
  const rank = ({ w, n }) => (fold(n) === want ? 0 : fold(n).startsWith(want) ? 1 : 2) * 2 + (w.kind === "interior" ? 1 : 0);
  return hits.sort((a, b) => rank(a) - rank(b) || a.n.localeCompare(b.n, "en", { numeric: true }));
}
function renderList() {
  const q = $("#search").value.trim().toLowerCase();
  const list = $("#world-list");
  const worlds = state.rom ? state.rom.worlds : [];
  const cur = state.world && state.world.id;
  let html = "";

  if (q) {
    html += groupSearchHtml(q);
    html += pokemonSearchHtml(q);
    html += trainerSearchHtml(q);
    html += itemSearchHtml(q);
    const hits = mapSearch(worlds, q);
    if (hits.length) html += `<h2>${hits.length} map${hits.length === 1 ? "" : "s"}</h2>`;
    else if (!html) html += `<h2>Nothing found</h2>`;
    for (const { w, n } of hits.slice(0, 300)) {
      const sub = w.maps.length > 1 ? w.name : (w.kind === "interior" ? "interior" : "");
      html += `<div class="item" data-world="${esc(w.id)}" data-map-name="${esc(n)}"><span>${esc(w.maps.length > 1 ? n : w.name)}</span><small>${esc(sub)}</small></div>`;
    }
  } else {
    const outdoor = worlds.filter((w) => w.kind === "overworld");
    const indoor = worlds.filter((w) => w.kind === "interior");
    html += `<h2>Outdoor areas</h2>`;
    for (const w of outdoor) {
      html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small>${w.maps.length > 1 ? w.maps.length + " maps" : ""}</small></div>`;
    }
    // Group interiors by base name, e.g. all Silph Co. floors together.
    const groups = new Map();
    for (const w of indoor) {
      const base = w.base || w.name.replace(/ \(\d+\)$/, "");
      if (!groups.has(base)) groups.set(base, []);
      groups.get(base).push(w);
    }
    html += `<h2>Interiors</h2>`;
    for (const [base, ws] of [...groups].sort((a, b) => a[0].localeCompare(b[0]))) {
      if (ws.length === 1) {
        const w = ws[0];
        html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small class="nerd-only">${w.width}×${w.height}</small></div>`;
      } else {
        const open = ws.some((w) => w.id === cur) ? "open" : "";
        html += `<details ${open}><summary><div class="item"><span>${esc(base)}</span><small>${ws.length}</small></div></summary><div class="sub">`;
        ws.sort((a, b) => a.name.localeCompare(b.name, "en", { numeric: true }));
        for (const w of ws) {
          html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small class="nerd-only">${w.width}×${w.height}</small></div>`;
        }
        html += `</div></details>`;
      }
    }
  }
  list.innerHTML = html;
}

$("#world-list").addEventListener("click", async (e) => {
  const heatBtn = e.target.closest(".heat-btn");
  if (heatBtn) return showHeat(+heatBtn.dataset.heat);
  const dx = e.target.closest("[data-dex]");
  if (dx) return openDex(+dx.dataset.dex);
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const mk = e.target.closest("[data-map]");
  if (mk) return goToMap(mk.dataset.map);
  const it = e.target.closest(".item[data-world]");
  if (!it) return;
  const wid = it.dataset.world;
  const name = it.dataset.mapName;
  const w = state.rom.worlds.find((ww) => ww.id === wid);
  const m = name && w.maps.find((mm) => mm.name === name);
  if (m && w.maps.length > 1) return goToMap(m.key);
  openWorld(wid);
});

$("#search").addEventListener("input", renderList);

// ---------- map events ----------
map.on("mousemove", (e) => {
  const px = e.latlng.lng, py = -e.latlng.lat;
  const hit = mapAt(px, py);
  $("#cursor-info").innerHTML = hit
    ? `<b>${esc(state.world.maps.length > 1 ? hit.m.name : state.world.name)}</b><span class="nerd-only"> &nbsp;x ${hit.lx}, y ${hit.ly} &nbsp;· map ${hit.m.key}</span>${tileInfoLine(hit)}`
    : isNerd() ? `x ${Math.floor(px / MT)}, y ${Math.floor(py / MT)}` : "";
});
map.on("mouseout", () => { $("#cursor-info").innerHTML = ""; });

// ---------- terrain overlay and tile inspector ----------
const tileInfos = new Map(); // map key -> Promise | data
function tileInfoLine(hit) {
  if (!$("#opt-terrain").checked) return "";
  const key = hit.m.key;
  const info = tileInfos.get(key);
  if (!info) {
    tileInfos.set(key, api(`/api/${state.rom.id}/tileinfo/${encodeURIComponent(key)}`).then((d) => tileInfos.set(key, d)));
    return "";
  }
  if (info instanceof Promise) return "";
  const i = hit.ly * info.w + hit.lx;
  const enc = ["", " · wild: land", " · wild: water"][info.encounter[i]] || "";
  return `<br><small>metatile ${info.metatile[i]} · ${esc(info.behaviorNames[info.behavior[i]])} · ${info.collision[i] ? "blocked" : "walkable"} · elevation ${info.elevation[i]}${enc}</small>`;
}

function drawTerrain(w) {
  terrainLayer.clearLayers();
  if (!w || !$("#opt-terrain").checked) return;
  for (const m of w.maps) {
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    L.imageOverlay(`/api/${state.rom.id}/terrain/${encodeURIComponent(m.key)}.png`, b, { className: "terrain-mask" }).addTo(terrainLayer);
  }
}

map.on("click", (e) => {
  const hit = mapAt(e.latlng.lng, -e.latlng.lat);
  if (hit) selectMap(hit.m.key);
});

// Hide labels that would cover another one, routes before towns.
function thinLabels() {
  const spans = [...map.getContainer().querySelectorAll(".map-label span")];
  for (const s of spans) s.style.visibility = "";
  const taken = [];
  const boxes = spans.map((s) => ({ s, r: s.getBoundingClientRect(), major: !!s.closest(".major") }));
  for (const { s, r } of boxes.sort((a, b) => b.major - a.major)) {
    if (!r.width) continue;
    const hit = taken.some((t) => r.left < t.right && r.right > t.left && r.top < t.bottom && r.bottom > t.top);
    if (hit) s.style.visibility = "hidden"; else taken.push(r);
  }
}
map.on("moveend zoomend", () => requestAnimationFrame(thinLabels));

function updateZoomClasses() {
  const z = map.getZoom();
  const el = map.getContainer();
  el.classList.toggle("zoomed-out", z < -2);
  el.classList.toggle("very-zoomed-out", z < -4);
  // Scaled tiles end between two screen pixels, which leaves thin lines between them.
  el.classList.toggle("tile-overlap", (Math.pow(2, z % 1) * window.devicePixelRatio) % 1 !== 0);
  const showWarps = $("#opt-warps").checked && z >= -1;
  if (showWarps && !map.hasLayer(warpsLayer)) warpsLayer.addTo(map);
  if (!showWarps && map.hasLayer(warpsLayer)) map.removeLayer(warpsLayer);
  for (const [layer, opt] of [[itemsLayer, "#opt-items"], [hiddenItemsLayer, "#opt-hidden"], [trainersLayer, "#opt-trainers"],
    [specialsLayer, "#opt-specials"], [shopsLayer, "#opt-shops"], [npcsLayer, "#opt-npcs"], [signsLayer, "#opt-signs"],
    [obstaclesLayer, "#opt-obstacles"]]) {
    const show = $(opt).checked && z >= -2;
    if (show && !map.hasLayer(layer)) layer.addTo(map);
    if (!show && map.hasLayer(layer)) map.removeLayer(layer);
  }
  // Item balls cover exactly one map tile: 16 px at zoom 0.
  el.style.setProperty("--tile-scale", Math.max(0.75, Math.pow(2, z)));
  const showSpawns = $("#opt-spawns").checked && z >= -2;
  if (showSpawns && !map.hasLayer(spawnsLayer)) spawnsLayer.addTo(map);
  if (!showSpawns && map.hasLayer(spawnsLayer)) map.removeLayer(spawnsLayer);
  // Pokémon icons grow with the map: 32 px at zoom 0, between 24 and 48 px.
  el.style.setProperty("--spawn-scale", Math.min(1.5, Math.max(0.75, Math.pow(2, z))));
}
map.on("zoomend", updateZoomClasses);
map.on("moveend", writeHash);

$("#opt-labels").addEventListener("change", (e) => map.getContainer().classList.toggle("hide-labels", !e.target.checked));
$("#opt-borders").addEventListener("change", (e) => e.target.checked ? bordersLayer.addTo(map) : map.removeLayer(bordersLayer));
$("#opt-warps").addEventListener("change", updateZoomClasses);
$("#opt-spawns").addEventListener("change", updateZoomClasses);
$("#opt-items").addEventListener("change", updateZoomClasses);
$("#opt-hidden").addEventListener("change", updateZoomClasses);
$("#opt-trainers").addEventListener("change", updateZoomClasses);
$("#opt-specials").addEventListener("change", updateZoomClasses);
$("#opt-shops").addEventListener("change", updateZoomClasses);
$("#opt-npcs").addEventListener("change", updateZoomClasses);
$("#opt-signs").addEventListener("change", updateZoomClasses);
$("#opt-obstacles").addEventListener("change", updateZoomClasses);
$("#opt-sight").addEventListener("change", () => drawAllSight(state.world));
$("#opt-missing").addEventListener("change", () => drawMissing(state.world));
$("#opt-terrain").addEventListener("change", () => drawTerrain(state.world));
$("#opt-anim").addEventListener("change", () => { animTiles.clear(); if (tileLayer) tileLayer.redraw(); });
$("#opt-grid").addEventListener("change", (e) => e.target.checked ? gridLayer.addTo(map) : map.removeLayer(gridLayer));

// ---------- URL hash: #rom/world/zoom/x/y ----------
let hashLock = false;
// #rom/world/zoom/x/y[/map][?dex=25&heat=16&show=sight,terrain&hide=spawns]: enough to send
// someone exactly what you're looking at.
const LAYER_OPTS = [...document.querySelectorAll("#layers input[id^=opt-]")].map((el) => ({ el, on: el.defaultChecked }));
function writeHash() {
  if (hashLock || !state.rom || !state.world) return;
  const c = map.getCenter();
  const x = (c.lng / MT).toFixed(1), y = (-c.lat / MT).toFixed(1);
  const sel = state.selected ? `/${state.selected}` : "";
  const q = new URLSearchParams();
  if (state.dexOpen) q.set("dex", state.dexOpen);
  if (state.heat) q.set("heat", state.heat);
  const show = LAYER_OPTS.filter((o) => o.el.checked && !o.on).map((o) => o.el.id.slice(4));
  const hide = LAYER_OPTS.filter((o) => !o.el.checked && o.on).map((o) => o.el.id.slice(4));
  if (show.length) q.set("show", show.join(","));
  if (hide.length) q.set("hide", hide.join(","));
  const qs = q.toString().replace(/%2C/g, ",");
  history.replaceState(null, "", `#${state.rom.id}/${state.world.id}/${map.getZoom()}/${x}/${y}${sel}${qs ? `?${qs}` : ""}`);
}

function readHash() {
  const [path, qs = ""] = location.hash.slice(1).split("?");
  const [rom, world, z, x, y, select] = decodeURIComponent(path).split("/");
  const q = new URLSearchParams(qs);
  return { rom, world, select, zoom: z !== undefined ? +z : undefined, x: x !== undefined ? +x - 0.5 : undefined, y: y !== undefined ? +y - 0.5 : undefined,
    dex: q.get("dex") ? +q.get("dex") : null, heat: q.get("heat") ? +q.get("heat") : null,
    show: (q.get("show") || "").split(",").filter(Boolean), hide: (q.get("hide") || "").split(",").filter(Boolean) };
}

// Layer toggles from a shared link, before the map is drawn.
function applyLayerOpts(h) {
  for (const [ids, on] of [[h.show, true], [h.hide, false]]) {
    for (const id of ids) {
      const el = document.getElementById(`opt-${id}`);
      if (el && el.checked !== on) { el.checked = on; el.dispatchEvent(new Event("change")); }
    }
  }
}
for (const o of LAYER_OPTS) o.el.addEventListener("change", () => writeHash());
// ---------- phones ----------
// On narrow screens the sidebar is a drawer and the layers panel folds away behind a button.
const narrow = () => window.matchMedia("(max-width: 760px)").matches;
$("#menu-btn").addEventListener("click", () => document.body.classList.toggle("sidebar-open"));
$("#layers-btn").addEventListener("click", () => {
  const open = document.body.classList.toggle("layers-open");
  if (!narrow()) localStorage.setItem("pokemap-layers", open ? "open" : "closed");
});
if (!narrow() && localStorage.getItem("pokemap-layers") !== "closed") document.body.classList.add("layers-open");

// ---------- details for nerds ----------
const isNerd = () => $("#nerd").checked;
$("#nerd").checked = localStorage.getItem("pokemap-nerd") === "1";
document.body.classList.toggle("nerd", isNerd());
$("#nerd").addEventListener("change", () => {
  localStorage.setItem("pokemap-nerd", isNerd() ? "1" : "0");
  document.body.classList.toggle("nerd", isNerd());
  fillRomSelect();
});
function fillRomSelect() {
  $("#rom-select").innerHTML = state.roms.map((r) => {
    const game = r.game && r.game !== r.title ? `Pokémon ${r.game}` : r.title;
    // Two dumps of one game need something to tell them apart.
    const twin = state.roms.some((o) => o !== r && o.game === r.game);
    return `<option value="${esc(r.id)}">${esc(game)}${isNerd() || twin ? ` (${esc(r.code)} v1.${r.version})` : ""}</option>`;
  }).join("");
  if (state.rom) $("#rom-select").value = state.rom.id;
}

// ---------- first visit ----------
function showHint() {
  if (localStorage.getItem("pokemap-hint")) return;
  $("#hint span").innerHTML = narrow()
    ? "<b>Tap</b> a Pokémon, trainer or item to see more, or a <b>door</b> to go inside. Pinch to zoom in."
    : "<b>Scroll</b> to zoom in. <b>Hover</b> over a Pokémon, trainer or item to see more, and <b>click a door</b> to go inside.";
  $("#hint").hidden = false;
}
$("#hint button").addEventListener("click", () => {
  $("#hint").hidden = true;
  localStorage.setItem("pokemap-hint", "seen");
});

// ---------- don't get lost ----------
// When a move ends on empty space, glide back to the nearest map.
let rescuedFrom = null;
map.on("moveend", () => {
  const w = state.world;
  if (!w || hashLock) return;
  const view = map.getBounds().pad(-0.25); // the middle half
  const cx = view.getCenter().lng / MT, cy = -view.getCenter().lat / MT;
  const vw = (view.getEast() - view.getWest()) / MT, vh = (view.getNorth() - view.getSouth()) / MT;
  let best = null;
  for (const m of w.maps) {
    const dx = Math.max(m.x - cx, 0, cx - m.x - m.w), dy = Math.max(m.y - cy, 0, cy - m.y - m.h);
    if (dx < vw / 2 && dy < vh / 2) { rescuedFrom = null; return; }
    if (!best || Math.hypot(dx, dy) < best.d) best = { m, d: Math.hypot(dx, dy) };
  }
  const at = `${cx.toFixed(1)},${cy.toFixed(1)}`;
  if (!best || rescuedFrom === at) return; // it didn't help last time
  rescuedFrom = at;
  // Far enough in to fill about half the view.
  const { m } = best, inX = Math.min(m.w / 2, vw / 4), inY = Math.min(m.h / 2, vh / 4);
  const x = Math.max(m.x + inX, Math.min(cx, m.x + m.w - inX)), y = Math.max(m.y + inY, Math.min(cy, m.y + m.h - inY));
  setTimeout(() => map.panTo(ll(x * MT, y * MT), { animate: true, duration: 0.4 }), 0);
});
map.on("click dragstart", () => { if (narrow()) document.body.classList.remove("sidebar-open", "layers-open"); });
// A tooltip near the edge would be cut off: put it where it fits. Beside or under the marker if
// there's room, else as close as it goes.
map.on("tooltipopen", (e) => {
  const el = e.tooltip.getElement();
  if (!el || e.tooltip.options.sticky) return;
  el.style.translate = "";
  el.classList.remove("moved");
  const r = el.getBoundingClientRect(), box = map.getContainer().getBoundingClientRect(), pad = 8;
  const top = Math.max(box.top, $("#title-chip").getBoundingClientRect().bottom) + pad;
  const panel = $("#layers").getBoundingClientRect(); // no size while it's folded away
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(v, hi));
  const place = (x, y) => {
    y = clamp(y, top, Math.max(top, box.bottom - pad - r.height));
    const right = panel.width && y < panel.bottom ? panel.left : box.right;
    return { x, y, fits: x >= box.left + pad && x + r.width <= right - pad, right };
  };
  const p = map.latLngToContainerPoint(e.tooltip.getLatLng());
  const px = box.left + p.x, py = box.top + p.y, half = MT * Math.max(1, map.getZoomScale(map.getZoom(), 0));
  const stay = place(r.left, r.top);
  if (stay.fits && stay.y === r.top) return;
  const options = [
    ...(r.top >= top ? [place(clamp(r.left, box.left + pad, stay.right - pad - r.width), r.top)] : []), // slide sideways
    place(px + half, py - r.height / 2), place(px - half - r.width, py - r.height / 2), // beside
    ...(py + half + r.height <= box.bottom - pad ? [place(clamp(px - r.width / 2, box.left + pad, stay.right - pad - r.width), py + half / 2)] : []), // under
  ];
  const best = options.find((o) => o.fits) || place(clamp(r.left, box.left + pad, stay.right - pad - r.width), r.top);
  el.style.translate = `${best.x - r.left}px ${best.y - r.top}px`;
  el.classList.add("moved");
});
$("#world-list").addEventListener("click", (e) => {
  // Picking a place in the list shows it: close the drawer so the map is visible.
  if (narrow() && e.target.closest("[data-world], [data-map], [data-item-map], [data-world-id]")) {
    setTimeout(() => document.body.classList.remove("sidebar-open"), 50);
  }
});

$("#share").addEventListener("click", async (e) => {
  e.preventDefault();
  writeHash();
  try {
    await navigator.clipboard.writeText(location.href);
    e.target.textContent = "Link copied!";
  } catch {
    prompt("Copy this link:", location.href);
  }
  setTimeout(() => { e.target.textContent = "Copy link to this view"; }, 1500);
});

// ---------- boot ----------
async function selectRom(id, view = {}) {
  state.rom = state.roms.find((r) => r.id === id) || state.roms[0];
  $("#rom-select").value = state.rom.id;
  // DS games have maps but no game data yet: hide the toggles that would do nothing.
  document.body.classList.toggle("ds-rom", !!state.rom.ds);
  document.body.classList.toggle("no-people", !!state.rom.ds && !state.rom.people);
  try {
    state.enc = await api(`/api/${state.rom.id}/encounters`);
  } catch {
    state.enc = { maps: {}, species: {} };
  }
  document.body.classList.toggle("no-enc", !Object.keys(state.enc.maps).length);
  try {
    state.items = await api(`/api/${state.rom.id}/items`);
  } catch {
    state.items = { maps: {} };
  }
  try {
    state.trainers = await api(`/api/${state.rom.id}/trainers`);
  } catch {
    state.trainers = { maps: {} };
  }
  try {
    state.events = await api(`/api/${state.rom.id}/events`);
  } catch {
    state.events = { maps: {} };
  }
  try {
    state.npcs = await api(`/api/${state.rom.id}/npcs`);
  } catch {
    state.npcs = { maps: {} };
  }
  state.otherEnc = null;
  if (state.rom.counterpart) {
    try {
      state.otherEnc = await api(`/api/${state.rom.counterpart}/encounters`);
    } catch {
      state.otherEnc = null;
    }
  }
  computeExclusives();
  sheetSizes.clear();
  tileInfos.clear();
  try {
    const dex = await api(`/api/${state.rom.id}/dex`);
    state.dex = dex.species;
    state.moveNames = dex.moves || [];
    state.itemNames = dex.items || {};
  } catch {
    state.dex = [];
  }
  state.dexCache.clear();
  closeDex();
  loadStoredSave();
  renderSaveCard();
  const wid = view.world && state.rom.worlds.some((w) => w.id === view.world) ? view.world : state.rom.worlds[0].id;
  hashLock = true;
  try {
    await openWorld(wid, view.world === wid ? view : {});
  } finally {
    hashLock = false;
    writeHash();
  }
}

$("#rom-select").addEventListener("change", (e) => selectRom(e.target.value));

(async function boot() {
  let data;
  try {
    data = await api("/api/roms");
  } catch (err) {
    showEmpty(`Could not reach the backend.<br><small>${esc(err.message)}</small>`);
    return;
  }
  state.roms = data.roms;
  if (!state.roms.length) {
    const why = data.errors.map((e) => `${esc(e.file)}: ${esc(e.error)}`).join("<br>");
    showEmpty(`No supported ROMs found.<br>Put a FireRed or LeafGreen <code>.gba</code> file in the <code>roms</code> folder and restart the server.${why ? `<br><br><small>${why}</small>` : ""}`);
    return;
  }
  fillRomSelect();
  const h = readHash();
  applyLayerOpts(h);
  state.heat = h.heat;
  await selectRom(h.rom, h);
  if (h.dex) openDex(h.dex);
  showHint();
})();

function showEmpty(html) {
  $("#empty").innerHTML = `<div>${html}</div>`;
  $("#empty").hidden = false;
}
