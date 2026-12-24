"use strict";
// Writes rows (objects with the same keys) as a CSV file in research/results.
const fs = require("fs");
const path = require("path");

// Results of another game than FireRed (GAME=emerald) go to their own folder.
const RESULTS = path.resolve(__dirname, "../results", process.env.GAME ? process.env.GAME.toLowerCase() : "");

function writeCsv(name, rows) {
  fs.mkdirSync(RESULTS, { recursive: true });
  const keys = Object.keys(rows[0] || {});
  const cell = (v) => (v === null || v === undefined ? "" : /[",\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));
  const file = path.join(RESULTS, name);
  fs.writeFileSync(file, [keys.join(","), ...rows.map((r) => keys.map((k) => cell(r[k])).join(","))].join("\n") + "\n");
  console.log(`wrote ${path.relative(process.cwd(), file)} (${rows.length} rows)`);
}

// Reads a CSV written by writeCsv back into rows of strings (numbers stay text).
function readCsv(file) {
  const lines = fs.readFileSync(file, "utf8").trim().split("\n");
  const split = (l) => { const out = []; let cur = "", q = false; for (let i = 0; i < l.length; i++) { const c = l[i]; if (q) { if (c === '"' && l[i + 1] === '"') { cur += '"'; i++; } else if (c === '"') q = false; else cur += c; } else if (c === '"') q = true; else if (c === ",") { out.push(cur); cur = ""; } else cur += c; } out.push(cur); return out; };
  const keys = split(lines[0]);
  return lines.slice(1).map((l) => Object.fromEntries(split(l).map((v, i) => [keys[i], v])));
}

module.exports = { writeCsv, readCsv, RESULTS };
