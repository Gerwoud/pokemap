// "What opened up?": pick a move you just got (Cut, Surf...) and see every place, item and wild Pokémon it
// lets you reach, nearest first, and where that is on the map. The engine walks the maps (pokemap-rs/src/reach.rs).
"use strict";

const REACH_FIRST = 12; // places shown before "Show all"
const reachLayer = L.layerGroup().addTo(map);
let reach = null; // {moves, pick, have: Set, opened: Map(map key -> what opened there), round, all, turn}

const reachMove = (id) => reach.moves.find((m) => m.id === id);
// What you'd normally have by then: the moves whose badge comes first, and those that need none. Where no move
// needs a badge, they're listed in the order you get them.
const reachBefore = (move) => {
  const before = reach.moves.some((m) => m.badge) ? reach.moves.filter((m) => m !== move && (m.badge || 0) < (move.badge || 9)) : reach.moves.slice(0, reach.moves.indexOf(move));
  return new Set(before.map((m) => m.id));
};

async function loadReach() {
  closeReach();
  const rom = state.rom.id, got = await api(`api/${rom}/reach`).catch(() => null);
  if (state.rom.id !== rom) return;
  reach = got && got.moves.length ? { moves: got.moves, pick: null, have: new Set(), opened: new Map(), round: [], all: false, turn: 0 } : null;
  $("#reach-open").hidden = !reach;
}

function openReach() {
  if (!reach) return;
  document.body.classList.add("reaching");
  $("#reach").hidden = false;
  renderReach();
  $("#reach .reach-close").focus({ preventScroll: true });
}

function closeReach() {
  document.body.classList.remove("reaching");
  $("#reach").hidden = true;
  reachLayer.clearLayers();
  if (reach) Object.assign(reach, { pick: null, opened: new Map(), round: [], turn: reach.turn + 1 });
}

async function pickReach(id, have = reachBefore(reachMove(id))) {
  const mine = reach, turn = ++reach.turn;
  Object.assign(reach, { pick: id, have, all: false });
  const done = busy("Walking every road…");
  let got = null;
  try { got = await api(`api/${state.rom.id}/reach/${[...have].join(",") || "none"}/${id}`); } catch {} finally { done(); }
  if (reach !== mine || turn !== reach.turn) return;
  reach.failed = !got;
  reach.opened = new Map((got ? got.opened : []).map((o) => [o.map, o]));
  reach.round = got ? got.round : [];
  renderReach();
  drawReach(state.world);
}

// What there is to find on the new ground: [things on the ground, hidden ones, Pokémon to get, trainers, wild].
const REACH_ROD = /^(old_rod|good_rod|super_rod)$/; // you can fish from the shore: only new where the whole place is
function reachFinds(o) {
  const spots = new Set(o.things.map(([x, y]) => `${x},${y}`));
  const on = (list) => (list || []).filter((t) => spots.has(`${t.x},${t.y}`));
  const items = on(state.items.maps[o.map]).filter((i) => !isDone("items", o.map, i));
  const events = on(state.events.maps[o.map]);
  const mons = events.filter((e) => e.mons && e.mons.length && !saveFlag(e.flag) && !isDone("specials", o.map, e)).map((e) => e.mons[0]);
  const wild = new Map();
  for (const meth of (state.enc.maps[o.map] || { methods: [] }).methods) {
    if (meth.swarm || !(REACH_ROD.test(meth.method) ? o.new && o.water : meth.method === "water" ? o.water : o.land)) continue;
    for (const m of meth.mons) wild.set(m.species, m.name);
  }
  return { items, mons, wild, shops: events.filter((e) => e.kind === "shop").length, trainers: on(state.trainers.maps[o.map]).filter((t) => !isDone("trainers", o.map, t)).length };
}

const reachName = (key) => {
  const w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === key));
  return !w ? "" : w.maps.length > 1 ? w.maps.find((m) => m.key === key).name : w.name;
};

