"use strict";
// Writes rows (objects with the same keys) as a CSV file in research/results.
const fs = require("fs");
const path = require("path");

const RESULTS = path.resolve(__dirname, "../results");

function writeCsv(name, rows) {
  fs.mkdirSync(RESULTS, { recursive: true });
  const keys = Object.keys(rows[0] || {});
  const cell = (v) => (v === null || v === undefined ? "" : /[",\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));
  const file = path.join(RESULTS, name);
  fs.writeFileSync(file, [keys.join(","), ...rows.map((r) => keys.map((k) => cell(r[k])).join(","))].join("\n") + "\n");
  console.log(`wrote ${path.relative(process.cwd(), file)} (${rows.length} rows)`);
}

module.exports = { writeCsv, RESULTS };
