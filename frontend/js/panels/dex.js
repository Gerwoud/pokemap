// The Pokédex panel and the caught checklist.
"use strict";

// The colour comes from css/tokens.css; these types have white text on it.
const LIGHT_TYPES = new Set(["Fighting", "Poison", "Ghost", "Water", "Dragon", "Dark", "???"]);
const typeTag = (t) => {
  const key = t === "???" ? "unknown" : t.toLowerCase();
  return `<span class="type${LIGHT_TYPES.has(t) ? " light" : ""}" style="--c:var(--type-${esc(key)}, var(--type-unknown))">${esc(t)}</span>`;
};
const STAT_MAX = 255;

async function openDex(sp) {
  if (!state.dex.length) return;
  const panel = $("#dex"), rom = state.rom;
  if (!state.dexCache.has(sp)) {
    let entry;
    try { entry = await api(`api/${rom.id}/dex/${sp}`); } catch { return; }
    if (rom !== state.rom) return; // another game was picked meanwhile
    state.dexCache.set(sp, entry);
  }
  panel.innerHTML = dexHtml(state.dexCache.get(sp));
  panel.hidden = false;
  panel.scrollTop = 0;
  state.dexOpen = sp;
  writeHash();
}

function closeDex() {
  $("#dex").hidden = true;
  state.dexOpen = null;
  writeHash();
}

// The game's own Pokédex (Kanto or Hoenn) first, as in the game; the National one on request.
const dexRegion = () => state.rom.region || "Regional";
const inRegion = (d) => d.reg != null; // Unova counts from 0: Victini
const hasRegional = () => state.dex.some(inRegion);
const dexNational = () => !hasRegional() || localStorage.getItem("pokemap-dex") === "national";
function dexShown() {
  if (dexNational()) return state.dex.map((d) => ({ ...d, show: d.no }));
  return state.dex.filter(inRegion).map((d) => ({ ...d, show: d.reg })).sort((a, b) => a.show - b.show);
}

function dexListHtml() {
  const caught = caughtSet(), list = dexShown(), nat = dexNational();
  const n = list.filter((d) => caught.has(d.species)).length;
  return `<div class="dex-top"><b>Pokédex</b><span class="dex-count">Caught <b>${n}</b> / ${list.length}</span><button type="button" class="dex-close" title="Close">×</button></div>
    ${hasRegional() ? `<div class="dex-which" role="group" aria-label="Which Pokédex">
      <button type="button" data-dexmode="regional" aria-pressed="${!nat}">${dexRegion()}</button><button type="button" data-dexmode="national" aria-pressed="${nat}">National</button></div>` : ""}
    <input id="dex-filter" type="search" placeholder="Filter by name, number or type" autocomplete="off">
    <label class="dex-missing"><input type="checkbox" id="dex-missing"> Only show the ones I still need</label>
    <div class="dex-list">${list.map((d) => `
      <div class="dex-row${caught.has(d.species) ? " caught" : ""}" data-dex="${d.species}" data-filter="${esc(`${d.show} ${d.name} ${d.types.join(" ")}`.toLowerCase())}">
        <small>#${String(d.show).padStart(3, "0")}</small><img src="${iconUrl(d.species)}" alt="" width="32" height="32">
        <span>${esc(d.name)}</span><span class="types">${d.types.map(typeTag).join("")}</span>${catchButton(d.species, caught)}</div>`).join("")}</div>`;
}

// ---------- Pokédex checklist ----------
// What you've caught, per game, kept in this browser.
const caughtKey = () => `pokemap:caught:${state.rom.game || state.rom.id}`;
function caughtSet() {
  try { return new Set(JSON.parse(localStorage.getItem(caughtKey()) || "[]")); } catch { return new Set(); }
}
function toggleCaught(sp) {
  const set = caughtSet();
  set.has(sp) ? set.delete(sp) : set.add(sp);
  keep(caughtKey(), JSON.stringify([...set]));
  for (const el of document.querySelectorAll(`[data-catch="${sp}"]`)) {
    el.classList.toggle("on", set.has(sp));
    el.closest(".dex-row")?.classList.toggle("caught", set.has(sp));
  }
  const count = $("#dex .dex-count b");
  if (count) count.textContent = dexShown().filter((d) => set.has(d.species)).length;
  filterDexList();
  drawMissing(state.world);
  if (state.selected) for (const el of document.querySelectorAll(`#details .mon[data-species="${sp}"]`)) el.classList.toggle("caught", set.has(sp));
}
const catchButton = (sp, caught) => `<button type="button" class="catch${caught.has(sp) ? " on" : ""}" data-catch="${sp}" title="Caught it"></button>`;

