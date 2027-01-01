"use strict";
// Checks the rules of double battles (frontend/js/sim/double.js), each in a small battle made for it,
// and what must hold in every battle on random teams against the game's double trainers.
//
// Run:  [GAME=emerald] node research/validation/doubles.js [random battles=2000]

const { load } = require("../lib/engine.js");
const { g } = load();
const data = g.sim.data, { BT } = g;
const plainName = (s) => s.toLowerCase().replace(/[^a-z]/g, "");
const move = (name) => +Object.keys(data.moves).find((k) => plainName(data.moves[k].name) === plainName(name));
const species = (name) => +Object.keys(data.species).find((k) => data.species[k].name.toLowerCase() === name.toLowerCase());
let bad = 0, n = 0;
const check = (what, ok, more = "") => { n++; if (!ok) { bad++; console.log("WRONG", what, more); } };

const mon = (name, moves = ["Splash"], more = {}) => ({ species: species(name), level: 50, moves: moves.map(move), ability: 0, ...more });
// A turn where everyone does as told: acts[place] = [move name, target place]. No critical hits, the lowest rolls.
function turn(mine, theirs, acts, { before, rnd = (k) => k - 1 } = {}) {
  const b = new BT.DoubleBattle(data, [mine, theirs], { seed: 5, log: true });
  b.start();
  b.rnd = rnd;
  b.choose = function (i) {
    const p = this.looking(i), [name, target] = acts[p] || ["Splash", p], me = this.at(p), id = move(name), slot = me.moves.indexOf(id);
    if (slot < 0) throw new Error(`${me.name} doesn't know ${name}`);
    return { move: id, slot, target };
  };
  if (before) before(b);
  const mons = [0, 1, 2, 3].map((p) => b.at(p)), hp = mons.map((m) => m.hp);
  b.step();
  return { b, mons, lost: mons.map((m, p) => hp[p] - m.hp), text: b.log.map((l) => l.text).join(" | ") };
}
const near = (a, b) => Math.abs(a - b) <= 2;
const wall = (more) => mon("Snorlax", ["Splash", "Protect", "Follow Me", "Helping Hand", "Roar", "Baton Pass", "Counter"], more);
const user = (...moves) => mon("Kingler", moves), fast = (...moves) => mon("Electrode", moves);

