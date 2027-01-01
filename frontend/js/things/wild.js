// Wild Pokémon: encounter tables, Repel odds, search, and version exclusives.
"use strict";

const iconUrl = (sp) => `api/${state.rom.id}/icon/${sp}.png`;
const iconSheetUrl = (sp) => `api/${state.rom.id}/iconsheet/${sp}.png`;
// "Holds Stick (50%)" for wild Pokémon that can carry an item.
function heldLine(sp, small = false) {
  const held = state.enc.held && state.enc.held[sp];
  if (!held) return "";
  const text = `Holds ${held.map((h) => `${h.name} (${h.chance}%)`).join(", ")}`;
  return small ? `<small class="held">${esc(text)}</small>` : `<br><small>${esc(text)}</small>`;
}

const lv = (m) => (m.min === m.max ? `Lv ${m.min}` : `Lv ${m.min}–${m.max}`);

// ---------- Repel calculator ----------
// With a Repel on, a wild Pokémon whose level is below your lead's level doesn't appear: the
// slot and its level are rolled first, and a blocked roll means no encounter at all. Each
// slot's level is uniform between its min and max. Fishing ignores Repel.
const REPEL_KEY = "pokemap:repel";
const repelLevel = () => { const n = parseInt(localStorage.getItem(REPEL_KEY), 10); return n >= 1 && n <= 100 ? n : 0; };
const repelApplies = (meth) => meth.method === "land" || meth.method === "dark" || meth.method === "water" || meth.method === "rock_smash";

// Share (0..1) of a Pokémon's encounters left with the lead at `lead`, as a percentage of all
// rolls on this method.
function repelPass(m, lead) {
  return (m.slots || [[m.min, m.max, m.chance]]).reduce((sum, [lo, hi, pct]) => {
    const ok = Math.max(0, hi - Math.max(lo, lead) + 1) / (hi - lo + 1);
    return sum + pct * ok;
  }, 0);
}

function repelHtml(e) {
  if (!e.methods.some(repelApplies)) return "";
  const lead = repelLevel();
  return `<div class="repel"><label title="Wild Pokémon below your first Pokémon's level don't appear while a Repel is on">Repel, lead at Lv
    <input type="number" id="repel-level" min="1" max="100" value="${lead || ""}" placeholder="off"></label>
    ${lead ? `<button type="button" id="repel-off">Off</button>` : ""}${(() => {
      const mine = typeof saveLead === "function" && saveLead();
      return mine && mine.level !== lead ? `<button type="button" id="repel-lead" data-level="${mine.level}" title="The first Pokémon in your saved party">Your lead: Lv ${mine.level}</button>` : "";
    })()}</div>`;
}

function encounterHtml(key) {
  const e = state.enc.maps[key];
  if (!e) return "";
  const caught = caughtSet();
  const lead = repelLevel();
  return `<div class="enc">${repelHtml(e)}${catchControlHtml()}${e.methods.map((meth, mi) => {
    const repel = lead && repelApplies(meth);
    const pass = repel ? meth.mons.map((m) => repelPass(m, lead)) : null;
    const left = repel ? pass.reduce((a, b) => a + b, 0) : 100;
    const pct = (m, i) => (repel ? (left ? Math.round((pass[i] / left) * 1000) / 10 : 0) : m.chance);
    return `
    <div class="enc-method">
      <div class="enc-head"><span${meth.note ? ` title="${esc(meth.note)}"` : ""}>${esc(meth.label)}</span>${repel
        ? `<small class="repel-left" title="Share of the usual encounters that still happen with the Repel on">${left ? `${Math.round(left)}% still appear` : "all blocked"}</small>`
        : `<small class="nerd-only" title="Base encounter rate">rate ${meth.rate}</small>`}</div>
      ${meth.quirk && (mi === 0 || e.methods[mi - 1].quirk !== meth.quirk) ? `<div class="enc-note quirk">${esc(meth.quirk)}</div>` : ""}
      ${meth.swarm && (mi === 0 || e.methods[mi - 1].note !== meth.note) ? `<div class="enc-note">${esc(meth.note)}</div>` : ""}
      ${meth.mons.map((m, i) => `
        <div class="mon${caught.has(m.species) ? " caught" : ""}${repel && !pass[i] ? " blocked" : ""}" data-species="${m.species}" title="Find every place with ${esc(m.name)}">
          <img src="${iconUrl(m.species)}" alt="" width="32" height="32">
          <span class="mon-name">${esc(m.name)}${exclusiveTag(m.species)}${heldLine(m.species, true)}${catchLine(m, caught.has(m.species))}</span>
          <span class="mon-lv">${repel && pass[i] && m.min < lead ? lv({ min: lead, max: m.max }) : lv(m)}</span>
          <span class="mon-pct"><i style="width:${pct(m, i)}%"></i><b>${repel && !pass[i] ? "—" : `${pct(m, i)}%`}</b></span>
        </div>`).join("")}
    </div>`;
  }).join("")}</div>`;
}

