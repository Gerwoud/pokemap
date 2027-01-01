"use strict";
// The app's own simulator in Node: loads frontend/js/sim/*.js unchanged, together with the
// game data from research/data, so a study gets the same battles, catches, TMs and battle plans
// as the page. Only the bits of the page they touch (the DOM, storage, the worker) are stand-ins.

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const SIM = path.join(ROOT, "frontend/js/sim");
const DATA = path.join(ROOT, "research/data");
// In page order; panel.js is left out (it's the page itself), and simRun is defined here instead.
const FILES = ["battle.js", "double.js", "ai.js", "team.js", "catch.js", "tms.js", "guide.js"];

function roms() {
  return fs.existsSync(DATA) ? fs.readdirSync(DATA).filter((d) => fs.existsSync(path.join(DATA, d, "battle.json"))) : [];
}

// The sim with one game loaded. `rom` is a folder name in research/data (the first one if left out).
// The files are joined into one function body in this process, not run in a vm sandbox: in a
// sandbox every global (Math, sim, ...) goes through a slow lookup, which made battles 3.7x slower.
// GAME=emerald (any part of a folder name in research/data) picks another game; FireRed by default.
function load(rom = process.env.GAME ? roms().find((r) => r.includes(process.env.GAME.toLowerCase())) : roms()[0]) {
  if (!rom) throw new Error("No game data: run `python research/export.py` first.");
  const read = (part) => JSON.parse(fs.readFileSync(path.join(DATA, rom, `${part}.json`), "utf8"));
  const sources = FILES.map((f) => `// ---- ${f}\n${fs.readFileSync(path.join(SIM, f), "utf8")}`).join("\n");
  // Every top-level name the files define, so a study can reach it: g.BT, g.mainBattles(), ...
  const names = [...new Set([...sources.matchAll(/^(?:async\s+)?(?:function\s*\*?|const|let|var)\s+([A-Za-z_$][\w$]*)/gm)].map((m) => m[1]))];
  const page = `
    const element = () => ({ addEventListener() {}, checked: false, hidden: true, isConnected: false, textContent: "", innerHTML: "", lastChild: {}, scrollIntoView() {}, dataset: {} });
    const $ = () => element(), $$ = () => [];
    const document = { documentElement: { dataset: {} }, querySelector: () => element() };
    const localStorage = { getItem: () => null, setItem() {} }, location = { origin: "" };
    const esc = (s) => String(s), iconUrl = () => "", money = (n) => "₽" + n;
    const nuzOn = () => false, nuzData = () => ({}), nuzArea = (k) => k;
    const trainerTitle = (t) => (t.class && t.class !== t.name ? t.class + " " + t.name : t.name);
    const api = async () => { throw new Error("no network here"); };
    const state = { rom: null, enc: null, items: null, trainers: null, events: null, npcs: null };
    function mapName(key) {
      for (const w of state.rom.worlds) { const m = w.maps.find((mm) => mm.key === key); if (m) return w.maps.length > 1 ? m.name : w.name; }
      return key;
    }
    // What the page asks its web worker; here it runs right away.
    async function simRun(job, id, extra = {}) {
      const theirs = sim.data.trainers[id], mine = extra.mine || sim.team, opts = { badges: sim.badges, ...extra, mine: undefined };
      if (job === "rate") return BT.winRate(sim.data, mine, theirs, opts);
      if (job === "level") return BT.levelFor(sim.data, mine, theirs, opts);
      if (job === "drama") return BT.dramatic(sim.data, mine, theirs, opts);
      throw new Error("unknown job " + job);
    }`;
  const body = `"use strict";\n${page}\n${sources}\n;loadSim = async () => {};
    Object.assign(state, setup.state); Object.assign(sim, setup.sim);
    return { state, ${names.filter((n) => n !== "state").map((n) => `get ${n}() { return ${n}; }`).join(", ")} };`;
  const g = new Function("setup", body)({
    state: { rom: read("rom"), enc: read("encounters"), items: read("items"), trainers: read("trainers"), events: read("events"), npcs: read("npcs") },
    sim: { rom, data: read("battle"), team: [], badges: 0, starter: "", foe: null, edit: -1, before: null },
  });
  if (process.env.ENGINE === "rust") useRust(g);
  return { rom, g };
}

// ENGINE=rust: battles run in the Rust port of the engine (engine-rs), which gives the same battle for
// the same seed (research/validation/rust.js) about 15-25 times faster. Only BT.winRate is replaced;
// training, move choice and everything else stays here, and so do double battles.
function useRust(g) {
  const file = path.join(ROOT, "engine-rs/pokesim.node");
  if (!fs.existsSync(file)) throw new Error("ENGINE=rust: build it first: (cd engine-rs && cargo build --release && cp target/release/libpokesim.so pokesim.node)");
  const native = require(file), data = g.sim.data, handle = native.load(JSON.stringify(data)), js = g.BT.winRate;
  g.BT.winRate = (d, mine, theirs, { n = 1000, seed = 1, badges = 0 } = {}) =>
    d === data && !theirs.double ? JSON.parse(native.winRate(handle, JSON.stringify(mine), JSON.stringify(theirs), n, seed, badges)) : js(d, mine, theirs, { n, seed, badges });
}

module.exports = { load, roms, ROOT };
