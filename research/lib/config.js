"use strict";
// Settings shared by the studies, from the environment, so replicate runs don't need new code:
//   SEED=100003 WINS=0.5 node research/studies/tiers.js
// SEED picks the stream of random numbers the battles are played with; WINS the win rate that
// counts as winning. Results go to files with a suffix for anything that isn't the default.
const SEED = +(process.env.SEED || 1);
const WINS = +(process.env.WINS || 0.7);
const TMS = process.env.TMS === "1"; // let every Pokémon use the TMs within reach by then
const suffix = (SEED === 1 ? "" : `_seed${SEED}`) + (WINS === 0.7 ? "" : `_wins${Math.round(WINS * 100)}`) + (TMS ? "_tms" : "");
// The TM numbers you can get before a main battle, any number of times or once (see tms.js).
const tmsInReach = (g, b) => (TMS ? [...g.tmSources(b.id).entries()].filter(([, s]) => s.badges <= b.badges).map(([n]) => n) : []);
const named = (base) => `${base}${suffix}.csv`;
module.exports = { SEED, WINS, TMS, suffix, named, tmsInReach };
