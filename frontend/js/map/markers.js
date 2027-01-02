// Everything standing on the map: doors, wild Pokémon, items, trainers, people and signs.
"use strict";
// A DS room many towns share (every Pokémon Center is one room) has each town's way out:
// show those of the town you came in from, else the room's own.
function shownWarps(m) {
  if (!m.warps.some((wp) => wp.header)) return m.warps;
  const h = m.warps.some((wp) => wp.header === state.header) ? state.header : m.warps[0].header;
  return m.warps.filter((wp) => wp.header === h);
}
const warpAt = new Map(); // "x,y" world tile -> going through the door or exit there

// A gift giver's speech bubble: every Pokémon they offer (Birch's bag holds three starters).
function bubbleHtml(mons) {
  const species = [...new Set(mons.map((p) => p.species))].slice(0, 4);
  return `<div class="ev-bubble${species.length > 1 ? " multi" : ""}" style="--n:${species.length}">${species
    .map((sp) => `<img src="${iconUrl(sp)}" alt="">`).join("")}</div>`;
}

// Map header weather (FRLG ids) worth showing: what it is, and the overlay it gets.
const WEATHER_NAMES = { 1: "Sunny with clouds", 2: "Sunny", 3: "Rain", 4: "Snow", 5: "Thunderstorm", 6: "Fog", 7: "Volcanic ash",
  8: "Sandstorm", 9: "Fog", 10: "Underwater", 11: "Shade", 13: "Downpour" };
const WEATHER_FX = { 3: "wx-rain", 5: "wx-rain", 6: "wx-fog", 7: "wx-ash", 8: "wx-sand", 9: "wx-fog", 11: "wx-shade", 13: "wx-rain" };

