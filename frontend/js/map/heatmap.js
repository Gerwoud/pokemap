// "Show on map": every tile where a Pokémon can appear, by its odds.
"use strict";

// Colour every tile where the chosen Pokémon can appear, by its encounter chance.
const HEAT_GROUP = { land: "land", water: "water", rock_smash: "rock_smash", old_rod: "fishing", good_rod: "fishing", super_rod: "fishing",
  dark: "dark", shaking: "shaking", ripple: "water", fish_ripple: "fishing", headbutt: "headbutt", feebas: "fishing" };
const heatColor = (c) => tok(c >= 40 ? "odds-4" : c >= 20 ? "odds-3" : c >= 10 ? "odds-2" : "odds-1").slice(1);  // magenta: no tileset uses it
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
  return { routes: r.routes, note: r.who[sp], level: r.level, when: r.when };
}

// The chosen Pokémon's own sprites stay bright and on top while the others fade.
const heatMonStyle = document.head.appendChild(document.createElement("style"));
function drawHeat(w) {
  heatLayer.clearLayers();
  heatMonStyle.textContent = state.heat
    ? `.leaflet-container.heat-on .spawn.sp-${+state.heat} { opacity: 1; z-index: 1000 !important; }` : "";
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
      { stroke: false, fillColor: tok("cave"), fillOpacity: 0.62, interactive: false }).addTo(heatLayer);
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
          html: `<div style="--c:#${heatColor(best)}" title="${esc(m.name)}"><img src="${iconUrl(state.heat)}" alt="" width="32" height="32"><span>${best ? `${best}%` : "roams"}</span></div>` }),
        zIndexOffset: 2000,
      }).on("click", () => map.fitBounds(b, { ...heatPadding(), maxZoom: 1 })).addTo(heatLayer);
    }
    for (const [group, g] of groups) {
      const url = `api/${state.rom.id}/encmask/${encodeURIComponent(m.key)}/${group}.png?c=${heatColor(g.chance)}`;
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
    ${next ? `<button type="button" class="heat-next" title="Go to the next place with ${esc(name)}">Next: ${esc(next.world.name)}</button>` : ""}
    <span class="heat-legend"><i style="background:var(--odds-1)"></i>under 10% <i style="background:var(--odds-2)"></i>10% <i style="background:var(--odds-3)"></i>20% <i style="background:var(--odds-4)"></i>40% and up</span>
    <button type="button" class="heat-off" title="Stop showing where it lives (Esc)">Show whole map</button>`;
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
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && state.heat && $("#sim").hidden && $("#dex").hidden) showHeat(null);
});
