// Static and gift Pokémon, and shops.
"use strict";

const EVENT_LABEL = { wild: "Static encounter", gift: "Gift Pokémon", prize: "Game Corner prize", egg: "Gift egg" };
const money = (n) => `₽${n.toLocaleString("en-US")}`;
const pokePicUrl = (sp) => `api/${state.rom.id}/pokepic/${sp}.png`;

function eventMonLine(p) {
  return [p.level ? `Lv ${p.level}` : "Egg", p.chance ? `${p.chance}%${p.shinyChance ? ` (${p.shinyChance}% shiny)` : ""}` : "",
    p.item ? `@ ${p.item}` : "", p.needs ? `from ${p.needs}` : "",
    p.coins ? `${p.coins.toLocaleString("en-US")} coins` : ""]
    .filter(Boolean).join(" · ");
}

function eventTooltip(ev) {
  const label = EVENT_LABEL[ev.kind] || ev.kind;
  if (ev.mons.length === 1) {
    const p = ev.mons[0];
    return `<div class="tr-tip"><div class="tr-head"><img src="${pokePicUrl(p.species)}" alt="" width="64" height="64">
      <div><small>${label}</small><b>${esc(p.name)}</b><small>${esc(eventMonLine(p))}</small>${ev.when ? `<small class="ev-when">${esc(ev.when)}</small>` : ""}</div></div></div>`;
  }
  const choose = ev.kind === "prize" ? "Buy one with coins" : ev.when || "Choose one";
  return `<div class="tr-tip"><div class="tr-head ev-head"><div><small>${label}</small><b>${choose}</b></div></div>
    <div class="tr-party">${ev.mons.map((p) => `
      <div class="tr-mon"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><span><b>${esc(p.name)}</b></span>
        <span class="lv">${esc(eventMonLine(p))}</span></div>`).join("")}</div></div>`;
}

// Some shops sell more with every few badges.
const soldItem = (it, title = it.name) => `<span>${esc(title)}${it.badges ? `<small class="from-badges">from ${it.badges} badge${it.badges === 1 ? "" : "s"}</small>` : ""}</span>`;

function shopTooltip(ev) {
  return `<div class="item-tip"><div class="item-tip-head"><b>Shop</b><span class="tag">${ev.items.length} items</span></div>
    <div class="shop-list">${ev.items.map((it) => `
      <div><img src="${itemIconUrl(it.id)}" alt="" width="24" height="24">${soldItem(it)}<small class="price">${money(it.price)}</small></div>`).join("")}</div></div>`;
}

// Every static/gift event with a species: [{key, ev, mon}]
function findSpecials(sp) {
  const out = [];
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) {
      if (ev.kind === "shop") continue;
      for (const mon of ev.mons) if (mon.species === sp) out.push({ key, ev, mon });
    }
  }
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) if (n.trade && n.trade.species === sp) out.push({ key, ev: { ...n, kind: "trade" }, mon: n.trade });
  }
  return out;
}

function specialRow({ key, ev, mon }) {
  if (ev.kind === "trade") {
    return `<div class="item place" data-item-map="${esc(key)}" data-x="${ev.x}" data-y="${ev.y}"><span>${esc(mapName(key))}</span><small>Trade for ${esc(mon.requestName)} · “${esc(mon.nickname)}”</small></div>`;
  }
  return `<div class="item place" data-item-map="${esc(key)}" data-x="${ev.x}" data-y="${ev.y}"><span>${esc(mapName(key))}</span><small>${EVENT_LABEL[ev.kind]} · ${esc(eventMonLine(mon))}${ev.when ? ` · ${esc(ev.when)}` : ""}</small></div>`;
}

function eventsHtml(m) {
  const list = (state.events.maps[m.key] || []).filter((ev) => ev.kind !== "shop");
  if (!list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Special Pokémon</span>${leftHtml("specials", m.key)}</div>
    ${list.flatMap((ev) => ev.mons.map((p) => `
      <div class="mon ev" data-species="${p.species}" title="Open ${esc(p.name)} in the Pokédex">
        <img src="${iconUrl(p.species)}" alt="" width="32" height="32">
        <span class="mon-name">${esc(p.name)}<small>${EVENT_LABEL[ev.kind]}${ev.when ? ` · ${esc(ev.when)}` : ""}</small></span>
        <span class="mon-lv">${esc(eventMonLine(p))}</span>
        ${ev.kind === "prize" ? "" : tickHtml("specials", m.key, ev, p.name)}
      </div>`)).join("")}</div></div>`;
}

function shopsHtml(m) {
  const list = (state.events.maps[m.key] || []).filter((ev) => ev.kind === "shop");
  return list.map((ev, i) => `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Shop${list.length > 1 ? ` ${i + 1}` : ""}</span><small>${ev.items.length} items</small></div>
    ${ev.items.map((it) => `<div class="item-row" data-item-map="${esc(m.key)}" data-x="${ev.x}" data-y="${ev.y}">
      <img src="${itemIconUrl(it.id)}" alt="" width="24" height="24">${soldItem(it)}<small class="price">${money(it.price)}</small></div>`).join("")}
    </div></div>`).join("");
}

async function goToMap(key) {
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === key));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === key);
  if (d.maps.length > 1) {
    await openWorld(w.id, { x: m.x + m.w / 2, y: m.y + m.h / 2, zoom: -1, select: key });
  } else {
    await openWorld(w.id);
  }
}
