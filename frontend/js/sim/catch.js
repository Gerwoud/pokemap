// "What should I catch?": tries every Pokémon you can get by now in your team against the chosen trainer.
"use strict";

// Badges you need to get into each area, following the story of the original games: boats, guards
// and a sleeping Snorlax aren't walls the map could tell us about. Areas that aren't here
// open after the Elite Four, or need an event.
const STORY = {
  kanto: {
    0: "Pallet Town|Viridian City|Viridian Forest|Pewter City|Route 1|Route 2|Route 22",
    1: "Route 3|Route 4|Route 5|Route 6|Route 11|Route 24|Route 25|Mt. Moon|Cerulean City|Vermilion City|S.S. Anne|Diglett's Cave",
    // Cut, from the S.S. Anne, works with Misty's badge: east to Rock Tunnel. Celadon and the rest
    // come after Lt. Surge in the story; Saffron's guards let you through once you have Celadon's Tea.
    2: "Route 9|Route 10|Rock Tunnel",
    3: "Lavender Town|Route 7|Route 8|Celadon City|Rocket Hideout|Saffron City",
    // Snorlax blocks the way south until Mr. Fuji gives you the Poké Flute, at the top of the
    // Pokémon Tower; its ghosts only show themselves through the Silph Scope from the Rocket Hideout.
    4: "Pokémon Tower|Silph Co.|Route 12|Route 13|Route 14|Route 15|Route 16|Route 17|Route 18|Fuchsia City|Safari Zone",
    5: "Route 19|Route 20|Route 21|Seafoam Islands|Cinnabar Island|Pokémon Mansion|Power Plant",
    7: "One Island|Two Island|Three Island|Kindle Road|Treasure Beach|Cape Brink|Bond Bridge|Three Isle Port|Berry Forest|Mt. Ember|Mt. Ember (1)|Mt. Ember (2)|Mt. Ember (3)|Mt. Ember (4)|Mt. Ember (5)",
    8: "Route 23|Victory Road|Indigo Plateau",
    never: "Mt. Ember (6)|Mt. Ember (7)|Mt. Ember (8)|Mt. Ember (9)|Mt. Ember (10)|Mt. Ember (11)|Mt. Ember (12)|Pallet Town Oak's Lab",
  },
  hoenn: {
    0: "Littleroot Town|Oldale Town|Petalburg City|Petalburg Woods|Rustboro City|Route 101|Route 102|Route 103|Route 104|Route 116",
    1: "Rusturf Tunnel|Dewford Town|Route 106|Granite Cave|Slateport City|Route 109|Route 110|Mauville City|Route 117",
    3: "Route 112|Route 113|Route 114|Fiery Path|Fallarbor Town|Meteor Falls (1)|Mt. Chimney|Jagged Pass|Lavaridge Town",
    4: "Route 111|Mirage Tower|Rustboro City house (2)", // the desert needs the Go-Goggles; the house revives its fossil
    5: "Route 105|Route 107|Route 108|Route 115|Route 118|Route 119|Route 120|Route 121|Route 122|Route 123|Abandoned Ship|New Mauville|Fortree City|Lilycove City|Mt. Pyre|Safari Zone",
    6: "Route 124|Route 125|Route 126|Route 127|Mossdeep City|Shoal Cave|Magma Hideout|Aqua Hideout",
    7: "Underwater|Route 128|Route 129|Route 130|Route 131|Route 132|Route 133|Route 134|Pacifidlog Town|Seafloor Cavern|Sootopolis City|Cave Of Origin",
    8: "Ever Grande City|Victory Road|Meteor Falls (2)|Meteor Falls (3)|Meteor Falls (4)",
    never: "Littleroot Town Pokémon Lab|Route 101 gift|Mossdeep City house (4)|Safari Zone extension",
  },
};
// Maps whose name doesn't tell them apart: Emerald's Safari Zone extension (Johto Pokémon) only opens
// after the Hall of Fame, but is called "Safari Zone" like the rest.
const RENAMED = { BPEE: { "26.12": "Safari Zone extension", "26.13": "Safari Zone extension" } };
// What a way of finding Pokémon needs besides getting there: Surf's badge, and Rock Smash or a rod.
const MEANS = {
  kanto: { water: 5, rock_smash: 7, old_rod: 1, good_rod: 4, super_rod: 4 }, // both rods are behind Snorlax
  hoenn: { water: 5, rock_smash: 3, old_rod: 1, good_rod: 5, super_rod: 6 },
};
// HM moves with the badges by which you'd normally have them. TMs are left out: most exist only once.
const HM_MOVES = {
  kanto: { 15: 1, 19: 4, 57: 4, 70: 4, 249: 7 }, // Cut, Fly (Route 16, behind Snorlax), Surf, Strength, Rock Smash
  hoenn: { 15: 1, 249: 3, 70: 3, 57: 5, 19: 5, 291: 7, 127: 8 }, // and Dive, Waterfall
};
// Evolution stones: by which badge you can get each (Kanto: Mt. Moon and the Celadon store), and its name.
const STONES = {
  kanto: { 94: 1, 93: Infinity, 95: 3, 96: 3, 97: 3, 98: 3 },
  hoenn: { 95: 3, 96: 5, 97: 5, 98: 5, 94: 6, 93: 6 },
};
const STONE_NAMES = { 93: "Sun Stone", 94: "Moon Stone", 95: "Fire Stone", 96: "Thunderstone", 97: "Water Stone", 98: "Leaf Stone" };
const CATCH = { quick: 120, sure: 1000, best: 12, show: 5, wins: 0.6 };
const NOT_COUNTED = new Set([7, 8, 38]); // moves that knock out the user or need a sleeping target, and one-hit KOs

