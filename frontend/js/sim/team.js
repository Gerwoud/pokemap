// The team you try out: kept in this browser per game, filled from your save or by hand.
"use strict";

const sim = {
  rom: null,        // id of the game `data` belongs to
  data: null,       // /api/{rom}/battle
  team: [],         // [{species, level, ivs, evs, nature, ability, item, moves, name, own}]; own = moves picked by hand
  badges: 0,
  starter: "",      // which starter you chose: decides the rival's team
  foe: null,        // trainer id
  edit: -1,         // team slot being edited
  before: null,     // your own team while you try a trained one
};

const teamKey = () => `pokemap:team:${state.rom.game || state.rom.id}`;
function storeTeam() {
  localStorage.setItem(teamKey(), JSON.stringify({ team: sim.team, badges: sim.badges, starter: sim.starter, before: sim.before }));
}
async function loadSim() {
  if (sim.rom === state.rom.id) return;
  const rom = state.rom.id, data = await api(`/api/${rom}/battle`);
  if (rom !== state.rom.id) return;
  Object.assign(sim, { rom, data, team: [], badges: 0, starter: "", foe: null, edit: -1, before: null });
  try {
    const kept = JSON.parse(localStorage.getItem(teamKey()) || "null");
    if (kept) Object.assign(sim, { badges: kept.badges || 0, starter: kept.starter || "", before: kept.before || null, team: kept.team.filter((m) => data.species[m.species]) });
  } catch { /* start with an empty team */ }
  if (!sim.starter) sim.starter = starters()[0];
  if (!sim.team.length && state.save) teamFromSave();
}
const starters = () => (/^BP[RG]/.test(state.rom.code) ? ["Bulbasaur", "Charmander", "Squirtle"] : ["Treecko", "Torchic", "Mudkip"]);

function teamFromSave() {
  const s = state.save;
  sim.team = (s.party || []).filter((p) => !p.egg && sim.data.species[p.species]).map((p) => {
    const abilities = sim.data.species[p.species].abilities;
    return { species: p.species, level: levelOf(p) || 5, ivs: p.ivs, evs: p.evs, nature: p.nature || 0, happiness: p.happiness,
      ability: abilities[p.abilityBit] || abilities[0], item: p.item || 0, moves: p.moves, name: p.nickname, own: true };
  });
  sim.badges = ((state.npcs && state.npcs.badges) || []).filter((b) => saveFlag(b.flag)).length;
  sim.edit = -1;
  sim.before = null;
  storeTeam();
}

// The four moves a Pokémon would know at its level if you never taught it anything.
function usualMoves(species, level) {
  let out = [];
  for (const [lv, id] of sim.data.species[species].learn) if (lv <= level && !out.includes(id)) out = [...out, id].slice(-4);
  return out;
}
// Everything it can know: {level: by leveling up to now, later, other: TMs, tutors, eggs and earlier stages}
function movesFor(species, level) {
  const d = sim.data.species, now = new Set(), later = new Set(), other = new Set(d[species].other);
  for (const [lv, id] of d[species].learn) (lv <= level ? now : later).add(id);
  for (let sp = species, k = 0; k < 2; k++) {
    const before = Object.keys(d).find((x) => d[x].evolves.includes(+sp));
    if (!before) break;
    for (const [lv, id] of d[before].learn) if (lv <= level) other.add(id);
    for (const id of d[before].other) other.add(id);
    sp = before;
  }
  for (const id of now) { later.delete(id); other.delete(id); }
  for (const id of later) other.delete(id);
  return { now: [...now], later: [...later], other: [...other] };
}
function newMon(species, level) {
  return { species, level, ivs: Array(6).fill(15), evs: Array(6).fill(0), nature: 0, ability: sim.data.species[species].abilities[0] || 0, item: 0,
    moves: usualMoves(species, level), own: false };
}
const simName = (m) => m.name && m.name.toLowerCase() !== sim.data.species[m.species].name.toLowerCase() ? m.name : sim.data.species[m.species].name;

// ---------- the battles that matter ----------
// Every trainer you can meet with the teams it can have: id -> {t, label, teams: [{id, label}]}
function simFoe(id) {
  for (const list of Object.values(state.trainers.maps)) {
    for (const t of list) {
      const teams = [...(t.variants || [{ ...t, label: t.rematches ? "First battle" : "" }]).map((v) => ({ id: v.trainerId, label: v.label })),
        ...(t.rematches || []).map((r, i) => ({ id: r.trainerId, label: `Rematch ${i + 1}` }))];
      if (t.trainerId === id || teams.some((v) => v.id === id)) return { title: trainerTitle(t), pic: t.pic, teams };
    }
  }
  const t = sim.data.trainers[id];
  return t && { title: trainerTitle(t), pic: t.pic, teams: [{ id, label: "" }] };
}
const topLevel = (id) => Math.max(...sim.data.trainers[id].mons.map((m) => m.level));

// Gym leaders, the rival, team bosses, Elite Four and Champion, weakest first.
// Each with the badges you'd have by then.
function mainBattles() {
  const MAIN = new Set(["Leader", "Elite Four", "Champion", "Rival", "Boss", "Magma Leader", "Aqua Leader"]);
  const out = new Map();
  const mine = (v) => !v.label || !/chose/.test(v.label) || v.label.includes(`chose ${sim.starter}`);
  for (const list of Object.values(state.trainers.maps)) {
    for (const t of list) {
      if (!MAIN.has(t.class) && !(t.class === "Trainer" && ["Brendan", "May", "Wally", "Steven"].includes(t.name))) continue;
      const seen = new Set();
      for (const v of t.variants || [t]) {
        const nth = /^(\d)\w\w battle/.exec(v.label || "");
        if (!mine(v) || seen.has(nth && nth[1]) || /^Rematch/.test(v.label || "")) continue;
        seen.add(nth && nth[1]);
        out.set(v.trainerId, { id: v.trainerId, title: trainerTitle(t), leader: t.class === "Leader" });
      }
    }
  }
  // The Champion isn't placed on a map in these games.
  const last = Object.entries(sim.data.trainers).filter(([, t]) => t.class === "Champion" && Math.max(...t.mons.map((m) => m.level)) > 20).map(([id]) => +id);
  const k = last.length > 1 ? { Charmander: 0, Squirtle: 1, Bulbasaur: 2 }[sim.starter] || 0 : 0;
  if (last.length) out.set(last[k], { id: last[k], title: trainerTitle(sim.data.trainers[last[k]]), leader: false });
  const list = [...out.values()].map((b) => ({ ...b, level: topLevel(b.id) })).sort((a, b) => a.level - b.level);
  let badges = 0;
  for (const b of list) { b.badges = badges; if (b.leader) badges++; }
  return list;
}
