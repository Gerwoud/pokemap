"use strict";
// Study 1: which Pokémon helps most in a playthrough, measured.
//
// For every family you can catch, every starter and every main battle from the first one where you
// can catch it: the lowest level at which the starter and that Pokémon together win WINS of 150
// battles, next to the level the starter needs alone (from the starter study). The difference is
// the levels it saves you. Both are trained to that level, evolving and learning moves on the way.
//
// Families that can evolve more than one way by stone (Eevee) are tried once per branch. A control
// partner, a second copy of the starter, measures what any second Pokémon does.
//
// Needs the matching starters_solo csv (SEED=... WINS=... node research/studies/starters.js solo).
// Run:  [SEED=n] [WINS=x] node research/studies/tiers.js [family ...]  ->  research/results/tiers[_seedn][_winsx].csv

const fs = require("fs");
const path = require("path");
const { writeCsv, readCsv, RESULTS } = require("../lib/csv.js");
const { SEED, WINS, TMS, named, tmsInReach } = require("../lib/config.js");

const N = 150, BELOW = 15; // search from 15 levels under the boss
const CONTROL = "(starter twin)";

function soloNeeds() {
  const file = path.join(RESULTS, named("starters_solo"));
  if (!fs.existsSync(file)) throw new Error(`Run \`node research/studies/starters.js solo\` with the same SEED and WINS first (${path.basename(file)}).`);
  const out = {};
  for (const r of readCsv(file)) out[`${r.starter}|${r.battle}`] = r.need_level === "" ? null : +r.need_level;
  return out;
}

// Every family you can catch in this game: the first badge count at which one of them is within
// reach, and the easiest spot then; one entry per stone branch where there's a choice.
function families(g) {
  const data = g.sim.data, out = new Map();
  const starters = new Set(g.starters().flatMap((n) => [...g.familyOf(+Object.keys(data.species).find((k) => data.species[k].name === n))]));
  for (let badges = 0; badges <= 8; badges++) {
    for (const spot of g.catchable(badges)) {
      const fam = g.familyOf(spot.species), key = Math.min(...fam);
      if (starters.has(spot.species)) continue;
      const old = out.get(key);
      if (!old || (old.badges === badges && g.ease(spot) > g.ease(old.spot))) {
        if (!old || old.badges === badges) out.set(key, { key, badges, spot, name: data.species[key].name });
      }
    }
  }
  const list = [];
  for (const f of out.values()) {
    // stone branches: a member with more than one stone evolution
    const branches = [...g.familyOf(f.key)].flatMap((sp) => {
      const stones = g.STONES[g.storyOf()]; // only stones this game sells or hides
      const ways = Object.entries(data.species[sp].evolvesBy || {}).filter(([to, item]) => data.species[to] && Number.isFinite(stones[item] ?? Infinity)).map(([to]) => to);
      return ways.length > 1 ? ways.map(Number) : [];
    });
    if (!branches.length) list.push(f);
    for (const to of branches) list.push({ ...f, branch: to, spot: { ...f.spot, branch: to }, name: `${f.name} (${data.species[to].name})` });
  }
  return list;
}

async function work(g, task) {
  const data = g.sim.data;
  g.sim.starter = task.starter;
  const b = g.mainBattles()[task.battle - 1];
  const foes = data.trainers[b.id].mons.map((m) => g.BT.makeMon(data, m)), st = { badges: b.badges };
  const byName = (n) => +Object.keys(data.species).find((k) => data.species[k].name === n);
  // The helper starts as caught, with the moves it would pick by then (also when it's already past the level tried).
  const tms = tmsInReach(g, b);
  const helper = task.control ? { ...g.newMon(byName(task.starter), 5), name: "", tmsInReach: tms } : { ...g.trained({ ...task.spot, tmsInReach: tms }, task.spot.level, foes, st), name: "" };
  const team = [{ ...g.newMon(byName(task.starter), 5), name: "", tmsInReach: tms }, helper];
  const at = (level) => g.growTeam(team, level, foes, st);
  const rate = (level) => { const r = g.BT.winRate(data, at(level), data.trainers[b.id], { n: N, badges: b.badges, seed: SEED }); return r.wins / r.n; };
  const top = task.solo ?? 100, floor = Math.max(5, b.level - BELOW, task.spot.level);
  let need = null, lo = floor, hi = top;
  if (lo <= hi && rate(hi) >= WINS) {
    if (rate(lo) >= WINS) need = lo;
    else { while (lo < hi) { const mid = (lo + hi) >> 1; if (rate(mid) >= WINS) hi = mid; else lo = mid + 1; } need = hi; }
  }
  const grown = need === null ? null : at(need)[1];
  return {
    starter: task.starter, family: task.name, caught: data.species[task.spot.species].name,
    place: task.spot.place, how: task.spot.how, from_badges: task.badges, catch_level: task.spot.level,
    battle: task.battle, title: b.title, badges: b.badges, boss_level: b.level,
    solo_need: task.solo, censored: task.solo === null, pair_need: need,
    saved: need === null ? 0 : top - need, floor: need !== null && need === floor,
    became: grown ? data.species[grown.species].name : "", moves: grown ? grown.moves.map((id) => data.moves[id].name).join(" / ") : "",
  };
}

async function main() {
  const { pool } = require("../lib/pool.js"); // here, not at the top: the workers load this file too
  const { load } = require("../lib/engine.js");
  const { g } = load();
  // `node tiers.js Scyther Cubone` reruns only those families, keeping the rest of the csv
  const only = process.argv.slice(2);
  const solo = soloNeeds(), main = g.mainBattles();
  const fams = families(g).filter((f) => !only.length || only.includes(f.name));
  const tasks = [];
  for (const starter of g.starters()) {
    g.sim.starter = starter;
    const entries = [...fams];
    if (!only.length || only.includes(CONTROL)) entries.push({ name: CONTROL, badges: 0, control: true, spot: { species: 0, level: 5, place: "", how: "" } });
    for (const f of entries) {
      main.forEach((b, i) => {
        if (i === 0 || b.badges < f.badges) return; // the first battle is in the lab
        const spot = f.control ? { ...f.spot, species: +Object.keys(g.sim.data.species).find((k) => g.sim.data.species[k].name === starter) } : f.spot;
        tasks.push({ starter, name: f.name, badges: f.badges, spot, control: !!f.control, battle: i + 1, solo: solo[`${starter}|${i + 1}`] });
      });
    }
  }
  tasks.sort((a, b) => b.battle - a.battle); // the longest searches first
  console.log(`seed ${SEED}, wins ${WINS}${TMS ? ", with TMs" : ""}: ${fams.length} families and a control, ${tasks.length} pairings`);
  const rows = await pool(__filename, tasks, { label: "tiers" });
  const file = path.join(RESULTS, named("tiers"));
  const kept = only.length && fs.existsSync(file) ? readCsv(file).filter((r) => !only.includes(r.family)) : [];
  writeCsv(named("tiers"), [...kept, ...rows].sort((a, b) => a.family.localeCompare(b.family) || a.starter.localeCompare(b.starter) || a.battle - b.battle));
}

module.exports = { work, families, CONTROL };
if (require.main === module) main();
