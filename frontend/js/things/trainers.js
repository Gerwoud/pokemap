// Trainers: their teams, tooltips and search.
"use strict";

const trainerTitle = (t) => (t.class && t.class !== t.name ? `${t.class} ${t.name}` : t.name);

function partyHtml(party) {
  return party.map((p) => `
    <div class="tr-mon"><img src="${iconUrl(p.species)}" alt="" width="32" height="32">
      <span><b>${esc(p.name)}</b>${p.item ? ` <small>@ ${esc(p.item)}</small>` : ""}
      ${p.moves ? `<small class="moves">${p.moves.map(esc).join(" · ")}</small>` : ""}</span>
      <span class="lv">Lv ${p.level}</span></div>`).join("");
}

// One line per team: icons with levels underneath.
function teamStrip(label, party) {
  return `<div class="team"><small>${esc(label)}</small><div class="team-mons">${party.map((p) => `
    <span title="${esc(p.name)}"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><i>${p.level}</i></span>`).join("")}</div></div>`;
}

function trainerTooltip(t, beaten) {
  const teams = t.variants;
  const body = teams
    ? teams.map((v) => teamStrip(v.label, v.party)).join("")
    : partyHtml(t.party);
  const rematches = (t.rematches || []).map((r, i) => teamStrip(`${t.class === "Leader" && state.rom.ds ? "Rematch" : `${/^IP[KG]/.test(state.rom.code) ? "Phone" : "VS Seeker"} rematch`} ${i + 1}`, r.party)).join("");
  return `<div class="tr-tip">
    <div class="tr-head"><img src="api/${state.rom.id}/trainerpic/${t.pic}.png" alt="" width="64" height="64">
      <div><small>${esc(t.class)}</small><b>${esc(t.name)}</b>
        <div>${beaten ? `<span class="tag beaten">Beaten</span>` : ""}${t.double ? `<span class="tag">${{ triple: "Triple", rotation: "Rotation" }[t.style] || "Double"} battle</span>` : ""}${t.sight ? `<span class="tag sight">Sight ${t.sight}</span>` : ""}${t.trigger ? `<span class="tag">Starts on the marked tile</span>` : ""}</div>
        ${t.items.length ? `<small>Uses ${t.items.map(esc).join(", ")}</small>` : ""}</div></div>
    ${t.intro ? `<p class="tr-quote">“${esc(t.intro)}”</p>` : ""}
    <div class="tr-party">${body}</div>
    ${rematches ? `<div class="tr-rematch">${rematches}</div>` : ""}
    ${givesHtml(t.gives)}</div>`;
}

function trainerRow(key, t, place) {
  const lvs = t.party.map((p) => p.level);
  const lv = Math.min(...lvs) === Math.max(...lvs) ? `Lv ${lvs[0]}` : `Lv ${Math.min(...lvs)}–${Math.max(...lvs)}`;
  return `<div class="item-row trainer-row" data-item-map="${esc(key)}" data-x="${t.x}" data-y="${t.y}">
    ${t.gfx === null ? `<span class="npc-mini trigger-mini">!</span>` : `<img src="api/${state.rom.id}/npc/${t.gfx}/down.png" alt="" class="npc-mini">`}
    <span>${esc(place || trainerTitle(t))}<small>${t.party.length}× · ${lv}</small></span>${!state.rom.battle ? "" : `<button type="button" class="battle-btn" data-battle="${t.trainerId}" title="See how your team would do">Battle</button>`}${tickHtml("trainers", key, t, trainerTitle(t))}</div>`;
}

function trainersHtml(m) {
  // a pair (twins) stands on two tiles but is one battle: list it once
  const list = (state.trainers.maps[m.key] || []).filter((t, i, all) => !t.double || all.findIndex((o) => o.trainerId === t.trainerId) === i);
  if (!list.length) return "";
  return `<div class="enc"><div class="enc-method"><div class="enc-head"><span>Trainers</span>${leftHtml("trainers", m.key)}</div>
    ${list.map((t) => trainerRow(m.key, t)).join("")}</div></div>`;
}

function trainerSearchHtml(q) {
  const hits = [], withMon = [], seen = new Set();
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) {
      // a pair (twins) stands on two tiles but is one battle: list it once
      const id = `${key}|${t.trainerId}|${trainerTitle(t)}`;
      if (seen.has(id)) continue;
      seen.add(id);
      if (looseHas(trainerTitle(t), q)) { hits.push({ key, t }); continue; }
      // Trainers whose team (any variant or rematch) has a Pokémon of that name.
      const teams = [t, ...(t.variants || []), ...(t.rematches || [])];
      const mon = teams.flatMap((v) => v.party).find((p) => looseHas(p.name, q));
      if (mon && q.length >= 3) withMon.push({ key, t, mon });
    }
  }
  if (!hits.length && !withMon.length) return "";
  let html = "";
  if (hits.length) {
    html += `<h2>Trainers</h2>`;
    for (const { key, t } of hits.slice(0, 40)) html += trainerRow(key, t, `${trainerTitle(t)} — ${mapName(key)}`);
  }
  if (withMon.length) {
    html += `<h2>Trainers with ${esc(withMon[0].mon.name)}</h2>`;
    for (const { key, t } of withMon.slice(0, 40)) html += trainerRow(key, t, `${trainerTitle(t)} — ${mapName(key)}`);
  }
  return html;
}
