// "What should I catch?": tries every Pokémon you can get by now in your team against the chosen trainer.
"use strict";

// Badges you need to get into each area, following the story of the original games: boats, guards
// and a sleeping Snorlax aren't walls the map could tell us about. Areas that aren't here
// open after the Elite Four, or need an event.
const STORY = {
  kanto: {
    0: "Pallet Town|Viridian City|Viridian Forest|Pewter City|Route 1|Route 2|Route 22",
    1: "Route 3|Route 4|Route 5|Route 6|Route 11|Route 24|Route 25|Mt. Moon|Cerulean City|Vermilion City|S.S. Anne|Diglett's Cave",
    2: "Route 7|Route 8|Route 9|Route 10|Route 12|Route 13|Route 14|Route 15|Route 16|Route 17|Route 18|Rock Tunnel|Pokémon Tower|Celadon City|Saffron City|Silph Co.|Fuchsia City|Safari Zone",
    5: "Route 19|Route 20|Route 21|Seafoam Islands|Cinnabar Island|Pokémon Mansion|Power Plant",
    7: "One Island|Two Island|Three Island|Kindle Road|Treasure Beach|Cape Brink|Bond Bridge|Three Isle Port|Berry Forest|Mt. Ember|Mt. Ember (1)|Mt. Ember (2)|Mt. Ember (3)|Mt. Ember (4)|Mt. Ember (5)",
    8: "Route 23|Victory Road",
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
    never: "Littleroot Town Pokémon Lab|Route 101 gift|Mossdeep City house (4)",
  },
};
// What a way of finding Pokémon needs besides getting there: Surf's badge, and Rock Smash or a rod.
const MEANS = {
  kanto: { water: 5, rock_smash: 7, old_rod: 1, good_rod: 2, super_rod: 2 },
  hoenn: { water: 5, rock_smash: 3, old_rod: 1, good_rod: 5, super_rod: 6 },
};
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
  const pool = new Set(usualMoves(species, from));
  for (;;) {
    const next = Object.entries(sim.data.species[species].evolvesAt).find(([sp, lv]) => lv <= level && sim.data.species[sp]);
    const until = next ? Math.max(from, next[1]) : level;
    for (const [lv, id] of sim.data.species[species].learn) if (lv > from && lv <= until) pool.add(id);
    if (!next) break;
    from = until;
    species = +next[0];
    for (const [lv, id] of sim.data.species[species].learn) if (lv === from) pool.add(id);
  }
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
  for (const id of [...pool].reverse().sort((a, b) => risky(a) - risky(b))) if (moves.length < 4 && !moves.includes(id)) moves.push(id);
  return { ...mon, moves, own: true };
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

  const have = new Set(team.map((m) => m.species)), top = topLevel(id);
  const spots = catchable(badges).filter((s) => s.level <= top && !have.has(s.species));
  // One entry per family as it would be at a level: the spot that's easiest to use.
  const optionsAt = (level) => {
    const options = new Map();
    for (const spot of spots) {
      const mon = trained(spot, Math.max(level, spot.level), foes, st), old = options.get(mon.species);
      if (have.has(mon.species)) continue;
      if (!old || ease(spot) > ease(old.spot)) options.set(mon.species, { spot, mon });
    }
    return [...options.values()];
  };
  const rate = async (mine, n) => {
    const r = await simRun("rate", id, { n, badges, mine });
    return { win: r.wins / r.n, hurt: r.mons.reduce((a, m) => a + m.dealt, 0) / total, left: r.left, mons: r.mons };
  };
  const now = await rate(team, CATCH.sure);
  // With a full team it takes the place of the one that does least, but never of your best.
  const out = team.length < 6 ? -1 : now.mons.map((m, i) => [m.dealt, i]).sort((a, b) => a[0] - b[0])[0][1];
  const rest = team.filter((_, i) => i !== out);
  // Winning counts most; when that's a tie, how much you hurt them and who's left.
  const score = (r) => r.win * 100 + r.hurt * 5 + r.left * 0.5;
  const place = (o, mon) => (o.first ? [mon, ...rest] : [...rest, mon]);
  // Everything at one level, best first; null when something else was asked meanwhile.
  const tryAll = async (all, what) => {
    let tried = [];
    for (let k = 0; k < all.length; k += 4) { // a few at a time, so changing your mind stops it
      if (stale()) return null;
      box.lastChild.textContent = `${what}… ${k} of ${all.length}`;
      tried.push(...await Promise.all(all.slice(k, k + 4).flatMap((o) => [true, false].map(async (first) => {
        const mine = place({ first }, o.mon);
        return { ...o, first, mine, r: await rate(mine, CATCH.quick) };
      }))));
    }
    if (stale()) return null;
    const seen = new Set();
    tried = tried.sort((a, b) => score(b.r) - score(a.r)).filter((o) => !seen.has(o.mon.species) && seen.add(o.mon.species)).slice(0, CATCH.best);
    await Promise.all(tried.map(async (o) => { o.r = await rate(o.mine, CATCH.sure); }));
    return stale() ? null : tried;
  };
  const better = (list) => list.filter((o) => score(o.r) > score(now) + 0.5).sort((a, b) => score(b.r) - score(a.r));

  const all = optionsAt(usual);
  let good = await tryAll(all, "Trying everything you can catch"), training = false;
  if (!good) return;
  good = better(good);
  // Nothing wins as you are now: many only learn the move that matters a few levels later
  // (Mankey's Low Kick against Brock), so train the new one, up to the trainer's own level.
  if (now.win < CATCH.wins && !(good.length && good[0].r.win >= CATCH.wins) && top > usual) {
    const grown = await tryAll(optionsAt(top), "Trying them with some training");
    if (!grown) return;
    const able = better(grown).filter((o) => o.r.win >= CATCH.wins);
    await Promise.all(able.map(async (o) => {
      let lo = Math.max(usual, o.spot.level), hi = o.mon.level;
      while (lo < hi) { // the lowest level that does it
        const mid = (lo + hi) >> 1, r = await rate(place(o, trained(o.spot, mid, foes, st)), CATCH.quick * 2);
        if (r.win >= CATCH.wins) hi = mid; else lo = mid + 1;
      }
      o.mon = trained(o.spot, hi, foes, st);
      o.mine = place(o, o.mon);
      o.r = await rate(o.mine, CATCH.sure);
    }));
    if (stale()) return;
    const list = able.length ? able.sort((a, b) => a.mon.level - b.mon.level || score(b.r) - score(a.r)) : better(grown);
    if (list.length && (able.length || !good.length || score(list[0].r) > score(good[0].r) + 5)) { good = list; training = true; }
  }
  good = good.slice(0, CATCH.show);
  sim.finds = good;
  box.innerHTML = catchHtml(good, now, { tried: all.length, badges, out: out < 0 ? null : team[out], usual, top, training });
}

