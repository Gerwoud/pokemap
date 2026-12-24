"use strict";
// Study 1: which Pokémon helps most in a playthrough, measured.
//
// For every family you can catch, every starter and every main battle from the first one where you
// can catch it: the lowest level at which the starter and that Pokémon together win 70% of 150
// battles, next to the level the starter needs alone (from the starter study). The difference is
// the levels it saves you. Both are trained to that level, evolving and learning moves on the way.
//
// Needs research/results/starters_solo.csv (node research/studies/starters.js solo).
// Run:  node research/studies/tiers.js [family ...]  ->  research/results/tiers.csv

const fs = require("fs");
const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");

const WINS = 0.7, N = 150, BELOW = 15; // search from 15 levels under the boss

function soloNeeds() {
  const file = path.join(RESULTS, "starters_solo.csv");
  if (!fs.existsSync(file)) throw new Error("Run `node research/studies/starters.js solo` first.");
  const [head, ...rows] = fs.readFileSync(file, "utf8").trim().split("\n").map((l) => l.split(","));
  const at = (k) => head.indexOf(k), out = {};
  for (const r of rows) out[`${r[at("starter")]}|${r[at("battle")]}`] = r[at("need_level")] === "" ? null : +r[at("need_level")];
  return out;
}

// Every family you can catch in this game: the first badge count at which one of them is within
// reach, and the easiest spot then.
function families(g) {
  const out = new Map(), starters = new Set(g.starters().flatMap((n) => [...g.familyOf(+Object.keys(g.sim.data.species).find((k) => g.sim.data.species[k].name === n))]));
  for (let badges = 0; badges <= 8; badges++) {
    for (const spot of g.catchable(badges)) {
      const fam = g.familyOf(spot.species), key = Math.min(...fam);
      if (starters.has(spot.species)) continue;
      const old = out.get(key);
      if (!old || (old.badges === badges && g.ease(spot) > g.ease(old.spot))) {
        if (!old || old.badges === badges) out.set(key, { key, badges, spot });
      }
    }
  }
  return [...out.values()];
}

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  const team = [{ ...g.newMon(byName(task.starter), 5), name: "" }, { ...g.newMon(task.spot.species, task.spot.level), name: "" }];
  const at = (level) => g.growTeam(team, level, foes, st);
  const wins = (level) => { const r = g.BT.winRate(data, at(level), data.trainers[b.id], { n: N, badges: b.badges }); return r.wins / r.n >= WINS; };
  const top = task.solo ?? 100;
  let need = null, lo = Math.max(5, b.level - BELOW, task.spot.level), hi = top;
  if (lo <= hi && wins(hi)) {
    if (wins(lo)) need = lo;
    else { while (lo < hi) { const mid = (lo + hi) >> 1; if (wins(mid)) hi = mid; else lo = mid + 1; } need = hi; }
  }
  const grown = need === null ? null : at(need)[1];
  return {
    starter: task.starter, family: data.species[task.key].name, caught: data.species[task.spot.species].name,
    place: task.spot.place, how: task.spot.how, from_badges: task.badges,
    battle: task.battle, title: b.title, badges: b.badges, boss_level: b.level,
    solo_need: task.solo, pair_need: need,
    // levels saved; when neither wins by level 100 it saves nothing we can measure
    saved: need === null ? 0 : top - need, floor: need !== null && need === Math.max(5, b.level - BELOW, task.spot.level),
    became: grown ? data.species[grown.species].name : "", moves: grown ? grown.moves.map((id) => data.moves[id].name).join(" / ") : "",
  };
}

async function main() {
  const { pool } = require("../lib/pool.js"); // here, not at the top: the workers load this file too
  const { load } = require("../lib/engine.js");
  const { g } = load();
  // `node tiers.js Scyther Cubone` reruns only those families, keeping the rest of tiers.csv
  const only = process.argv.slice(2);
  const solo = soloNeeds(), fams = families(g).filter((f) => !only.length || only.includes(g.sim.data.species[f.key].name)), main = g.mainBattles();
  const tasks = [];
  for (const starter of g.starters()) {
    g.sim.starter = starter;
    for (const f of fams) {
      main.forEach((b, i) => {
        if (i === 0 || b.badges < f.badges) return; // the first battle is in the lab
        tasks.push({ starter, key: f.key, badges: f.badges, spot: f.spot, battle: i + 1, solo: solo[`${starter}|${i + 1}`] });
      });
    }
  }
  console.log(`${fams.length} families, ${tasks.length} pairings`);
  const rows = await pool(__filename, tasks, { label: "tiers" });
  const file = path.join(RESULTS, "tiers.csv");
  const kept = only.length && fs.existsSync(file) ? readCsv(file).filter((r) => !only.includes(r.family)) : [];
  writeCsv("tiers.csv", [...kept, ...rows]);
}

module.exports = { work, families };
if (require.main === module) main();
