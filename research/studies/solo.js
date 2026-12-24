"use strict";
// Study 4: who can beat the game alone?
//
// Every family you can catch (study 1's list) and the three starters, each on its own against every
// main battle from the first one where you can have it: the lowest level at which it wins 70% of 250
// battles, trained to that level (evolving, level-up moves and the HMs you'd have; no TMs).
//
// Run:  node research/studies/solo.js [family ...]  ->  research/results/solo.csv

const fs = require("fs");
const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");
const { families } = require("./tiers.js");

const WINS = 0.7, N = 250;

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const me = [{ ...g.newMon(task.species, task.level), name: "" }];
  const at = (level) => g.growTeam(me, level, foes, st);
  const wins = (level) => { const r = g.BT.winRate(data, at(level), data.trainers[b.id], { n: N, badges: b.badges }); return r.wins / r.n >= WINS; };
  let need = null, lo = Math.max(5, task.level), hi = 100;
  if (wins(hi)) {
    // Most Pokémon win somewhere near the boss's level: look there first, then halve.
    const guess = Math.min(hi, Math.max(lo, b.level + 5));
    if (wins(guess)) hi = guess; else lo = guess + 1;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (wins(mid)) hi = mid; else lo = mid + 1; }
    need = hi;
  }
  const grown = at(need ?? 100)[0];
  return {
    family: data.species[task.key].name, caught: data.species[task.species].name, starter_pick: task.starter, from_badges: task.badges,
    battle: task.battle, title: b.title, badges: b.badges, boss_level: b.level, need_level: need, over_boss: need === null ? null : need - b.level,
    became: data.species[grown.species].name, moves: grown.moves.map((id) => data.moves[id].name).join(" / "),
  };
}

async function main() {
  const { pool } = require("../lib/pool.js"); // here, not at the top: the workers load this file too
  const { load } = require("../lib/engine.js");
  const { g } = load();
  const data = g.sim.data, main = g.mainBattles();
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  // The rival's team follows your starter; for the others, take the first starter's rival.
  const mons = [
    ...g.starters().map((name) => ({ key: byName(name), species: byName(name), level: 5, badges: 0, starter: name, first: 1 })),
    ...families(g).map((f) => ({ key: f.key, species: f.spot.species, level: f.spot.level, badges: f.badges, starter: g.starters()[0], first: 2 })),
  ];
  // `node solo.js Scyther Cubone` reruns only those families, keeping the rest of solo.csv
  const only = process.argv.slice(2), tasks = [];
  for (const m of mons) {
    if (only.length && !only.includes(data.species[m.key].name)) continue;
    main.forEach((b, i) => { if (i + 1 >= m.first && b.badges >= m.badges) tasks.push({ ...m, battle: i + 1 }); });
  }
  // the longest searches (late battles) first, so no core sits idle at the end
  tasks.sort((a, b) => b.battle - a.battle);
  console.log(`${mons.length} Pokémon, ${tasks.length} searches`);
  const rows = await pool(__filename, tasks, { label: "solo" });
  const file = path.join(RESULTS, "solo.csv");
  const kept = only.length && fs.existsSync(file) ? readCsv(file).filter((r) => !only.includes(r.family)) : [];
  writeCsv("solo.csv", [...kept, ...rows].sort((a, b) => a.family.localeCompare(b.family) || a.battle - b.battle));
}

module.exports = { work };
if (require.main === module) main();
