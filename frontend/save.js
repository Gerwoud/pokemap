// ---------- save files ----------
// A FireRed/LeafGreen .sav is read right here in the browser and never uploaded. We keep only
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
  trainerFlagsStart: 0x500, // a trainer's flag is set once you've beaten them
};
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

function parseMon(dv, o) {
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
  const g = block("G"), a = block("A"), m = block("M");
  const ivs = data.getUint32(m + 4, true);
  if ((ivs >> 30) & 1) return { egg: true, species: data.getUint16(g, true) };
  return {
    species: data.getUint16(g, true),
    item: data.getUint16(g + 2, true),
    nickname: saveText(dv, o + 8, 10),
    level: dv.getUint8(o + 84),
    hp: dv.getUint16(o + 86, true), maxHp: dv.getUint16(o + 88, true),
    moves: [0, 1, 2, 3].map((k) => data.getUint16(a + k * 2, true)).filter(Boolean),
    ivs: [0, 1, 2, 3, 4, 5].map((k) => (ivs >> (k * 5)) & 31), // HP Atk Def Spe SpA SpD
    shiny: (((otId >>> 16) ^ (otId & 0xffff) ^ (pid >>> 16) ^ (pid & 0xffff)) < 8),
  };
}

function parseSave(buf) {
  const dv = new DataView(buf);
  const slots = [];
  for (const base of [0, SAVE.sections * SAVE.sectionSize]) {
    if (base + SAVE.sections * SAVE.sectionSize > buf.byteLength) continue;
    const secs = {};
    let counter = 0;
    for (let i = 0; i < SAVE.sections; i++) {
      const o = base + i * SAVE.sectionSize;
      if (dv.getUint32(o + 0xff8, true) !== SAVE.signature) break;
      secs[dv.getUint16(o + 0xff4, true)] = o;
      counter = dv.getUint32(o + 0xffc, true);
    }
    if ([0, 1, 2, 3, 4].every((id) => id in secs)) slots.push({ secs, counter });
  }
  if (!slots.length) throw new Error("That doesn't look like a FireRed or LeafGreen save file.");
  slots.sort((a, b) => b.counter - a.counter); // the newer save of the two
  const { secs } = slots[0];
  const sb2 = new DataView(buf, secs[0], SAVE.sectionData);
  const sb1Bytes = new Uint8Array(4 * SAVE.sectionData);
  for (let i = 1; i <= 4; i++) sb1Bytes.set(new Uint8Array(buf, secs[i], SAVE.sectionData), (i - 1) * SAVE.sectionData);
  const sb1 = new DataView(sb1Bytes.buffer);

  const name = saveText(sb2, SAVE.name, 8);
  const party = [];
  const count = Math.min(6, sb1.getUint32(SAVE.partyCount, true));
  for (let i = 0; i < count; i++) {
    const mon = parseMon(sb1, SAVE.party + i * SAVE.monSize);
    if (mon) party.push(mon);
  }
  const money = (sb1.getUint32(SAVE.money, true) ^ sb2.getUint32(SAVE.securityKey, true)) >>> 0;
  const dexBits = (off) => {
    const out = [];
    for (let no = 1; no <= 386; no++) if (sb2.getUint8(off + ((no - 1) >> 3)) >> ((no - 1) & 7) & 1) out.push(no);
    return out;
  };
  return {
    name: name || "Player",
    party, money: money <= 999999 ? money : null,
    gender: sb2.getUint8(SAVE.gender) ? "female" : "male",
    trainerId: sb2.getUint16(SAVE.trainerId, true),
    hours: sb2.getUint16(SAVE.playHours, true), minutes: sb2.getUint8(SAVE.playMinutes),
    owned: dexBits(SAVE.dexOwned), seen: dexBits(SAVE.dexSeen),
    map: `${sb1.getInt8(SAVE.mapGroup)}.${sb1.getInt8(SAVE.mapNum)}`,
    x: sb1.getInt16(SAVE.posX, true), y: sb1.getInt16(SAVE.posY, true),
    flags: [...sb1Bytes.slice(SAVE.flags, SAVE.flags + SAVE.flagBytes)],
  };
}