const percent = (x) => (x > 0 && x < 0.01 ? "under 1%" : x < 1 && x > 0.99 ? "over 99%" : `${Math.round(x * 100)}%`);
function catchHtml(good, now, { tried, badges, out, usual, top, training }) {
  const head = `<div class="dex-sec">What should I catch?<small>${tried} Pokémon tried, all within reach with ${badges} badge${badges === 1 ? "" : "s"}</small></div>`;
  const note = `<p class="sim-note">${training ? "The rest of your team stays as it is; only the new one is trained" : `Trained to your team's level (${usual})`}, with moves it learns by itself. Where you can go follows the story, so a spot can still be a detour.${nuzOn() ? " Areas you've already used in your Nuzlocke are left out." : ""}</p>`;
  if (!good.length) return `${head}<p class="sim-empty">${tried ? now.win >= 0.95 ? "Nobody new: your team already wins this." : `Nothing you can catch now makes a real difference${top > usual ? `, even trained to level ${top}` : ""}.` : "There's nothing new to catch yet."}</p>${tried ? note : ""}`;
  return `${head}${training ? `<p class="sim-empty">${good[0].r.win >= CATCH.wins ? `Nothing wins at your team's level (${usual}) yet. Catch one of these and train it:` : `Nobody turns this around alone, even at level ${top}, but these get furthest.`}</p>` : good.every((o) => o.r.win < 0.1) ? `<p class="sim-empty">Nobody turns this around at level ${usual}, but these get furthest.</p>` : ""}
    <ol class="sim-finds">${good.map((o, i) => {
      const sp = o.spot.species, name = sim.data.species[sp].name, became = o.mon.species !== sp ? sim.data.species[o.mon.species].name : "";
      const color = o.r.win >= 0.7 ? "good" : o.r.win >= 0.4 ? "mid" : "bad";
      return `<li><img src="${iconUrl(sp)}" alt="" width="32" height="32">
        <div><b>${esc(name)}</b>${training ? ` <b class="train">train to Lv ${o.mon.level}</b>` : ""}${became ? ` <small>${esc(became)} by level ${o.mon.level}</small>` : ""}
          <small class="where">${esc(o.spot.place)} · ${esc(o.spot.how)}${o.spot.gift ? "" : ` · ${o.spot.chance}%`} · Lv ${o.spot.level}</small>
          <small>${o.mon.moves.map((id) => esc(moveName(id))).join(" · ")}${o.first ? " · send it out first" : ""}${out ? ` · instead of ${esc(simName(out))}` : ""}</small></div>
        <span class="sim-gain">${percent(now.win)} → <b class="${color}">${percent(o.r.win)}</b></span>
        <span class="sim-buttons"><button type="button" data-find="${i}">Show on map</button><button type="button" data-try="${i}">Add to team</button></span></li>`;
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
    sim.team = sim.finds[+take.dataset.try].mine;
    sim.edit = -1;
    simChanged();
    $("#sim").scrollTop = 0;
  }
});
