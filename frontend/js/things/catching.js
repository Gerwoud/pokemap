// Catch odds: the chance to catch a wild Pokémon with one ball, the way the games work it out:
// Gen 3 as in pokeemerald's Cmd_handleballthrow (FireRed and LeafGreen are the same), Gold and
// Silver as in pokegold's PokeBallEffect, Red, Blue and Yellow as in pokered's ItemUseBall. Off until you pick a ball above the encounter table;
// then each Pokémon shows its odds and the balls you'd need on average.
"use strict";

const CATCH_KEY = "pokemap:catch";
// Ball multiplier ×10, as the game has it. Net, Nest and Repeat depend on the target.
const BALLS = {
  poke: { name: "Poké Ball", x: () => 10 },
  great: { name: "Great Ball", x: () => 15 },
  ultra: { name: "Ultra Ball", x: () => 20 },
  net: { name: "Net Ball", x: (d) => (d.types.includes("Water") || d.types.includes("Bug") ? 30 : 10) },
  nest: { name: "Nest Ball", x: (d, level) => (level < 40 ? Math.max(10, 40 - level) : 10) },
  repeat: { name: "Repeat Ball", x: (d, level, caught) => (caught ? 30 : 10) },
};
const GEN2_BALLS = ["poke", "great", "ultra"]; // the Apricorn balls depend on too much to show here
const gen2 = () => !!state.rom?.gbc || !!state.rom?.gb; // the Game Boy games: Poké, Great and Ultra Ball
const CATCH_HP = { full: "full HP", half: "half HP", one: "1 HP" };
const CATCH_STATUS = { none: "no status", sleep: "asleep or frozen", par: "paralyzed, poisoned or burned" };

function catchSettings() {
  try {
    const s = JSON.parse(localStorage.getItem(CATCH_KEY) || "{}");
    const ok = BALLS[s.ball] && (!gen2() || GEN2_BALLS.includes(s.ball));
    return { ball: ok ? s.ball : "", hp: CATCH_HP[s.hp] ? s.hp : "full", status: CATCH_STATUS[s.status] ? s.status : "none" };
  } catch {
    return { ball: "", hp: "full", status: "none" };
  }
}

// One ball at one level: 0..1.
function catchChance(d, level, settings, caught) {
  if (state.rom?.gb) return catchChance1(d, level, settings);
  return gen2() ? catchChance2(d, level, settings) : catchChance3(d, level, settings, caught);
}

// Red, Blue and Yellow: a first random byte (0-255, at most 200 for a Great Ball, 150 for an Ultra
// Ball) catches it outright below the status bonus (25 asleep or frozen, 12 for the others); above
// the catch rate it fails; else a second byte must not exceed W = maxHP·255/(8 or 12) / (HP/4),
// worked out in bytes as the game does.
function catchChance1(d, level, { ball, hp, status }) {
  const maxHp = Math.floor(((d.hp + 8) * 2 * level) / 100) + level + 10; // average DVs, no stat experience
  const now = hp === "full" ? maxHp : hp === "half" ? Math.max(1, Math.floor(maxHp / 2)) : 1;
  const top = ball === "poke" ? 255 : ball === "great" ? 200 : 150;
  const bonus = status === "sleep" ? 25 : status === "par" ? 12 : 0;
  const quarter = (now >> 2) & 255 || 1;
  const w = Math.floor(Math.floor((maxHp * 255) / (ball === "great" ? 8 : 12)) / quarter);
  let caught = 0;
  for (let r1 = 0; r1 <= top; r1++) {
    if (r1 < bonus) { caught += 1; continue; }
    if (r1 - bonus > d.catchRate) continue;
    caught += w > 255 ? 1 : (w + 1) / 256;
  }
  return caught / (top + 1);
}

// Gold and Silver, bugs included: burn, poison and paralysis add nothing (the game meant +5), and
// big HP is worked out in quarters, in bytes.
function catchChance2(d, level, { ball, hp, status }) {
  const maxHp = Math.floor(((d.hp + 8) * 2 * level) / 100) + level + 10; // average DVs, no stat experience
  const now = hp === "full" ? maxHp : hp === "half" ? Math.max(1, Math.floor(maxHp / 2)) : 1;
  let rate = d.catchRate;
  if (ball === "great") rate = Math.min(255, rate + (rate >> 1));
  if (ball === "ultra") rate = Math.min(255, rate * 2);
  let three = 3 * maxHp, two = 2 * now;
  if (three > 255) { three = (three >> 2) & 255; two = Math.max(1, (two >> 2) & 255); }
  if (!three) return 0;
  let x = Math.max(1, Math.floor((rate * ((three - two) & 255)) / three));
  if (status === "sleep") x = Math.min(255, x + 10);
  return (x + 1) / 256; // caught when a random byte is at most x
}