const storyOf = () => (/^BP[RG]/.test(state.rom.code) ? "kanto" : "hoenn");
// The badges needed for a place: its most exact name in the table, or Infinity.
function badgesFor(place) {
  let best = "", need = Infinity;
  for (const [n, names] of Object.entries(STORY[storyOf()])) {
    for (const name of names.split("|")) {
      if (name.length > best.length && (place === name || place.startsWith(`${name} `))) { best = name; need = n === "never" ? Infinity : +n; }
    }
  }
  return need;
}
function placeNames() {
  const names = new Map();
  // A building or floor on its own has its full name on the world: "Pallet Town Oak's Lab".
  for (const w of state.rom.worlds) for (const m of w.maps) names.set(m.key, w.maps.length > 1 ? m.name : w.name);
  for (const [key, name] of Object.entries(RENAMED[state.rom.code] || {})) if (names.has(key)) names.set(key, name);
  return names;
}

// Good odds, but an area you were in earlier beats a slightly better one further on.
const ease = (s) => s.chance / (1 + badgesFor(s.place) / 2);

// Everything you can get with these badges: species -> its best spot {species, key, place, how, chance, level, gift}
function catchable(badges) {
  const names = placeNames(), means = MEANS[storyOf()], out = new Map();
  const done = nuzOn() ? nuzData() : {}; // in a Nuzlocke an area gives one Pokémon
  const add = (spot) => {
    const old = out.get(spot.species);
    if (!old || ease(spot) > ease(old)) out.set(spot.species, spot);
  };
  for (const [key, e] of Object.entries(state.enc.maps)) {
    const place = names.get(key) || "";
    if (badgesFor(place) > badges || done[nuzArea(key)]) continue;
    for (const meth of e.methods) {
      if ((means[meth.method] || 0) > badges) continue;
      for (const m of meth.mons) add({ species: m.species, key, place, how: meth.label, chance: m.chance, level: Math.round((m.min + m.max) / 2) });
    }
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    const place = names.get(key) || "";
    if (badgesFor(place) > badges) continue;
    for (const ev of list) {
      if (!["gift", "wild", "prize"].includes(ev.kind) || badgesFor(`${place} ${ev.kind}`) > badges) continue;
      for (const m of ev.mons) if (m.level) add({ species: m.species, key, place, how: { gift: "Gift", wild: "One only", prize: "Game Corner prize" }[ev.kind], chance: 0, level: m.level, gift: true });
    }
  }
  return [...out.values()].filter((s) => sim.data.species[s.species]);
}