function drawOverlays(w) {
  bordersLayer.clearLayers();
  weatherLayer.clearLayers();
  labelsLayer.clearLayers();
  warpsLayer.clearLayers();
  warpAt.clear();
  spawnsLayer.clearLayers();
  itemsLayer.clearLayers();
  hiddenItemsLayer.clearLayers();
  trainersLayer.clearLayers();
  specialsLayer.clearLayers();
  shopsLayer.clearLayers();
  npcsLayer.clearLayers();
  signsLayer.clearLayers();
  obstaclesLayer.clearLayers();
  clearDoneMarks();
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
      L.marker(b.getNorthEast(), { // in the top-right corner, like a sign: out of the way of the town itself
        interactive: false,
        zIndexOffset: 5000, // above people and Pokémon standing there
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
    for (const wp of shownWarps(m)) {
      // An invisible hotspot on the warp tile. Doors play their real opening animation on
      // hover (tall doors also cover the tile above); other warps light up.
      const h = wp.door || 1;
      const top = wp.y - (h - 1);
      const html = wp.door
        ? `<div class="warp door" style="--h:${h};background-image:url(api/${state.rom.id}/${wp.doorUrl})"></div>`
        : `<div class="warp spot">${wp.arrow ? `<div class="warp-arrow ${wp.arrow}" style="background-image:url(api/${state.rom.id}/arrow.png)"></div>` : ""}</div>`;
      const mk = L.marker(ll(wp.x * MT + MT / 2, (top - (wp.lift || 0)) * MT), {
        icon: L.divIcon({ className: "warp-icon", html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(wp.destName ? `→ ${esc(wp.destName)}` : `→ map ${wp.destMap}`, { direction: "top", offset: [0, -2] });
      mk.on("mouseover", (e) => animateDoor(e.target, true));
      mk.on("mouseout", (e) => animateDoor(e.target, false));
      if (wp.destWorld) {
        const go = () => openWorld(wp.destWorld, { x: wp.destX, y: wp.destY, zoom: 1, header: wp.destMap, name: wp.destName, through: { world: w, x: wp.x, y: wp.y } });
        mk.on("click", go);
        for (let y = top; y <= wp.y; y++) warpAt.set(`${wp.x},${y}`, go); // someone standing in the door still lets you in
      }
      mk.addTo(warpsLayer);
    }
    for (const dv of m.dives || []) {
      // Dive down from deep water, or come up from the seafloor: same spot on the map above or below
      const up = dv.kind === "emerge";
      const mk = L.marker(ll(dv.x * MT + MT / 2, dv.y * MT + MT / 2), {
        icon: L.divIcon({ className: `dive-spot${up ? " up" : ""}`, html: `<div>${up ? "▲ UP" : "▼ DIVE"}</div>`, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(`${up ? "Surface" : "Dive"} → ${esc(dv.destName)}<br><small>HM08 Dive</small>`, { direction: "top", offset: [0, -10] });
      mk.on("click", () => openWorld(dv.destWorld, { x: dv.destX, y: dv.destY, zoom: 1, through: { world: w, x: dv.x, y: dv.y } }));
      mk.addTo(warpsLayer);
    }
    // On the DS maps `lift` moves markers with the ground: the camera angle draws hills higher up.
    for (const sp of m.spawns || []) {
      // Anchor at the bottom-centre of the tile so the Pokémon stands on it.
      const mk = L.marker(ll(sp.x * MT + MT / 2, (sp.y - (sp.lift || 0)) * MT + MT * 0.8), {
        icon: L.divIcon({
          className: `spawn ${sp.method} sp-${sp.species}`,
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
      // On a phone the tap already showed its tooltip: open the place's table (the Pokédex is a tap
      // away from there); with a mouse, a click opens the Pokédex.
      mk.on("click", () => { selectMap(sp.map); if (narrow()) document.body.classList.add("sheet-open"); else openDex(sp.species); });
      mk.addTo(spawnsLayer);
    }
    for (const it of state.items.maps[m.key] || []) {
      const mk = L.marker(ll((m.x + it.x) * MT + MT / 2, (m.y + it.y - (it.lift || 0)) * MT + MT / 2), {
        icon: L.divIcon({
          className: `item-ball${it.hidden ? " hidden" : ""}`,
          html: `<div class="ball" style="background-image:url(api/${state.rom.id}/itemball.png)"></div>`,
          iconSize: [0, 0],
        }),
        riseOnHover: true,
      });
      const tip = () => itemTooltip(it) + (isDone("items", m.key, it) ? `<div class="save-note">Already picked up</div>` : "");
      mk.bindTooltip(tip(), { direction: "top", offset: [0, -10], className: "item-tooltip" });
      mk.on("click", () => selectMap(m.key));
      tickable(mk, "items", m.key, it, tip);
      mk.addTo(it.hidden ? hiddenItemsLayer : itemsLayer);
    }
    baseMarkers(m); // Emerald's secret bases
    for (const t of state.trainers.maps[m.key] || []) {
      const tx = m.x + t.x, ty = m.y + t.y - (t.lift || 0);
      // Feet on the tile: anchor the sprite's bottom-centre at the tile's bottom edge. A battle
      // started by a trigger tile with nobody to show gets a "!" on that tile.
      const html = t.gfx === null
        ? `<div class="trigger-mark">!</div>`
        : `<img src="api/${state.rom.id}/npc/${t.gfx}/${t.facing}.png" alt="">`;
      const mk = L.marker(ll(tx * MT + MT / 2, (ty + 1) * MT), {
        icon: L.divIcon({ className: "npc", html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      // Several teams make a tall tooltip: open it beside the trainer so it stays on screen.
      const tall = (t.variants && t.variants.length > 2) || (t.rematches && t.rematches.length > 1);
      const tip = () => trainerTooltip(t, isDone("trainers", m.key, t));
      mk.bindTooltip(tip(), tall
        ? { direction: "right", offset: [14, -16], className: "trainer-tooltip" }
        : { direction: "top", offset: [0, -30], className: "trainer-tooltip" });
      mk.on("mouseover", () => showSight(t, tx, ty, m));
      mk.on("mouseout", () => sightLayer.clearLayers());
      mk.on("click", () => selectMap(m.key));
      tickable(mk, "trainers", m.key, t, tip);
      mk.addTo(trainersLayer);
    }
    for (const ev of state.events.maps[m.key] || []) {
      const ex = m.x + ev.x, ey = m.y + ev.y - (ev.lift || 0);
      const shop = ev.kind === "shop";
      // People and overworld Pokémon stand on their tile like trainers. Gift givers carry a
      // bubble with the Pokémon they hand out; a battle trigger with no sprite shows the icon.
      const bubble = shop ? `<div class="ev-bubble shop">₽</div>`
        : ev.kind !== "wild" ? bubbleHtml(ev.mons) : "";
      const html = ev.gfx === null
        ? `<div class="spawn-sprite ghost" style="background-image:url(${iconSheetUrl(ev.mons[0].species)})"></div>`
        : `<img src="api/${state.rom.id}/npc/${ev.gfx}/${ev.facing}.png" alt="" onload="this.parentNode.style.setProperty('--h',this.naturalHeight)">${bubble}`;
      const mk = L.marker(ll(ex * MT + MT / 2, (ey + 1) * MT), {
        icon: L.divIcon({ className: `npc event ${ev.kind}${saveFlag(ev.flag) ? " gone" : ""}`, html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      const tip = () => (shop ? shopTooltip(ev) : eventTooltip(ev)) + (saveFlag(ev.flag) ? `<div class="save-note">Not there in your save</div>`
        : !shop && isDone("specials", m.key, ev) ? `<div class="save-note">Done</div>` : "");
      mk.bindTooltip(tip(), {
        direction: "top", offset: [0, -30], className: shop ? "item-tooltip shop-tooltip" : "trainer-tooltip",
      });
      mk.on("click", () => { selectMap(m.key); if (!shop) openDex(ev.mons[0].species); });
      if (!shop && ev.kind !== "prize") tickable(mk, "specials", m.key, ev, tip);
      mk.addTo(shop ? shopsLayer : specialsLayer);
    }
    const people = state.npcs.maps[m.key] || { npcs: [], signs: [] };
    for (const ob of people.obstacles || []) {
      // Trees, boulders and rocks stand on their tile like people; a waterfall gets a tag, and so do Unova's boulders (3D models).
      const html = ob.gfx === null
        ? `<div class="hm-tag">HM${String(ob.hm || "").padStart(2, "0")}</div>`
        : `<img src="api/${state.rom.id}/npc/${ob.gfx}/down.png" alt="">`;
      const mk = L.marker(ll((m.x + ob.x) * MT + MT / 2, (m.y + ob.y + 1 - (ob.lift || 0)) * MT), {
        icon: L.divIcon({ className: `npc obstacle${ob.gfx === null ? " waterfall" : ""}`, html, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      mk.bindTooltip(obstacleTooltip(ob), { direction: "top", offset: [0, -20], className: "item-tooltip" });
      mk.on("click", () => selectMap(m.key));
      mk.addTo(obstaclesLayer);
    }
    for (const n of people.npcs) addWalker(m, n);
    for (const sg of people.signs) {
      const mk = L.marker(ll((m.x + sg.x) * MT + MT / 2, (m.y + sg.y - (sg.lift || 0)) * MT), {
        icon: L.divIcon({ className: "sign-icon", html: `<div class="sign-spot"></div>`, iconSize: [0, 0] }),
        riseOnHover: true,
      });
      const tip = () => talkHtml(sg.texts, givenNote(m.key, sg)) + givesHtml(sg.gives);
      mk.bindTooltip(tip(), { direction: "top", offset: [0, -2], className: "talk-tooltip" });
      mk.on("click", () => selectMap(m.key));
      if (isGift(sg)) tickable(mk, "gifts", m.key, sg, tip);
      mk.addTo(signsLayer);
    }
  }
  drawHeat(w);
  drawAllSight(w);
  drawMissing(w);
  drawTerrain(w);
  if (typeof drawNuzlocke === "function") drawNuzlocke(w);
  if (typeof drawPins === "function") drawPins(w);
  drawMirage(w);
  drawReach(w);
  drawPlayer(w);
}

function animateDoor(marker, open) {
  const el = marker.getElement() && marker.getElement().querySelector(".door");
  if (!el) return;
  el.classList.toggle("open", open);
  el.classList.toggle("closing", !open);
}
