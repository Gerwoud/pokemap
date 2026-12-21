// Starting up and switching games. Loaded last.
"use strict";

async function selectRom(id, view = {}) {
  state.rom = state.roms.find((r) => r.id === id) || state.roms[0];
  $("#rom-select").value = state.rom.id;
  // Colours of the game (css/tokens.css); an unknown game keeps the FireRed ones.
  document.documentElement.dataset.game = (state.rom.game || "").toLowerCase().replace(/[^a-z]/g, "");
  document.documentElement.style.setProperty("--ball", `url(/api/${state.rom.id}/itemball.png)`); // the Pokédex's "caught" mark
  // DS games have maps but no game data yet: hide the toggles that would do nothing.
  document.body.classList.toggle("ds-rom", !!state.rom.ds);
  document.body.classList.toggle("no-people", !!state.rom.ds && !state.rom.people);
  try {
    state.enc = await api(`/api/${state.rom.id}/encounters`);
  } catch {
    state.enc = { maps: {}, species: {} };
  }
  document.body.classList.toggle("no-enc", !Object.keys(state.enc.maps).length);
  try {
    state.items = await api(`/api/${state.rom.id}/items`);
  } catch {
    state.items = { maps: {} };
  }
  try {
    state.trainers = await api(`/api/${state.rom.id}/trainers`);
  } catch {
    state.trainers = { maps: {} };
  }
  try {
    state.events = await api(`/api/${state.rom.id}/events`);
  } catch {
    state.events = { maps: {} };
  }
  try {
    state.npcs = await api(`/api/${state.rom.id}/npcs`);
  } catch {
    state.npcs = { maps: {} };
  }
  state.otherEnc = null;
  if (state.rom.counterpart) {
    try {
      state.otherEnc = await api(`/api/${state.rom.counterpart}/encounters`);
    } catch {
      state.otherEnc = null;
    }
  }
  computeExclusives();
  sheetSizes.clear();
  tileInfos.clear();
  try {
    const dex = await api(`/api/${state.rom.id}/dex`);
    state.dex = dex.species;
    state.moveNames = dex.moves || [];
    state.itemNames = dex.items || {};
  } catch {
    state.dex = [];
  }
  state.dexCache.clear();
  closeDex();
  closeSim();
  loadStoredSave();
  renderSaveCard();
  const wid = view.world && state.rom.worlds.some((w) => w.id === view.world) ? view.world : state.rom.worlds[0].id;
  hashLock = true;
  try {
    await openWorld(wid, view.world === wid ? view : {});
  } finally {
    hashLock = false;
    writeHash();
  }
}

$("#rom-select").addEventListener("change", (e) => {
  state.heat = null; // "Show on map" darkens the rest: don't carry that into another game
  selectRom(e.target.value);
});

(async function boot() {
  let data;
  try {
    data = await api("/api/roms");
  } catch (err) {
    showEmpty(`Could not reach the backend.<br><small>${esc(err.message)}</small>`);
    return;
  }
  state.roms = data.roms;
  if (!state.roms.length) {
    const why = data.errors.map((e) => `${esc(e.file)}: ${esc(e.error)}`).join("<br>");
    showEmpty(`No supported ROMs found.<br>Put a FireRed or LeafGreen <code>.gba</code> file in the <code>roms</code> folder and restart the server.${why ? `<br><br><small>${why}</small>` : ""}`);
    return;
  }
  fillRomSelect();
  const h = readHash();
  applyLayerOpts(h);
  state.heat = h.heat;
  await selectRom(h.rom, h);
  if (h.dex) openDex(h.dex);
  showHint();
})();

function showEmpty(html) {
  $("#empty").innerHTML = `<div>${html}</div>`;
  $("#empty").hidden = false;
}