function reachPlaceHtml(o) {
  const f = reachFinds(o), bits = [];
  if (f.trainers) bits.push(`${f.trainers} trainer${f.trainers === 1 ? "" : "s"}`);
  if (f.shops) bits.push("shop");
  const row = (i) => `<button type="button" class="item-row" data-reach-item="${esc(o.map)}" data-x="${i.x}" data-y="${i.y}" title="${esc(i.desc)}">
    <img src="${itemIconUrl(i.item)}" alt="" width="24" height="24"><span>${esc(i.name)}${qty(i)}</span>${i.hidden ? `<small class="tag">Hidden</small>` : ""}</button>`;
  const mons = [...f.mons.map((m) => [m.species, m.name, true]), ...[...f.wild].map(([sp, name]) => [sp, name, false])];
  return `<li><button type="button" class="reach-place" data-reach-map="${esc(o.map)}"><b>${esc(reachName(o.map))}</b>
      <span class="tag${o.new ? " beaten" : ""}">${o.new ? "New place" : "New part"}</span>${bits.length ? `<small>${bits.join(" · ")}</small>` : ""}</button>
    ${f.items.map(row).join("")}
    ${mons.length ? `<div class="reach-mons">${mons.map(([sp, name, gift]) => `<button type="button" data-reach-dex="${sp}" class="${gift ? "gift" : ""}" title="${esc(name)}${gift ? " (one to get)" : " (wild)"}" aria-label="${esc(name)}"><img src="${iconUrl(sp)}" alt="" width="32" height="32"></button>`).join("")}</div>` : ""}</li>`;
}

function renderReach() {
  const box = $("#reach"), move = reach.pick && reachMove(reach.pick);
  const label = (m) => `${m.hmItem ? `<img src="${itemIconUrl(m.hmItem)}" alt="" width="24" height="24">` : ""}<span>${esc(m.moveName)}${m.badge ? `<small>badge ${m.badge}</small>` : ""}</span>`;
  let html = `<div class="reach-top"><h2>What opened up?</h2><button type="button" class="reach-close" title="Close" aria-label="Close">×</button></div>
    <p>Which move did you just get?</p>
    <div class="reach-moves">${reach.moves.map((m) => `<button type="button" data-reach-pick="${m.id}" aria-pressed="${m.id === reach.pick}" title="${m.leader ? `Works once you have ${esc(m.leader)}'s badge` : ""}">${label(m)}</button>`).join("")}</div>`;
  if (move) {
    const others = reach.moves.filter((m) => m !== move);
    html += `<fieldset><legend>You already have</legend>${others.map((m) => `<label><input type="checkbox" data-reach-have="${m.id}"${reach.have.has(m.id) ? " checked" : ""}> ${esc(m.moveName)}</label>`).join("")}</fieldset>`;
    const all = [...reach.opened.values()], worth = [], rest = [];
    let items = 0;
    for (const o of all) {
      const f = reachFinds(o), n = f.items.length;
      items += n;
      (n || f.mons.length || f.wild.size || f.trainers || (o.new && f.shops) ? worth : rest).push(o);
    }
    const fresh = rest.filter((o) => o.new);
    if (reach.failed) html += `<p role="alert">That didn't work. Try again, or reload the page.</p>`;
    else if (!worth.length && !fresh.length) html += `<p role="status"><b>${esc(move.moveName)} opens nothing new here</b>, with what you already have.</p>`;
    else {
      const n = all.filter((o) => o.new).length;
      html += `<p role="status"><b>${n ? `${n} new place${n === 1 ? "" : "s"}` : "New corners of places you know"}${items ? `, ${items} item${items === 1 ? "" : "s"}` : ""}.</b> Nearest first.</p>
        <ol>${(reach.all ? worth : worth.slice(0, REACH_FIRST)).map(reachPlaceHtml).join("")}</ol>
        ${!reach.all && worth.length > REACH_FIRST ? `<button type="button" class="reach-all">Show all ${worth.length}</button>` : ""}
        ${fresh.length ? `<details><summary>${fresh.length} more place${fresh.length === 1 ? "" : "s"}, like houses and gates</summary>${fresh.map((o) => `<button type="button" class="reach-place" data-reach-map="${esc(o.map)}">${esc(reachName(o.map))}</button>`).join("")}</details>` : ""}`;
    }
    const round = [...new Set(reach.round.map((r) => reachName(r.map)))];
    if (round.length) html += `<p class="reach-note">Also handy as a shortcut in ${round.map(esc).join(", ")}.</p>`;
    html += `<p class="reach-note">This looks at the land. The story can still hold you up: a guard, a locked door, someone in the way.</p>`;
  }
  const at = box.scrollTop;
  box.innerHTML = html;
  box.scrollTop = at;
}