{ // Moves that hit both do half to each, and full damage to one alone
  const two = turn([user("Surf"), wall()], [wall(), wall()], { 0: ["Surf", 1] });
  check("Surf hits both foes and not the partner", two.lost[1] > 0 && two.lost[3] > 0 && two.lost[2] === 0, two.lost);
  const one = turn([user("Surf"), wall()], [wall()], { 0: ["Surf", 1] });
  check("Surf does double to a foe that is alone", near(one.lost[1], 2 * two.lost[1]), [one.lost, two.lost]);
  const gone = turn([user("Surf"), wall()], [wall(), wall()], { 0: ["Surf", 1] }, { before: (b) => { b.at(1).hp = 1; } });
  check("the second foe takes half even when the first faints", gone.lost[3] === two.lost[3], [gone.lost, two.lost]);
}
{ // Earthquake hits everyone for full damage, the partner too
  const all = turn([user("Earthquake"), wall()], [wall(), wall()], { 0: ["Earthquake", 1] }), one = turn([user("Earthquake"), wall()], [wall()], { 0: ["Earthquake", 1] });
  check("Earthquake hits everyone but the user", all.lost[0] === 0 && all.lost[1] > 0 && all.lost[1] === all.lost[2] && all.lost[2] === all.lost[3], all.lost);
  check("Earthquake isn't halved", all.lost[1] === one.lost[1], [all.lost, one.lost]);
  const safe = turn([user("Earthquake"), wall({ ability: 26 })], [wall(), wall()], { 0: ["Earthquake", 1] });
  check("a partner with Levitate is safe", safe.lost[2] === 0 && safe.lost[1] > 0, safe.lost);
}
{ // Explosion: everyone is hit, and the user faints once
  const x = turn([fast("Explosion"), wall()], [wall(), wall()], { 0: ["Explosion", 1] });
  check("Explosion hits all three and then the user faints", x.lost[1] > 0 && x.lost[2] > 0 && x.lost[3] > 0 && x.mons[0].hp === 0, x.lost);
  check("Explosion faints the user once", x.text.split(`${x.mons[0].name} fainted`).length === 2, x.text);
  const damp = turn([fast("Explosion"), wall()], [wall(), wall({ ability: 6 })], { 0: ["Explosion", 1] });
  check("Damp on anyone stops it", damp.lost.every((h) => h === 0), damp.lost);
}
{ // Walls take a third off with two behind them, half with one
  const hit = (foes, up) => turn([user("Strength"), wall()], foes, { 0: ["Strength", 1] }, { before: (b) => { if (up) b.sides[1].reflect = 5; } }).lost[1];
  const bare = hit([wall(), wall()], false), two = hit([wall(), wall()], true), one = hit([wall()], true);
  check("Reflect lets two thirds through with two out", near(two, (bare * 2) / 3), [bare, two]);
  check("Reflect lets half through with one out", near(one, bare / 2), [bare, one]);
}
{ // Helping Hand, Follow Me, Lightning Rod
  const alone = turn([user("Strength"), wall()], [wall(), wall()], { 0: ["Strength", 3] });
  const helped = turn([user("Strength"), wall()], [wall(), wall()], { 0: ["Strength", 3], 2: ["Helping Hand", 2] });
  check("a move reaches the chosen foe only", alone.lost[3] > 0 && alone.lost[1] === 0, alone.lost);
  check("Helping Hand adds half", near(helped.lost[3], alone.lost[3] * 1.5), [alone.lost, helped.lost]);
  const pulled = turn([user("Strength"), wall()], [wall(), wall()], { 0: ["Strength", 3], 1: ["Follow Me", 1] });
  check("Follow Me draws the move", pulled.lost[1] > 0 && pulled.lost[3] === 0, pulled.lost);
  const wide = turn([user("Surf"), wall()], [wall(), wall()], { 0: ["Surf", 1], 1: ["Follow Me", 1] });
  check("Follow Me doesn't draw a move that hits both", wide.lost[3] > 0 && wide.lost[1] > 0, wide.lost);
  const rod = turn([fast("Thunderbolt"), wall()], [wall(), wall({ ability: 31 })], { 0: ["Thunderbolt", 1] });
  check("Lightning Rod draws Electric moves", rod.lost[3] > 0 && rod.lost[1] === 0, rod.lost);
}
{ // A target that is gone
  const both = { 0: ["Strength", 1], 2: ["Strength", 1] }, weak = { before: (b) => { b.at(1).hp = 1; } };
  const x = turn([user("Strength"), fast("Strength")], [wall(), wall()], both, weak);
  check("the move goes to the partner of a foe that fainted", x.mons[1].hp === 0 && x.lost[3] > 0, x.lost);
  const y = turn([user("Strength"), fast("Strength")], [wall(), wall(), mon("Chansey")], both, weak), fresh = y.b.at(1);
  check("a replacement comes in at once and takes the hit", fresh.species === species("Chansey") && fresh.hp < fresh.max && y.lost[3] === 0, y.text);
}
{ // Protect covers one; Counter answers whoever hit it
  const x = turn([user("Surf"), wall()], [wall(), wall()], { 0: ["Surf", 1], 1: ["Protect", 1] }, { rnd: (k) => k - 1 });
  check("Protect covers only its user", x.lost[1] === 0 && x.lost[3] > 0, x.lost);
  const c = turn([fast("Strength"), fast("Splash")], [wall(), wall()], { 0: ["Strength", 1], 1: ["Counter", 2] });
  check("Counter goes back to the one who hit", c.lost[0] > 0 && c.lost[2] === 0, c.lost);
  const own = turn([fast("Strength"), wall()], [wall(), wall()], { 0: ["Strength", 2], 2: ["Counter", 1] });
  check("Counter doesn't answer its own partner", own.lost[2] > 0 && own.lost[0] === 0 && own.lost[1] === 0, own.lost);
}
{ // Intimidate, Leech Seed, Roar and Baton Pass
  const x = turn([mon("Gyarados", ["Splash"], { ability: 22 }), wall()], [wall(), wall()], {});
  check("Intimidate lowers both foes", x.mons[1].stages[1] === -1 && x.mons[3].stages[1] === -1 && x.mons[2].stages[1] === 0);
  const seed = turn([wall(), mon("Venusaur", ["Leech Seed"])], [wall(), wall()], { 2: ["Leech Seed", 1] }, { rnd: () => 0, before: (b) => { b.at(0).hp = b.at(2).hp = 50; } });
  check("Leech Seed feeds the one who sowed it", seed.lost[1] > 0 && seed.lost[2] < 0 && seed.lost[0] === 0, seed.lost);
  const roar = turn([wall(), wall()], [wall(), wall()], { 0: ["Roar", 1] });
  check("Roar fails when nobody is waiting", roar.mons[1] === roar.b.at(1) && roar.text.includes("failed"), roar.text);
  const pass = turn([wall(), wall()], [wall(), wall()], { 0: ["Baton Pass", 0] });
  check("Baton Pass fails when nobody is waiting", pass.mons[0] === pass.b.at(0) && pass.text.includes("failed"), pass.text);
  const tied = turn([wall(), wall(), mon("Chansey")], [wall(), wall()], { 0: ["Baton Pass", 0] }, { before: (b) => {
    for (const [p, by] of [[1, 0], [3, 2]]) { b.at(p).vol.meanLook = true; b.at(p).vol.by = { meanLook: b.at(by) }; }
  } });
  check("only what the one leaving held comes free", tied.b.at(0) !== tied.mons[0] && !tied.mons[1].vol.meanLook && tied.mons[3].vol.meanLook, tied.text);
}

