// ---------- Game Boy save files (Red, Blue, Yellow; Gold, Silver, Crystal) ----------
// Read here in the browser like the GBA ones, never uploaded. Where each thing is comes from the
// backend (/api/{rom}/savelayout, from pret's save RAM layout); this turns the bytes into the same
// shape parseSave gives: name, position, flags, Pokédex, party, money, bag, the current box.
"use strict";

const GB_CHARS = (() => {
  const c = { 0x7f: " ", 0xe3: "-", 0xe6: "?", 0xe7: "!", 0xe8: ".", 0xef: "♂", 0xf5: "♀", 0xf4: ",", 0xf3: "/" };
  for (let i = 0; i < 26; i++) { c[0x80 + i] = String.fromCharCode(65 + i); c[0xa0 + i] = String.fromCharCode(97 + i); }
  for (let i = 0; i < 10; i++) c[0xf6 + i] = String(i);
  return c;
})();
const gbText = (u8, off, len = 11) => {
  let out = "";
  for (let i = 0; i < len; i++) {
    const b = u8[off + i];
    if (b === 0x50) break; // the end of a name
    out += GB_CHARS[b] ?? "";
  }
  return out.trim();
};
const be16 = (u8, o) => (u8[o] << 8) | u8[o + 1];
const be24 = (u8, o) => (u8[o] << 16) | (u8[o + 1] << 8) | u8[o + 2];
const bcd = (u8, o, n) => { let v = 0; for (let i = 0; i < n; i++) v = v * 100 + (u8[o + i] >> 4) * 10 + (u8[o + i] & 15); return v; };
const bitsSet = (u8, o, n) => { const out = []; for (let i = 1; i <= n; i++) if ((u8[o + ((i - 1) >> 3)] >> ((i - 1) & 7)) & 1) out.push(i); return out; };
const GB_FACING = { 0: "down", 4: "up", 8: "left", 12: "right" }; // how both generations keep the way you face
const popcount = (b) => { let n = 0; for (; b; b >>= 1) n += b & 1; return n; };

// DVs (two bytes: Attack/Defense, Speed/Special) as the page's six IVs: HP, Atk, Def, Spe, SpA, SpD.
function gbDvs(a, b) {
  const atk = a >> 4, def = a & 15, spe = b >> 4, spc = b & 15;
  const hp = ((atk & 1) << 3) | ((def & 1) << 2) | ((spe & 1) << 1) | (spc & 1);
  return { ivs: [hp, atk, def, spe, spc, spc], shiny: def === 10 && spe === 10 && spc === 10 && [2, 3, 6, 7, 10, 11, 14, 15].includes(atk) };
}

// A Pokémon in the party or a box. Gen 1: 44 bytes in the party (33 in a box), species in the games'
// own order; Gen 2: 48 (32), species by Pokédex number.
function gbMon(u8, o, gen, inBox, L) {
  if (gen === 1) {
    const species = L.species[u8[o]] || 0;
    if (!species) return null;
    const dv = gbDvs(u8[o + 27], u8[o + 28]);
    const mon = { species, item: 0, exp: be24(u8, o + 14), moves: [8, 9, 10, 11].map((k) => u8[o + k]).filter(Boolean),
      ivs: dv.ivs, evs: [], shiny: false, level: u8[o + 3], hp: be16(u8, o + 1) };
    if (!inBox) Object.assign(mon, { level: u8[o + 33], maxHp: be16(u8, o + 34) });
    return mon;
  }
  const species = u8[o];
  if (!species || species > 251) return null;
  const dv = gbDvs(u8[o + 21], u8[o + 22]);
  const mon = { species, item: u8[o + 1], exp: be24(u8, o + 8), moves: [2, 3, 4, 5].map((k) => u8[o + k]).filter(Boolean),
    ivs: dv.ivs, evs: [], shiny: dv.shiny, happiness: u8[o + 27], level: u8[o + 31] };
  if (!inBox) Object.assign(mon, { hp: be16(u8, o + 34), maxHp: be16(u8, o + 36) });
  return mon;
}

// A list of (item, count) pairs ended by 0xFF, after its count byte; or ids alone (Gen 2's key items).
function gbItems(u8, countAt, listAt, pairs = true) {
  const out = [], n = Math.min(u8[countAt], 64);
  for (let i = 0; i < n; i++) {
    const id = pairs ? u8[listAt + 2 * i] : u8[listAt + i];
    if (id === 0xff) break;
    out.push({ id, qty: pairs ? u8[listAt + 2 * i + 1] : 1 });
  }
  return out;
}

