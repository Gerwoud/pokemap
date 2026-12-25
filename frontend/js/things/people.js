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

function talkHtml(texts, extra = "") {
  const boxes = texts.length
    ? texts.map((t) => `<div class="talk-box">${esc(t).replace(/\n\n/g, "<br><br>")}</div>`).join("")
    : `<div class="talk-box muted">…</div>`;
  return `<div class="talk">${extra}${boxes}</div>`;
}
