// ---------- save files ----------
// A Gen 3 .sav (FireRed/LeafGreen, Ruby/Sapphire, Emerald) is read right here in the browser and never uploaded. We keep only
// what the map needs (name, position, event flags, Pokédex, party, money) in this browser's
// storage.
//
// Layout: two slots of 14 sections (4 KiB each: 3968 bytes of data, then a footer with the
// section id at 0xFF4, a signature at 0xFF8 and a save counter at 0xFFC). Section 0 is
// SaveBlock2 (player, Pokédex), sections 1-4 are SaveBlock1 (position, event flags).
const SAVE = {
  sectionSize: 0x1000, sectionData: 3968, sections: 14, signature: 0x08012025,
  // SaveBlock2
  name: 0x00, gender: 0x08, trainerId: 0x0a, playHours: 0x0e, playMinutes: 0x10, dexOwned: 0x28, dexSeen: 0x5c,
  securityKey: 0x0f20, // money is stored XORed with this
  // SaveBlock1
  posX: 0x00, posY: 0x02, mapGroup: 0x04, mapNum: 0x05, flags: 0x0ee0, flagBytes: 0x120,
  partyCount: 0x34, party: 0x38, monSize: 100, money: 0x0290,
  // bag pockets: [offset, slots]; quantities (not in the PC) are XORed with the security key
  pockets: { "PC": [0x0298, 30], "Items": [0x0310, 42], "Key items": [0x03b8, 30], "Poké Balls": [0x0430, 13],
    "TMs & HMs": [0x0464, 58], "Berries": [0x054c, 43] },
  // PC storage (sections 5-13): current box, then 14 boxes of 30 Pokémon, then the box names
  boxes: 14, boxSlots: 30, boxMonSize: 80, boxNames: 4 + 14 * 30 * 80,
  trainerFlagsStart: 0x500, // a trainer's flag is set once you've beaten them
};
// Where Ruby/Sapphire and Emerald keep things instead (SaveBlock1/2 offsets differ by game;
// Ruby and Sapphire don't encrypt money or bag quantities).
const SAVE_LAYOUTS = {
  Emerald: {
    securityKey: 0x00ac, partyCount: 0x234, party: 0x238, money: 0x0490, flags: 0x1270, flagBytes: 0x12c,
    pockets: { "PC": [0x0498, 50], "Items": [0x0560, 30], "Key items": [0x05d8, 30], "Poké Balls": [0x0650, 16],
      "TMs & HMs": [0x0690, 64], "Berries": [0x0790, 46] },
  },
  Ruby: {
    securityKey: null, partyCount: 0x234, party: 0x238, money: 0x0490, flags: 0x1220, flagBytes: 0x120,
    pockets: { "PC": [0x0498, 50], "Items": [0x0560, 20], "Key items": [0x05b0, 20], "Poké Balls": [0x0600, 16],
      "TMs & HMs": [0x0640, 64], "Berries": [0x0740, 46] },
  },
};
SAVE_LAYOUTS.Sapphire = SAVE_LAYOUTS.Ruby;
const saveLayout = () => (state.rom && SAVE_LAYOUTS[state.rom.game]) || {};

const SAVE_CHARS = (() => {
  const c = { 0x00: " ", 0xab: "!", 0xac: "?", 0xad: ".", 0xae: "-", 0xb5: "♂", 0xb6: "♀", 0xb8: ",", 0xba: "/" };
  for (let i = 0; i < 10; i++) c[0xa1 + i] = String(i);
  for (let i = 0; i < 26; i++) { c[0xbb + i] = String.fromCharCode(65 + i); c[0xd5 + i] = String.fromCharCode(97 + i); }
  return c;
})();

const saveText = (dv, off, len) => {
  let out = "";
  for (let i = 0; i < len; i++) {
    const b = dv.getUint8(off + i);
    if (b === 0xff) break;
    out += SAVE_CHARS[b] ?? "";
  }
  return out.trim();
};