// What it is after training to a level: evolved where a level is enough, with the four moves
// that do most against this trainer out of those it learned on the way.
function trained(spot, level, foes, st) {
  let species = spot.species, from = spot.level;
  const evolved = [];
  // Your own Pokémon keep what they know, and a TM once taught can always be used again.
  const pool = new Set([...(spot.moves || usualMoves(species, from)), ...(spot.tms || [])]);
  for (;;) {
    let next = Object.entries(sim.data.species[species].evolvesAt).find(([sp, lv]) => lv <= level && sim.data.species[sp]);
    let stone = null;
    if (!next) { // a stone, once you can get one
      // A branch chosen for this spot (Eevee into Jolteon, say) is the only one; otherwise the first in reach.
      const all = Object.entries(sim.data.species[species].evolvesBy || {}).filter(([sp]) => sim.data.species[sp]);
      const ways = all.filter(([, item]) => (STONES[storyOf()][item] ?? Infinity) <= st.badges);
      const by = all.some(([sp]) => +sp === spot.branch) ? ways.find(([sp]) => +sp === spot.branch) : ways[0];
      if (by) {
        // Right away when the evolved form gains a type and learns attacks of it (Eevee into Jolteon);
        // otherwise after the strongest move it learns as it is, since most learn little after.
        const was = new Set(sim.data.species[species].types), to = sim.data.species[by[0]];
        const gains = to.learn.some(([lv, id]) => lv > 1 && sim.data.moves[id].power > 1 && !was.has(sim.data.moves[id].type) && to.types.includes(sim.data.moves[id].type));
        const strong = sim.data.species[species].learn.filter(([lv, id]) => lv >= from && lv <= 45 && sim.data.moves[id].power >= 80).map(([lv]) => lv);
        const at = gains ? from : Math.max(from, strong.length ? Math.min(...strong) : from);
        if (at <= level) { next = [by[0], at]; stone = by[1]; }
      }
    }
    if (next) evolved.push({ to: +next[0], at: Math.max(from, next[1]), stone });
    const until = next ? Math.max(from, next[1]) : level;
    for (const [lv, id] of sim.data.species[species].learn) if (lv > from && lv <= until) pool.add(id);
    if (!next) break;
    from = until;
    species = +next[0];
    for (const [lv, id] of sim.data.species[species].learn) if (lv === from) pool.add(id);
  }
  // HMs you'd have by now: they can be taught to a Pokémon you've had all along just as well.
  for (const [id, need] of Object.entries(HM_MOVES[storyOf()])) if (st.badges >= need && sim.data.species[species].other.includes(+id)) pool.add(+id);
  // TMs within reach, by number, when the caller allows them (only the research studies do so far)
  for (const n of spot.tmsInReach || []) if ((sim.data.species[species].tms || []).includes(n)) pool.add(sim.data.tmMoves[n - 1]);
  // Moves the engine leaves out (Psych Up, Bide, ...) would only fail: they don't take a slot.
  for (const id of [...pool]) if (BT.LEFT_OUT.has(sim.data.moves[id].effect)) pool.delete(id);
  const mon = newMon(species, level), me = Object.assign(BT.makeMon(sim.data, mon), { mine: true });
  const hurt = [...pool].filter((id) => !NOT_COUNTED.has(sim.data.moves[id].effect))
    .map((id) => ({ id, on: foes.map((f) => Math.min(1, BT.expected(sim.data, id, me, f, st) / f.max)) }));
  const best = foes.map(() => 0), moves = [], risky = (id) => NOT_COUNTED.has(sim.data.moves[id].effect);
  while (moves.length < 4) {
    const gain = (m) => m.on.reduce((sum, d, i) => sum + Math.max(0, d - best[i]), 0);
    const top = hurt.filter((m) => !moves.includes(m.id)).sort((a, b) => gain(b) - gain(a))[0];
    if (!top || gain(top) < 0.01) break;
    moves.push(top.id);
    top.on.forEach((d, i) => { best[i] = Math.max(best[i], d); });
  }
  // Slots still free: attacks first, the most damage first, so a second attack is there when
  // the best one takes two turns or misses; then the rest, the latest learned first.
  const raw = new Map(hurt.map((m) => [m.id, foes.reduce((sum, f) => sum + BT.expected(sim.data, m.id, me, f, st) / f.max, 0)]));
  const rest = [...pool].reverse().sort((a, b) => risky(a) - risky(b) || (raw.get(b) || 0) - (raw.get(a) || 0));
  for (const id of rest) if (moves.length < 4 && !moves.includes(id)) moves.push(id);
  return { ...mon, moves, own: true, branch: spot.branch, tmsInReach: spot.tmsInReach, evolved: [...(spot.evolved || []), ...evolved] };
}

