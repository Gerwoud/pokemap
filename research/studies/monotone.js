"use strict";
// Checks the level search: for a random sample of pairings from tiers.csv, every level from the
// search's lower bound up to ten above the level the bisection found, with the same battles.
// Did the bisection miss a lower level that also wins? Does the win rate cross the threshold more than once?
//
// Run:  node research/studies/monotone.js [n=240]  ->  research/results/monotone.csv

const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");
const { SEED, WINS } = require("../lib/config.js");
const { families, CONTROL } = require("./tiers.js");

const N = 150, BELOW = 15;

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  const f = families(g).find((x) => x.name === task.family);
  const team = [{ ...g.newMon(byName(task.starter), 5), name: "" }, { ...g.trained(f.spot, f.spot.level, foes, st), name: "" }];
  const floor = Math.max(5, b.level - BELOW, f.spot.level), top = Math.min(task.solo, task.bisect + 10);
  let scan = null, crossings = 0, prev = null;
  for (let L = floor; L <= top; L++) {
    const r = g.BT.winRate(data, g.growTeam(team, L, foes, st), data.trainers[b.id], { n: N, badges: b.badges, seed: SEED });
    const ok = r.wins / r.n >= WINS;
    if (ok && scan === null) scan = L;
    if (prev !== null && ok !== prev) crossings++;
    prev = ok;
  }
  return { ...task, scan_need: scan, crossings };
}

async function main() {
  const { pool } = require("../lib/pool.js");
  const n = +(process.argv[2] || 240);
  const rows = readCsv(path.join(RESULTS, "tiers.csv")).filter((r) => r.family !== CONTROL && r.pair_need !== "" && r.solo_need !== "");
  // a fixed, reproducible sample
  let s = 12345; const rnd = () => ((s = (s * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
  const pick = [...rows].sort(() => rnd() - 0.5).slice(0, n);
  const tasks = pick.map((r) => ({ starter: r.starter, family: r.family, battle: +r.battle, solo: +r.solo_need, bisect: +r.pair_need, bisect_need: +r.pair_need }));
  writeCsv("monotone.csv", await pool(__filename, tasks, { label: "monotone" }));
}

module.exports = { work };
if (require.main === module) main();
