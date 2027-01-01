// ---------- Nuzlocke mode ----------
// Track the first encounter of every area (all floors of a place count as one area): which
// Pokémon it was and whether you caught it, it fainted, or you missed it. Kept per game in
// this browser. The map outlines areas by status, and areas you haven't been to yet stand out.
const NUZ_STATUS = {
  caught: { label: "Caught", color: "var(--nuz-caught)", tok: "nuz-caught" },
  fainted: { label: "Fainted", color: "var(--nuz-fainted)", tok: "nuz-fainted" },
  missed: { label: "Missed", color: "var(--nuz-missed)", tok: "nuz-missed" },
};
const nuzlockeLayer = L.layerGroup().addTo(map);
const nuzKey = () => `pokemap:nuzlocke:${state.rom.game || state.rom.id}`;
const nuzOn = () => $("#opt-nuzlocke").checked;

function nuzData() {
  try { return JSON.parse(localStorage.getItem(nuzKey()) || "{}"); } catch { return {}; }
}
function nuzSave(data) {
  keep(nuzKey(), JSON.stringify(data));
}

// The place a map belongs to: its own name without the floor number, so every floor of
// Mt. Moon is one area.
function nuzArea(key) {
  for (const w of state.rom.worlds) {
    const m = w.maps.find((mm) => mm.key === key);
    if (m) return m.name.replace(/ \(\d+\)$/, "");
  }
  return key;
}

// Every map with wild Pokémon, grouped by place.
function nuzAreas() {
  const areas = new Map(); // name -> {keys, species}
  for (const [key, e] of Object.entries(state.enc.maps)) {
    const name = nuzArea(key);
    if (!areas.has(name)) areas.set(name, { keys: [], species: new Set() });
    const a = areas.get(name);
    a.keys.push(key);
    for (const meth of e.methods) for (const mon of meth.mons) a.species.add(mon.species);
  }
  return areas;
}

function nuzSummary(data, areas) {
  const counts = { caught: 0, fainted: 0, missed: 0 };
  for (const name of areas.keys()) if (data[name]) counts[data[name].status]++;
  const open = areas.size - counts.caught - counts.fainted - counts.missed;
  return `<div class="nuz-summary"><span><b>${counts.caught}</b> caught</span>
    <span><b>${counts.fainted}</b> fainted</span>
    <span><b>${counts.missed}</b> missed</span><span class="open"><b>${open}</b> open</span></div>`;
}

// The Nuzlocke box in the map details.
function nuzlockeHtml(m) {
  if (!nuzOn() || !state.enc.maps[m.key]) return "";
  const areas = nuzAreas(), data = nuzData();
  const name = nuzArea(m.key), area = areas.get(name), entry = data[name];
  const names = new Map(state.dex.map((d) => [d.species, d.name]));
  const options = [...area.species].map((sp) => [sp, names.get(sp) || state.enc.species[sp] || `#${sp}`])
    .sort((a, b) => a[1].localeCompare(b[1]))
    .map(([sp, n]) => `<option value="${sp}"${entry && entry.species === sp ? " selected" : ""}>${esc(n)}</option>`).join("");
  return `<div class="nuz" data-area="${esc(name)}">
    <div class="nuz-head"><b>Nuzlocke · ${esc(name)}</b>${entry ? `<span class="nuz-tag" style="background:${NUZ_STATUS[entry.status].color}">${NUZ_STATUS[entry.status].label}</span>` : `<span class="nuz-tag open">Open</span>`}</div>
    <div class="nuz-row">${entry && entry.species ? `<img src="${iconUrl(entry.species)}" alt="" width="32" height="32">` : ""}
      <select class="nuz-species"><option value="">First encounter…</option>${options}</select></div>
    <div class="nuz-row">${Object.entries(NUZ_STATUS).map(([k, s]) =>
      `<button type="button" data-nuz="${k}" class="${entry && entry.status === k ? "on" : ""}" style="--c:${s.color}">${s.label}</button>`).join("")}
      ${entry ? `<button type="button" data-nuz="clear" class="clear" title="Forget this area" aria-label="Forget this area">×</button>` : ""}</div>
    ${nuzSummary(data, areas)}</div>`;
}

function nuzSet(area, patch) {
  const data = nuzData();
  if (patch === null) delete data[area];
  else data[area] = { ...(data[area] || { status: "caught" }), ...patch };
  nuzSave(data);
  if (state.selected) selectMap(state.selected);
  drawNuzlocke(state.world);
}

$("#details").addEventListener("change", (e) => {
  const sel = e.target.closest(".nuz-species");
  if (!sel) return;
  const area = sel.closest(".nuz").dataset.area;
  if (sel.value) nuzSet(area, { species: +sel.value });
});
$("#details").addEventListener("click", (e) => {
  const b = e.target.closest("[data-nuz]");
  if (!b) return;
  e.stopPropagation();
  const box = b.closest(".nuz");
  const area = box.dataset.area;
  if (b.dataset.nuz === "clear") return nuzSet(area, null);
  const sp = +box.querySelector(".nuz-species").value;
  // You can miss an encounter without knowing what it was
  if (!sp && b.dataset.nuz !== "missed") { box.querySelector(".nuz-species").focus(); return; }
  nuzSet(area, { species: sp || null, status: b.dataset.nuz });
}, true);

// Outline every area: its status colour, or dashed yellow while it's still open.
function drawNuzlocke(w) {
  nuzlockeLayer.clearLayers();
  if (!w || !nuzOn()) return;
  const data = nuzData();
  for (const m of w.maps) {
    if (!state.enc.maps[m.key]) continue;
    const entry = data[nuzArea(m.key)];
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    const color = tok(entry ? NUZ_STATUS[entry.status].tok : "nuz-open");
    L.rectangle(b, { color, weight: 4, opacity: 0.95, dashArray: entry ? null : "8 6", fillColor: color, fillOpacity: entry ? 0.2 : 0.05, interactive: false })
      .addTo(nuzlockeLayer);
    if (entry) {
      L.marker(ll(m.x * MT + 4, m.y * MT + 4), {
        interactive: false,
        icon: L.divIcon({ className: "nuz-badge", html: `<div style="--c:${NUZ_STATUS[entry.status].color}">${entry.species ? `<img src="${iconUrl(entry.species)}" alt="">` : ""}<b>${NUZ_STATUS[entry.status].label}</b></div>`, iconSize: [0, 0] }),
      }).addTo(nuzlockeLayer);
    }
  }
}

$("#opt-nuzlocke").checked = localStorage.getItem("pokemap-nuzlocke") === "1"; // a run lasts longer than a visit
$("#opt-nuzlocke").addEventListener("change", () => {
  keep("pokemap-nuzlocke", nuzOn() ? "1" : "0");
  drawNuzlocke(state.world);
  if (state.selected) selectMap(state.selected);
});
