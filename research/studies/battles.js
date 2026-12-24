"use strict";
// The main battles per starter, with the trainer behind each (the rival's team follows your starter).
// Run:  node research/studies/battles.js  ->  research/results/main_battles.json
const fs = require("fs");
const path = require("path");
const { load } = require("../lib/engine.js");
const { RESULTS } = require("../lib/csv.js");
const { g } = load();
const out = {};
for (const s of g.starters()) {
  g.sim.starter = s;
  out[s] = g.mainBattles().map((b, i) => ({ battle: i + 1, id: b.id, title: b.title, badges: b.badges, level: b.level }));
}
fs.mkdirSync(RESULTS, { recursive: true });
fs.writeFileSync(path.join(RESULTS, "main_battles.json"), JSON.stringify(out));
console.log("wrote main_battles.json");
