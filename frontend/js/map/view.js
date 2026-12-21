// What happens as you move, zoom and point: labels, markers per zoom, tooltips on screen.
"use strict";

map.on("mousemove", (e) => {
  const px = e.latlng.lng, py = -e.latlng.lat;
  const hit = mapAt(px, py);
  $("#cursor-info").innerHTML = hit
    ? `<b>${esc(state.world.maps.length > 1 ? hit.m.name : state.world.name)}</b><span class="nerd-only"> &nbsp;x ${hit.lx}, y ${hit.ly} &nbsp;· map ${hit.m.key}</span>${tileInfoLine(hit)}`
    : isNerd() ? `x ${Math.floor(px / MT)}, y ${Math.floor(py / MT)}` : "";
});
map.on("mouseout", () => { $("#cursor-info").innerHTML = ""; });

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
