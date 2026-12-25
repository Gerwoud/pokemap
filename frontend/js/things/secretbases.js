// Emerald's secret bases: their spots on the map, and a room to decorate behind each one with every
// decoration in the game. Placing follows the game's own rules (pokeemerald's CanPlaceDecoration):
// desks, chairs and mats on the floor, posters on the back wall, dolls and cushions on a desk or a
// mat, nothing on the PC or the trainer spot, 16 at most. Your layout is kept in this browser.
"use strict";

const MB = { NORMAL: 0x00, TRAINER_SPOT: 0xb3, HOLDS_SMALL: 0xb5, NORTH_WALL: 0xb7, HOLE: 0xc2, HOLDS_LARGE: 0xc3 };
const SOLID_BOARD = 85; // fills the holes in a base's floor
const BASE_CATEGORIES = ["Desk", "Chair", "Plant", "Ornament", "Mat", "Poster", "Doll", "Cushion"];
const bases = { data: null, room: null, roomImg: null, atlas: null, placed: [], cat: "Desk", sel: null, hover: null, sprites: new Map() };

async function loadBases() {
  bases.data = null;
  if (!/Emerald/.test(state.rom.game || "")) return;
  try { bases.data = await api(`/api/${state.rom.id}/secretbases`); } catch { bases.data = null; }
}

// ---------- on the map ----------
function baseMarkers(m) {
  for (const b of (bases.data && bases.data.maps[m.key]) || []) {
    const mk = L.marker(ll((m.x + b.x) * MT + MT / 2, (m.y + b.y) * MT + MT / 2), {
      icon: L.divIcon({ className: "base-spot", html: `<div title="Secret base"></div>`, iconSize: [0, 0] }),
      riseOnHover: true,
    });
    mk.bindTooltip(`<div class="item-tip"><div class="item-tip-head"><b>Secret base</b><span class="tag">${esc(b.kind)} ${b.layout}</span></div>
      <p>Use Secret Power here. Click to decorate it.</p>${baseSaved(b.id).length ? `<p><small>${baseSaved(b.id).length} decorations placed</small></p>` : ""}</div>`,
      { direction: "top", offset: [0, -10], className: "item-tooltip" });
    mk.on("click", () => openBase(b.id));
    mk.addTo(specialsLayer);
  }
}

// ---------- what you placed ----------
const baseKey = (id) => `pokemap:base:${state.rom.game || state.rom.id}:${id}`;
function baseSaved(id) {
  try { return JSON.parse(localStorage.getItem(baseKey(id)) || "[]"); } catch { return []; }
}
function baseSave() {
  try { localStorage.setItem(baseKey(bases.room.id), JSON.stringify(bases.placed)); } catch {}
}
const decor = (id) => bases.data.decorations.find((d) => d.id === id);

// The room as the game keeps it: a metatile a cell, plus the cells dolls and cushions stand on.
function baseGrid(placed) {
  const r = bases.room, grid = r.blocks.slice(), objects = new Set(), owner = new Array(grid.length).fill(-1);
  placed.forEach((p, k) => {
    const d = decor(p.d);
    if (!d) return;
    if (d.permission === "sprite") {
      for (let j = 0; j < d.w; j++) { objects.add((p.y) * r.width + p.x + j); owner[p.y * r.width + p.x + j] = k; }
      return;
    }
    for (let j = 0; j < d.h; j++) {
      for (let i = 0; i < d.w; i++) {
        const x = p.x + i, y = p.y - d.h + 1 + j, at = y * r.width + x;
        if (x < 0 || y < 0 || x >= r.width || y >= r.height) continue;
        // On the back wall, a decoration other than a poster uses the metatile drawn over the wall
        const wall = d.permission !== "wall" && r.behaviors[grid[at]] === MB.NORTH_WALL ? 1 : 0;
        grid[at] = 512 + d.tiles[j * d.w + i] + wall;
        owner[at] = k;
      }
    }
  });
  return { grid, objects, owner };
}

