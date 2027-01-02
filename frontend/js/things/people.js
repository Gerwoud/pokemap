// What people say, give and trade.
"use strict";

// What someone says, as the game's text boxes.
// The Pokémon someone trades you, with what they want for it.
function tradeHtml(t) {
  if (!t) return "";
  // Red, Blue and Yellow give a traded Pokémon a random ID and random DVs
  const ivs = t.ivs ? Object.entries(t.ivs).map(([k, v]) => `${v} ${k}`).join(" · ") : "random";
  const id = t.otId == null ? "random" : String(t.otId).padStart(5, "0");
  return `<div class="gives trade">
    <div class="trade-mons"><img src="${iconUrl(t.request)}" alt="" width="32" height="32"><span>${esc(t.requestName)}</span>
      <b>⇄</b><img src="${iconUrl(t.species)}" alt="" width="32" height="32"><span>“${esc(t.nickname)}” <small>${esc(t.name)}</small></span></div>
    <small>OT ${esc(t.ot)} · ID ${id}${t.itemName ? ` · holds ${esc(t.itemName)}` : ""}</small>
    <small>${state.rom.gb ? "DVs" : "IVs"} ${esc(ivs)}</small></div>`;
}

// Items someone hands over, as a strip under their text box or tooltip.
// What an item costs when a script sells it: Game Corner coins or money (vending machines).
const givePrice = (g) => (g.coins ? `${g.coins.toLocaleString("en")} coins` : g.price ? money(g.price) : "");

function givesHtml(gives) {
  if (!gives || !gives.length) return "";
  const head = gives.every((g) => g.coins) ? "Prizes" : gives.every((g) => g.price) ? "Sells" : "Gives";
  return `<div class="gives"><small>${head}</small>${gives.map((g) =>
    `<span><img src="${itemIconUrl(g.item)}" alt="" width="24" height="24">${esc(g.name)}${g.qty > 1 ? ` ×${g.qty}` : ""}${givePrice(g) ? `<em>${esc(givePrice(g))}</em>` : ""}</span>`).join("")}</div>`;
}

// ---------- gifts: what people give for nothing ----------
const isGift = (n) => !!n.gives && n.gives.some((g) => !givePrice(g));
// The same gift can be on the map more than once: someone who moves as the story goes on (the same items and the same
// words), or something to read right next to whoever gives it.
const sameGift = (a, b) => a.gives.length === b.gives.length && a.gives.every((g, i) => g.item === b.gives[i].item)
  && (a.sign || b.sign ? Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y)) <= 1 : a.texts.join() === b.texts.join());
const giftLists = new WeakMap(); // a map's people -> {list: each gift once, of: giver -> its gift}
function giftsIn(key) {
  const ppl = state.npcs.maps[key];
  if (!ppl) return { list: [], of: new Map() };
  if (!giftLists.has(ppl)) {
    const list = [], of = new Map();
    for (const [n, sign] of [...ppl.npcs.map((n) => [n, false]), ...ppl.signs.map((n) => [n, true])]) {
      if (!isGift(n)) continue;
      const one = { x: n.x, y: n.y, gives: n.gives, texts: n.texts, sign };
      const known = list.find((g) => sameGift(g, one));
      if (!known) list.push(one);
      of.set(n, known || one);
    }
    giftLists.set(ppl, { list, of });
  }
  return giftLists.get(ppl);
}
const giftsOf = (key) => giftsIn(key).list;
const giftAt = (key, n) => giftsIn(key).of.get(n) || n; // a gift from the list is its own

const givesText = (gives) => gives.map((g) => `${g.name}${qty(g)}`).join(", ");
const givenNote = (key, n) => (isGift(n) && isDone("gifts", key, n) ? `<div class="save-note">Done</div>` : "");

function giftsHtml(m) {
  const list = giftsOf(m.key);
  if (!list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Gifts from people</span>${leftHtml("gifts", m.key)}</div>
    ${list.map((g) => `<div class="item-row" data-item-map="${esc(m.key)}" data-x="${g.x}" data-y="${g.y}">
      <img src="${itemIconUrl(g.gives[0].item)}" alt="" width="24" height="24"><span>${esc(givesText(g.gives))}</span>${tickHtml("gifts", m.key, g, givesText(g.gives))}</div>`).join("")}</div></div>`;
}

function talkHtml(texts, extra = "") {
  const boxes = texts.length
    ? texts.map((t) => `<div class="talk-box">${esc(t).replace(/\n\n/g, "<br><br>")}</div>`).join("")
    : `<div class="talk-box muted">…</div>`;
  return `<div class="talk">${extra}${boxes}</div>`;
}
