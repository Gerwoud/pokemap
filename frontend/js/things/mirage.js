// Mirage Island: the island off Route 130 that the games only show on some days (Ruby, Sapphire,
// Emerald). An easter egg: tick it under "More" and it rises out of the sea, Wynaut and all.
"use strict";

const mirageLayer = L.layerGroup().addTo(map);
let mirage = null;
const MIRAGE_KEY = "pokemap-mirage";

async function loadMirage() {
  mirage = null;
  if (!/Emerald|Ruby|Sapphire/.test(state.rom.game || "")) { document.body.classList.remove("has-mirage"); return; }
  try { mirage = await api(`/api/${state.rom.id}/mirage`); } catch { mirage = null; }
  document.body.classList.toggle("has-mirage", !!mirage);
  try { $("#opt-mirage").checked = !!mirage && localStorage.getItem(MIRAGE_KEY) === "1"; } catch {}
}

function drawMirage(w) {
  mirageLayer.clearLayers();
  if (!mirage || !w || !$("#opt-mirage").checked) return;
  const m = w.maps.find((mm) => mm.key === mirage.map);
  if (!m) return;
  const x0 = (m.x + mirage.x) * MT, y0 = (m.y + mirage.y) * MT;
  L.imageOverlay(`/api/${state.rom.id}/mirage.png`, L.latLngBounds(ll(x0, y0), ll(x0 + mirage.w * MT, y0 + mirage.h * MT)),
    { className: "mirage-overlay", interactive: false }).addTo(mirageLayer);
  for (const sp of mirage.spawns) {
    const mk = L.marker(ll((m.x + sp.x) * MT + MT / 2, (m.y + sp.y) * MT + MT * 0.8), {
      icon: L.divIcon({ className: "spawn land", iconSize: [0, 0],
        html: `<div class="spawn-shadow"></div><div class="spawn-sprite" style="background-image:url(${iconSheetUrl(sp.species)})"></div>` }),
    });
    mk.bindTooltip(`<b>${esc(sp.name)}</b><br>Mirage Island · ${sp.chance}% · ${lv(sp)}`, { direction: "top", offset: [0, -28] });
    mk.on("click", () => { selectMap(mirage.map); openDex(sp.species); });
    mk.addTo(mirageLayer);
  }
}

$("#opt-mirage").addEventListener("change", (e) => {
  try { localStorage.setItem(MIRAGE_KEY, e.target.checked ? "1" : "0"); } catch {}
  drawMirage(state.world);
  if (e.target.checked && mirage && state.world && !state.world.maps.some((m) => m.key === mirage.map)) return;
  if (e.target.checked && mirage) {  // show it rising
    const m = state.world.maps.find((mm) => mm.key === mirage.map);
    map.flyTo(ll((m.x + mirage.x + mirage.w / 2) * MT, (m.y + mirage.y + mirage.h / 2) * MT), 0, { duration: 1.2 });
  }
});