// ---------- trying them out ----------
let catchRun = 0;
async function simCatch() {
  const run = ++catchRun, box = $("#sim-catch"), id = sim.foe, team = sim.team, badges = sim.badges;
  const stale = () => run !== catchRun || !box.isConnected || sim.team !== team || $("#sim").hidden;
  const theirs = sim.data.trainers[id].mons, foes = theirs.map((m) => BT.makeMon(sim.data, m)), st = { badges };
  const usual = Math.round(team.reduce((a, m) => a + m.level, 0) / team.length);
  const total = foes.reduce((a, f) => a + f.max, 0);
  box.hidden = false;
  box.innerHTML = `<div class="dex-sec">What should I catch?</div><p class="sim-empty">Trying everything you can catch…</p>`;
  box.scrollIntoView({ behavior: "smooth", block: "nearest" });

  const top = topLevel(id), have = new Set(team.map((m) => m.species));
  const spots = catchable(badges).filter((s) => s.level <= top && !have.has(s.species));
  const rate = async (mine, n) => {
    const r = await simRun("rate", id, { n, badges, mine });
    return { win: r.wins / r.n, hurt: r.mons.reduce((a, m) => a + m.dealt, 0) / total, left: r.left, mons: r.mons };
  };
  // Winning counts most; when that's a tie, how much you hurt them and who's left.
  const score = (r) => r.win * 100 + r.hurt * 5 + r.left * 0.5;
  // Your own team trained up to a level: evolved where leveling does it, still itself otherwise.
  const grow = (level) => team.map((m) => {
    if (m.level >= level) return m;
    const g = trained(m, level, foes, st), from = sim.data.species[m.species].abilities, to = sim.data.species[g.species].abilities;
    return { ...m, species: g.species, level, moves: g.moves, own: true, ability: to[Math.max(0, from.indexOf(m.ability))] || to[0] || 0 };
  });
  // How a team does without help. A full team gives up the one that does least.
  const without = async (mine) => {
    const now = await rate(mine, CATCH.sure);
    const out = mine.length < 6 ? -1 : now.mons.map((m, i) => [m.dealt, i]).sort((a, b) => a[0] - b[0])[0][1];
    return { mine, now, out, rest: mine.filter((_, i) => i !== out) };
  };
  const join = (base, mon, first) => (first ? [mon, ...base.rest] : [...base.rest, mon]);
  // Every catch at one level, best first; null when something else was asked meanwhile.
  const tryAll = async (level, base, what) => {
    const options = new Map(), own = new Set(base.mine.map((m) => m.species));
    for (const spot of spots) { // one entry per family: the spot that's easiest to use
      const mon = trained(spot, Math.max(level, spot.level), foes, st), old = options.get(mon.species);
      if (!own.has(mon.species) && (!old || ease(spot) > ease(old.spot))) options.set(mon.species, { spot, mon });
    }
    const all = [...options.values()];
    let tried = [];
    for (let k = 0; k < all.length; k += 4) { // a few at a time, so changing your mind stops it
      if (stale()) return null;
      box.lastChild.textContent = `${what}… ${k} of ${all.length}`;
      tried.push(...await Promise.all(all.slice(k, k + 4).flatMap((o) => [true, false].map(async (first) => {
        const mine = join(base, o.mon, first);
        return { ...o, first, mine, r: await rate(mine, CATCH.quick) };
      }))));
    }
    if (stale()) return null;
    const seen = new Set();
    tried = tried.sort((a, b) => score(b.r) - score(a.r)).filter((o) => !seen.has(o.mon.species) && seen.add(o.mon.species)).slice(0, CATCH.best);
    await Promise.all(tried.map(async (o) => { o.r = await rate(o.mine, CATCH.sure); }));
    if (stale()) return null;
    tried = tried.filter((o) => score(o.r) > score(base.now) + 0.5).sort((a, b) => score(b.r) - score(a.r));
    return { list: tried, count: all.length };
  };

  let base = await without(team), level = usual;
  let found = await tryAll(usual, base, "Trying everything you can catch");
  if (!found) return;
  const wins = (list) => list.some((o) => o.r.win >= CATCH.wins);
  // Nothing wins as you are now. Many only learn the move that matters later (Mankey's Low Kick
  // against Brock), so look for the lowest level, up to the trainer's own, where one does.
  if (base.now.win < CATCH.wins && !wins(found.list) && top > usual) {
    base = await without(grow(top));
    level = top;
    found = await tryAll(top, base, "Trying them with training");
    if (!found) return;
    if (wins(found.list) || base.now.win >= CATCH.wins) {
      const best = found.list.slice(0, 6);
      let lo = usual + 1, hi = top;
      while (lo < hi) {
        if (stale()) return;
        box.lastChild.textContent = "Looking for the level you need…";
        const mid = (lo + hi) >> 1, mine = grow(mid), then = { rest: mine.filter((_, i) => i !== base.out) };
        const rates = await Promise.all([rate(mine, CATCH.quick * 2), ...best.map((o) => rate(join(then, trained(o.spot, Math.max(mid, o.spot.level), foes, st), o.first), CATCH.quick * 2))]);
        if (rates.some((r) => r.win >= CATCH.wins)) hi = mid; else lo = mid + 1;
      }
      if (hi < top) {
        base = await without(grow(hi));
        level = hi;
        found = await tryAll(hi, base, `Trying them at level ${hi}`);
        if (!found) return;
      }
    }
  }
  sim.finds = found.list.slice(0, CATCH.show);
  sim.findsTrained = level > usual;
  box.innerHTML = catchHtml(sim.finds, base.now, { tried: found.count, badges, out: base.out < 0 ? null : base.mine[base.out], usual, level });
}

