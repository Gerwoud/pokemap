// People walking around, the way the game moves them.
"use strict";

const sheetUrl = (gfx) => `api/${state.rom.id}/npcsheet/${gfx}.png`;
const sheetSizes = new Map(); // gfx -> Promise<{w, h}> of one frame
function sheetSize(gfx) {
  if (!sheetSizes.has(gfx)) {
    sheetSizes.set(gfx, new Promise((resolve) => {
      const img = new Image();
      img.onload = () => resolve({ w: img.naturalWidth / 3, h: img.naturalHeight / 4 });
      img.onerror = () => resolve(null);
      img.src = sheetUrl(gfx);
    }));
  }
  return sheetSizes.get(gfx);
}

const ROW = { down: 0, up: 1, left: 2, right: 3 };
const DIRS = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
const walkers = []; // people on the current world: {mk, el, n, m, x, y, facing, busy, alt}
const occupied = new Set(); // "x,y" world tiles taken by people

function setFrame(wk, col) {
  if (!wk.size) return;
  wk.el.style.backgroundPosition = `-${col * wk.size.w}px -${ROW[wk.facing] * wk.size.h}px`;
}

function addWalker(m, n) {
  const x = m.x + n.x, y = m.y + n.y;
  const lift = n.lift || 0; // DS: how far up the picture the ground is
  const mk = L.marker(ll(x * MT + MT / 2, (y + 1 - lift) * MT), {
    icon: L.divIcon({ className: `npc person${n.hidden && !state.save ? " maybe" : ""}${saveFlag(n.flag) ? " gone" : ""}`, html: `<div class="walker"></div>`, iconSize: [0, 0] }),
    riseOnHover: true,
  });
  const note = !n.hidden ? "" : state.save
    ? (saveFlag(n.flag) ? `<div class="talk-note">Not there in your save</div>` : `<div class="talk-note">There in your save, but not at every point in the story</div>`)
    : `<div class="talk-note">Only here at some points in the story</div>`;
  const when = n.when ? `<div class="talk-note">${esc(n.when)}</div>` : ""; // weekday people (Gold and Silver)
  const tip = () => talkHtml(n.texts, note + when + givenNote(m.key, n)) + givesHtml(n.gives) + tradeHtml(n.trade);
  mk.bindTooltip(tip(), { direction: "top", offset: [0, -30], className: "talk-tooltip" });
  mk.on("click", () => (warpAt.get(`${x},${y}`) || (() => selectMap(m.key)))());
  if (isGift(n)) tickable(mk, "gifts", m.key, n, tip);
  const wk = { mk, n, m, x, y, lift, facing: n.facing, busy: false, alt: false, size: null,
    tiles: n.tiles ? new Set(n.tiles.map(([tx, ty]) => `${m.x + tx},${m.y + ty}`)) : null };
  mk.on("add", () => {
    wk.el = mk.getElement().querySelector(".walker");
    sheetSize(n.gfx).then((size) => {
      if (!size || !wk.el) return;
      wk.size = size;
      Object.assign(wk.el.style, { width: `${size.w}px`, height: `${size.h}px`, backgroundImage: `url(${sheetUrl(n.gfx)})` });
      setFrame(wk, 0);
    });
  });
  occupied.add(`${x},${y}`);
  walkers.push(wk);
  mk.addTo(npcsLayer);
}

// People wander and look around like in the game: one step is 16 frames (~267 ms).
const STEP_MS = 267;
function stepWalker(wk) {
  const options = Object.entries(DIRS).filter(([, [dx, dy]]) => {
    const k = `${wk.x + dx},${wk.y + dy}`;
    return wk.tiles.has(k) && !occupied.has(k);
  });
  if (!options.length) return;
  const [dir, [dx, dy]] = options[Math.floor(Math.random() * options.length)];
  wk.facing = dir;
  occupied.delete(`${wk.x},${wk.y}`);
  wk.x += dx; wk.y += dy;
  occupied.add(`${wk.x},${wk.y}`);
  wk.busy = true;
  wk.alt = !wk.alt;
  setFrame(wk, wk.alt ? 1 : 2);
  const icon = wk.mk.getElement();
  icon.classList.add("walking");
  wk.mk.setLatLng(ll(wk.x * MT + MT / 2, (wk.y + 1 - wk.lift) * MT));
  setTimeout(() => setFrame(wk, 0), STEP_MS / 2);
  setTimeout(() => { icon.classList.remove("walking"); wk.busy = false; }, STEP_MS);
}

setInterval(() => {
  if (document.hidden || !$("#opt-anim").checked || !map.hasLayer(npcsLayer)) return;
  const view = map.getBounds().pad(0.2);
  for (const wk of walkers) {
    if (wk.busy || !wk.el || !view.contains(wk.mk.getLatLng())) continue;
    if (wk.n.move === "wander" && Math.random() < 0.08) stepWalker(wk);
    else if (wk.n.move === "look" && Math.random() < 0.04) {
      const looks = wk.n.looks;
      wk.facing = looks[Math.floor(Math.random() * looks.length)];
      setFrame(wk, 0);
    } else if (wk.n.move === "wander" && Math.random() < 0.03) {
      wk.facing = Object.keys(DIRS)[Math.floor(Math.random() * 4)];
      setFrame(wk, 0);
    }
  }
}, 250);
