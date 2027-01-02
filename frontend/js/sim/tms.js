// "Which TM should I teach?": tries every attacking TM you can get by now on each of your Pokémon
// that can learn it, in place of the move it can best do without.
"use strict";

const TMS = { quick: 200, sure: 1000, best: 10, show: 5, tries: 16 };

// TM number -> the easiest place to get it: {badges, key, place, how, x, y, buy}.
// A gym leader's TM only counts once you've beaten them, and none before the battle against `foe`.
function tmSources(foe = sim.foe) {
  const names = placeNames(), out = new Map();
  const leaders = new Map(mainBattles().filter((b) => b.leader).map((b) => [b.id, b.badges + 1]));
  const add = (name, key, how, need, at, buy = false) => {
    const m = /^TM(\d\d)/.exec(name || "");
    if (!m || need === Infinity) return;
    const old = out.get(+m[1]);
    // The fewest badges first; then something you can buy again over something there's one of.
    if (!old || need < old.badges || (need === old.badges && buy && !old.buy)) {
      out.set(+m[1], { badges: need, key, place: names.get(key) || mapName(key), how, x: at.x, y: at.y, buy });
    }
  };
  const placeBadges = (key) => badgesFor(names.get(key) || "");
  for (const [key, list] of Object.entries(state.items.maps)) {
    for (const it of list) add(it.name, key, it.hidden ? "Hidden item" : "Item ball", placeBadges(key), it);
  }
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) {
      if (!t.gives) continue;
      const ids = (t.variants || [t]).map((v) => v.trainerId);
      if (ids.includes(foe)) continue; // you get it after this battle
      const leader = ids.map((id) => leaders.get(id)).find((n) => n !== undefined);
      for (const g of t.gives) add(g.name, key, `From ${t.name}`, leader ?? placeBadges(key), t);
    }
  }
  for (const [key, ppl] of Object.entries(state.npcs.maps)) {
    for (const n of ppl.npcs) {
      for (const g of n.gives || []) add(g.name, key, g.coins ? `${g.coins} coins` : "Gift", placeBadges(key), n, !!g.coins);
    }
  }
  for (const [key, list] of Object.entries(state.events.maps)) {
    for (const ev of list) {
      if (ev.kind === "shop") for (const it of ev.items) add(it.name, key, `Shop · ${money(it.price)}`, Math.max(placeBadges(key), it.badges || 0), ev, true);
    }
  }
  return out;
}

// How much of each foe's HP a set of moves takes in one hit, added up over the foes.
function tmCover(me, moves, foes, st) {
  return foes.reduce((sum, f) => sum + Math.max(0, ...moves.map((id) => (NOT_COUNTED.has(sim.data.moves[id].effect) ? 0
    : Math.min(1, BT.expected(sim.data, id, me, f, st) / f.max)))), 0);
}

// Every attacking TM one of your Pokémon could learn now, with the move it would replace,
// most promising first. Your side always picks the move that hurts most, so a Toxic or a
// Calm Mind would never be used here and isn't tried.
function tmOptions(team, foes, st, sources, used = new Set()) {
  const out = [];
  team.forEach((m, i) => {
    const me = Object.assign(BT.makeMon(sim.data, m), { mine: true }), now = tmCover(me, m.moves, foes, st);
    for (const n of sim.data.species[m.species].tms || []) {
      const src = sources.get(n), id = sim.data.tmMoves[n - 1], mv = sim.data.moves[id];
      if (!src || src.badges > st.badges || (used.has(n) && !src.buy) || m.moves.includes(id) || mv.power <= 1 || NOT_COUNTED.has(mv.effect)) continue;
      let best = null;
      for (let k = m.moves.length < 4 ? -1 : 0; k < m.moves.length; k++) {
        const moves = k < 0 ? [...m.moves, id] : m.moves.map((x, j) => (j === k ? id : x));
        const c = tmCover(me, moves, foes, st);
        if (!best || c > best.c) best = { moves, c, out: k < 0 ? 0 : m.moves[k] };
        if (k < 0) break; // a free slot: nothing to give up
      }
      if (best.c > now + 0.02) out.push({ i, n, id, src, moves: best.moves, out: best.out, gain: best.c - now });
    }
  });
  return out.sort((a, b) => b.gain - a.gain);
}