// The order of a Pokémon's four 12-byte data blocks (Growth, Attacks, EVs, Misc) is set by its
// personality value mod 24, and the blocks are XORed with personality ^ OT id.
const MON_ORDERS = ["GAEM", "GAME", "GEAM", "GEMA", "GMAE", "GMEA", "AGEM", "AGME", "AEGM", "AEMG", "AMGE", "AMEG",
  "EGAM", "EGMA", "EAGM", "EAMG", "EMGA", "EMAG", "MGAE", "MGEA", "MAGE", "MAEG", "MEGA", "MEAG"];

// A Pokémon in the party (100 bytes) or a box (80 bytes, no level or stats: worked out from
// its experience later).
function parseMon(dv, o, inBox = false) {
  const pid = dv.getUint32(o, true), otId = dv.getUint32(o + 4, true);
  if (!pid && !otId) return null;
  const key = (pid ^ otId) >>> 0;
  const data = new DataView(new ArrayBuffer(48));
  let sum = 0;
  for (let i = 0; i < 48; i += 4) {
    const v = (dv.getUint32(o + 32 + i, true) ^ key) >>> 0;
    data.setUint32(i, v, true);
    sum += (v & 0xffff) + (v >>> 16);
  }
  if ((sum & 0xffff) !== dv.getUint16(o + 28, true)) return null; // corrupt or not a Pokémon
  const order = MON_ORDERS[pid % 24];
  const block = (c) => order.indexOf(c) * 12;
  const g = block("G"), a = block("A"), m = block("M"), e = block("E");
  const ivs = data.getUint32(m + 4, true);
  if ((ivs >> 30) & 1) return { egg: true, species: data.getUint16(g, true) };
  const mon = {
    species: data.getUint16(g, true),
    item: data.getUint16(g + 2, true),
    exp: data.getUint32(g + 4, true),
    nickname: saveText(dv, o + 8, 10),
    moves: [0, 1, 2, 3].map((k) => data.getUint16(a + k * 2, true)).filter(Boolean),
    ivs: [0, 1, 2, 3, 4, 5].map((k) => (ivs >> (k * 5)) & 31), // HP Atk Def Spe SpA SpD
    evs: [0, 1, 2, 3, 4, 5].map((k) => data.getUint8(e + k)),
    nature: pid % 25, abilityBit: ivs >>> 31, happiness: data.getUint8(g + 9),
    shiny: (((otId >>> 16) ^ (otId & 0xffff) ^ (pid >>> 16) ^ (pid & 0xffff)) < 8),
  };
  if (!inBox) Object.assign(mon, { level: dv.getUint8(o + 84), hp: dv.getUint16(o + 86, true), maxHp: dv.getUint16(o + 88, true) });
  return mon;
}

// Experience needed for a level, per growth rate (as in the Pokédex: 0 Medium Fast ... 5 Slow).
function expForLevel(growth, n) {
  const n3 = n ** 3;
  switch (growth) {
    case 1: return Math.floor(n <= 50 ? n3 * (100 - n) / 50 : n <= 68 ? n3 * (150 - n) / 100 : n <= 98 ? n3 * Math.floor((1911 - 10 * n) / 3) / 500 : n3 * (160 - n) / 100);
    case 2: return Math.floor(n <= 15 ? n3 * (Math.floor((n + 1) / 3) + 24) / 50 : n <= 36 ? n3 * (n + 14) / 50 : n3 * (Math.floor(n / 2) + 32) / 50);
    case 3: return Math.floor(1.2 * n3 - 15 * n * n + 100 * n - 140);
    case 4: return Math.floor(4 * n3 / 5);
    case 5: return Math.floor(5 * n3 / 4);
    default: return n3;
  }
}
function levelOf(mon) {
  if (mon.level) return mon.level;
  const d = state.dex.find((x) => x.species === mon.species);
  if (!d || d.growth === undefined) return null;
  let n = 1;
  while (n < 100 && expForLevel(d.growth, n + 1) <= mon.exp) n++;
  return n;
}