function filterDexList() {
  const box = $("#dex-filter");
  if (!box) return;
  const q = box.value.trim().toLowerCase();
  const missing = $("#dex-missing") && $("#dex-missing").checked;
  for (const row of $("#dex").querySelectorAll(".dex-row")) {
    row.hidden = (q && !row.dataset.filter.includes(q)) || (missing && row.classList.contains("caught"));
  }
}

// Outline every map that still has a wild Pokémon you haven't caught.
function drawMissing(w) {
  missingLayer.clearLayers();
  if (!w || !$("#opt-missing").checked) return;
  const caught = caughtSet();
  for (const m of w.maps) {
    const e = state.enc.maps[m.key];
    if (!e) continue;
    const need = new Set();
    for (const meth of e.methods) for (const mon of meth.mons) if (!caught.has(mon.species)) need.add(mon.species);
    if (!need.size) continue;
    const b = L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT), ll((m.x + m.w) * MT, m.y * MT));
    L.rectangle(b, { color: tok("mark-need"), weight: 2, dashArray: "6 4", fillColor: tok("mark-need"), fillOpacity: 0.08, interactive: false }).addTo(missingLayer);
    L.marker(ll(m.x * MT + 4, m.y * MT + 4), {
      interactive: false,
      icon: L.divIcon({ className: "missing-tag", html: `<div>${[...need].slice(0, 6).map((sp) => `<img src="${iconUrl(sp)}" alt="">`).join("")}${need.size > 6 ? `<b>+${need.size - 6}</b>` : ""}</div>`, iconSize: [0, 0] }),
    }).addTo(missingLayer);
  }
}