let tmRun = 0;
async function simTms() {
  const run = ++tmRun, box = $("#sim-tms"), id = sim.foe, team = sim.team, badges = sim.badges;
  const stale = () => run !== tmRun || !box.isConnected || sim.team !== team || $("#sim").hidden;
  box.hidden = false;
  box.innerHTML = `<div class="dex-sec">Which TM should I teach?</div><p class="sim-empty">Trying every TM you can get…</p>`;
  box.scrollIntoView({ behavior: "smooth", block: "nearest" });
  if (!team.length) { box.lastChild.textContent = "Add some Pokémon to your team first."; return; }

  const foes = sim.data.trainers[id].mons.map((m) => BT.makeMon(sim.data, m)), st = { badges };
  const total = foes.reduce((a, f) => a + f.max, 0);
  const rate = async (mine, n) => {
    const r = await simRun("rate", id, { n, badges, mine });
    return { win: r.wins / r.n, hurt: r.mons.reduce((a, m) => a + m.dealt, 0) / total, left: r.left };
  };
  const score = (r) => r.win * 100 + r.hurt * 5 + r.left * 0.5; // as for catches
  const sources = tmSources();
  const options = tmOptions(team, foes, st, sources);
  const now = await rate(team, TMS.sure);
  if (stale()) return;
  const teach = (o) => team.map((m, i) => (i === o.i ? { ...m, moves: o.moves, tms: [...(m.tms || []), o.id], own: true } : m));

  let tried = [];
  const first = options.slice(0, TMS.tries);
  for (let k = 0; k < first.length; k += 4) { // a few at a time, so changing your mind stops it
    if (stale()) return;
    box.lastChild.textContent = `Trying every TM you can get… ${k} of ${first.length}`;
    tried.push(...await Promise.all(first.slice(k, k + 4).map(async (o) => ({ ...o, mine: teach(o), r: await rate(teach(o), TMS.quick) }))));
  }
  tried = tried.sort((a, b) => score(b.r) - score(a.r)).slice(0, TMS.best);
  await Promise.all(tried.map(async (o) => { o.r = await rate(o.mine, TMS.sure); }));
  if (stale()) return;
  sim.tmFinds = tried.filter((o) => score(o.r) > score(now) + 0.5).sort((a, b) => score(b.r) - score(a.r)).slice(0, TMS.show);
  box.innerHTML = tmHtml(sim.tmFinds, now, { options: options.length, badges, team });
}

function tmHtml(good, now, { options, badges, team }) {
  const head = `<div class="dex-sec">Which TM should I teach?<small>${options} TM${options === 1 ? "" : "s"} your team can learn with ${badges} badge${badges === 1 ? "" : "s"}</small></div>`;
  const note = `<p class="sim-note">Only attacking TMs: in these battles your Pokémon always pick the move that hurts most. Where you get each TM follows the story, so a spot can still be a detour. Most TMs exist only once: teach each to one Pokémon.</p>`;
  const say = (text) => `<p class="sim-empty">${text}</p>`;
  if (!options) return head + say("None of your Pokémon can learn a TM that's within reach and better than what they know.") + note;
  if (!good.length) return head + say(now.win >= CATCH.wins ? "Your team already wins this; no TM makes a real difference." : "No TM you can get now makes a real difference here.") + note;
  return `${head}<ol class="sim-finds">${good.map((o, i) => {
    const m = team[o.i], color = o.r.win >= 0.7 ? "good" : o.r.win >= 0.4 ? "mid" : "bad";
    const once = o.src.buy ? "" : " · only one";
    return `<li><img src="${iconUrl(m.species)}" alt="" width="32" height="32">
      <div><b>TM${String(o.n).padStart(2, "0")} ${esc(moveName(o.id))}</b> <small>for ${esc(simName(m))}${o.out ? `, instead of ${esc(moveName(o.out))}` : ""}</small>
        <small class="where">${esc(o.src.place)} · ${esc(o.src.how)}${once}</small>
        <small>${o.moves.map((id) => esc(moveName(id))).join(" · ")}</small></div>
      <span class="sim-gain">${percent(now.win)} → <b class="${color}">${percent(o.r.win)}</b></span>
      <span class="sim-buttons"><button type="button" data-tm-find="${i}">Show on map</button><button type="button" data-tm-teach="${i}">Teach it</button></span></li>`;
  }).join("")}</ol>${note}`;
}

$("#sim").addEventListener("click", async (e) => {
  const show = e.target.closest("[data-tm-find]"), take = e.target.closest("[data-tm-teach]");
  if (show) {
    const { src } = sim.tmFinds[+show.dataset.tmFind];
    closeSim();
    await goToItem(src.key, src.x, src.y);
  }
  if (take) {
    sim.team = sim.tmFinds[+take.dataset.tmTeach].mine;
    sim.edit = -1;
    simChanged();
    $("#sim").scrollTop = 0;
  }
});