function catchChance3(d, level, { ball, hp, status }, caught) {
  const maxHp = Math.floor(((2 * (d.hp ?? d.stats.HP) + 15) * level) / 100) + level + 10; // average IVs, no EVs
  const now = hp === "full" ? maxHp : hp === "half" ? Math.max(1, Math.floor(maxHp / 2)) : 1;
  let odds = Math.floor((Math.floor((d.catchRate * BALLS[ball].x(d, level, caught)) / 10) * (maxHp * 3 - now * 2)) / (3 * maxHp));
  if (status === "sleep") odds *= 2;
  else if (status === "par") odds = Math.floor((odds * 15) / 10);
  if (odds > 254) return 1;
  if (odds <= 0) return 0;
  // Four shake checks, each a 16-bit random number below this
  const shake = Math.floor(1048560 / Math.floor(Math.sqrt(Math.floor(Math.sqrt(Math.floor(16711680 / odds))))));
  return Math.min(1, shake / 65536) ** 4;
}

// Averaged over the levels it can have here (each equally likely within a slot).
function catchFor(m, settings, caught) {
  const d = state.dex.find((x) => x.species === m.species);
  if (!d || d.catchRate === undefined) return null;
  const slots = m.slots || [[m.min, m.max, m.chance]];
  let sum = 0, weight = 0;
  for (const [lo, hi, pct] of slots) {
    for (let level = lo; level <= hi; level++) { sum += (pct / (hi - lo + 1)) * catchChance(d, level, settings, caught); weight += pct / (hi - lo + 1); }
  }
  return weight ? sum / weight : null;
}

// The DS games work it out another way, which isn't here.
const hasCatchOdds = () => state.dex.length > 0 && !state.rom.ds;

function catchControlHtml() {
  if (!hasCatchOdds()) return "";
  const s = catchSettings();
  const balls = gen2() ? Object.fromEntries(GEN2_BALLS.map((k) => [k, BALLS[k]])) : BALLS;
  const options = (all, now) => Object.entries(all).map(([k, v]) => `<option value="${k}"${k === now ? " selected" : ""}>${esc(typeof v === "string" ? v : v.name)}</option>`).join("");
  return `<div class="repel catch-ctl"><label title="The chance to catch each Pokémon with one ball">Catch odds
    <select id="catch-ball"><option value="">pick a ball…</option>${options(balls, s.ball)}</select></label>
    ${s.ball ? `<select id="catch-hp" aria-label="Its HP">${options(CATCH_HP, s.hp)}</select>
    <select id="catch-status" aria-label="Its status">${options(CATCH_STATUS, s.status)}</select>` : ""}</div>`;
}

// The small line under a Pokémon's name, or "" when catch odds are off.
function catchLine(m, caught) {
  const s = catchSettings();
  if (!s.ball || !hasCatchOdds()) return "";
  const p = catchFor(m, s, caught);
  if (p === null) return "";
  const pct = p >= 0.995 ? "100" : p < 0.001 ? "<0.1" : (100 * p).toFixed(p < 0.1 ? 1 : 0);
  const balls = p >= 0.995 ? "1 ball" : p > 0 ? `~${Math.ceil(1 / p)} balls` : "";
  return `<small class="catch-odds" title="Catch odds with one ${esc(BALLS[s.ball].name)} at ${esc(CATCH_HP[s.hp])}, ${esc(CATCH_STATUS[s.status])}; balls needed on average">${pct}% · ${balls}</small>`;
}

function setCatch(change) {
  try { localStorage.setItem(CATCH_KEY, JSON.stringify({ ...catchSettings(), ...change })); } catch {}
  if (state.selected) selectMap(state.selected);
}
document.addEventListener("change", (e) => {
  if (e.target.id === "catch-ball") setCatch({ ball: e.target.value });
  if (e.target.id === "catch-hp") setCatch({ hp: e.target.value });
  if (e.target.id === "catch-status") setCatch({ status: e.target.value });
});