// Random battles
let s = 11;
const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)], all = Object.keys(data.species).map(Number), pairs = Object.values(data.trainers).filter((t) => t.double);
const anyone = (level) => {
  const sp = pick(all), d = data.species[sp], pool = [...new Set([...d.learn.map(([, id]) => id), ...d.other])];
  return { species: sp, level, moves: [...new Set([0, 1, 2, 3].map(() => pick(pool)))].filter(Boolean), ability: pick(d.abilities), item: pick([0, 0, 139, 142, 200, 183, 186, 187, 196]) };
};
const N = +(process.argv[2] || 2000), used = new Set();
for (let k = 0; k < N; k++) {
  const t = pairs[k % pairs.length], level = Math.max(...t.mons.map((m) => m.level));
  const mine = Array.from({ length: 1 + (k % 4) }, () => anyone(level)), mons = k % 3 ? t.mons : Array.from({ length: 2 + (k % 4) }, () => anyone(level));
  try {
    const b = new BT.DoubleBattle(data, [mine, mons], { seed: k + 1, badges: k % 9, ai: t.ai, items: t.items, log: k % 5 === 0 }), { step, perform } = b;
    b.perform = function (i, id, ...rest) { used.add(data.moves[id].effect); return perform.call(this, i, id, ...rest); };
    b.step = function () {
      step.call(this);
      for (const [i, x] of this.sides.entries()) {
        if (x.out[0] === x.out[1]) throw new Error("the same Pokémon twice on the field");
        for (const m of x.mons) if (!(Number.isInteger(m.hp) && m.hp >= 0 && m.hp <= m.max) || m.pp.some((q) => !(q >= 0))) throw new Error(`HP or PP out of range: ${m.name} ${m.hp} ${m.pp}`);
        if (!this.over() && this.bench(i).length && [i, i + 2].some((p) => this.at(p).hp <= 0)) throw new Error("an empty place with someone waiting");
      }
    };
    const r = b.run();
    check("the battle ends", !r.drawn || r.turns === 300);
  } catch (e) { check(`random battle ${k}`, false, e.stack.split("\n").slice(0, 5).join("\n")); }
}
console.log(`${n - bad} of ${n} checks right; ${used.size} different move effects used in ${N} random battles`);
process.exitCode = bad ? 1 : 0;
