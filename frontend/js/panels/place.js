// The panel about the selected place.
"use strict";

function selectMap(key) {
  const w = state.world;
  const m = w.maps.find((mm) => mm.key === key);
  if (!m) return;
  state.selected = key;
  highlightLayer.clearLayers();
  const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
  if (w.maps.length > 1) {
    L.rectangle(b, { color: tok("mark-pick"), weight: 3, fill: false, interactive: false }).addTo(highlightLayer);
  }

  const dests = new Map();
  for (const wp of shownWarps(m)) {
    if (!wp.destWorld) continue;
    const k = `${wp.destWorld}/${wp.destMap}`; // a gate leads to a town and to a route of the same region
    if (!dests.has(k)) dests.set(k, wp);
  }
  const typeNames = { 1: "Town", 2: "City", 3: "Route", 4: "Underground", 5: "Underwater", 8: "Indoor", 9: "Secret base" };
  $("#details").innerHTML = `
    <h3>${esc(state.world.maps.length > 1 ? m.name : state.worldName || state.world.name)}</h3>
    <div class="sheet-sum">${esc(placeSummary(m))}</div>
    <div class="meta">${typeNames[m.mapType] || ""}${WEATHER_NAMES[m.weather] ? ` · ${WEATHER_NAMES[m.weather]}` : ""}${Object.keys(m.weatherAreas || {}).map((wx) => WEATHER_NAMES[wx] ? ` · ${WEATHER_NAMES[wx]} in parts` : "").join("")}<span class="nerd-only"><br>Map ${m.key} · ${m.w}×${m.h} tiles</span>${m.primaryTileset !== undefined ? `<span class="nerd-only"><br>
      Tilesets ${m.primaryTileset} / ${m.secondaryTileset}</span>` : ""}</div>
    ${dests.size ? `<div class="meta">Leads to</div><ul>${[...dests.values()].map((wp) =>
      `<li><a href="#" data-world="${esc(wp.destWorld)}" data-x="${wp.destX}" data-y="${wp.destY}" data-header="${esc(wp.destMap)}" data-from-x="${wp.x}" data-from-y="${wp.y}">${esc(wp.destName)}</a></li>`).join("")}</ul>` : ""}
    ${typeof nuzlockeHtml === "function" ? nuzlockeHtml(m) : ""}
    ${encounterHtml(m.key)}
    ${eventsHtml(m)}
    ${trainersHtml(m)}
    ${itemsHtml(m)}
    ${giftsHtml(m)}
    ${shopsHtml(m)}`;
  $("#details").hidden = false;
  writeHash();
}

// One line for the phone's sheet while it's folded: what there is to see when you open it.
function placeSummary(m) {
  const enc = state.enc.maps[m.key];
  const mons = new Set(enc ? enc.methods.flatMap((meth) => meth.mons.map((x) => x.species)) : []).size;
  const count = (n, one, many = `${one}s`) => (n ? `${n} ${n === 1 ? one : many}` : "");
  const todo = (kind) => {
    const { all, left } = countLeft(kind, m.key), { one, many } = DONE[kind];
    return left === all ? count(all, one, many) : left ? `${count(left, one, many)} left` : `${many} done`;
  };
  const parts = [count(mons, "Pokémon", "Pokémon"), todo("trainers"), todo("items"), todo("gifts")].filter(Boolean);
  return parts.length ? parts.join(" · ") : "Tap for details";
}

$("#details").addEventListener("click", (e) => {
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const sp = e.target.closest("[data-species]");
  if (sp) return openDex(+sp.dataset.species);
  const a = e.target.closest("a[data-world]");
  if (a) e.preventDefault();
  if (a) openWorld(a.dataset.world, { x: +a.dataset.x, y: +a.dataset.y, zoom: 1, header: a.dataset.header, name: a.textContent, through: { world: state.world, x: +a.dataset.fromX, y: +a.dataset.fromY } });
});