// Which games a GBA save can be from: FireRed and LeafGreen keep a 1 where Ruby and Sapphire have
// nothing and Emerald the key its money is scrambled with. The pairs can't be told apart.
function saveGames(sb2) {
  const v = sb2.getUint32(0xac, true);
  return v === 1 ? ["FireRed", "LeafGreen"] : v === 0 ? ["Ruby", "Sapphire"] : ["Emerald"];
}

function parseSave(buf) {
  const L = { ...SAVE, ...saveLayout() };
  const dv = new DataView(buf);
  const slots = [];
  for (const base of [0, L.sections * L.sectionSize]) {
    if (base + L.sections * L.sectionSize > buf.byteLength) continue;
    const secs = {};
    let counter = 0;
    for (let i = 0; i < L.sections; i++) {
      const o = base + i * L.sectionSize;
      if (dv.getUint32(o + 0xff8, true) !== L.signature) break;
      secs[dv.getUint16(o + 0xff4, true)] = o;
      counter = dv.getUint32(o + 0xffc, true);
    }
    if ([0, 1, 2, 3, 4].every((id) => id in secs)) slots.push({ secs, counter });
  }
  if (!slots.length) throw new Error(`That doesn't look like a ${state.rom.game} save file.`);
  slots.sort((a, b) => b.counter - a.counter); // the newer save of the two
  const { secs } = slots[0];
  const sb2 = new DataView(buf, secs[0], L.sectionData);
  const games = saveGames(sb2);
  if (!games.includes(state.rom.game)) throw new Error(`This save is from ${games.join(" or ")}, and you're looking at ${state.rom.game}. Pick that game first.`);
  const sb1Bytes = new Uint8Array(4 * L.sectionData);
  for (let i = 1; i <= 4; i++) sb1Bytes.set(new Uint8Array(buf, secs[i], L.sectionData), (i - 1) * L.sectionData);
  const sb1 = new DataView(sb1Bytes.buffer);

  const name = saveText(sb2, L.name, 8);
  const party = [];
  const count = Math.min(6, sb1.getUint32(L.partyCount, true));
  for (let i = 0; i < count; i++) {
    const mon = parseMon(sb1, L.party + i * L.monSize);
    if (mon) party.push(mon);
  }
  const secKey = L.securityKey === null ? 0 : sb2.getUint32(L.securityKey, true);
  const money = (sb1.getUint32(L.money, true) ^ secKey) >>> 0;
  const bag = {};
  for (const [pocket, [off, slots]] of Object.entries(L.pockets)) {
    const list = [];
    for (let i = 0; i < slots; i++) {
      const id = sb1.getUint16(off + i * 4, true);
      const qty = sb1.getUint16(off + i * 4 + 2, true) ^ (pocket === "PC" ? 0 : secKey & 0xffff);
      if (id && id < 400 && qty > 0 && qty < 1000) list.push({ id, qty });
    }
    if (list.length) bag[pocket] = list;
  }
  // PC boxes, if the save has them (sections 5-13)
  const boxes = [];
  if ([5, 6, 7, 8, 9, 10, 11, 12, 13].every((id) => id in secs)) {
    const pcBytes = new Uint8Array(9 * L.sectionData);
    for (let i = 5; i <= 13; i++) pcBytes.set(new Uint8Array(buf, secs[i], L.sectionData), (i - 5) * L.sectionData);
    const pc = new DataView(pcBytes.buffer);
    for (let b = 0; b < L.boxes; b++) {
      const mons = [];
      for (let i = 0; i < L.boxSlots; i++) {
        const mon = parseMon(pc, 4 + (b * L.boxSlots + i) * L.boxMonSize, true);
        if (mon) mons.push({ slot: i, ...mon });
      }
      boxes.push({ name: saveText(pc, L.boxNames + b * 9, 9) || `BOX ${b + 1}`, mons });
    }
  }
  const dexBits = (off) => {
    const out = [];
    for (let no = 1; no <= 386; no++) if (sb2.getUint8(off + ((no - 1) >> 3)) >> ((no - 1) & 7) & 1) out.push(no);
    return out;
  };
  return {
    name: name || "Player",
    party, money: money <= 999999 ? money : null, bag, boxes,
    gender: sb2.getUint8(L.gender) ? "female" : "male",
    trainerId: sb2.getUint16(L.trainerId, true),
    hours: sb2.getUint16(L.playHours, true), minutes: sb2.getUint8(L.playMinutes),
    owned: dexBits(L.dexOwned), seen: dexBits(L.dexSeen),
    map: `${sb1.getInt8(L.mapGroup)}.${sb1.getInt8(L.mapNum)}`,
    x: sb1.getInt16(L.posX, true), y: sb1.getInt16(L.posY, true),
    flags: [...sb1Bytes.slice(L.flags, L.flags + L.flagBytes)],
  };
}

