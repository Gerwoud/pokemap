"use strict";
// A progress bar for the study running now:  watch -n 2 node research/progress.js
const fs = require("fs");
const path = require("path");
const file = path.join(__dirname, ".progress.json");
if (!fs.existsSync(file)) { console.log("No study has reported progress yet."); process.exit(0); }
const p = JSON.parse(fs.readFileSync(file, "utf8"));
const width = 40, share = p.total ? p.finished / p.total : 0, full = Math.round(share * width);
const t = (s) => (s >= 3600 ? `${Math.floor(s / 3600)} h ` : "") + `${Math.floor((s % 3600) / 60)} min ${Math.floor(s % 60)} s`;
const stale = (Date.now() - p.at) / 1000;
console.log(`${p.label} (${p.game})`);
console.log(`[${"█".repeat(full)}${"░".repeat(width - full)}] ${(100 * share).toFixed(1)}%  ${p.finished} of ${p.total}`);
console.log(p.finished < p.total ? `running ${t(p.seconds)}, about ${t(p.eta)} to go` : `done in ${t(p.seconds)}`);
if (stale > 120 && p.finished < p.total) console.log(`(no update for ${t(stale)}: the study may have stopped, or the next one hasn't reported yet)`);
