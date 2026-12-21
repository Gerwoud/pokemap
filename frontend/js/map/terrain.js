// The terrain overlay and what's under the cursor.
"use strict";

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