const playerLayer = L.layerGroup().addTo(map);
const saveKey = () => `pokemap:save:${state.rom.game || state.rom.id}`;
function loadStoredSave() {
  try { state.save = JSON.parse(localStorage.getItem(saveKey()) || "null"); } catch { state.save = null; }
}
const saveFlag = (f) => !!(state.save && f !== undefined && f !== null && (state.save.flags[f >> 3] >> (f & 7)) & 1);
// A trainer with its own flag (the Game Boy games) is beaten when it's set; a GBA trainer's flag
// follows from its number.
const trainerBeaten = (t) => !!state.save && (t.flag !== undefined
  ? saveFlag(t.flag)
  : [t, ...(t.variants || [])].some((v) => saveFlag(SAVE.trainerFlagsStart + v.trainerId)));

async function useSave(save) {
  const mine = uncatch(caughtSet(), state.save); // without what an earlier save added
  state.save = save;
  // The save's Pokédex joins the checklist: what you'd ticked yourself stays ticked.
  const bySpecies = new Map(state.dex.map((d) => [d.no, d.species]));
  // the Pokédex counts by number; your party and boxes (not eggs) already name their species
  const held = [...save.party, ...(save.boxes || []).flatMap((b) => b.mons)].filter((p) => !p.egg).map((p) => p.species);
  const theirs = new Set([...save.owned.map((no) => bySpecies.get(no)).filter(Boolean), ...held]);
  save.added = [...theirs].filter((sp) => !mine.has(sp)); // what "Forget" takes off again
  keep(saveKey(), JSON.stringify(save));
  keep(caughtKey(), JSON.stringify([...mine, ...save.added]));
  renderSaveCard();
  await goToPlayer();
}

function uncatch(caught, save) {
  const added = new Set((save && save.added) || []);
  return new Set([...caught].filter((sp) => !added.has(sp)));
}

async function goToPlayer() {
  const s = state.save;
  if (!s) return;
  if (narrow()) document.body.classList.remove("sidebar-open");
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === s.map));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === s.map);
  await openWorld(w.id, { x: m.x + s.x, y: m.y + s.y, zoom: 1, select: s.map });
}

function forgetSave() {
  keep(caughtKey(), JSON.stringify([...uncatch(caughtSet(), state.save)]));
  localStorage.removeItem(saveKey());
  state.save = null;
  renderSaveCard();
  if (state.world) drawOverlays(state.world);
}