function dexHtml(d) {
  const total = Object.values(d.stats).reduce((a, b) => a + b, 0);
  const stats = Object.entries(d.stats).map(([k, v]) => `
    <div class="stat"><span>${k}</span><b>${v}</b><i><u style="width:${(v / STAT_MAX) * 100}%;background:var(--hp-${v >= 100 ? "high" : v >= 60 ? "mid" : "low"})"></u></i></div>`).join("");
  const chain = d.chain.length > 1 ? `<div class="dex-sec">Evolution</div><div class="evo">${d.chain.map((stage, i) => `
    ${i ? `<div class="evo-arrow">→</div>` : ""}<div class="evo-stage">${stage.map((e) => `
      <div class="evo-mon ${e.species === d.species ? "cur" : ""}" data-dex="${e.species}">
        <img src="${iconUrl(e.species)}" alt="" width="32" height="32"><span>${esc(e.name)}</span>
        ${e.how ? `<small>${esc(e.how)}</small>` : ""}</div>`).join("")}</div>`).join("")}</div>` : "";
  const wild = findSpecies(d.species), specials = findSpecials(d.species), roam = roamerInfo(d.species);
  const roamRows = roam ? `<div class="dex-version">Roams ${esc((state.rom.worlds[0] || {}).name || "the region")}'s routes ${esc(roam.when || "after you enter the Hall of Fame")}${roam.note ? `, ${esc(roam.note)}` : ""}. It moves to a
    neighbouring route each time you change maps and flees from battle.</div>` +
    roam.routes.map((key) => `<div class="item place" data-map="${esc(key)}"><span>${esc(mapName(key))}</span><small>Roaming · Lv ${roam.level}</small></div>`).join("") : "";
  const where = wild.length || specials.length || roam
    ? roamRows + specials.map(specialRow).join("") + wild.map((p) => `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`).join("")
    : `<div class="muted">Not found in the wild in this game: ${d.chain.length > 1 && !d.chain[0].some((e) => e.species === d.species)
      ? "evolve it." : "trade for it from another game, or get it at an event."}</div>`;
  let version = "";
  if (exclusive.other && exclusive.mine.has(d.species)) {
    version = `<div class="dex-version">Only in the wild in ${esc(state.rom.game)}, not in ${esc(exclusive.other.game)}.</div>`;
  } else if (exclusive.other && exclusive.theirs.has(d.species)) {
    const there = [];
    for (const [key, e] of Object.entries(state.otherEnc.maps)) {
      for (const meth of e.methods) for (const m of meth.mons) if (m.species === d.species) there.push({ key, label: meth.label, ...m });
    }
    version = `<div class="dex-version">${esc(exclusive.other.game)} exclusive. There it's found at:</div>` +
      there.sort((a, b) => b.chance - a.chance).map((p) => `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`).join("");
  }
  const find = (prefix, n) => `<a class="dex-find" data-search="${esc(prefix)}:${esc(n.toLowerCase())}" title="Pokémon that share this">${esc(n)}</a>`;
  const gb = d.gen === 1 || d.gen === 2; // no abilities or EV yields yet; Gen 1 has no genders or eggs either
  const facts = [
    ["Height", `${d.height ?? "?"} m`], ["Weight", `${d.weight ?? "?"} kg`],
    ...(gb ? [] : [["Abilities", d.abilities.map((a) => find("ability", a) + (a === d.hiddenAbility ? " (hidden)" : "")).join(" / ") || "—"]]),
    ...(d.gen === 1 ? [] : [["Gender", d.gender]]),
    ["Catch rate", d.catchRate], ["Base EXP", d.expYield], ["Growth", d.growth],
    ...(d.gen === 1 ? [] : [["Egg groups", d.eggGroups.map((g) => find("egg", g)).join(", ") || "—"], ["Hatch", `${d.eggCycles} cycles`]]),
  ];
  if (!gb) facts.push(["EV yield", Object.entries(d.evYield).map(([k, v]) => `${v} ${k}`).join(", ") || "—"]); // Gen 2 has stat experience
  if (d.items.length) facts.push(["Held items", d.items.map((i) => `${esc(i.name)} (${i.chance}%)`).join(", ")]);
  const moveRow = (first, m, note = "") => `<tr>${first === null ? "" : `<td>${first}</td>`}<td><button type="button" class="move-name" data-move="${m.id}" title="What it does">${esc(m.name)}</button>${note}</td><td>${typeTag(m.type)}</td>
    <td>${m.power > 1 ? m.power : "—"}</td><td>${m.accuracy ? m.accuracy : "—"}</td><td>${m.pp}</td></tr>`;
  const moveTable = (head, rows) => `<table class="moves"><thead><tr>${head === null ? "" : `<th>${head}</th>`}<th>Move</th><th>Type</th><th>Pow</th><th>Acc</th><th>PP</th></tr></thead><tbody>${rows}</tbody></table>`;
  const moves = d.learnset.map((m) => moveRow(m.level, m)).join("");
  const tmPlaces = tmWhere();
  const tmhm = (d.tmhm || []).map((m) => {
    const where = tmPlaces.get(m.tm);
    return moveRow(m.tm, m, where ? `<small class="tm-where">${esc([...where].join(" · "))}</small>` : "");
  }).join("");
  const egg = (d.eggMoves || []).map((m) => moveRow(null, m)).join("");
  return `<div class="dex-top"><button type="button" class="dex-back" title="All Pokémon">☰ All</button>
      <b>#${String(d.no).padStart(3, "0")}</b><button type="button" class="dex-close" title="Close">×</button></div>
    <div class="dex-head"><div class="dex-pic"><img src="${pokePicUrl(d.species)}" alt="" width="96" height="96" data-species="${d.species}">
      ${d.gen === 1 ? "" : `<button type="button" class="shiny-btn" title="Show the shiny colours">✦</button>`}</div>
      <div><h3>${esc(d.name)}</h3><small>${esc(d.category || "")} Pokémon</small><div>${d.types.map(typeTag).join("")}</div></div>
      ${catchButton(d.species, caughtSet())}</div>
    ${d.description ? `<p class="dex-desc">${esc(d.description)}</p>` : ""}
    <div class="dex-sec">Base stats <small>total ${total}</small></div><div class="stats">${stats}</div>
    <dl class="facts">${facts.map(([k, v]) => `<dt>${k}</dt><dd>${typeof v === "string" && v.includes("<") ? v : esc(v)}</dd>`).join("")}</dl>
    ${chain}
    <div class="dex-sec">Where to find${wild.length || roam ? ` <button type="button" class="heat-btn" data-heat="${d.species}">Show on map</button>` : ""}</div><div class="dex-where">${where}${version}</div>
    <div class="dex-sec">Level-up moves</div>
    ${moveTable("Lv", moves)}
    ${tmhm ? `<div class="dex-sec">TM &amp; HM moves <small>${d.tmhm.length}</small></div>${moveTable("", tmhm)}` : ""}
    ${egg ? `<div class="dex-sec">Egg moves <small>bred from a parent that knows them</small></div>${moveTable(null, egg)}` : ""}`;
}

