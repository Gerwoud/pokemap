// Ticking things off as you play: items, trainers, what people hand you, and the Pokémon you're given or meet once. Kept per game in this
// browser. What a loaded save says you did counts too, and stays ticked as long as the save is loaded.
"use strict";

const doneKey = () => `pokemap:done:${state.rom.game || state.rom.id}`;
let doneIn = null, doneSet = new Set(); // what's ticked, and the game it belongs to
function ticks() {
  if (doneIn !== doneKey()) {
    doneIn = doneKey();
    try { doneSet = new Set(JSON.parse(localStorage.getItem(doneIn) || "[]")); } catch { doneSet = new Set(); }
  }
  return doneSet;
}

// Each thing's name in the list: where it lies, or for trainers their map and number (a pair is one battle, and the
// Game Boy games use a number again on other maps).
const DONE = {
  items: {
    id: (key, it) => `i/${key}/${it.x}/${it.y}`, saved: (it) => saveFlag(it.flag),
    list: (key) => state.items.maps[key] || [], one: "item", many: "items", css: "taken",
  },
  trainers: {
    id: (key, t) => `t/${key}/${t.trainerId}${t.flag === undefined ? "" : `/${t.flag}`}`, saved: trainerBeaten,
    list: (key) => state.trainers.maps[key] || [], one: "trainer", many: "trainers", css: "beaten",
  },
  // What people hand you (or what you find by reading something). The save isn't asked: it doesn't say who gave you what.
  gifts: {
    id: (key, n) => { const g = giftAt(key, n); return `g/${key}/${g.x}/${g.y}`; }, saved: () => false,
    list: giftsOf, one: "gift", many: "gifts", css: "given",
  },
  // Not from the save: its flag says whether they're there, which is also so before the story brings them.
  // Game Corner prizes can be bought again and again.
  specials: {
    id: (key, ev) => `e/${key}/${ev.x}/${ev.y}`, saved: () => false,
    list: (key) => (state.events.maps[key] || []).filter((ev) => ev.kind !== "shop" && ev.kind !== "prize"), css: "gone",
  },
};
const isDone = (kind, key, thing) => DONE[kind].saved(thing) || ticks().has(DONE[kind].id(key, thing));

// How many of a place's things are left: {left, all}.
function countLeft(kind, key) {
  const all = new Map(DONE[kind].list(key).map((x) => [DONE[kind].id(key, x), isDone(kind, key, x)]));
  return { all: all.size, left: [...all.values()].filter((d) => !d).length };
}
function leftText(kind, key) {
  const { all, left } = countLeft(kind, key);
  return left === all ? `${all || ""}` : left ? `${left} of ${all} left` : "All done";
}
// The number in a list's heading, which follows your ticks.
const leftHtml = (kind, key) => `<small data-left="${kind}" data-left-map="${esc(key)}">${leftText(kind, key)}</small>`;

// The box at the end of a row.
function tickHtml(kind, key, thing, name) {
  const saved = DONE[kind].saved(thing), on = isDone(kind, key, thing);
  return `<button type="button" class="tick" data-done="${esc(DONE[kind].id(key, thing))}" aria-pressed="${on}" aria-label="${esc(name)}: done"
    title="${saved ? "Done, says your save file" : "Tick off"}"${saved ? " disabled" : ""}></button>`;
}

// ---------- on the map ----------
const doneMarks = new Map(); // id -> the markers that stand for it
map.createPane("ticks").style.zIndex = 660; // over the tooltips, which Leaflet keeps at 650
const tickLayer = L.layerGroup().addTo(map);
function clearDoneMarks() {
  doneMarks.clear();
  tickLayer.clearLayers();
}

