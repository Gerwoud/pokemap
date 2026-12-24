"use strict";
// Study 3: what's a level worth next to IVs, natures, EVs and badges?
//
// The starter alone against every main battle (as in the starter study), with one thing changed
// at a time, and the lowest level at which it wins 70% of 400 battles. Every variant plays the
// same seeded battles, so the differences between them aren't drowned in luck.
//
// Run:  node research/studies/worth.js [variant ...]  ->  research/results/worth.csv

const fs = require("fs");
const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");

const WINS = 0.7, N = 400;
const ATK = 1, DEF = 2, SPE = 3, SPA = 4, SPD = 5;
// Gen 3 natures: number = 5 x (raised stat) + (lowered stat), stats in the order Atk Def Spe SpA SpD.
const NATURE_STATS = [ATK, DEF, SPE, SPA, SPD];
const nature = (up, down) => NATURE_STATS.indexOf(up) * 5 + NATURE_STATS.indexOf(down);

const VARIANTS = {
  base: () => ({}),
  iv0: () => ({ ivs: Array(6).fill(0) }),
  iv31: () => ({ ivs: Array(6).fill(31) }),
  best_nature: (main, other) => ({ nature: nature(main, other) }),
  worst_nature: (main, other) => ({ nature: nature(other, main) }),
  // In Gen 3 a move's type makes it physical or special, so the starters attack with both:
  // lowering Defense instead of the other attacking stat (Mild, for Sp. Atk) keeps all their moves.
  mixed_nature: (main) => ({ nature: nature(main, DEF) }),
  evs_trained: () => ({ evs: Array(6).fill(85) }),
  evs_max: (main) => ({ evs: [0, 1, 2, 3, 4, 5].map((s) => (s === main || s === SPE ? 252 : 0)) }),
  no_badges: () => ({}),
  all_out: (main) => ({ ivs: Array(6).fill(31), nature: nature(main, DEF), evs: [0, 1, 2, 3, 4, 5].map((s) => (s === main || s === SPE ? 252 : 0)) }),
};

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  const start = { ...g.newMon(byName(task.starter), 5), name: "" };
  // Its attacking stat: the higher base stat of what it is by the middle of the search
  const mid = g.growTeam([start], 50, foes, st)[0], base = data.species[mid.species].stats;
  const main = base[SPA] > base[ATK] ? SPA : ATK, other = main === SPA ? ATK : SPA;
  const me = [{ ...start, ...VARIANTS[task.variant](main, other) }];
  const badges = task.variant === "no_badges" ? 0 : b.badges; // HMs still as by then: only the stat boosts go
  const wins = (level) => { const r = g.BT.winRate(data, g.growTeam(me, level, foes, st), data.trainers[b.id], { n: N, badges }); return r.wins / r.n >= WINS; };
  let need = null;
  if (wins(100)) {
    let lo = 5, hi = 100;
    while (lo < hi) { const m = (lo + hi) >> 1; if (wins(m)) hi = m; else lo = m + 1; }
    need = hi;
  }
  return { starter: task.starter, battle: task.battle, title: b.title, badges: b.badges, boss_level: b.level, variant: task.variant,
    attack_stat: main === SPA ? "Sp. Atk" : "Attack", need_level: need };
}

async function main() {
  const { pool } = require("../lib/pool.js"); // here, not at the top: the workers load this file too
  const { load } = require("../lib/engine.js");
  const { g } = load();
  // `node worth.js mixed_nature all_out` reruns only those variants, keeping the rest of worth.csv
  const only = process.argv.slice(2), tasks = [];
  for (const starter of g.starters()) {
    g.mainBattles().forEach((b, i) => {
      for (const variant of Object.keys(VARIANTS)) {
        if ((variant === "no_badges" && b.badges === 0) || (only.length && !only.includes(variant))) continue;
        tasks.push({ starter, battle: i + 1, variant });
      }
    });
  }
  const rows = await pool(__filename, tasks, { label: "worth" });
  const file = path.join(RESULTS, "worth.csv");
  const kept = only.length && fs.existsSync(file) ? readCsv(file).filter((r) => !only.includes(r.variant)) : [];
  writeCsv("worth.csv", [...kept, ...rows]);
}

module.exports = { work, VARIANTS };
if (require.main === module) main();