const percent = (x) => (x > 0 && x < 0.01 ? "under 1%" : x < 1 && x > 0.99 ? "over 99%" : `${Math.round(x * 100)}%`);
function catchHtml(good, now, { tried, badges, out, usual, level }) {
  const training = level > usual;
  const head = `<div class="dex-sec">What should I catch?<small>${tried} Pokémon tried, all within reach with ${badges} badge${badges === 1 ? "" : "s"}</small></div>`;
  const note = `<p class="sim-note">${training ? `Everyone is trained to level ${level}, your own Pokémon too` : `Trained to your team's level (${usual})`}, with moves they learn by leveling and HMs you'd have by now, but no TMs. Where you can go follows the story, so a spot can still be a detour.${nuzOn() ? " Areas you've already used in your Nuzlocke are left out." : ""}</p>`;
  const say = (text) => `<p class="sim-empty">${text}</p>`;
  if (!tried) return head + say("There's nothing new to catch yet.");
  if (!good.length) return head + say(now.win >= CATCH.wins ? training ? `Nobody new: train your own team to level ${level} and it wins ${percent(now.win)}.` : "Nobody new: your team already wins this." : `Nothing you can catch now makes a real difference${training ? `, even at level ${level}` : ""}.`) + note;
  const intro = training
    ? `Nothing wins at your team's level (${usual}). <b class="train">Train everyone to level ${level}</b>: your own team then wins ${percent(now.win)}${good[0].r.win >= CATCH.wins ? ", and with one of these:" : ". Even one of these isn't enough, but they get furthest:"}`
    : good.every((o) => o.r.win < 0.1) ? "Nobody turns this around yet, but these get furthest." : "";
  return `${head}${intro ? say(intro) : ""}
    <ol class="sim-finds">${good.map((o, i) => {
      const sp = o.spot.species, name = sim.data.species[sp].name, became = o.mon.species !== sp ? sim.data.species[o.mon.species].name : "";
      const color = o.r.win >= 0.7 ? "good" : o.r.win >= 0.4 ? "mid" : "bad";
      return `<li><img src="${iconUrl(sp)}" alt="" width="32" height="32">
        <div><b>${esc(name)}</b>${became ? ` <small>${esc(became)} by level ${o.mon.level}</small>` : ""}
          <small class="where">${esc(o.spot.place)} · ${esc(o.spot.how)}${o.spot.gift ? "" : ` · ${o.spot.chance}%`} · Lv ${o.spot.level}</small>
          <small>${o.mon.moves.map((id) => esc(moveName(id))).join(" · ")}${o.first ? " · send it out first" : ""}${out ? ` · instead of ${esc(simName(out))}` : ""}</small></div>
        <span class="sim-gain">${percent(now.win)} → <b class="${color}">${percent(o.r.win)}</b></span>
        <span class="sim-buttons"><button type="button" data-find="${i}">Show on map</button><button type="button" data-try="${i}">${training ? "Try this team" : "Add to team"}</button></span></li>`;
    }).join("")}</ol>${note}`;
}

$("#sim").addEventListener("click", async (e) => {
  const show = e.target.closest("[data-find]"), take = e.target.closest("[data-try]");
  if (show) {
    const { spot } = sim.finds[+show.dataset.find];
    closeSim();
    if (spot.gift) return goToMap(spot.key);
    await goToMap(spot.key);
    state.heat = spot.species;
    drawHeat(state.world);
    fitHeat({ keys: [spot.key] });
    writeHash();
  }
  if (take) {
    if (sim.findsTrained && !sim.before) sim.before = sim.team; // to go back to
    sim.team = sim.finds[+take.dataset.try].mine;
    sim.edit = -1;
    simChanged();
    $("#sim").scrollTop = 0;
  }
});