// Lets a marker fade once its thing is done, and offers the tick under it when you click it. `tip` makes its tooltip.
function tickable(mk, kind, key, thing, tip) {
  const id = DONE[kind].id(key, thing), icon = mk.options.icon.options, plain = icon.className;
  const paint = () => {
    const on = isDone(kind, key, thing), el = mk.getElement();
    icon.className = on ? `${plain} ${DONE[kind].css} is-done` : plain; // for when it's drawn again
    if (el) for (const c of [DONE[kind].css, "is-done"]) el.classList.toggle(c, on || plain.split(" ").includes(c));
    if (mk.getTooltip()) mk.setTooltipContent(tip());
  };
  if (!doneMarks.has(id)) doneMarks.set(id, []);
  doneMarks.get(id).push(paint);
  paint();
  mk.on("click", () => (DONE[kind].saved(thing) ? tickLayer.clearLayers() : offerTick(id, mk.getLatLng(), kind === "items" ? MT / 2 : 0)));
}

function offerTick(id, at, below) {
  tickLayer.clearLayers();
  L.marker(L.latLng(at.lat - below, at.lng), {
    keyboard: false, pane: "ticks",
    icon: L.divIcon({ className: "tick-here", html: `<button type="button" data-done="${esc(id)}">${ticks().has(id) ? "Undo" : "Tick off"}</button>`, iconSize: [0, 0] }),
  }).on("click", () => toggleDone(id)).addTo(tickLayer);
  requestAnimationFrame(clearOfTip);
}
// A tall tooltip on a phone reaches over the spot: then the button goes under it, if there's room.
function clearOfTip() {
  const b = document.querySelector(".tick-here button"), tip = document.querySelector(".leaflet-tooltip");
  if (!b || !tip) return;
  const r = b.getBoundingClientRect(), t = tip.getBoundingClientRect(), down = t.bottom + 6 - r.top;
  const hint = $("#hint").getBoundingClientRect(); // the tip of a first visit, if it's still there
  const floor = Math.min(narrow() ? $("#details").getBoundingClientRect().top : map.getContainer().getBoundingClientRect().bottom, hint.height ? hint.top : Infinity);
  if (t.top < r.bottom && down > 0 && t.left < r.right && t.right > r.left && r.bottom + down < floor) b.style.marginTop = `${down}px`;
}
map.on("click", () => tickLayer.clearLayers());

// ---------- ticking ----------
function toggleDone(id) {
  const set = ticks();
  if (set.has(id)) set.delete(id); else set.add(id);
  keep(doneKey(), JSON.stringify([...set]));
  for (const paint of doneMarks.get(id) || []) paint();
  for (const b of document.querySelectorAll(`[data-done="${CSS.escape(id)}"]`)) {
    if (b.matches(".tick")) b.setAttribute("aria-pressed", set.has(id)); else b.textContent = set.has(id) ? "Undo" : "Tick off";
  }
  showLeft();
}
function showLeft() {
  for (const el of document.querySelectorAll("[data-left]")) el.textContent = leftText(el.dataset.left, el.dataset.leftMap);
  const m = state.world && state.world.maps.find((x) => x.key === state.selected), sum = $("#details .sheet-sum");
  if (m && sum) sum.textContent = placeSummary(m);
  if (reach && reach.pick) renderReach(); // it leaves out what's done
  showDoneTotal();
}
function showDoneTotal() {
  const n = ticks().size;
  $("#done-total").hidden = !n;
  $("#done-total b").textContent = n;
}

// Before the row it's in, which would take you to the thing.
document.addEventListener("click", (e) => {
  const b = e.target.closest(".tick");
  if (!b) return;
  e.stopPropagation();
  toggleDone(b.dataset.done);
}, true);

$("#done-clear").addEventListener("click", () => {
  const n = ticks().size;
  if (!confirm(`Forget all ${n} thing${n === 1 ? "" : "s"} you ticked off in ${state.rom.game || "this game"}? This can't be undone.`)) return;
  ticks().clear();
  keep(doneKey(), "[]");
  showDoneTotal();
  drawOverlays(state.world);
  if (state.selected) selectMap(state.selected);
  if (reach && reach.pick) renderReach();
});

const hideDone = () => map.getContainer().classList.toggle("hide-done", $("#opt-done").checked);
$("#opt-done").checked = localStorage.getItem("pokemap-hide-done") === "1"; // a playthrough lasts longer than a visit
$("#opt-done").addEventListener("change", () => { keep("pokemap-hide-done", $("#opt-done").checked ? "1" : "0"); hideDone(); });
hideDone();
