"use strict";
// Runs simulated battles away from the page, so it never freezes.
importScripts(...["battle.js", "double.js", "ai.js"].map((f) => f + self.location.search)); // the same version as the page
let data = null;
onmessage = (e) => {
  const m = e.data;
  if (m.data) data = m.data;
  if (m.job === "rate") postMessage({ id: m.id, result: BT.winRate(data, m.mine, m.theirs, m.opts) });
  else if (m.job === "level") postMessage({ id: m.id, result: BT.levelFor(data, m.mine, m.theirs, m.opts) });
  else if (m.job === "drama") postMessage({ id: m.id, result: BT.dramatic(data, m.mine, m.theirs, m.opts) });
  else if (m.job === "replay") postMessage({ id: m.id, result: BT.replay(data, m.mine, m.theirs, m.opts) });
};