// Why it can't go there, or "" if it can (the game's checks, in its order).
function baseWhyNot(d, x, y, g) {
  const r = bases.room;
  if (bases.placed.length >= r.maxDecorations) return `A base holds ${r.maxDecorations} decorations`;
  const beh = (cx, cy) => (cx < 0 || cy < 0 || cx >= r.width || cy >= r.height ? -1 : r.behaviors[g.grid[cy * r.width + cx]]);
  const obj = (cx, cy) => g.objects.has(cy * r.width + cx);
  const cells = [];
  for (let i = 0; i < d.h; i++) for (let j = 0; j < d.w; j++) cells.push([x + j, y - i, i]);
  switch (d.permission) {
    case "floor": case "floor-pass":
      for (const [cx, cy] of cells) {
        const b = beh(cx, cy);
        if (!(b === MB.NORMAL || (d.id === SOLID_BOARD && b === MB.HOLE))) return "Needs free floor";
        if (obj(cx, cy)) return "Something stands there";
      }
      return "";
    case "floor-behind":
      for (const [cx, cy, i] of cells) {
        const b = beh(cx, cy);
        if (i < d.h - 1 ? !(b === MB.NORMAL || b === MB.TRAINER_SPOT) : !(b === MB.NORMAL || b === MB.NORTH_WALL)) return "Needs free floor (its top may go over the wall)";
        if (obj(cx, cy)) return "Something stands there";
      }
      return "";
    case "wall":
      for (const [cx, cy] of cells) if (beh(cx, cy) !== MB.NORTH_WALL) return "Posters go on the back wall";
      return "";
    case "sprite":
      for (let j = 0; j < d.w; j++) {
        const b = beh(x + j, y);
        const ok = d.h === 2 ? b === MB.HOLDS_LARGE : b === MB.HOLDS_SMALL || b === MB.HOLDS_LARGE;
        if (!ok) {
          const under = baseGrid(bases.placed).owner[y * r.width + x + j];
          const on = under >= 0 ? decor(bases.placed[under].d) : null;
          if (on && on.w === 1 && on.category === "Desk") return `${on.name}s hold nothing in the game: use a bigger desk or a mat`;
          if (on && on.category === "Desk") return `Only the back of the ${on.name} holds things, not its front row`;
          return d.h === 2 ? "Big dolls go on the middle of a big desk or a 3×3 mat (the green tiles)" : "Dolls and cushions go on a desk or a mat (the green tiles)";
        }
        if (obj(x + j, y)) return "Something stands there";
      }
      return "";
  }
  return "";
}

// ---------- the panel ----------
async function openBase(id) {
  const panel = $("#base");
  closeDex();
  if (typeof closeSim === "function") closeSim();
  try { bases.room = await api(`/api/${state.rom.id}/secretbase/${id}`); } catch { return; }
  bases.placed = baseSaved(id);
  bases.sel = null; bases.hover = null;
  const load = (src) => new Promise((ok) => { const im = new Image(); im.onload = () => ok(im); im.onerror = () => ok(null); im.src = src; });
  [bases.roomImg, bases.atlas] = await Promise.all([
    load(`/api/${state.rom.id}/secretbase/${id}.png`), load(`/api/${state.rom.id}/secretbase/${id}-tiles.png`)]);
  document.body.classList.remove("sidebar-open");
  panel.hidden = false;
  renderBase();
}
function closeBase() {
  $("#base").hidden = true;
  bases.room = null;
}

function renderBase() {
  const r = bases.room, ds = bases.data.decorations;
  const cost = bases.placed.reduce((s, p) => s + (decor(p.d)?.price || 0), 0);
  $("#base").innerHTML = `<div class="dex-top"><b>Secret base</b><span class="base-kind">${esc(r.kind)} · layout ${r.layout}</span>
      <button type="button" class="base-close" title="Close">×</button></div>
    <div class="base-cols">
      <section class="base-room">
        <canvas id="base-canvas" width="${r.width * 16}" height="${r.height * 16}" style="--w:${r.width * 16}px" aria-label="The base's room: click to place, click a decoration to take it away"></canvas>
        <div class="base-status"><span><b>${bases.placed.length}</b> / ${r.maxDecorations} decorations · ₽${cost.toLocaleString()}</span>
          <button type="button" class="quiet" data-base="undo" ${bases.placed.length ? "" : "disabled"}>Undo</button>
          <button type="button" class="quiet" data-base="clear" ${bases.placed.length ? "" : "disabled"}>Clear all</button></div>
        <p class="base-msg" id="base-msg">${bases.sel ? "" : "Pick a decoration, then click in the room. Click one in the room to take it away."}</p>
      </section>
      <section class="base-pick">
        <div class="base-tabs" role="tablist">${BASE_CATEGORIES.map((c) => `<button type="button" role="tab" data-cat="${c}" aria-selected="${c === bases.cat}">${c}</button>`).join("")}</div>
        <div class="base-list">${ds.filter((d) => d.category === bases.cat).map((d) => `
          <button type="button" class="base-item${bases.sel === d.id ? " on" : ""}" data-decor="${d.id}" title="${esc(d.desc)}">
            <canvas width="${Math.max(d.w, 1) * 16}" height="${(d.permission === "sprite" ? 2 : d.h) * 16}" data-icon="${d.id}"></canvas>
            <span>${esc(d.name)}<small>₽${d.price.toLocaleString()} · ${d.w}×${d.h}</small></span></button>`).join("")}</div>
        ${bases.sel ? `<p class="base-desc">${esc(decor(bases.sel).desc)}</p>` : ""}
      </section>
    </div>`;
  drawBaseIcons();
  drawBase();
}

