"use strict";
// Checks the Rust engine (engine-rs) against the JavaScript one, battle by battle: random teams against
// the game's real trainers (their parties, items and AI), the same seed in both, and the result, the
// number of turns and every Pokémon's HP at the end compared.
//
// Run:  (cd engine-rs && cargo build --release && cp target/release/libpokesim.so pokesim.node)
//       [GAME=emerald] node research/validation/rust.js [battles=5000] [seed=1]

const path = require("path");
const { load } = require("../lib/engine.js");
const sim = require(path.join(__dirname, "../../engine-rs/pokesim.node"));

const N = +(process.argv[2] || 5000), SEED = +(process.argv[3] || 1);
const { g } = load();
const data = g.sim.data, BT = g.BT;
const h = sim.load(JSON.stringify(data));

let s = SEED >>> 0;
const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const int = (lo, hi) => lo + Math.floor(rnd() * (hi - lo + 1));

const species = Object.keys(data.species).map(Number).filter((k) => data.species[k].stats && data.species[k].stats.some((x) => x));
const trainers = Object.keys(data.trainers).filter((k) => data.trainers[k].mons && data.trainers[k].mons.length);
const ITEMS = [0, 0, 0, 0, 139, 142, 141, 200, 183, 186, 187, 196, 198, 133, 134, 168, 180, 219];
function mon(level) {
  const sp = pick(species), d = data.species[sp];
  const pool = [...new Set([...d.learn.map(([, id]) => id), ...(d.other || [])])].filter((id) => data.moves[id]);
  const moves = [];
  for (let k = 0; k < 4 && pool.length; k++) moves.push(pool.splice(Math.floor(rnd() * pool.length), 1)[0]);
  return { species: sp, level, moves, ivs: Array.from({ length: 6 }, () => int(0, 31)), nature: int(0, 24),
    ability: d.abilities.length ? pick(d.abilities) : 0, item: rnd() < 0.3 ? pick(ITEMS) : 0 };
}

let same = 0, tried = 0;
const bad = [];
const t0 = Date.now();
for (let k = 0; k < N; k++) {
  const tr = data.trainers[pick(trainers)];
  const top = Math.max(...tr.mons.map((m) => m.level));
  const mine = Array.from({ length: int(1, 3) }, () => mon(Math.max(2, Math.min(100, top + int(-8, 8)))));
  const seed = int(1, 2 ** 31), badges = int(0, 8);
  const b = new BT.Battle(data, [mine, tr.mons], { seed, badges, ai: tr.ai, items: tr.items });
  const r = b.run();
  const js = { win: r.win, turns: r.turns, hp: b.sides.map((x) => x.mons.map((m) => m.hp)) };
  const rs = JSON.parse(sim.battle(h, JSON.stringify(mine), JSON.stringify(tr), seed, badges));
  tried++;
  const key = (x) => JSON.stringify([x.win, x.turns, x.hp]);
  if (key(js) === key(rs)) same++;
  else if (bad.length < 20) bad.push({ k, seed, badges, trainer: tr.name, js, rs, mine });
}
console.log(`${same} of ${tried} battles identical (${(100 * same / tried).toFixed(2)}%) in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
for (const x of bad.slice(0, 5)) console.log(JSON.stringify({ k: x.k, seed: x.seed, badges: x.badges, trainer: x.trainer, js: x.js, rs: x.rs }));
if (bad.length) require("fs").writeFileSync(path.join(__dirname, "rust_mismatches.json"), JSON.stringify(bad, null, 1));
