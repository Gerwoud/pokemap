// The search box and the list of places.
"use strict";

// Pokémon that share a type, ability or egg group: "water", "type:water", "ability:levitate",
// "egg:monster". Without a prefix the query has to match a name exactly.
const GROUP_KINDS = [
  { prefix: "type", field: "types", title: (n) => `${n}-type Pokémon` },
  { prefix: "ability", field: "abilities", title: (n) => `Pokémon with ${n}` },
  { prefix: "egg", field: "eggGroups", title: (n) => `${n} egg group` },
];

function groupSearchHtml(q) {
  const m = q.match(/^(type|ability|egg|egg group)\s*:\s*(.+)$/);
  let html = "";
  for (const kind of GROUP_KINDS) {
    if (m && !(m[1] === kind.prefix || (m[1] === "egg group" && kind.prefix === "egg"))) continue;
    const want = m ? m[2] : q;
    const mons = state.dex.filter((d) => (d[kind.field] || []).some((x) => x.toLowerCase() === want));
    if (!mons.length) continue;
    const label = mons[0][kind.field].find((x) => x.toLowerCase() === want);
    const places = (d) => findSpecies(d.species).length + findSpecials(d.species).length;
    const wild = mons.filter(places);
    html += `<h2>${esc(kind.title(label))} (${wild.length} to find${mons.length > wild.length ? `, ${mons.length - wild.length} not in the wild` : ""})</h2>`;
    for (const d of wild) {
      const n = places(d);
      html += `<div class="mon-result"><div class="mon-title" data-dex="${d.species}" title="Open in the Pokédex"><img src="${iconUrl(d.species)}" alt="" width="32" height="32"><b>${esc(d.name)}</b><small>${n} place${n === 1 ? "" : "s"}</small>${findSpecies(d.species).length ? `<button type="button" class="heat-btn" data-heat="${d.species}">Show on map</button>` : ""}</div></div>`;
    }
  }
  return html;
}

// ---------- sidebar ----------
// Compare names without accents or case, so "pokemon center" finds "Pokémon Center".
const fold = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[’']/g, "").toLowerCase();
// Looser still, for names of Pokémon, items and trainers: "mr mime" finds Mr. Mime, "pokeball" Poké Ball.
const loose = (s) => fold(s).replace(/[\s.\-]/g, "");
const looseHas = (name, q) => loose(name).includes(loose(q));
function mapSearch(worlds, q) {
  const want = fold(q).replace(/\bpoke ?cent(er|re)s?\b/, "pokemon center").replace(/\bpokemarts?\b/, "poke mart");
  const words = want.split(/\s+/).filter(Boolean);
  const hits = [];
  for (const w of worlds) {
    const names = w.maps.length > 1 ? [...new Set(w.maps.map((m) => m.name))] : [w.name];
    if (w.maps.length > 1 && fold(w.name).includes(want) && !names.some((n) => fold(n).includes(want))) names.push(w.name);
    for (const n of names) if (words.every((x) => fold(n).includes(x))) hits.push({ w, n });
  }
  // The exact name, then names starting with it, then outdoors before indoors, then 2 before 10.
  const rank = ({ w, n }) => (fold(n) === want ? 0 : fold(n).startsWith(want) ? 1 : 2) * 2 + (w.kind === "interior" ? 1 : 0);
  return hits.sort((a, b) => rank(a) - rank(b) || a.n.localeCompare(b.n, "en", { numeric: true }));
}
function renderList() {
  const q = $("#search").value.trim().toLowerCase();
  const list = $("#world-list");
  const worlds = state.rom ? state.rom.worlds : [];
  const cur = state.world && state.world.id;
  let html = "";

  if (q) {
    html += groupSearchHtml(q);
    html += pokemonSearchHtml(q);
    html += trainerSearchHtml(q);
    html += itemSearchHtml(q);
    const hits = mapSearch(worlds, q);
    if (hits.length) html += `<h2>${hits.length} map${hits.length === 1 ? "" : "s"}</h2>`;
    else if (!html) html += `<h2>${busyJobs.length ? "Still reading the game…" : "Nothing found"}</h2>`;
    for (const { w, n } of hits.slice(0, 300)) {
      const sub = w.maps.length > 1 ? w.name : (w.kind === "interior" ? "interior" : "");
      html += `<div class="item" data-world="${esc(w.id)}" data-map-name="${esc(n)}"><span>${esc(w.maps.length > 1 ? n : w.name)}</span><small>${esc(sub)}</small></div>`;
    }
  } else {
    const outdoor = worlds.filter((w) => w.kind === "overworld");
    const indoor = worlds.filter((w) => w.kind === "interior");
    html += `<h2>Outdoor areas</h2>`;
    for (const w of outdoor) {
      html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small>${w.maps.length > 1 ? w.maps.length + " maps" : ""}</small></div>`;
    }
    // Group interiors by base name, e.g. all Silph Co. floors together.
    const groups = new Map();
    for (const w of indoor) {
      const base = w.base || w.name.replace(/ \(\d+\)$/, "");
      if (!groups.has(base)) groups.set(base, []);
      groups.get(base).push(w);
    }
    html += `<h2>Interiors</h2>`;
    for (const [base, ws] of [...groups].sort((a, b) => a[0].localeCompare(b[0]))) {
      if (ws.length === 1) {
        const w = ws[0];
        html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small class="nerd-only">${w.width}×${w.height}</small></div>`;
      } else {
        const open = ws.some((w) => w.id === cur) ? "open" : "";
        html += `<details ${open}><summary><div class="item"><span>${esc(base)}</span><small>${ws.length}</small></div></summary><div class="sub">`;
        ws.sort((a, b) => a.name.localeCompare(b.name, "en", { numeric: true }));
        for (const w of ws) {
          html += `<div class="item ${w.id === cur ? "active" : ""}" data-world="${esc(w.id)}"><span>${esc(w.name)}</span><small class="nerd-only">${w.width}×${w.height}</small></div>`;
        }
        html += `</div></details>`;
      }
    }
  }
  list.innerHTML = html;
}

$("#world-list").addEventListener("click", async (e) => {
  const heatBtn = e.target.closest(".heat-btn");
  if (heatBtn) return showHeat(+heatBtn.dataset.heat);
  const dx = e.target.closest("[data-dex]");
  if (dx) return openDex(+dx.dataset.dex);
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const mk = e.target.closest("[data-map]");
  if (mk) return goToMap(mk.dataset.map);
  const it = e.target.closest(".item[data-world]");
  if (!it) return;
  const wid = it.dataset.world;
  const name = it.dataset.mapName;
  const w = state.rom.worlds.find((ww) => ww.id === wid);
  const m = name && w.maps.find((mm) => mm.name === name);
  if (m && w.maps.length > 1) return goToMap(m.key);
  openWorld(wid);
});

$("#search").addEventListener("input", renderList);