function drawDecor(g, d, x, y, grid, alpha = 1) {
  g.globalAlpha = alpha;
  if (d.permission === "sprite") {
    const im = baseSprite(d.sprite);
    if (im && im.complete && im.naturalWidth) {
      const cx = x * 16 + (d.w * 16) / 2, by = (y + 1) * 16;
      g.drawImage(im, Math.round(cx - im.naturalWidth / 2), by - im.naturalHeight);
    }
  } else if (bases.atlas) {
    for (let j = 0; j < d.h; j++) {
      for (let i = 0; i < d.w; i++) {
        const cx = x + i, cy = y - d.h + 1 + j;
        let t = d.tiles[j * d.w + i];
        if (grid && d.permission !== "wall" && bases.room.behaviors[grid[cy * bases.room.width + cx]] === MB.NORTH_WALL) t += 1;
        g.drawImage(bases.atlas, (t % 32) * 16, Math.floor(t / 32) * 16, 16, 16, cx * 16, cy * 16, 16, 16);
      }
    }
  }
  g.globalAlpha = 1;
}

function baseSprite(gfx) {
  if (!bases.sprites.has(gfx)) {
    const im = new Image();
    im.onload = () => { if (bases.room) { drawBase(); drawBaseIcons(); } };
    im.src = `/api/${state.rom.id}/npc/${gfx}/down.png`;
    bases.sprites.set(gfx, im);
  }
  return bases.sprites.get(gfx);
}

function drawBase() {
  const c = $("#base-canvas");
  if (!c) return;
  const g = c.getContext("2d"), r = bases.room;
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, c.width, c.height);
  if (bases.roomImg) g.drawImage(bases.roomImg, 0, 0);
  // Floor decorations change the room's metatiles one after the other; dolls stand on top
  const grid = r.blocks.slice();
  bases.placed.forEach((p) => {
    const d = decor(p.d);
    if (!d || d.permission === "sprite") return;
    for (let j = 0; j < d.h; j++) for (let i = 0; i < d.w; i++) {
      const cx = p.x + i, cy = p.y - d.h + 1 + j, at = cy * r.width + cx;
      if (cx < 0 || cy < 0 || cx >= r.width || cy >= r.height) continue;
      const t = d.tiles[j * d.w + i] + (d.permission !== "wall" && r.behaviors[grid[at]] === MB.NORTH_WALL ? 1 : 0);
      g.drawImage(bases.atlas, (t % 32) * 16, Math.floor(t / 32) * 16, 16, 16, cx * 16, cy * 16, 16, 16);
      grid[at] = 512 + t;
    }
  });
  bases.placed.forEach((p) => { const d = decor(p.d); if (d && d.permission === "sprite") drawDecor(g, d, p.x, p.y); });
  // With a decoration chosen: every tile it can stand on (its bottom-left corner) lights up
  if (bases.sel) {
    const d = decor(bases.sel), gr = baseGrid(bases.placed);
    g.fillStyle = "rgba(63, 224, 106, .32)";
    for (let y = 0; y < r.height; y++) for (let x = 0; x < r.width; x++) {
      if (!baseWhyNot(d, x, y, gr)) g.fillRect(x * 16 + 1, y * 16 + 1, 14, 14);
    }
  }
  // Where the chosen decoration would go
  const h = bases.hover;
  if (h && bases.sel) {
    const d = decor(bases.sel), why = baseWhyNot(d, h.x, h.y, baseGrid(bases.placed));
    drawDecor(g, d, h.x, h.y, grid, 0.75);
    const top = d.permission === "sprite" ? h.y : h.y - d.h + 1, rows = d.permission === "sprite" ? 1 : d.h;
    g.strokeStyle = why ? "#ff4b3e" : "#3fe06a"; g.lineWidth = 1;
    g.strokeRect(h.x * 16 + 0.5, top * 16 + 0.5, d.w * 16 - 1, rows * 16 - 1);
    const msg = $("#base-msg");
    if (msg) msg.textContent = why || `${d.name}: click to place it`;
  } else if (h && !bases.sel) {
    const k = baseGrid(bases.placed).owner[h.y * r.width + h.x];
    if (k >= 0) {
      g.strokeStyle = "#ffe14a"; g.lineWidth = 1;
      g.strokeRect(h.x * 16 + 0.5, h.y * 16 + 0.5, 15, 15);
      const msg = $("#base-msg");
      if (msg) msg.textContent = `${decor(bases.placed[k].d).name}: click to take it away`;
    }
  }
}

