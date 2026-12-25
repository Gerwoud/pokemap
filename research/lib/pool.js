"use strict";
// Runs a study's tasks on every core: each worker loads the engine once, then calls the study's
// `work(g, task)` for the tasks it's handed. Results come back in the order of the tasks.
//
//   const results = await pool(__filename, tasks)   // in the study; the study exports work()

const os = require("os");
const fs = require("fs");
const path = require("path");
const PROGRESS = path.join(__dirname, "../.progress.json");
const { Worker, isMainThread, parentPort, workerData } = require("worker_threads");

function pool(study, tasks, { threads = os.cpus().length, rom, label = "tasks" } = {}) {
  return new Promise((done, fail) => {
    const results = new Array(tasks.length);
    let next = 0, finished = 0, running = 0;
    const started = Date.now();
    const report = () => {
      const s = (Date.now() - started) / 1000, eta = finished ? (s / finished) * (tasks.length - finished) : 0;
      process.stderr.write(`\r${label}: ${finished} of ${tasks.length} done, ${s.toFixed(0)} s${finished < tasks.length ? `, about ${eta.toFixed(0)} s to go` : ""}   `);
      // the same, for research/progress.js (watch -n 2 node research/progress.js)
      try { fs.writeFileSync(PROGRESS, JSON.stringify({ label, game: process.env.GAME || "firered", finished, total: tasks.length, seconds: s, eta, at: Date.now() })); } catch {}
    };
    if (!tasks.length) return done(results);
    for (let t = 0; t < Math.min(threads, tasks.length); t++) {
      const w = new Worker(__filename, { workerData: { study, rom } });
      running++;
      const give = () => {
        if (next >= tasks.length) { w.terminate(); if (--running === 0) { report(); process.stderr.write("\n"); done(results); } return; }
        const i = next++;
        w.postMessage({ i, task: tasks[i] });
      };
      w.on("message", ({ i, result }) => { results[i] = result; finished++; report(); give(); });
      w.on("error", fail);
      give();
    }
  });
}

if (!isMainThread) {
  const { load } = require("./engine.js");
  const { g } = load(workerData.rom);
  const { work } = require(workerData.study);
  parentPort.on("message", async ({ i, task }) => parentPort.postMessage({ i, result: await work(g, task) }));
}

module.exports = { pool };