function parseSaveGb(buf, L) {
  const u8 = new Uint8Array(buf), O = L.offsets, gen = L.format === "gb1" ? 1 : 2;
  if (u8.length < 0x8000) throw new Error("That's not a Game Boy save file: it should be 32 KiB.");
  // the checksum over the game data: Gen 1 one byte (the sum, inverted), Gen 2 two (the sum, little end first)
  let sum = 0;
  for (let i = O.GameData; i < O.GameDataEnd; i++) sum += u8[i];
  const ok = gen === 1 ? ((~sum) & 0xff) === u8[O.Checksum] : (sum & 0xffff) === (u8[O.Checksum] | (u8[O.Checksum + 1] << 8));
  if (!ok) throw new Error(`That doesn't look like a ${state.rom.game} save file (its checksum doesn't match).`);

  const party = [];
  const count = Math.min(6, u8[O.PartyCount]);
  const monSize = gen === 1 ? 44 : 48, nicks = gen === 1 ? O.PartyMonNicks : O.PartyMonNicknames;
  for (let i = 0; i < count; i++) {
    const mon = gbMon(u8, O.PartyMons + i * monSize, gen, false, L);
    if (mon) party.push({ ...mon, nickname: gbText(u8, nicks + i * 11) });
  }
  const box = [];
  const boxSize = gen === 1 ? 33 : 32, boxCount = Math.min(20, u8[O.BoxCount]);
  const boxNicks = gen === 1 ? O.BoxMonNicks : O.BoxMonNicknames;
  for (let i = 0; i < boxCount; i++) {
    const mon = gbMon(u8, O.BoxMons + i * boxSize, gen, true, L);
    if (mon) box.push({ slot: i, ...mon, nickname: gbText(u8, boxNicks + i * 11) });
  }
  const bag = {};
  if (gen === 1) {
    bag.Items = gbItems(u8, O.NumBagItems, O.BagItems);
    bag.PC = gbItems(u8, O.NumBoxItems, O.BoxItems);
  } else {
    bag.Items = gbItems(u8, O.NumItems, O.Items);
    bag["Key items"] = gbItems(u8, O.NumKeyItems, O.KeyItems, false);
    bag["Poké Balls"] = gbItems(u8, O.NumBalls, O.Balls);
    bag["TMs & HMs"] = L.tmItems.map((id, k) => ({ id, qty: u8[O.TMsHMs + k] })).filter((it) => it.id && it.qty);
    bag.PC = gbItems(u8, O.NumPCItems, O.PCItems);
  }
  for (const k of Object.keys(bag)) if (!bag[k].length) delete bag[k];
  // the flags, laid end to end as the backend numbers them
  const flags = [];
  for (const [off, n] of L.flagBlocks) for (let i = 0; i < n; i++) flags.push(u8[off + i]);
  const dexCount = gen === 1 ? 151 : 251;
  return {
    name: gbText(u8, O.PlayerName, 8) || "Player",
    party, money: gen === 1 ? bcd(u8, O.PlayerMoney, 3) : be24(u8, O.Money), bag,
    boxes: box.length ? [{ name: "Current box", mons: box }] : [],
    gender: O.PlayerGender !== undefined && u8[O.PlayerGender] & 1 ? "female" : "male", // Crystal only
    facing: GB_FACING[u8[gen === 1 ? O.PlayerFacing : O.PlayerDirection] & 12] || "down", trainerId: be16(u8, O.PlayerID),
    hours: gen === 1 ? u8[O.PlayTimeHours] : be16(u8, O.GameTimeHours),
    minutes: u8[gen === 1 ? O.PlayTimeMinutes : O.GameTimeMinutes],
    owned: bitsSet(u8, gen === 1 ? O.PokedexOwned : O.PokedexCaught, dexCount), seen: bitsSet(u8, O.PokedexSeen, dexCount),
    badges: gen === 1 ? popcount(u8[O.ObtainedBadges]) : popcount(u8[O.JohtoBadges]) + popcount(u8[O.KantoBadges]),
    map: gen === 1 ? String(u8[O.CurMap]) : `${u8[O.MapGroup]}.${u8[O.MapNumber]}`,
    x: u8[O.XCoord], y: u8[O.YCoord],
    flags,
  };
}
