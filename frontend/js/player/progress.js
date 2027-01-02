// Your progress in a file, to go on in another browser or on another device: what you ticked off, the Pokédex
// checklist, Nuzlocke runs, pins, teams, secret bases and what a loaded save file said. All your games in one file.
// The file never passes through a server.
"use strict";

const PROGRESS_MAX = 20e6; // bytes: far more than every game filled in
const isObj = (v) => !!v && typeof v === "object" && !Array.isArray(v);
const isNums = (v) => Array.isArray(v) && v.every(Number.isFinite);

// ---------- what a file may hold ----------
// People send each other files, and what's in them ends up on the page: nothing that could be HTML, and only
// the shapes this page writes itself. Each part: what's usable of it, or null.
function plain(v) {
  if (typeof v === "string") return v.replace(/[<>"]/g, "").slice(0, 500);
  if (Array.isArray(v)) return v.map(plain);
  if (isObj(v)) return Object.fromEntries(Object.entries(v).filter(([k]) => k !== "__proto__").map(([k, x]) => [plain(k), plain(x)]));
  return v;
}
const isMon = (p) => isObj(p) && Number.isFinite(p.species) && (p.egg === true
  || (isNums(p.ivs) && isNums(p.moves) && (p.evs === undefined || isNums(p.evs)) && ["undefined", "string"].includes(typeof p.nickname)));
const isMons = (v) => Array.isArray(v) && v.every(isMon);
const isTeam = (v) => isMons(v) && v.length <= 6 && v.every((m) => Number.isFinite(m.level) && isNums(m.evs));
const list = (v, ok) => { const got = Array.isArray(v) ? plain(v.filter(ok)) : []; return got.length ? got : null; };
const PROGRESS = {
  done: (v) => list(v, (x) => typeof x === "string" && /^[iteg]\//.test(x)),
  caught: (v) => list(v, Number.isInteger),
  pins: (v) => {
    const got = Array.isArray(v) ? v.map(readPin).filter(Boolean) : [];
    return got.length ? got : null;
  },
  nuzlocke: (v) => {
    const got = isObj(v) ? Object.entries(plain(v)).filter(([, e]) => isObj(e) && Object.hasOwn(NUZ_STATUS, e.status)) : [];
    return got.length ? Object.fromEntries(got.map(([area, e]) => [area, { status: e.status, species: Number.isInteger(e.species) ? e.species : null }])) : null;
  },
  team: (v) => (isObj(v) && isTeam(v.team) && v.team.length
    ? plain({ team: v.team, badges: Number.isInteger(v.badges) ? v.badges : 0, starter: String(v.starter || ""), before: isTeam(v.before) ? v.before : null }) : null),
  save: (v) => (isObj(v) && typeof v.name === "string" && typeof v.map === "string" && isMons(v.party)
    && [v.x, v.y, v.hours, v.minutes, v.trainerId].every(Number.isFinite) && [v.owned, v.seen, v.flags].every(isNums)
    && (v.badges === undefined || Number.isInteger(v.badges)) && (v.money == null || Number.isFinite(v.money)) && (v.added === undefined || isNums(v.added))
    && (v.boxes === undefined || (Array.isArray(v.boxes) && v.boxes.every((b) => isObj(b) && isMons(b.mons))))
    && (v.bag === undefined || (isObj(v.bag) && Object.values(v.bag).every((p) => Array.isArray(p) && p.every((i) => isObj(i) && Number.isFinite(i.id) && Number.isFinite(i.qty)))))
    ? plain(v) : null),
  bases: (v) => {
    const got = isObj(v) ? Object.entries(plain(v)).filter(([, b]) => Array.isArray(b) && b.length && b.every((p) => isObj(p) && [p.d, p.x, p.y].every(Number.isInteger))) : [];
    return got.length ? Object.fromEntries(got) : null;
  },
};

// {game: {part: data}}, each part checked; games and parts with nothing in them are left out.
function readGames(games) {
  const out = {};
  for (const [game, parts] of Object.entries(isObj(games) ? games : {})) {
    if (!isObj(parts) || !/^[\w .'-]{1,80}$/.test(game) || game === "__proto__") continue;
    const got = Object.entries(PROGRESS).map(([part, read]) => [part, read(parts[part])]).filter(([, v]) => v);
    if (got.length) out[game] = Object.fromEntries(got);
  }
  return out;
}

// ---------- this browser ----------
// Everything is kept as pokemap:<part>:<game>, a secret base as pokemap:base:<game>:<base>.
function progressHere() {
  const games = {};
  for (const [key, text] of Object.entries(localStorage)) {
    const m = key.match(/^pokemap:(done|caught|nuzlocke|pins|team|save):(.+)$/) || key.match(/^pokemap:(base):(.+):([^:]+)$/);
    if (!m) continue;
    try {
      const mine = games[m[2]] ||= {}, v = JSON.parse(text);
      if (m[3]) (mine.bases ||= {})[m[3]] = v; else mine[m[1]] = v;
    } catch {} // not ours, or cut off
  }
  return readGames(games);
}

// The file's progress added to what's here. Ticks, checklists and pins are joined; where there's room for one
// thing only (an area's first encounter, the team, the save, a base), it's the file's.
function joinProgress(here, file) {
  const union = (a = [], b = []) => [...new Set([...a, ...b])], out = { ...here, ...file };
  if (here.done || file.done) out.done = union(here.done, file.done);
  if (here.pins || file.pins) {
    const have = new Set((file.pins || []).map((p) => p.id));
    out.pins = [...(here.pins || []).filter((p) => !have.has(p.id)), ...(file.pins || [])];
  }
  for (const part of ["nuzlocke", "bases"]) if (here[part] || file[part]) out[part] = { ...here[part], ...file[part] };
  // A save adds to the checklist, and "Forget" takes that off again: keep what you ticked yourself apart
  const mine = union([...uncatch(here.caught || [], here.save)], [...uncatch(file.caught || [], file.save)]);
  if (out.save) out.save = { ...out.save, added: (out.save.added || []).filter((sp) => !mine.includes(sp)) };
  const caught = union(mine, out.save && out.save.added);
  if (caught.length) out.caught = caught; else delete out.caught;
  return out;
}

// What the file would put in the place of something else, in words.
function replaces(here, file) {
  const other = (a, b) => a !== undefined && b !== undefined && JSON.stringify(a) !== JSON.stringify(b);
  const some = (part) => Object.keys(file[part] || {}).some((k) => other((here[part] || {})[k], file[part][k]));
  return [some("nuzlocke") && "Nuzlocke encounters", other(here.team, file.team) && "team", other(here.save, file.save) && "save file", some("bases") && "secret bases"].filter(Boolean);
}

// All of it or nothing: a browser without room keeps what it had.
function storeProgress(games) {
  const put = [];
  for (const [game, parts] of Object.entries(games)) {
    for (const [part, v] of Object.entries(parts)) {
      if (part === "bases") for (const [id, b] of Object.entries(v)) put.push([`pokemap:base:${game}:${id}`, b]);
      else put.push([`pokemap:${part}:${game}`, v]);
    }
  }
  const was = put.map(([key]) => [key, localStorage.getItem(key)]);
  try {
    for (const [key, v] of put) localStorage.setItem(key, JSON.stringify(v));
  } catch {
    for (const [key] of was) localStorage.removeItem(key);
    for (const [key, v] of was) if (v !== null) localStorage.setItem(key, v);
    throw new Error("This browser doesn't have enough room for it. Nothing was changed.");
  }
}

// ---------- the two buttons ----------
const amount = (n, one, many = `${one}s`) => (n ? `${n} ${n === 1 ? one : many}` : "");
const gameSummary = (p) => [amount((p.done || []).length, "thing ticked off", "things ticked off"), amount((p.caught || []).length, "Pokémon caught", "Pokémon caught"),
  amount(Object.keys(p.nuzlocke || {}).length, "Nuzlocke area"), amount((p.pins || []).length, "pin"), p.team && "your team", p.save && "your save file", amount(Object.keys(p.bases || {}).length, "secret base")].filter(Boolean).join(", ");

$("#progress-save").addEventListener("click", (e) => {
  e.preventDefault();
  const games = progressHere();
  if (!Object.keys(games).length) return alert("There's nothing to save yet. Tick something off, drop a pin or start a Nuzlocke first.");
  const now = new Date(), day = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([JSON.stringify({ app: "Better Town Map", progress: 1, saved: now.toISOString(), games })], { type: "application/json" }));
  a.download = `better-town-map-progress-${day}.json`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
});

async function readProgress(file) {
  const wrong = new Error("That isn't a progress file from Better Town Map. For your game's own save (.sav), use \"Load save file\".");
  if (file.size > PROGRESS_MAX) throw wrong;
  let got;
  try { got = JSON.parse(await file.text()); } catch { throw wrong; }
  if (isObj(got) && got.progress > 1) throw new Error("This file is from a newer version of Better Town Map. Reload the page and try again.");
  // A file of exported pins is fine too
  const games = readGames(isObj(got) && got.game && got.pins ? { [got.game]: { pins: got.pins } } : isObj(got) && got.progress ? got.games : null);
  if (!Object.keys(games).length) throw wrong;
  return { games, saved: new Date(got.saved) };
}

$("#progress-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const { games, saved } = await readProgress(file), here = progressHere(), names = Object.keys(games);
    const swaps = names.map((g) => [g, replaces(here[g] || {}, games[g])]).filter(([, what]) => what.length);
    const when = Number.isNaN(+saved) ? "" : `, saved on ${saved.toLocaleDateString("en", { day: "numeric", month: "long", year: "numeric" })}`;
    if (!confirm([`Load this progress${when}?`, names.map((g) => `${g}: ${gameSummary(games[g])}`).join("\n"), "It's added to what you have here.",
      swaps.length && `These are replaced by the file's:\n${swaps.map(([g, what]) => `${g}: ${what.join(", ")}`).join("\n")}`].filter(Boolean).join("\n\n"))) return;
    storeProgress(Object.fromEntries(names.map((g) => [g, joinProgress(here[g] || {}, games[g])])));
    await showProgress(games);
  } catch (err) {
    alert(err.message);
  }
});

// Opens the game again where you are, now with what was loaded.
async function showProgress(games) {
  const open = games[state.rom.game || state.rom.id];
  doneIn = null;
  sim.rom = null;
  if (open && open.nuzlocke && !nuzOn()) $("#opt-nuzlocke").click();
  if (open && open.pins && !pinsOn()) $("#opt-pins").click();
  if (open) { writeHash(); await selectRom(state.rom.id, readHash()); }
  setTimeout(busy(open ? "Your progress is loaded." : `Your progress is loaded. Open ${Object.keys(games).join(" or ")} to see it.`), 5000);
}
