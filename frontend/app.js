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
  detailCache: new Map(),
  selected: null,     // selected map key
  enc: { maps: {}, species: {} }, // wild encounters of the current ROM
  items: { maps: {} },             // ground and hidden items of the current ROM
  trainers: { maps: {} },          // trainers standing on maps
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
const bordersLayer = L.layerGroup().addTo(map);
const labelsLayer = L.layerGroup().addTo(map);
const warpsLayer = L.layerGroup();
const spawnsLayer = L.layerGroup();
const itemsLayer = L.layerGroup();
const hiddenItemsLayer = L.layerGroup();
const trainersLayer = L.layerGroup();
const sightLayer = L.layerGroup().addTo(map);
const highlightLayer = L.layerGroup().addTo(map);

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

// ---------- world display ----------
async function openWorld(id, view = {}) {
  const w = await getWorld(id);
  state.world = w;
  state.selected = null;
  $("#details").hidden = true;

  const W = w.width * MT, H = w.height * MT;
  const bounds = L.latLngBounds(ll(0, H), ll(W, 0));

  if (tileLayer) map.removeLayer(tileLayer);
  tileLayer = L.tileLayer(`/api/${state.rom.id}/tiles/${encodeURIComponent(w.id)}/{z}/{x}/{y}.png`, {
    tileSize: 256, minZoom: -6, maxZoom: 3, minNativeZoom: w.minZoom, maxNativeZoom: w.maxZoom,
    noWrap: true, bounds, keepBuffer: 4,
  }).addTo(map);

  map.setMaxBounds(bounds.pad(0.5));
  const fit = map.getBoundsZoom(bounds, false, L.point(40, 40));
  map.setMinZoom(Math.max(-6, Math.floor(fit) - 1));

  drawOverlays(w);
  $("#title-chip").textContent = w.name;
  $("#download").href = `/api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`;
  $("#download").download = `${w.name}.png`;
  renderList();

  if (view.x !== undefined) {
    map.setView(ll(view.x * MT + MT / 2, view.y * MT + MT / 2), view.zoom ?? 1, { animate: false });
  } else {
    map.fitBounds(bounds, { padding: [40, 40], animate: false });
  }
  if (view.select) selectMap(view.select);
  else if (w.maps.length === 1) selectMap(w.maps[0].key);
  updateZoomClasses();
  writeHash();
}