const playerLayer = L.layerGroup().addTo(map);
const saveKey = () => `pokemap:save:${state.rom.game || state.rom.id}`;
function loadStoredSave() {
  try { state.save = JSON.parse(localStorage.getItem(saveKey()) || "null"); } catch { state.save = null; }
}
const saveFlag = (f) => !!(state.save && f !== undefined && f !== null && (state.save.flags[f >> 3] >> (f & 7)) & 1);
const trainerBeaten = (t) => !!state.save && [t, ...(t.variants || [])].some((v) => saveFlag(SAVE.trainerFlagsStart + v.trainerId));

async function useSave(save) {
  state.save = save;
  localStorage.setItem(saveKey(), JSON.stringify(save));
  // The save's Pokédex becomes the checklist.
  const bySpecies = new Map(state.dex.map((d) => [d.no, d.species]));
  localStorage.setItem(caughtKey(), JSON.stringify(save.owned.map((no) => bySpecies.get(no)).filter(Boolean)));
  renderSaveCard();
  await goToPlayer();
}

async function goToPlayer() {
  const s = state.save;
  if (!s) return;
  const w = state.rom.worlds.find((ww) => ww.maps.some((m) => m.key === s.map));
  if (!w) return;
  const d = await getWorld(w.id);
  const m = d.maps.find((mm) => mm.key === s.map);
  await openWorld(w.id, { x: m.x + s.x, y: m.y + s.y, zoom: 1 });
}

function forgetSave() {
  localStorage.removeItem(saveKey());
  state.save = null;
  renderSaveCard();
  if (state.world) drawOverlays(state.world);
}

function renderSaveCard() {
  const card = $("#save-card");
  const s = state.save;
  if (!s) { card.hidden = true; card.innerHTML = ""; return; }
  const badges = ((state.npcs && state.npcs.badges) || []).filter((b) => saveFlag(b.flag));
  card.innerHTML = `<div class="save-head"><b>${esc(s.name)}</b><small>ID ${String(s.trainerId).padStart(5, "0")} · ${s.hours}:${String(s.minutes).padStart(2, "0")} played</small></div>
    <div class="save-facts"><span>${badges.length} badge${badges.length === 1 ? "" : "s"}</span><span>${s.owned.length} caught · ${s.seen.length} seen</span>
      ${s.money !== null && s.money !== undefined ? `<span>₽${s.money.toLocaleString("en")}</span>` : ""}<span>at ${esc(mapName(s.map))}</span></div>
    ${s.party && s.party.length ? `<div class="save-party">${s.party.map(partyMonHtml).join("")}</div>` : ""}
    <div class="save-actions"><button type="button" data-save="go">Where am I?</button><button type="button" data-save="forget">Forget save</button></div>`;
  card.hidden = false;
}

function partyMonHtml(p) {
  if (p.egg) return `<span class="party-mon egg" title="An egg">🥚</span>`;
  const d = state.dex.find((x) => x.species === p.species);
  const name = d ? d.name : `#${p.species}`;
  const nick = p.nickname && p.nickname.toLowerCase() !== name.toLowerCase() ? `${p.nickname} (${name})` : name;
  const moves = p.moves.map((mv) => (state.moveNames && state.moveNames[mv]) || "").filter(Boolean);
  const tip = `${nick}${p.shiny ? " ✦ shiny" : ""}, Lv ${p.level}, ${p.hp}/${p.maxHp} HP` +
    `\nIVs ${p.ivs[0]}/${p.ivs[1]}/${p.ivs[2]}/${p.ivs[4]}/${p.ivs[5]}/${p.ivs[3]} (HP/Atk/Def/SpA/SpD/Spe)` +
    (moves.length ? `\n${moves.join(", ")}` : "");
  return `<span class="party-mon${p.hp ? "" : " fainted"}" data-dex="${p.species}" title="${esc(tip)}"><img src="${iconUrl(p.species)}" alt="" width="32" height="32"><small>${p.level}</small></span>`;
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
  L.marker(ll((m.x + s.x) * MT + MT / 2, (m.y + s.y + 1) * MT), {
    zIndexOffset: 1000,
    icon: L.divIcon({ className: "player-pin", html: `<div class="pin"><span>${esc(s.name)}</span></div>`, iconSize: [0, 0] }),
  }).bindTooltip(`${esc(s.name)} saved here`, { direction: "top", offset: [0, -34] }).addTo(playerLayer);
}

$("#save-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    await useSave(parseSave(await file.arrayBuffer()));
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
  else forgetSave();
});
