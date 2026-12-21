// The tiles trainers can spot you on.
"use strict";

// Tiles a trainer can spot you on, for each direction they look in.
const STEP = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
function showSight(t, tx, ty, m) {
  sightLayer.clearLayers();
  if (t.trigger && m) {
    const [gx, gy] = [m.x + t.trigger[0], m.y + t.trigger[1] - (t.lift || 0)];
    L.rectangle(L.latLngBounds(ll(gx * MT, (gy + 1) * MT), ll((gx + 1) * MT, gy * MT)), {
      color: tok("mark-pick"), weight: 2, dashArray: "3 3", fillColor: tok("mark-pick"), fillOpacity: 0.25, interactive: false,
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
      color: tok("nuz-fainted"), weight: 1, fillColor: tok("nuz-fainted"), fillOpacity: fill, interactive: false,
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