function drawOverlays(w) {
  bordersLayer.clearLayers();
  labelsLayer.clearLayers();
  warpsLayer.clearLayers();
  spawnsLayer.clearLayers();
  itemsLayer.clearLayers();
  hiddenItemsLayer.clearLayers();
  trainersLayer.clearLayers();
  sightLayer.clearLayers();
  highlightLayer.clearLayers();
  const multi = w.maps.length > 1;

  for (const m of w.maps) {
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    if (multi) {
      L.rectangle(b, { color: "#fff", weight: 1, opacity: 0.35, fill: false, interactive: false })
        .addTo(bordersLayer);
      const major = m.mapType === 1 || m.mapType === 2;
      L.marker(b.getCenter(), {
        interactive: false,
        icon: L.divIcon({ className: `map-label ${major ? "major" : "minor"}`, html: `<span>${esc(m.name)}</span>`, iconSize: [0, 0] }),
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
      const mk = L.marker(ll(wp.x * MT + MT / 2, top * MT), {
        icon: L.divIcon({ className: "warp-icon", html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(wp.destName ? `→ ${esc(wp.destName)}` : `→ map ${wp.destMap}`, { direction: "top", offset: [0, -2] });
      mk.on("mouseover", (e) => animateDoor(e.target, true));
      mk.on("mouseout", (e) => animateDoor(e.target, false));
      if (wp.destWorld) {
        mk.on("click", () => openWorld(wp.destWorld, { x: wp.destX, y: wp.destY, zoom: 1 }));
      }
      mk.addTo(warpsLayer);
    }
    for (const sp of m.spawns || []) {
      // Anchor at the bottom-centre of the tile so the Pokémon stands on it.
      const mk = L.marker(ll(sp.x * MT + MT / 2, sp.y * MT + MT * 0.8), {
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
      mk.bindTooltip(`<b>${esc(sp.name)}</b><br>${odds}`, { direction: "top", offset: [0, -28] });
      mk.on("click", () => selectMap(sp.map));
      mk.addTo(spawnsLayer);
    }
    for (const it of state.items.maps[m.key] || []) {
      const mk = L.marker(ll((m.x + it.x) * MT + MT / 2, (m.y + it.y) * MT + MT / 2), {
        icon: L.divIcon({
          className: `item-ball${it.hidden ? " hidden" : ""}`,
          html: `<div class="ball" style="background-image:url(/api/${state.rom.id}/itemball.png)"></div>`,
          iconSize: [0, 0],
        }),
        riseOnHover: true,
      });
      mk.bindTooltip(itemTooltip(it), { direction: "top", offset: [0, -10], className: "item-tooltip" });
      mk.on("click", () => selectMap(m.key));
      mk.addTo(it.hidden ? hiddenItemsLayer : itemsLayer);
    }
    for (const t of state.trainers.maps[m.key] || []) {
      const tx = m.x + t.x, ty = m.y + t.y;
      // Feet on the tile: anchor the sprite's bottom-centre at the tile's bottom edge.
      const mk = L.marker(ll(tx * MT + MT / 2, (ty + 1) * MT), {
        icon: L.divIcon({
          className: "npc",
          html: `<img src="/api/${state.rom.id}/npc/${t.gfx}/${t.facing}.png" alt="">`,
          iconSize: [0, 0],
        }),
        riseOnHover: true,
      });
      mk.bindTooltip(trainerTooltip(t), { direction: "top", offset: [0, -30], className: "trainer-tooltip" });
      mk.on("mouseover", () => showSight(t, tx, ty));
      mk.on("mouseout", () => sightLayer.clearLayers());
      mk.on("click", () => selectMap(m.key));
      mk.addTo(trainersLayer);
    }
  }
}

function animateDoor(marker, open) {
  const el = marker.getElement() && marker.getElement().querySelector(".door");
  if (!el) return;
  el.classList.toggle("open", open);
  el.classList.toggle("closing", !open);
}

// Tiles a trainer can spot you on, for each direction they look in.
const STEP = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
function showSight(t, tx, ty) {
  sightLayer.clearLayers();
  if (!t.sight) return;
  for (const dir of t.looks) {
    const [dx, dy] = STEP[dir];
    const x0 = Math.min(tx + dx, tx + dx * t.sight), y0 = Math.min(ty + dy, ty + dy * t.sight);
    const w = dx ? t.sight : 1, h = dy ? t.sight : 1;
    L.rectangle(L.latLngBounds(ll(x0 * MT, (y0 + h) * MT), ll((x0 + w) * MT, y0 * MT)), {
      color: "#ff6b6b", weight: 1, fillColor: "#ff6b6b", fillOpacity: 0.25, interactive: false,
    }).addTo(sightLayer);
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
    <h3>${esc(m.name)}</h3>
    <div class="meta">Map ${m.key} · ${m.w}×${m.h} tiles · ${typeNames[m.mapType] || "type " + m.mapType}<br>
      Tilesets ${m.primaryTileset} / ${m.secondaryTileset}</div>
    ${dests.size ? `<div class="meta">Leads to</div><ul>${[...dests.values()].map((wp) =>
      `<li><a data-world="${esc(wp.destWorld)}" data-x="${wp.destX}" data-y="${wp.destY}">${esc(wp.destName)}</a></li>`).join("")}</ul>` : ""}
    ${encounterHtml(m.key)}
    ${trainersHtml(m)}
    ${itemsHtml(m)}`;
  $("#details").hidden = false;
  writeHash();
}

$("#details").addEventListener("click", (e) => {
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const sp = e.target.closest("[data-species]");
  if (sp) {
    $("#search").value = state.enc.species[sp.dataset.species];
    renderList();
    return;
  }
  const a = e.target.closest("a[data-world]");
  if (a) openWorld(a.dataset.world, { x: +a.dataset.x, y: +a.dataset.y, zoom: 1 });
});

// ---------- wild encounters ----------
const iconUrl = (sp) => `/api/${state.rom.id}/icon/${sp}.png`;
const iconSheetUrl = (sp) => `/api/${state.rom.id}/iconsheet/${sp}.png`;
const lv = (m) => (m.min === m.max ? `Lv ${m.min}` : `Lv ${m.min}–${m.max}`);

function encounterHtml(key) {
  const e = state.enc.maps[key];
  if (!e) return "";
  return `<div class="enc">${e.methods.map((meth) => `
    <div class="enc-method">
      <div class="enc-head"><span>${esc(meth.label)}</span><small title="Base encounter rate">rate ${meth.rate}</small></div>
      ${meth.mons.map((m) => `
        <div class="mon" data-species="${m.species}" title="Find every place with ${esc(m.name)}">
          <img src="${iconUrl(m.species)}" alt="" width="32" height="32">
          <span class="mon-name">${esc(m.name)}</span>
          <span class="mon-lv">${lv(m)}</span>
          <span class="mon-pct"><i style="width:${m.chance}%"></i><b>${m.chance}%</b></span>
        </div>`).join("")}
    </div>`).join("")}</div>`;
}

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
  const species = Object.entries(state.enc.species)
    .filter(([, n]) => n.toLowerCase().includes(q)).slice(0, 12);
  if (!species.length) return "";
  let html = `<h2>Pokémon</h2>`;
  for (const [sp, name] of species) {
    const places = findSpecies(+sp);
    html += `<div class="mon-result"><div class="mon-title"><img src="${iconUrl(sp)}" alt="" width="32" height="32"><b>${esc(name)}</b><small>${places.length} place${places.length === 1 ? "" : "s"}</small></div>`;
    for (const p of places) {
      html += `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`;
    }
    html += `</div>`;
  }
  return html;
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

function itemRow(key, it, place) {
  return `<div class="item-row" data-item-map="${esc(key)}" data-x="${it.x}" data-y="${it.y}" title="${esc(it.desc)}">
    <img src="${itemIconUrl(it.item)}" alt="" width="24" height="24">
    <span>${esc(place || it.name)}${place ? "" : qty(it)}</span>
    ${it.hidden ? `<small class="tag">Hidden</small>` : ""}</div>`;
}

// ---------- trainers ----------
const trainerTitle = (t) => (t.class && t.class !== t.name ? `${t.class} ${t.name}` : t.name);

function trainerTooltip(t) {
  const party = t.party.map((p) => `
    <div class="tr-mon"><img src="${iconUrl(p.species)}" alt="" width="32" height="32">
      <span><b>${esc(p.name)}</b>${p.item ? ` <small>@ ${esc(p.item)}</small>` : ""}
      ${p.moves ? `<small class="moves">${p.moves.map(esc).join(" · ")}</small>` : ""}</span>
      <span class="lv">Lv ${p.level}</span></div>`).join("");
  return `<div class="tr-tip">
    <div class="tr-head"><img src="/api/${state.rom.id}/trainerpic/${t.pic}.png" alt="" width="64" height="64">
      <div><small>${esc(t.class)}</small><b>${esc(t.name)}</b>
        <div>${t.double ? `<span class="tag">Double battle</span>` : ""}${t.sight ? `<span class="tag sight">Sight ${t.sight}</span>` : ""}</div>
        ${t.items.length ? `<small>Uses ${t.items.map(esc).join(", ")}</small>` : ""}</div></div>
    <div class="tr-party">${party}</div></div>`;
}

function trainerRow(key, t, place) {
  const lvs = t.party.map((p) => p.level);
  const lv = Math.min(...lvs) === Math.max(...lvs) ? `Lv ${lvs[0]}` : `Lv ${Math.min(...lvs)}–${Math.max(...lvs)}`;
  return `<div class="item-row trainer-row" data-item-map="${esc(key)}" data-x="${t.x}" data-y="${t.y}">
    <img src="/api/${state.rom.id}/npc/${t.gfx}/down.png" alt="" class="npc-mini">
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
  const hits = [];
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) {
      if (trainerTitle(t).toLowerCase().includes(q)) hits.push({ key, t });
    }
  }
  if (!hits.length) return "";
  let html = `<h2>Trainers</h2>`;
  for (const { key, t } of hits.slice(0, 40)) {
    html += trainerRow(key, t, `${trainerTitle(t)} — ${mapName(key)}`);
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
  for (const [key, list] of Object.entries(state.items.maps)) {
    for (const it of list) {
      if (!it.name.toLowerCase().includes(q)) continue;
      if (!byName.has(it.name)) byName.set(it.name, { item: it.item, places: [] });
      byName.get(it.name).places.push({ key, it });
    }
  }
  if (!byName.size) return "";
  let html = `<h2>Items</h2>`;
  for (const [name, { item, places }] of [...byName].sort((a, b) => a[0].localeCompare(b[0])).slice(0, 20)) {
    html += `<div class="mon-result"><div class="mon-title"><img src="${itemIconUrl(item)}" alt="" width="24" height="24"><b>${esc(name)}</b><small>${places.length} place${places.length === 1 ? "" : "s"}</small></div>`;
    for (const p of places) html += itemRow(p.key, p.it, `${mapName(p.key)}${qty(p.it)}`);
    html += `</div>`;
  }
  return html;
}

async function goToItem(key, x, y) {
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === key));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === key);
  await openWorld(w.id, { x: m.x + x, y: m.y + y, zoom: 1, select: key });
}

// ---------- sidebar ----------
function renderList() {
  const q = $("#search").value.trim().toLowerCase();
  const list = $("#world-list");
  const worlds = state.rom ? state.rom.worlds : [];
  const cur = state.world && state.world.id;
  let html = "";

  if (q) {
    html += pokemonSearchHtml(q);
    html += trainerSearchHtml(q);
    html += itemSearchHtml(q);
    const hits = [];
    for (const w of worlds) {
      const names = [...new Set(w.maps.map((m) => m.name))];
      for (const n of names) if (n.toLowerCase().includes(q)) hits.push({ w, n });
      if (!names.some((n) => n.toLowerCase().includes(q)) && w.name.toLowerCase().includes(q)) hits.push({ w, n: w.name });
    }
    html += `<h2>${hits.length} map${hits.length === 1 ? "" : "s"}</h2>`;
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
    // Group interiors by base name, e.g. all "Silph Co. (n)" floors together.
    const groups = new Map();
    for (const w of indoor) {
      const base = w.name.replace(/ \(\d+\)$/, "");
      if (!groups.has(base)) groups.set(base, []);
      groups.get(base).push(w);
    }
    html += `<h2>Interiors</h2>`;
    for (const [base, ws] of [...groups].sort((a, b) => a[0].localeCompare(b[0]))) {
      if (ws.length === 1) {
        const w = ws[0];
        html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small>${w.width}×${w.height}</small></div>`;
      } else {
        const open = ws.some((w) => w.id === cur) ? "open" : "";
        html += `<details ${open}><summary><div class="item"><span>${esc(base)}</span><small>${ws.length}</small></div></summary><div class="sub">`;
        for (const w of ws) {
          html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small>${w.width}×${w.height}</small></div>`;
        }
        html += `</div></details>`;
      }
    }
  }
  list.innerHTML = html;
}

$("#world-list").addEventListener("click", async (e) => {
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
    ? `<b>${esc(hit.m.name)}</b> &nbsp;x ${hit.lx}, y ${hit.ly} &nbsp;· map ${hit.m.key}`
    : `x ${Math.floor(px / MT)}, y ${Math.floor(py / MT)}`;
});

map.on("click", (e) => {
  const hit = mapAt(e.latlng.lng, -e.latlng.lat);
  if (hit) selectMap(hit.m.key);
});

function updateZoomClasses() {
  const z = map.getZoom();
  const el = map.getContainer();
  el.classList.toggle("zoomed-out", z < -2);
  el.classList.toggle("very-zoomed-out", z < -4);
  const showWarps = $("#opt-warps").checked && z >= -1;
  if (showWarps && !map.hasLayer(warpsLayer)) warpsLayer.addTo(map);
  if (!showWarps && map.hasLayer(warpsLayer)) map.removeLayer(warpsLayer);
  for (const [layer, opt] of [[itemsLayer, "#opt-items"], [hiddenItemsLayer, "#opt-hidden"], [trainersLayer, "#opt-trainers"]]) {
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
$("#opt-grid").addEventListener("change", (e) => e.target.checked ? gridLayer.addTo(map) : map.removeLayer(gridLayer));

// ---------- URL hash: #rom/world/zoom/x/y ----------
let hashLock = false;
function writeHash() {
  if (hashLock || !state.rom || !state.world) return;
  const c = map.getCenter();
  const x = (c.lng / MT).toFixed(1), y = (-c.lat / MT).toFixed(1);
  const sel = state.selected ? `/${state.selected}` : "";
  history.replaceState(null, "", `#${state.rom.id}/${state.world.id}/${map.getZoom()}/${x}/${y}${sel}`);
}

function readHash() {
  const [rom, world, z, x, y, select] = decodeURIComponent(location.hash.slice(1)).split("/");
  return { rom, world, select, zoom: z !== undefined ? +z : undefined, x: x !== undefined ? +x - 0.5 : undefined, y: y !== undefined ? +y - 0.5 : undefined };
}

// ---------- boot ----------
async function selectRom(id, view = {}) {
  state.rom = state.roms.find((r) => r.id === id) || state.roms[0];
  $("#rom-select").value = state.rom.id;
  try {
    state.enc = await api(`/api/${state.rom.id}/encounters`);
  } catch {
    state.enc = { maps: {}, species: {} };
  }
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
  $("#rom-select").innerHTML = state.roms.map((r) => `<option value="${esc(r.id)}">${esc(r.title)} (${esc(r.code)} v1.${r.version})</option>`).join("");
  const h = readHash();
  await selectRom(h.rom, h);
})();

function showEmpty(html) {
  $("#empty").innerHTML = `<div>${html}</div>`;
  $("#empty").hidden = false;
}