function setRepel(n) {
  if (n >= 1 && n <= 100) localStorage.setItem(REPEL_KEY, String(n));
  else localStorage.removeItem(REPEL_KEY);
  if (state.selected) selectMap(state.selected);
}
document.addEventListener("change", (e) => { if (e.target.id === "repel-level") setRepel(parseInt(e.target.value, 10)); });
document.addEventListener("click", (e) => {
  if (e.target.id === "repel-off") setRepel(0);
  if (e.target.id === "repel-lead") setRepel(+e.target.dataset.level);
});

// Every place a species appears: [{key, method label, chance, min, max}]
function findSpecies(sp) {
  const out = [];
  for (const [key, e] of Object.entries(state.enc.maps)) {
    for (const meth of e.methods) {
      for (const m of meth.mons) if (m.species === sp) out.push({ key, label: meth.label, ...m });
    }
  }
  return out.sort((a, b) => b.chance - a.chance);
}

function mapName(key) {
  for (const w of state.rom.worlds) {
    const m = w.maps.find((mm) => mm.key === key);
    if (m) return w.maps.length > 1 ? m.name : w.name;
  }
  return key;
}

// Without a Pokédex: every Pokémon the game shows somewhere, in the wild or as a gift or
// one-time battle (the DS legendaries).
function knownSpecies() {
  const out = new Map(Object.entries(state.enc.species).map(([sp, n]) => [+sp, n]));
  for (const list of Object.values(state.events.maps)) {
    for (const ev of list) if (ev.kind !== "shop") for (const m of ev.mons) if (!out.has(m.species)) out.set(m.species, m.name);
  }
  return [...out];
}

function pokemonSearchHtml(q) {
  const names = state.dex.length ? state.dex.map((d) => [d.species, d.name]) : knownSpecies();
  // A number finds that Pokédex number: "25", "025" or "#25".
  const no = /^#?\d{1,4}$/.test(q) ? +q.replace("#", "") : 0;
  const byNo = no ? state.dex.filter((d) => d.no === no).map((d) => [d.species, d.name]) : [];
  const species = [...byNo, ...names.filter(([, n]) => looseHas(n, q))].slice(0, 12);
  if (!species.length) return "";
  let html = `<h2>Pokémon</h2>`;
  for (const [sp, name] of species) {
    const places = findSpecies(sp), specials = findSpecials(sp);
    const n = places.length + specials.length;
    html += `<div class="mon-result"><div class="mon-title" data-dex="${sp}" title="Open in the Pokédex"><img src="${iconUrl(sp)}" alt="" width="32" height="32"><b>${esc(name)}</b><small>${n ? `${n} place${n === 1 ? "" : "s"}` : exclusive.theirs.has(sp) ? `only in ${esc(exclusive.other.game)}` : roamerInfo(sp) ? "roams from route to route" : "not in the wild"}</small>${places.length ? `<button type="button" class="heat-btn" data-heat="${sp}">Show on map</button>` : ""}</div>`;
    for (const s of specials) html += specialRow(s);
    for (const p of places) {
      html += `<div class="item place" data-map="${esc(p.key)}"><span>${esc(mapName(p.key))}</span><small>${esc(p.label)} · ${p.chance}% · ${lv(p)}</small></div>`;
    }
    html += `</div>`;
  }
  return html;
}

// ---------- FireRed vs LeafGreen ----------
// Species met in the wild anywhere in an encounter set.
function wildSpecies(enc) {
  const out = new Set();
  for (const e of Object.values(enc.maps)) for (const meth of e.methods) for (const m of meth.mons) out.add(m.species);
  return out;
}

let exclusive = { mine: new Set(), theirs: new Set(), other: null };
function computeExclusives() {
  exclusive = { mine: new Set(), theirs: new Set(), other: null };
  if (!state.otherEnc) return;
  const mine = wildSpecies(state.enc), theirs = wildSpecies(state.otherEnc);
  for (const sp of mine) if (!theirs.has(sp)) exclusive.mine.add(sp);
  for (const sp of theirs) if (!mine.has(sp)) exclusive.theirs.add(sp);
  exclusive.other = state.roms.find((r) => r.id === state.rom.counterpart);
}
const exclusiveTag = (sp) => (exclusive.mine.has(sp) ? `<span class="tag excl" title="Not in the wild in ${esc(exclusive.other.game)}">${esc(state.rom.game)} only</span>` : "");
