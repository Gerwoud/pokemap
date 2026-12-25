"use strict";
// Study 5: does a second Pokémon pay for its training?
//
// The tier study trains both Pokémon of a pair to the same level for free. Here training costs
// experience: for every family, starter and main battle, the cheapest pair that still wins WINS of 150
// battles, counted in experience points the player has to earn (the starter's from level 5, the
// partner's from the level it is caught at), against the experience the starter needs alone.
//
// The partner may stay behind or run ahead of the starter: for each offset d in OFFSETS the partner is
// at the starter's level + d (never below its catch level), and the starter's level is found by
// bisection; one more option leaves the partner untrained at its catch level. The cheapest option wins.
//
// Needs the matching starters_solo csv. Run:  [SEED=n] node research/studies/budget.js [family ...]
//   -> research/results/budget[_seedn].csv

const fs = require("fs");
const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");
const { SEED, WINS, named, tmsInReach } = require("../lib/config.js");
const { expBetween } = require("../lib/exp.js");
const { families, CONTROL } = require("./tiers.js");

const N = 150, BELOW = 20;
const OFFSETS = [-10, -5, 0, 5, 10];

function soloNeeds() {
  const file = path.join(RESULTS, named("starters_solo"));
  if (!fs.existsSync(file)) throw new Error(`Run \`node research/studies/starters.js solo\` with the same SEED first (${path.basename(file)}).`);
  const out = {};
  for (const r of readCsv(file)) out[`${r.starter}|${r.battle}`] = r.need_level === "" ? null : +r.need_level;
  return out;
}

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  const tms = tmsInReach(g, b);
  const s0 = byName(task.starter), c = task.spot.level;
  const starter = { ...g.newMon(s0, 5), name: "", tmsInReach: tms };
  const helper = task.control ? { ...g.newMon(s0, c), name: "", tmsInReach: tms } : { ...g.trained({ ...task.spot, tmsInReach: tms }, c, foes, st), name: "" };
  const gs = data.species[s0].growth ?? 0, gp = data.species[task.spot.species].growth ?? 0;
  const cost = (ls, lp) => expBetween(gs, 5, ls) + expBetween(gp, c, lp);
  const memo = new Map();
  const wins = (ls, lp) => {
    const key = `${ls}|${lp}`;
    if (!memo.has(key)) {
      const team = [g.growTeam([starter], ls, foes, st)[0], g.growTeam([helper], lp, foes, st)[0]];
      const r = g.BT.winRate(data, team, data.trainers[b.id], { n: N, badges: b.badges, seed: SEED });
      memo.set(key, r.wins / r.n >= WINS);
    }
    return memo.get(key);
  };
  const top = task.solo ?? 100, floor = Math.max(5, b.level - BELOW);
  const soloCost = expBetween(gs, 5, top);
  const options = [...OFFSETS.map((d) => ({ d, lp: (ls) => Math.min(100, Math.max(c, ls + d)) })), { d: "caught", lp: () => c }];
  // Going alone is always an option: a partner that does not help costs nothing.
  let best = { d: "alone", ls: top, lp: c, cost: soloCost };
  for (const o of options) {
    let lo = floor, hi = top;
    if (!wins(hi, o.lp(hi))) continue;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (wins(mid, o.lp(mid))) hi = mid; else lo = mid + 1; }
    const ls = hi, lp = o.lp(hi), x = cost(ls, lp);
    if (!best || x < best.cost) best = { d: o.d, ls, lp, cost: x };
  }
  return {
    starter: task.starter, family: task.name, caught: data.species[task.spot.species].name, catch_level: c,
    battle: task.battle, title: b.title, badges: b.badges, boss_level: b.level,
    solo_need: task.solo, censored: task.solo === null, solo_exp: soloCost,
    pair_exp: best.cost, exp_saved: soloCost - best.cost, share_saved: soloCost ? (soloCost - best.cost) / soloCost : 0,
    starter_level: best.ls, partner_level: best.lp, offset: best.d, evaluated: memo.size,
  };
}

async function main() {
  const { pool } = require("../lib/pool.js");
  const { load } = require("../lib/engine.js");
  const { g } = load();
  const only = process.argv.slice(2);
  const solo = soloNeeds(), mainB = g.mainBattles();
  const fams = families(g).filter((f) => !only.length || only.includes(f.name));
  const tasks = [];
  for (const starter of g.starters()) {
    g.sim.starter = starter;
    const entries = [...fams];
    if (!only.length || only.includes(CONTROL)) entries.push({ name: CONTROL, badges: 0, control: true, spot: { species: 0, level: 5, place: "", how: "" } });
    for (const f of entries) {
      mainB.forEach((b, i) => {
        if (i === 0 || b.badges < f.badges) return;
        const spot = f.control ? { ...f.spot, species: +Object.keys(g.sim.data.species).find((k) => g.sim.data.species[k].name === starter) } : f.spot;
        tasks.push({ starter, name: f.name, badges: f.badges, spot, control: !!f.control, battle: i + 1, solo: solo[`${starter}|${i + 1}`] });
      });
    }
  }
  tasks.sort((a, b) => b.battle - a.battle);
  console.log(`budget, seed ${SEED}, wins ${WINS}: ${fams.length} families and a control, ${tasks.length} pairings`);
  const rows = await pool(__filename, tasks, { label: "budget" });
  const file = path.join(RESULTS, named("budget"));
  const kept = only.length && fs.existsSync(file) ? readCsv(file).filter((r) => !only.includes(r.family)) : [];
  writeCsv(named("budget"), [...kept, ...rows].sort((a, b) => a.family.localeCompare(b.family) || a.starter.localeCompare(b.starter) || a.battle - b.battle));
}

module.exports = { work };
if (require.main === module) main();