function renderSaveCard() {
  const card = $("#save-card");
  const s = state.save;
  $("#save-open").hidden = !!s;
  if (!s) { card.hidden = true; card.innerHTML = ""; return; }
  const badges = s.badges !== undefined ? { length: s.badges } : ((state.npcs && state.npcs.badges) || []).filter((b) => saveFlag(b.flag));
  card.innerHTML = `<div class="save-head"><b>${esc(s.name)}</b><small>ID ${String(s.trainerId).padStart(5, "0")} · ${s.hours}:${String(s.minutes).padStart(2, "0")} played</small></div>
    <div class="save-facts"><span>${badges.length} badge${badges.length === 1 ? "" : "s"}</span><span>${s.owned.length} caught · ${s.seen.length} seen</span>
      ${s.money !== null && s.money !== undefined ? `<span>₽${s.money.toLocaleString("en")}</span>` : ""}<span>at ${esc(mapName(s.map))}</span></div>
    ${s.party && s.party.length ? `<div class="save-party">${s.party.map(partyMonHtml).join("")}</div>` : ""}
    <div class="save-actions"><button type="button" data-save="go">Where am I?</button>${s.bag ? `<button type="button" data-save="view">Boxes &amp; bag</button>` : ""}<button type="button" data-save="forget">Forget</button></div>`;
  card.hidden = false;
}

function partyMonHtml(p) {
  if (p.egg) return `<span class="party-mon egg">Egg</span>`;
  return `<span class="party-mon${p.hp ? "" : " fainted"}" data-dex="${p.species}" title="${esc(monTip(p))}"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><small>${p.level}</small></span>`;
}

// The lead for Repel: the first party Pokémon that isn't an egg and hasn't fainted.
const saveLead = () => (state.save && state.save.party || []).find((p) => !p.egg && p.hp > 0);

// The player, standing where the game was saved.
function drawPlayer(w) {
  playerLayer.clearLayers();
  const s = state.save;
  if (!s || !w) return;
  const m = w.maps.find((mm) => mm.key === s.map);
  if (!m) return;
  // The game's own player sprite, facing the way you saved, with the name above; a pin if the
  // game has no sprite to show.
  const sprites = state.rom.player;
  const gfx = sprites && (s.gender === "female" && sprites[1] !== undefined ? sprites[1] : sprites[0]);
  const sprite = sprites ? `<img src="api/${state.rom.id}/npc/${gfx}/${s.facing || "down"}.png" alt="" onload="this.parentNode.style.setProperty('--h',this.naturalHeight)">` : "";
  L.marker(ll((m.x + s.x) * MT + MT / 2, (m.y + s.y + 1) * MT), {
    zIndexOffset: 1000,
    icon: L.divIcon({ className: `player-pin${sprites ? " npc has-sprite" : ""}`, html: `${sprite}<div class="pin"><span>${esc(s.name)}</span></div>`, iconSize: [0, 0] }),
  }).bindTooltip(`${esc(s.name)} saved here`, { direction: "top", offset: [0, -40] }).addTo(playerLayer);
}

$("#save-open").addEventListener("click", () => $("#save-file").click());
$("#save-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const buf = await file.arrayBuffer();
    const gb = state.rom.gb || state.rom.gbc; // the Game Boy games: their layout comes from the backend
    await useSave(gb ? parseSaveGb(buf, await api(`api/${state.rom.id}/savelayout`)) : parseSave(buf));
  } catch (err) {
    alert(err.message);
  }
});
$("#save-card").addEventListener("click", (e) => {
  const dx = e.target.closest("[data-dex]");
  if (dx) return openDex(+dx.dataset.dex);
  const b = e.target.closest("[data-save]");
  if (!b) return;
  if (b.dataset.save === "go") goToPlayer();
  else if (b.dataset.save === "view") openSaveView();
  else forgetSave();
});

