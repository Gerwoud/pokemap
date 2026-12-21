// The address bar: a link to exactly what you're looking at.
"use strict";

map.on("moveend", writeHash);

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
