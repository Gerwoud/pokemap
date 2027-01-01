// Opening a world (the region, or an indoor map), and the Escape Rope back outside.
"use strict";

let opening = 0; // counts the worlds asked for: only the newest opens, however long an older one takes
async function openWorld(id, view = {}) {
  const turn = ++opening, rom = state.rom;
  const loaded = busy("Loading the map…");
  let w;
  try { w = await getWorld(id); } finally { loaded(); }
  if (turn !== opening || rom !== state.rom) return;
  // The door you left the outside world through, for as long as you keep walking through doors.
  const from = view.through;
  if (!from) state.entrance = null;
  else if (from.world && !from.world.escape) {
    state.entrance = { world: from.world.id, name: mapNameAt(from.world, from.x, from.y), x: from.x, y: from.y };
  }
  state.world = w;
  state.header = view.header || null; // the DS map header a door led to: which town's room this is
  map.getContainer().classList.toggle("indoors", !!w.escape); // caves and buildings get black around them
  $("#cursor-info").innerHTML = "";
  state.selected = null;
  $("#details").hidden = true;

  const W = w.width * MT, H = w.height * MT;
  // Tall things in the first row can reach above the world (the DS games' tilted view): w.top pixels.
  const bounds = L.latLngBounds(ll(0, H), ll(W, -(w.top || 0)));

  if (tileLayer) map.removeLayer(tileLayer);
  animTiles.clear();
  tileLayer = new MapTileLayer({
    world: w.id, tileSize: 256, minZoom: -6, maxZoom: 3, minNativeZoom: w.minZoom, maxNativeZoom: w.maxZoom,
    noWrap: true, bounds, keepBuffer: 4,
  }).addTo(map);
  tileLayer.on("tileunload", (e) => animTiles.delete(e.tile));
  watchTiles(tileLayer);
  startAnimClock(w.animStepMs || 267);

  map.setMaxBounds(null); // set again below: moving there mustn't be held back by the old limits
  // Not setMinZoom(): coming from further out, that starts an animated zoom to the new limit,
  // which ends after the view is set below and undoes it (a forest opened tiny in the middle).
  // And the fit is measured without the old limit, which getBoundsZoom() would hold it to.
  map.options.minZoom = -6;
  const fit = map.getBoundsZoom(bounds, false, L.point(40, 40));
  map.options.minZoom = Math.max(-6, Math.floor(fit) - 1);

  drawOverlays(w);
  // A room many towns share takes the name of the town you came in from.
  const own = w.maps.length === 1 && w.maps[0].warps.some((wp) => wp.header && wp.header === state.header);
  const name = own && view.name ? view.name : w.name;
  state.worldName = name;
  $("#title-text").textContent = name;
  document.title = `${name} · Better Town Map`; // tabs and bookmarks say where you are
  updateEscape();
  $("#download").href = `api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`;
  $("#download").download = `${w.name}.png`;
  renderList();

  if (view.x !== undefined) {
    map.setView(ll(view.x * MT + MT / 2, view.y * MT + MT / 2), view.zoom ?? 1, { animate: false });
  } else {
    map.fitBounds(bounds, { padding: [40, 40], animate: false });
  }
  map.setMaxBounds(bounds.pad(0.5));
  map.fire("zoomlevelschange"); // so the − button knows the new limit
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
  if (rope) { // Ruby and Sapphire have no pictures of items
    const pic = new Image();
    pic.onerror = () => { b.querySelector("i").style.backgroundImage = ""; b.classList.add("drawn"); };
    pic.src = itemIconUrl(rope);
  }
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