// A move's window, under its row: what it does (api/{rom}/move/{id}), opened and closed by its name.
const moveCache = new Map();
async function toggleMoveInfo(btn) {
  const row = btn.closest("tr"), open = row.nextElementSibling;
  if (open && open.classList.contains("move-info")) {
    open.remove();
    btn.classList.remove("open");
    return;
  }
  const key = `${state.rom.id}/${btn.dataset.move}`;
  if (!moveCache.has(key)) moveCache.set(key, api(`api/${key.replace("/", "/move/")}`).catch(() => null));
  const m = await moveCache.get(key);
  if (!m || !row.isConnected || (row.nextElementSibling && row.nextElementSibling.classList.contains("move-info"))) return;
  const bits = [`<span class="move-cat">${esc(m.category)}</span>`];
  if (m.chance) bits.push(`${m.chance}% chance of its effect`);
  if (m.priority) bits.push(m.priority > 0 ? `goes first (priority +${m.priority})` : `goes last (priority ${m.priority})`);
  const info = document.createElement("tr");
  info.className = "move-info";
  info.innerHTML = `<td colspan="${row.children.length}"><div>${bits.join(" · ")}</div>${m.description ? `<p>${esc(m.description)}</p>` : ""}</td>`;
  row.after(info);
  btn.classList.add("open");
}

$("#dex").addEventListener("click", (e) => {
  const mv = e.target.closest(".move-name");
  if (mv) return toggleMoveInfo(mv);
  const sh = e.target.closest(".shiny-btn");
  if (sh) {
    const img = sh.parentNode.querySelector("img");
    const on = sh.classList.toggle("on");
    img.src = `api/${state.rom.id}/pokepic/${img.dataset.species}${on ? "-shiny" : ""}.png`;
    sh.title = on ? "Show the normal colours" : "Show the shiny colours";
    return;
  }
  const ct = e.target.closest("[data-catch]");
  if (ct) return toggleCaught(+ct.dataset.catch);
  const fs = e.target.closest("[data-search]");
  if (fs) {
    $("#search").value = fs.dataset.search;
    renderList();
    if (narrow()) document.body.classList.add("sidebar-open");
    return;
  }
  if (e.target.closest(".dex-close")) return closeDex();
  const mode = e.target.closest("[data-dexmode]");
  if (mode) {
    keep("pokemap-dex", mode.dataset.dexmode);
    const q = $("#dex-filter").value, miss = $("#dex-missing").checked;
    $("#dex").innerHTML = dexListHtml();
    $("#dex-filter").value = q; $("#dex-missing").checked = miss; filterDexList();
    return;
  }
  const heatBtn = e.target.closest(".heat-btn");
  if (heatBtn) return showHeat(+heatBtn.dataset.heat);
  if (e.target.closest(".dex-back")) {
    $("#dex").innerHTML = dexListHtml();
    $("#dex").scrollTop = 0;
    return;
  }
  const dx = e.target.closest("[data-dex]");
  if (dx) return openDex(+dx.dataset.dex);
  const ij = e.target.closest("[data-item-map]");
  if (ij) return goToItem(ij.dataset.itemMap, +ij.dataset.x, +ij.dataset.y);
  const mk = e.target.closest("[data-map]");
  if (mk) return goToMap(mk.dataset.map);
});
$("#dex").addEventListener("input", (e) => {
  if (e.target.id === "dex-filter" || e.target.id === "dex-missing") filterDexList();
});
$("#dex-open").addEventListener("click", () => {
  if (!state.dex.length) return;
  $("#dex").innerHTML = dexListHtml();
  $("#dex").hidden = false;
  $("#dex").scrollTop = 0;
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeDex(); });