// The new ground, tinted on the map: one picture per map, a pixel per step. The DS maps are seen at an angle, which
// draws hills higher up (a row's `lift`, in pixels): there it's finer, and as much taller as the highest hill.
function drawReach(w) {
  reachLayer.clearLayers();
  if (!w || !reach || !reach.opened.size) return;
  for (const m of w.maps) {
    const o = reach.opened.get(m.key);
    if (!o) continue;
    const c = document.createElement("canvas"), g = c.getContext("2d");
    const lifts = o.rows.map((r) => r[3] || 0), up = Math.max(0, ...lifts), down = Math.max(0, ...lifts.map((l) => -l));
    const k = up || down ? 4 : 1, px = MT / k; // dots per step, and map pixels per dot
    const over = Math.ceil(up / px), under = Math.ceil(down / px);
    c.width = m.w * k; c.height = m.h * k + over + under;
    g.fillStyle = tok("odds-2"); // magenta: no tileset uses it
    for (const [y, x, to, lift = 0] of o.rows) g.fillRect(x * k, y * k + over - Math.round(lift / px), (to - x + 1) * k, k);
    L.imageOverlay(c.toDataURL(), L.latLngBounds(ll(m.x * MT, (m.y + m.h) * MT + under * px), ll((m.x + m.w) * MT, m.y * MT - over * px)), { className: "reach-mask", opacity: 0.5 }).addTo(reachLayer);
  }
}

// To the new ground itself: the longest row of it, which is somewhere you can see.
async function goToReach(key) {
  const o = reach.opened.get(key), w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === key));
  if (!o || !w) return;
  const [y, from, to, lift = 0] = o.rows.reduce((a, b) => (b[2] - b[1] > a[2] - a[1] ? b : a));
  const m = (await getWorld(w.id)).maps.find((x) => x.key === key);
  await openWorld(w.id, { x: m.x + (from + to) / 2, y: m.y + y - lift / MT, zoom: 0, select: key });
}

$("#reach-open").addEventListener("click", openReach);
$("#reach").addEventListener("change", (e) => {
  const id = e.target.dataset.reachHave;
  if (!id) return;
  const have = new Set(reach.have);
  if (e.target.checked) have.add(id); else have.delete(id);
  pickReach(reach.pick, have).then(() => $(`[data-reach-have="${id}"]`)?.focus());
});
$("#reach").addEventListener("click", async (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  if (b.matches(".reach-close")) { closeReach(); $("#reach-open").focus(); return; }
  if (b.matches(".reach-all")) { reach.all = true; renderReach(); return; }
  const d = b.dataset;
  if (d.reachPick) { await pickReach(d.reachPick); $(`[data-reach-pick="${d.reachPick}"]`)?.focus(); return; }
  if (narrow()) document.body.classList.remove("sidebar-open");
  if (d.reachDex) openDex(+d.reachDex);
  else if (d.reachItem) goToItem(d.reachItem, +d.x, +d.y);
  else if (d.reachMap) goToReach(d.reachMap);
});