function drawBaseIcons() {
  for (const c of document.querySelectorAll("#base canvas[data-icon]")) {
    const d = decor(+c.dataset.icon), g = c.getContext("2d");
    g.imageSmoothingEnabled = false;
    g.clearRect(0, 0, c.width, c.height);
    if (d.permission === "sprite") drawDecor(g, { ...d, w: c.width / 16 }, 0, c.height / 16 - 1, null);
    else drawDecor(g, d, 0, d.h - 1, null);
  }
}

function baseCell(e) {
  const c = $("#base-canvas"), rect = c.getBoundingClientRect();
  const x = Math.floor(((e.clientX - rect.left) / rect.width) * bases.room.width);
  const y = Math.floor(((e.clientY - rect.top) / rect.height) * bases.room.height);
  return x >= 0 && y >= 0 && x < bases.room.width && y < bases.room.height ? { x, y } : null;
}

document.addEventListener("click", (e) => {
  if (!e.target.closest("#base")) return;
  if (e.target.closest(".base-close")) return closeBase();
  const cat = e.target.closest("[data-cat]");
  if (cat) { bases.cat = cat.dataset.cat; return renderBase(); }
  const item = e.target.closest("[data-decor]");
  if (item) { bases.sel = bases.sel === +item.dataset.decor ? null : +item.dataset.decor; return renderBase(); }
  const act = e.target.closest("[data-base]");
  if (act) {
    if (act.dataset.base === "undo") bases.placed.pop();
    if (act.dataset.base === "clear" && confirm("Take every decoration out of this base?")) bases.placed = [];
    baseSave();
    return renderBase();
  }
  if (e.target.id === "base-canvas") {
    const cell = baseCell(e);
    if (!cell) return;
    if (bases.sel) {
      const d = decor(bases.sel);
      if (baseWhyNot(d, cell.x, cell.y, baseGrid(bases.placed))) return;
      bases.placed.push({ d: d.id, x: cell.x, y: cell.y });
    } else {
      // Take away what's there: a doll or cushion first, then what it stands on
      const g = baseGrid(bases.placed), at = cell.y * bases.room.width + cell.x;
      const k = bases.placed.map((p, i) => i).reverse().find((i) => {
        const d = decor(bases.placed[i].d);
        return d.permission === "sprite" ? bases.placed[i].y === cell.y && cell.x >= bases.placed[i].x && cell.x < bases.placed[i].x + d.w : g.owner[at] === i;
      });
      if (k === undefined) return;
      bases.placed.splice(k, 1);
    }
    baseSave();
    renderBase();
  }
});
document.addEventListener("mousemove", (e) => {
  if (e.target.id !== "base-canvas" || !bases.room) return;
  const cell = baseCell(e);
  if (cell?.x === bases.hover?.x && cell?.y === bases.hover?.y) return;
  bases.hover = cell;
  drawBase();
});
document.addEventListener("mouseleave", (e) => {
  if (e.target.id === "base-canvas") { bases.hover = null; drawBase(); }
}, true);
document.addEventListener("contextmenu", (e) => {
  if (e.target.id !== "base-canvas" || !bases.sel) return;
  e.preventDefault(); // right click: put the decoration down again
  bases.sel = null;
  renderBase();
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !bases.room) return;
  if (bases.sel) { bases.sel = null; renderBase(); } else closeBase();
});
