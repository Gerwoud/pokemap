"use strict";
// Study 2: how hard each main battle is for each starter.
//
// solo: the starter alone, evolving and learning its moves by leveling (plus HMs by then), and the
//       lowest level at which it wins 70% of 300 battles against each main battle on its own.
// plan: the app's battle plan for each starter, with the catches and TMs it picks.
//
// Run:  node research/studies/starters.js [solo|plan]  ->  research/results/starters_solo.csv, starters_plan.csv

const { writeCsv } = require("../lib/csv.js");

const { SEED, WINS, named, tmsInReach } = require("../lib/config.js");
const N = 300;

async function work(g, task) {
  const data = g.sim.data;
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  g.sim.starter = task.starter;
  const main = g.mainBattles();
  if (task.kind === "solo") {
    const b = main[task.battle], foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
    const me = [{ ...g.newMon(byName(task.starter), 5), name: "", tmsInReach: tmsInReach(g, b) }];
    const at = (level) => g.growTeam(me, level, foes, st);
    const rate = (level) => { const r = g.BT.winRate(data, at(level), data.trainers[b.id], { n: N, badges: b.badges, seed: SEED }); return r.wins / r.n; };
    let need = null;
    if (rate(100) >= WINS) {
      let lo = 5, hi = 100;
      while (lo < hi) { const mid = (lo + hi) >> 1; if (rate(mid) >= WINS) hi = mid; else lo = mid + 1; }
      need = hi;
    }
    const grown = at(need ?? b.level);
    return {
      starter: task.starter, battle: task.battle + 1, title: b.title, badges: b.badges, boss_level: b.level,
      need_level: need, over_boss: need === null ? null : need - b.level,
      win_at_boss_level: +rate(b.level).toFixed(3), species_at_need: data.species[grown[0].species].name,
      moves_at_need: grown[0].moves.map((id) => data.moves[id].name).join(" / "),
    };
  }
  // the battle plan
  const pages = await g.planGuide({ starter: task.starter, wishes: [] });
  return pages.map((p, i) => ({
    starter: task.starter, battle: i + 1, title: p.battle.title, badges: p.battle.badges, boss_level: p.battle.level,
    plan_level: p.level, over_boss: p.level - p.battle.level, win: +p.win.toFixed(3), team_size: p.mine.length,
    team: p.mine.map((m) => data.species[m.species].name).join(" / "),
    caught: p.caught.map((c) => data.species[c.species].name).join(" / "),
    taught: p.taught.map((x) => `TM${String(x.n).padStart(2, "0")} ${data.moves[x.id].name} > ${data.species[x.species].name}`).join(" / "),
  }));
}

async function main() {
  const { pool } = require("../lib/pool.js"); // here, not at the top: the workers load this file too
  const { load } = require("../lib/engine.js");
  const { g } = load();
  const starters = g.starters(), count = g.mainBattles().length;
  const solo = starters.flatMap((starter) => Array.from({ length: count }, (_, battle) => ({ kind: "solo", starter, battle })));
  // the three plans take longest: start them first, next to the solo battles
  const only = process.argv[2]; // "solo" or "plan" to run one half
  const plans = only === "solo" ? [] : starters.map((starter) => ({ kind: "plan", starter }));
  const tasks = [...plans, ...(only === "plan" ? [] : solo)];
  const out = await pool(__filename, tasks, { label: "starters" });
  if (plans.length) writeCsv(named("starters_plan"), out.slice(0, plans.length).flat());
  if (only !== "plan") writeCsv(named("starters_solo"), out.slice(plans.length));
}

module.exports = { work };
if (require.main === module) main();