// ---------- your save in the side panel: party, PC boxes and bag ----------
function monTip(p) {
  const d = state.dex.find((x) => x.species === p.species);
  const name = d ? d.name : `#${p.species}`;
  const nick = p.nickname && p.nickname.toLowerCase() !== name.toLowerCase() ? `${p.nickname} (${name})` : name;
  const moves = p.moves.map((mv) => (state.moveNames && state.moveNames[mv]) || "").filter(Boolean);
  const item = p.item && state.itemNames ? state.itemNames[p.item] : "";
  return `${nick}${p.shiny ? " ✦ shiny" : ""}, Lv ${levelOf(p) ?? "?"}${p.maxHp ? `, ${p.hp}/${p.maxHp} HP` : ""}${item ? `, holds ${item}` : ""}` +
    (state.rom.gb || state.rom.gbc
      ? `\nDVs ${p.ivs[0]}/${p.ivs[1]}/${p.ivs[2]}/${p.ivs[4]}/${p.ivs[3]} (HP/Atk/Def/Spc/Spe)`
      : `\nIVs ${p.ivs[0]}/${p.ivs[1]}/${p.ivs[2]}/${p.ivs[4]}/${p.ivs[5]}/${p.ivs[3]} (HP/Atk/Def/SpA/SpD/Spe)`) +
    (moves.length ? `\n${moves.join(", ")}` : "");
}

function saveViewHtml() {
  const s = state.save;
  const name = (sp) => (state.dex.find((x) => x.species === sp) || {}).name || `#${sp}`;
  const party = (s.party || []).map((p) => p.egg ? `<div class="sv-mon"><span class="party-mon egg">Egg</span><b>Egg</b></div>` : `
    <div class="sv-mon${p.hp ? "" : " fainted"}" data-dex="${p.species}" title="${esc(monTip(p))}">
      <img src="${iconUrl(p.species)}" alt="" width="32" height="32">
      <span><b>${esc(p.nickname || name(p.species))}${p.shiny ? ` <em class="shiny">✦</em>` : ""}</b><small>${esc(name(p.species))} · Lv ${p.level}${p.item && state.itemNames[p.item] ? ` · ${esc(state.itemNames[p.item])}` : ""}</small>
        <small>${p.moves.map((mv) => esc(state.moveNames[mv] || "")).join(" · ")}</small></span>
      <span class="sv-hp"><i style="width:${p.maxHp ? Math.round((p.hp / p.maxHp) * 100) : 0}%"></i><small>${p.hp}/${p.maxHp}</small></span>
    </div>`).join("");
  const boxes = (s.boxes || []).filter((b) => b.mons.length).map((b) => `
    <div class="sv-box"><div class="sv-box-head">${esc(b.name)} <small>${b.mons.length}/30</small></div><div class="sv-grid">${
      Array.from({ length: 30 }, (_, i) => {
        const p = b.mons.find((m) => m.slot === i);
        if (!p) return `<span class="sv-slot"></span>`;
        if (p.egg) return `<span class="sv-slot"><small>Egg</small></span>`;
        return `<span class="sv-slot${p.shiny ? " shiny" : ""}" data-dex="${p.species}" title="${esc(monTip(p))}"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><small>${levelOf(p) ?? ""}</small></span>`;
      }).join("")}</div></div>`).join("");
  const bag = Object.entries(s.bag || {}).map(([pocket, list]) => `
    <div class="sv-pocket"><div class="sv-box-head">${esc(pocket === "PC" ? "Items in the PC" : pocket)} <small>${list.length}</small></div>${
      list.map((it) => `<span class="sv-item"><img src="${itemIconUrl(it.id)}" alt="" width="24" height="24">${esc((state.itemNames && state.itemNames[it.id]) || `Item ${it.id}`)}${it.qty > 1 ? ` <small>×${it.qty}</small>` : ""}</span>`).join("")}</div>`).join("");
  return `<div class="dex-top"><b>${esc(s.name)}'s save</b><button type="button" class="dex-close" title="Close" aria-label="Close">×</button></div>
    <div class="dex-sec">Party</div>${party || `<div class="muted">No Pokémon with you.</div>`}
    ${boxes ? `<div class="dex-sec">PC boxes</div>${boxes}` : (s.boxes && s.boxes.length ? "" : `<div class="muted">This save has no PC box data.</div>`)}
    ${bag ? `<div class="dex-sec">Bag</div>${bag}` : ""}`;
}

function openSaveView() {
  if (!state.save) return;
  const panel = $("#dex");
  panel.innerHTML = saveViewHtml();
  panel.hidden = false;
  panel.scrollTop = 0;
}
