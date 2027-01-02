// Items on the ground, hidden or behind an obstacle, and where TMs are.
"use strict";

const itemIconUrl = (id) => `api/${state.rom.id}/itemicon/${id}.png`;
// Ruby and Sapphire have no pictures of items: an item ball stands in.
document.addEventListener("error", (e) => {
  const pic = e.target;
  if (pic.tagName === "IMG" && /\/itemicon\//.test(pic.src)) pic.src = pic.src.replace(/itemicon\/.*$/, "itemball.png");
}, true);
const qty = (it) => (it.qty > 1 ? ` ×${it.qty}` : "");

function itemTooltip(it) {
  return `<div class="item-tip">
    <div class="item-tip-head"><img src="${itemIconUrl(it.item)}" alt="" width="24" height="24">
      <b>${esc(it.name)}${qty(it)}</b>${it.hidden ? `<span class="tag">Hidden</span>` : ""}</div>
    ${it.desc ? `<p>${esc(it.desc)}</p>` : ""}</div>`;
}

// What it takes to get past an HM obstacle.
function obstacleTooltip(ob) {
  const hm = ob.hm ? `HM${String(ob.hm).padStart(2, "0")} ` : "";
  const icon = ob.hmItem ? `<img src="${itemIconUrl(ob.hmItem)}" alt="" width="24" height="24">` : "";
  const badge = ob.badge ? ` and badge ${ob.badge}${ob.leader ? ` (from ${esc(ob.leader)})` : ""}` : "";
  return `<div class="item-tip">
    <div class="item-tip-head">${icon}<b>${esc(ob.name)}</b></div>
    <p>Needs ${esc(hm)}<b>${esc(ob.moveName || "")}</b>${badge}.</p></div>`;
}

function itemRow(key, it, place) {
  return `<div class="item-row" data-item-map="${esc(key)}" data-x="${it.x}" data-y="${it.y}" title="${esc(it.desc)}">
    <img src="${itemIconUrl(it.item)}" alt="" width="24" height="24">
    <span>${esc(place || it.name)}${place ? "" : qty(it)}</span>
    ${it.hidden ? `<small class="tag">Hidden</small>` : ""}${tickHtml("items", key, it, it.name)}</div>`;
}

function itemsHtml(m) {
  const list = state.items.maps[m.key];
  if (!list || !list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Items</span>${leftHtml("items", m.key)}</div>
    ${list.map((it) => itemRow(m.key, it)).join("")}</div></div>`;
}

function itemSearchHtml(q) {
  const byName = new Map();
  const entry = (name, item) => {
    if (!byName.has(name)) byName.set(name, { item, places: [], shops: [], gifts: [] });
    return byName.get(name);
  };
  for (const [key, list] of Object.entries(state.items.maps)) {
    for (const it of list) if (looseHas(it.name, q)) entry(it.name, it.item).places.push({ key, it });
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) {
      if (ev.kind !== "shop") continue;
      for (const it of ev.items) if (looseHas(it.name, q)) entry(it.name, it.id).shops.push({ key, ev, it });
    }
  }
  // Handed over by people, trainers and vending machines; one row per gift, or per map and kind.
  const gift = (key, x, y, g, label, from) => {
    if (!looseHas(g.name, q)) return;
    const e = entry(g.name, g.item);
    if (!e.gifts.some((o) => o.key === key && o.label === label && o.from === from)) e.gifts.push({ key, x, y, label, from });
  };
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const one of giftsOf(key)) for (const g of one.gives) if (!givePrice(g)) gift(key, one.x, one.y, g, "Gift", one);
    for (const n of ppl.npcs) for (const g of n.gives || []) if (givePrice(g)) gift(key, n.x, n.y, g, `${g.coins ? "Prize" : "Sold"} · ${givePrice(g)}`);
    for (const sg of ppl.signs) for (const g of sg.gives || []) if (givePrice(g)) gift(key, sg.x, sg.y, g, `${g.coins ? "Prize" : "Vending machine"} · ${givePrice(g)}`);
  }
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) for (const g of t.gives || []) gift(key, t.x, t.y, g, `From ${t.name}`);
  }
  if (!byName.size) return "";
  let html = `<h2>Items</h2>`;
  for (const [name, { item, places, shops, gifts }] of [...byName].sort((a, b) => a[0].localeCompare(b[0])).slice(0, 20)) {
    const n = places.length + shops.length + gifts.length;
    html += `<div class="mon-result"><div class="mon-title"><img src="${itemIconUrl(item)}" alt="" width="24" height="24"><b>${esc(name)}</b><small>${n} place${n === 1 ? "" : "s"}</small></div>`;
    for (const s of shops) {
      html += `<div class="item-row" data-item-map="${esc(s.key)}" data-x="${s.ev.x}" data-y="${s.ev.y}"><img src="${itemIconUrl(s.it.id)}" alt="" width="24" height="24">${soldItem(s.it, mapName(s.key))}<small class="price">Sold · ${money(s.it.price)}</small></div>`;
    }
    for (const g of gifts) {
      html += `<div class="item-row" data-item-map="${esc(g.key)}" data-x="${g.x}" data-y="${g.y}"><img src="${itemIconUrl(item)}" alt="" width="24" height="24"><span>${esc(mapName(g.key))}</span><small class="price">${esc(g.label)}</small>${g.from ? tickHtml("gifts", g.key, g.from, name) : ""}</div>`;
    }
    for (const p of places) html += itemRow(p.key, p.it, `${mapName(p.key)}${qty(p.it)}`);
    html += `</div>`;
  }
  return html;
}

// "TM24" -> Set of places it can be found: on the ground, hidden, or in a shop.
function tmWhere() {
  const out = new Map();
  const add = (name, where) => {
    const m = /^(TM|HM)\d\d/.exec(name || "");
    if (!m) return;
    if (!out.has(m[0])) out.set(m[0], new Set());
    out.get(m[0]).add(where);
  };
  for (const [key, list] of Object.entries(state.items.maps)) for (const it of list) add(it.name, mapName(key));
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) for (const g of t.gives || []) add(g.name, `from ${t.name}`);
  }
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) {
      for (const g of n.gives || []) add(g.name, g.coins ? `${mapName(key)} (${g.coins} coins)` : `gift in ${mapName(key)}`);
    }
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) if (ev.kind === "shop") for (const it of ev.items) add(it.name, `${mapName(key)} (shop)`);
  }
  return out;
}

async function goToItem(key, x, y) {
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === key));
  if (!w) return;
  // A hidden item: show the hidden-items layer, or there'd be nothing to see where we go
  const here = (state.items.maps[key] || []).filter((i) => i.x === x && i.y === y);
  const it = here.length && here.every((i) => i.hidden) ? here[0] : null;
  const opt = $("#opt-hidden");
  if (it && opt && !opt.checked) {
    opt.checked = true;
    opt.dispatchEvent(new Event("change", { bubbles: true }));
  }
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === key);
  await openWorld(w.id, { x: m.x + x, y: m.y + y, zoom: 1, select: key });
}
