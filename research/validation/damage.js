"use strict";
// Damage validation: the battle engine against Smogon's damage calculator (@smogon/calc, pinned in
// package.json), Generation 3, on random hits. Both give the 16 damage rolls (85..100%) of one hit;
// we count the hits where all 16 agree.
//
// A hit: random attacker and defender (any species both know), level 1..100, random IVs, EVs and
// nature, one of each side's abilities, and an attacking move the attacker can learn. No items,
// weather, stat stages, status or critical hits. Moves whose damage depends on more than that are left
// out and listed in the output (see SKIP).
//
// Run:  (cd research/validation && npm ci) && node research/validation/damage.js [hits=20000] [seed=1]
//       -> research/validation/damage_results.json, damage_mismatches.csv

const fs = require("fs");
const path = require("path");
const calc = require("@smogon/calc");
const { load } = require("../lib/engine.js");

const HITS = +(process.argv[2] || 20000), SEED = +(process.argv[3] || 1);
const { g } = load();
const data = g.sim.data, BT = g.BT, gen = calc.Generations.get(3);

// Moves whose power or damage depends on things a single hit here doesn't fix
const SKIP = new Set(["Return", "Frustration", "Flail", "Reversal", "Magnitude", "Hidden Power", "Low Kick", "Present", "Spit Up",
  "Beat Up", "Pursuit", "Revenge", "SmellingSalt", "Smellingsalt", "Facade", "Weather Ball", "Eruption", "Water Spout", "Rollout",
  "Fury Cutter", "Rage", "Bide", "Counter", "Mirror Coat", "Endeavor", "Psywave", "Future Sight", "Doom Desire", "Uproar",
  "Struggle", "Triple Kick", "Spite"]);
const RENAME = { "Faint Attack": "Feint Attack", "Hi Jump Kick": "High Jump Kick", "Vicegrip": "Vise Grip", "Smellingsalt": "Smelling Salts" };
const norm = (s) => s.toLowerCase().replace(/[^a-z0-9]/g, "");
const lookup = (names) => { const m = new Map(); for (const n of names) m.set(norm(n), n); return m; };
const calcSpecies = lookup([...gen.species].map((s) => s.name));
const calcMoves = lookup([...gen.moves].map((m) => m.name));
const calcAbilities = lookup([...gen.abilities].map((a) => a.name));
const speciesName = (n) => calcSpecies.get(norm(n.replace("♂", "-M").replace("♀", "-F")));
const moveName = (n) => calcMoves.get(norm(RENAME[n] || n));
const abilityName = (n) => calcAbilities.get(norm(n));

let s = SEED >>> 0;
const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const int = (lo, hi) => lo + Math.floor(rnd() * (hi - lo + 1));

const species = Object.keys(data.species).map(Number).filter((k) => speciesName(data.species[k].name));
const STATS = ["hp", "atk", "def", "spe", "spa", "spd"]; // the engine's order
function side() {
  const sp = pick(species), level = int(1, 100), ivs = STATS.map(() => int(0, 31));
  let left = 510; const evs = STATS.map(() => { const e = Math.min(left, int(0, 63) * 4); left -= e; return e; });
  const nature = int(0, 24), ability = pick(data.species[sp].abilities.length ? data.species[sp].abilities : [0]);
  return { sp, level, ivs, evs, nature, ability };
}
const toCalc = (x) => new calc.Pokemon(gen, speciesName(data.species[x.sp].name), {
  level: x.level, nature: BT.NATURES[x.nature], ability: x.ability ? abilityName(data.abilities[x.ability]) : undefined,
  ivs: Object.fromEntries(STATS.map((k, i) => [k, x.ivs[i]])), evs: Object.fromEntries(STATS.map((k, i) => [k, x.evs[i]])),
});
const toEngine = (x) => BT.makeMon(data, { species: x.sp, level: x.level, ivs: x.ivs, evs: x.evs, nature: x.nature, ability: x.ability, item: 0, moves: [] });

let tried = 0, same = 0, offByOne = 0, skipped = 0;
const mismatches = [], byMove = {}, byAbility = {};
while (tried < HITS) {
  const A = side(), D = side();
  const learn = [...new Set([...data.species[A.sp].learn.map(([, id]) => id), ...data.species[A.sp].other])];
  const id = pick(learn), mv = data.moves[id];
  if (!mv || mv.power <= 1 || SKIP.has(mv.name) || !moveName(mv.name)) { skipped++; continue; }
  const a = toEngine(A), d = toEngine(D), st = {};
  const range = BT.damageRange(data, id, a, d, st);
  const base = BT.baseDamage(data, id, a, d, st, false);
  if (range.max !== BT.roll(base, 100) && range.max !== 0) { skipped++; continue; } // multi-hit: compared per hit elsewhere
  let ours = range.max === 0 ? Array(16).fill(0) : Array.from({ length: 16 }, (_, k) => BT.roll(base, 85 + k));
  let theirs;
  try {
    const r = calc.calculate(gen, toCalc(A), toCalc(D), new calc.Move(gen, moveName(mv.name)));
    theirs = Array.isArray(r.damage) ? r.damage.flat() : Array(16).fill(r.damage);
    if (theirs.length !== 16) { skipped++; continue; }
  } catch (e) { skipped++; continue; }
  tried++;
  if (ours.every((v, k) => v === theirs[k])) { same++; continue; }
  const diff = Math.max(...ours.map((v, k) => Math.abs(v - theirs[k])));
  if (diff <= 1) offByOne++;
  byMove[mv.name] = (byMove[mv.name] || 0) + 1;
  const ab = `${data.abilities[A.ability] || "-"} > ${data.abilities[D.ability] || "-"}`;
  byAbility[ab] = (byAbility[ab] || 0) + 1;
  if (mismatches.length < 2000) {
    mismatches.push({ attacker: data.species[A.sp].name, level: A.level, defender: data.species[D.sp].name, dlevel: D.level, move: mv.name,
      atk_ability: data.abilities[A.ability] || "", def_ability: data.abilities[D.ability] || "", ours_min: ours[0], ours_max: ours[15], calc_min: theirs[0], calc_max: theirs[15], max_diff: diff });
  }
}
const top = (o) => Object.entries(o).sort((x, y) => y[1] - x[1]).slice(0, 15);
const result = { calc_version: require("@smogon/calc/package.json").version, seed: SEED, hits: tried, identical: same, share_identical: same / tried,
  off_by_at_most_one: offByOne, skipped_draws: skipped, skipped_moves: [...SKIP].sort(), mismatches_by_move: top(byMove), mismatches_by_ability: top(byAbility) };
fs.writeFileSync(path.join(__dirname, "damage_results.json"), JSON.stringify(result, null, 1));
const keys = Object.keys(mismatches[0] || { none: "" });
fs.writeFileSync(path.join(__dirname, "damage_mismatches.csv"), [keys.join(","), ...mismatches.map((m) => keys.map((k) => m[k]).join(","))].join("\n") + "\n");
console.log(`${same} of ${tried} hits identical in all 16 rolls (${(100 * same / tried).toFixed(2)}%); ${offByOne} more differ by at most 1 HP`);
console.log("most mismatches:", top(byMove).slice(0, 8).map(([k, v]) => `${k} ${v}`).join(", "));
console.log("by ability:", top(byAbility).slice(0, 6).map(([k, v]) => `${k} ${v}`).join(", "));
