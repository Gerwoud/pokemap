// Starting up and switching games. Loaded last.
"use strict";

// A game takes a moment to open (its data, then its first world): the loading chip says so.
async function selectRom(id, view = {}) {
  const asked = romOf(id), rom = asked || state.roms[0];
  if (!asked) view = {}; // the link's place is another game's
  const done = busy(`Loading ${rom.game || "the game"}…`);
  try { await openRom(rom, view); } finally { done(); }
}

async function openRom(entry, view) {
  state.rom = entry;
  map.closePopup(); // a pin you were writing belongs to the other game
  $("#rom-select").value = state.rom.id;
  $("#chip-game").textContent = state.rom.game || "";
  try { localStorage.setItem("pokemap-rom", state.rom.id); } catch {} // where the next visit starts
  // Colours of the game (css/tokens.css); an unknown game keeps the FireRed ones.
  document.documentElement.dataset.game = (state.rom.game || "").toLowerCase().replace(/[^a-z0-9]/g, "");
  document.documentElement.style.setProperty("--ball", `url(${new URL(`api/${state.rom.id}/itemball.png`, location.href)})`); // the Pokédex's "caught" mark (a whole address: CSS would read it from the stylesheet's folder)
  // DS games have maps but no game data yet: hide the toggles that would do nothing.
  document.body.classList.toggle("ds-rom", !!state.rom.ds);
  document.body.classList.toggle("no-battle", !state.rom.battle); // the team simulator: the GBA games
  document.body.classList.toggle("no-picture", !state.rom.worldPicture); // the poster and the map picture
  document.body.classList.toggle("no-people", !!state.rom.ds && !state.rom.people);
  // All at once: one after the other adds up on a slow connection. What a game lacks stays empty.
  const rom = state.rom.id, broken = [];
  const get = (path, empty) => api(path).catch((err) => {
    if (err.status === 500) broken.push(path.split("/").pop()); // it's in this game, but reading it went wrong
    return empty;
  });
  const [enc, items, trainers, events, npcs, otherEnc, dex] = await Promise.all([
    get(`api/${rom}/encounters`, { maps: {}, species: {} }),
    get(`api/${rom}/items`, { maps: {} }),
    get(`api/${rom}/trainers`, { maps: {} }),
    get(`api/${rom}/events`, { maps: {} }),
    get(`api/${rom}/npcs`, { maps: {} }),
    state.rom.counterpart ? get(`api/${state.rom.counterpart}/encounters`, null) : null,
    get(`api/${rom}/dex`, null),
  ]);
  if (state.rom.id !== rom) return; // another game was picked while this one loaded
  if (broken.length && !pageBroken) tellBroken(broken);
  Object.assign(state, { enc, items, trainers, events, npcs, otherEnc });
  loadReach(); // whether this game can tell what a move opens
  loadMusic(); // which song each map plays, if the game has music here
  await Promise.all([loadBases(), loadMirage()]); // Emerald's secret bases, Mirage Island
  if (state.rom.id !== rom) return;
  document.body.classList.toggle("no-npcs", !Object.keys(state.npcs.maps).length);
  document.body.classList.toggle("no-enc", !Object.keys(state.enc.maps).length);
  computeExclusives();
  sheetSizes.clear();
  tileInfos.clear();
  state.dex = dex ? dex.species : [];
  state.moveNames = (dex && dex.moves) || [];
  state.itemNames = (dex && dex.items) || {};
  $("#dex-open").hidden = !state.dex.length; // some DS games have no Pokédex here yet: no button that does nothing
  state.dexCache.clear();
  closeDex();
  closeSim();
  closeBase();
  loadStoredSave();
  renderSaveCard();
  showDoneTotal();
  const wid = view.world && state.rom.worlds.some((w) => w.id === view.world) ? view.world : state.rom.worlds[0].id;
  hashLock = true;
  try {
    await openWorld(wid, view.world === wid ? view : {});
  } finally {
    hashLock = false;
    writeHash();
  }
}

// A changed (randomized) or damaged file can hold something the reader trips over: say what's missing.
const PART_NAMES = { encounters: "wild Pokémon", items: "items", trainers: "trainers", events: "gifts and shops", npcs: "people and signs", dex: "the Pokédex" };
function tellBroken(parts) {
  const names = [...new Set(parts.map((p) => PART_NAMES[p] || p))];
  showProblem("Part of this game couldn't be read", `Missing from the map: ${names.join(", ")}. This can happen with a changed or damaged game file.`, `${state.rom.game || state.rom.file}: ${parts.join(", ")} can't be read`);
}

$("#rom-select").addEventListener("change", (e) => {
  state.heat = null; // "Show on map" darkens the rest: don't carry that into another game
  selectRom(e.target.value);
  if (narrow()) document.body.classList.remove("sidebar-open");
});

async function boot() {
  if (pageBroken) return; // problem.js says so
  // The static site: the visitor's own game files, read in this browser (js/byo/).
  if (window.POKEMAP_STATIC && !(await byoStart())) return;
  let data;
  try {
    data = await api("api/roms");
  } catch (err) {
    if (pageBroken) return;
    if (window.POKEMAP_STATIC) return showEmpty("Your game didn't open", `Something went wrong in this browser. Reload the page to try again: your game files are still here.<br><small>${esc(err.message)}</small>`, true);
    showEmpty("Can't reach the Better Town Map server", `Is it still running? Start it again (<code>python backend/server.py</code> or <code>start.bat</code>), then reload this page.<br><small>${esc(err.message)}</small>`);
    return;
  }
  state.roms = data.roms;
  if (!state.roms.length) {
    const why = data.errors.map((e) => `${esc(e.file)}: ${esc(e.error)}`).join("<br>");
    showEmpty("No games found", `Put your own Pokémon game (a <code>.gb</code>, <code>.gbc</code>, <code>.gba</code> or <code>.nds</code> file) in the <code>roms</code> folder and restart the server.${why ? `<br><small>${why}</small>` : ""}`);
    return;
  }
  fillRomSelect();
  const h = readHash();
  applyLayerOpts(h);
  state.heat = romOf(h.rom) ? h.heat : null;
  let last = null;
  try { last = localStorage.getItem("pokemap-rom"); } catch {}
  const linked = romOf(h.rom);
  await selectRom(linked ? h.rom : last, linked ? h : {});
  if (h.rom && !linked) setTimeout(busy("That link is to a game you don't have here."), 6000);
  if (h.dex && linked) openDex(h.dex);
  showHint();
}

boot().catch((err) => {
  if (!isOurs(err)) return;
  $("#byo")?.remove();
  showEmpty("Better Town Map didn't open", `Something went wrong. Reload the page to try again: your games, pins and saves are kept. If it keeps happening, <a href="${REPORT_URL}" target="_blank" rel="noopener">tell us</a>.<br><small>${esc(err.message || err)}</small>`, true);
});
