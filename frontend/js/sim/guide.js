// "My guidebook": the hard battles of the game in story order, each with the team you'd have by then,
// the level that wins, and what to catch when that isn't enough. Built from the simulator, printed
// as a booklet in a new window (the browser's "Save as PDF" makes the file).
"use strict";

const GUIDE = { wins: 0.7, quick: 200, sure: 1000, over: 6 }; // over: levels above their best before we look for help

// Your team trained to a level: evolved where leveling does it, moves picked for this trainer.
function growTeam(team, level, foes, st) {
  return team.map((m) => {
    if (m.level >= level) return m;
    const g = trained(m, level, foes, st), from = sim.data.species[m.species].abilities, to = sim.data.species[g.species].abilities;
    return { ...m, species: g.species, level, moves: g.moves, own: true, ability: to[Math.max(0, from.indexOf(m.ability))] || to[0] || 0 };
  });
}

// Where a trainer stands, by the name of the place.
function trainerPlace(id) {
  const names = placeNames();
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) {
      const ids = [t.trainerId, ...(t.variants || []).map((v) => v.trainerId)];
      if (ids.includes(id)) return names.get(key) || "";
    }
  }
  return "";
}

// A Pokémon and everything it evolves from or into.
function familyOf(species) {
  const fam = new Set([species]);
  for (let grew = true; grew;) {
    grew = false;
    for (const [sp, d] of Object.entries(sim.data.species)) {
      const to = Object.keys(d.evolvesAt || {}).map(Number);
      if (!fam.has(+sp) && to.some((x) => fam.has(x))) { fam.add(+sp); grew = true; }
      if (fam.has(+sp)) for (const x of to) if (!fam.has(x)) { fam.add(x); grew = true; }
    }
  }
  return fam;
}
// The spot for one Pokémon, or for the first of its family that can be caught.
function spotFor(species, badges) {
  const fam = familyOf(species);
  return catchable(badges).filter((s) => fam.has(s.species)).sort((a, b) => ease(b) - ease(a))[0] || null;
}

async function planGuide({ starter, wishes = [], helpers = true, progress = () => {} }) {
  await loadSim();
  const byName = (n) => +Object.keys(sim.data.species).find((k) => sim.data.species[k].name === n);
  sim.starter = starter;
  let team = [{ ...newMon(byName(starter), 5), name: "" }], level = 5;
  const rate = async (id, mine, badges, n) => {
    const r = await simRun("rate", id, { n, badges, mine });
    return { win: r.wins / r.n, mons: r.mons, left: r.left };
  };
  const battles = mainBattles(), pages = [], shownEvos = new Set();
  // Once you face the Elite Four you can't leave to catch anything: their five battles count as one.
  const e4 = battles.findIndex((b) => /^Elite Four/.test(b.title));
  const typesOf = (sp) => new Set(sim.data.species[sp].types);
  const overlap = (sp, mine) => mine.filter((m) => [...typesOf(sp)].some((t) => typesOf(m.species).has(t))).length;
  let opened = -1;
  const usedTms = new Set(); // most TMs exist once: each goes to one Pokémon
  for (const [k, b] of battles.entries()) {
    progress(`${k + 1} of ${battles.length}: ${b.title}`);
    const theirs = sim.data.trainers[b.id].mons, foes = theirs.map((m) => BT.makeMon(sim.data, m)), st = { badges: b.badges };
    const top = b.level, notes = [], caught = [], taught = [];
    // places that open with the badges you have now
    const newPlaces = b.badges > opened ? Object.entries(STORY[storyOf()]).filter(([n]) => n !== "never" && +n > opened && +n <= b.badges).flatMap(([, s]) => s.split("|")) : [];
    opened = Math.max(opened, b.badges);
    // the Pokémon you asked for, as soon as they can be caught
    const canCatch = k > 0 && (e4 < 0 || k <= e4); // the first battle is in the lab, with only your starter
    for (const sp of wishes) {
      if (!canCatch || team.length >= 6 || team.some((m) => m.wish === sp)) continue;
      const spot = spotFor(sp, b.badges);
      if (!spot) continue;
      const mon = trained(spot, Math.max(level, spot.level), foes, st);
      team.push({ ...mon, wish: sp });
      caught.push({ spot, species: spot.species, why: "you asked for it" });
    }
    // the lowest level that wins, for a team
    const need = async (mine) => {
      let lo = level, hi = top + GUIDE.over;
      if ((await rate(b.id, growTeam(mine, hi, foes, st), b.badges, GUIDE.quick)).win < GUIDE.wins) return null;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if ((await rate(b.id, growTeam(mine, mid, foes, st), b.badges, GUIDE.quick)).win >= GUIDE.wins) hi = mid; else lo = mid + 1;
      }
      return hi;
    };
    // Before the Elite Four: the helpers that do most over all five battles together.
    if (helpers && k === e4) {
      const block = battles.slice(e4);
      const blockWin = async (mine) => (await Promise.all(block.map((x) => rate(x.id, growTeam(mine, x.level, x.id === b.id ? foes : sim.data.trainers[x.id].mons.map((m) => BT.makeMon(sim.data, m)), { badges: x.badges }), x.badges, 150)))).reduce((a, r) => a + r.win, 0) / block.length;
      while (team.length < 6) {
        const now = await blockWin(team), have = new Set(team.map((m) => m.species)), seen = new Map();
        for (const spot of catchable(b.badges)) {
          if (have.has(spot.species)) continue;
          const mon = trained(spot, Math.max(top, spot.level), foes, st), old = seen.get(mon.species);
          if (!old || ease(spot) > ease(old.spot)) seen.set(mon.species, { spot, mon });
        }
        const quick = [];
        for (const o of seen.values()) quick.push({ ...o, s: (await rate(b.id, [...growTeam(team, top, foes, st), o.mon], b.badges, 80)).win - 0.12 * overlap(o.mon.species, team) });
        quick.sort((x, y) => y.s - x.s);
        let best = null;
        for (const o of quick.slice(0, 5)) {
          const helper = trained(o.spot, Math.max(level, o.spot.level), foes, st);
          const w = await blockWin([...team, helper]) - 0.04 * overlap(o.mon.species, team);
          if (!best || w > best.w) best = { w, o, helper };
        }
        if (!best || best.w < now + 0.04) break;
        team.push(best.helper);
        caught.push({ spot: best.o.spot, species: best.o.spot.species, why: "the Elite Four and the Champion come one after another, with no way out to catch more" });
      }
    }
    let at = await need(team);
    // Too hard, or only by training past where you are: a TM you can get by now may do it.
    // Up to two, each one only if you then need two levels fewer (or can win at all).
    for (let t = 0; t < 2 && helpers && (at === null || at > level); t++) {
      const options = tmOptions(team, foes, st, tmSources(b.id), usedTms).slice(0, 4);
      let best = null;
      for (const o of options) {
        const mine2 = team.map((m, i) => (i === o.i ? { ...m, moves: o.moves, tms: [...(m.tms || []), o.id], own: true } : m));
        const with_ = await need(mine2);
        if (with_ !== null && (at === null || with_ <= at - 2) && (!best || with_ < best.at)) best = { o, at: with_, team: mine2 };
      }
      if (!best) break;
      team = best.team;
      at = best.at;
      if (!best.o.src.buy) usedTms.add(best.o.n);
      taught.push({ ...best.o, species: team[best.o.i].species });
    }
    // Too hard, or only by training far past them: try everything you can catch by now.
    if (helpers && canCatch && k !== e4 && team.length < 6 && (at === null || at > top)) {
      const have = new Set(team.map((m) => m.species)), seen = new Map();
      for (const spot of catchable(b.badges)) {
        if (have.has(spot.species) || spot.level > top) continue;
        const mon = trained(spot, Math.max(top, spot.level), foes, st), old = seen.get(mon.species);
        if (!old || ease(spot) > ease(old.spot)) seen.set(mon.species, { spot, mon });
      }
      const tried = [];
      // Win most, but a type the team doesn't have yet counts for something.
      for (const o of seen.values()) tried.push({ ...o, r: await rate(b.id, [...growTeam(team, top, foes, st), o.mon], b.badges, 100) });
      tried.sort((x, y) => (y.r.win - 0.12 * overlap(y.mon.species, team)) - (x.r.win - 0.12 * overlap(x.mon.species, team)));
      for (const o of tried.slice(0, 4)) {
        const helper = trained(o.spot, Math.max(level, o.spot.level), foes, st);
        const with_ = await need([...team, helper]);
        if (with_ !== null && (at === null || with_ <= at - 2)) { team.push(helper); caught.push({ spot: o.spot, species: o.spot.species, why: "it makes this battle easier" }); at = with_; break; }
      }
    }
    let lv = at === null ? top + GUIDE.over : Math.max(level, at);
    let mine = growTeam(team, lv, foes, st), r = await rate(b.id, mine, b.badges, GUIDE.sure);
    // The search used few battles per step; when the sure count falls just short, a level or two more.
    for (let up = 0; at !== null && r.win < GUIDE.wins && up < 3; up++) {
      lv++;
      mine = growTeam(team, lv, foes, st);
      r = await rate(b.id, mine, b.badges, GUIDE.sure);
    }
    const [lower, higher] = await Promise.all([
      lv - 3 >= level ? rate(b.id, growTeam(team, lv - 3, foes, st), b.badges, 500) : null,
      rate(b.id, growTeam(team, lv + 3, foes, st), b.badges, 500)]);
    if (at === null) notes.push("Even this far up it stays risky: bring Potions, and save before you go in.");
    const star = mine.map((m, i) => [r.mons[i].dealt, m]).sort((x, y) => y[0] - x[0])[0][1];
    const evos = mine.flatMap((m) => (m.evolved || []).filter((x) => !shownEvos.has(`${x.to}`)).map((x) => ({ ...x, mon: m })));
    for (const x of evos) shownEvos.add(`${x.to}`);
    pages.push({ battle: b, place: trainerPlace(b.id), theirs, mine, level: lv, win: r.win, lower, higher, star, caught, taught, newPlaces, notes, evos });
    team = [...mine]; // keep what they became (a copy: the page keeps its own list)
    level = lv;
  }
  return pages;
}

// ---------- the booklet ----------
function guideHtml(pages, { starter, wishes }) {
  const rom = state.rom.id, name = (sp) => sim.data.species[sp].name;
  const icon = (sp) => `<img class="ic" src="/api/${rom}/icon/${sp}.png" alt="" width="32" height="32">`;
  const pic = (sp) => `<img class="pic" src="/api/${rom}/pokepic/${sp}.png" alt="" width="64" height="64">`;
  const moves = (m) => m.moves.map((id) => esc(sim.data.moves[id].name)).join(" · ");
  const pc = (x) => (x === null || x === undefined ? "" : percent(x));
  const odds = (x) => (x >= 0.95 ? "almost always" : x >= 0.85 ? "about 9 in 10" : x >= 0.7 ? "about 3 in 4" : x >= 0.5 ? "about half the time" : "less than half the time");
  const cls = (x) => (x >= 0.7 ? "good" : x >= 0.4 ? "mid" : "bad");
  const game = state.rom.game || state.rom.title;
  const wishText = wishes.length ? ` and ${wishes.map((sp) => `<b>${esc(name(sp))}</b>`).join(", ")}` : "";
  const ladder = pages.map((p, i) => `<tr><th>${i + 1}</th><td><img src="/api/${rom}/trainerpic/${sim.data.trainers[p.battle.id].pic}.png" alt="" width="40" height="40"></td>
      <td><b>${esc(p.battle.title)}</b><small>${esc(p.place)}</small></td><td class="num">Lv ${p.level}</td><td class="num ${cls(p.win)}">${pc(p.win)}</td>
      <td>${p.caught.map((c) => icon(c.species)).join("")}${p.taught.map((x) => `<small class="tm">TM${String(x.n).padStart(2, "0")}</small>`).join("")}</td></tr>`).join("");
  const page = (p, i) => {
    const t = sim.data.trainers[p.battle.id];
    return `<section class="page">
      <header class="bar"><span>Battle ${i + 1} of ${pages.length}</span><span>${esc(p.place)}${p.battle.badges ? ` · ${p.battle.badges} badge${p.battle.badges > 1 ? "s" : ""}` : ""}</span></header>
      <div class="foe"><img src="/api/${rom}/trainerpic/${t.pic}.png" alt="" width="128" height="128"><div><h2>${esc(p.battle.title)}</h2>
        <p>${p.theirs.length} Pokémon, up to Lv ${p.battle.level}.</p></div></div>
      <h3>Their team</h3><table class="mons">${p.theirs.map((m) => `<tr><td>${icon(m.species)}</td><td><b>${esc(name(m.species))}</b></td><td class="num">Lv ${m.level}</td><td class="mv">${moves(m)}</td></tr>`).join("")}</table>
      ${p.newPlaces.length ? `<h3>Opens up before this battle</h3><p class="places">${p.newPlaces.map(esc).join(" · ")}</p>` : ""}
      ${p.caught.length ? `<h3>Catch first</h3>${p.caught.map((c) => `<div class="catchbox">${pic(c.species)}<div><b>${esc(name(c.species))}</b>, ${esc(c.spot.place)}<small>${esc(c.spot.how)}${c.spot.chance ? ` · ${c.spot.chance}%` : ""} · Lv ${c.spot.level}. Why: ${c.why}.</small></div></div>`).join("")}` : ""}
      ${p.taught.length ? `<h3>Teach a TM</h3>${p.taught.map((x) => `<div class="catchbox">${pic(x.species)}<div><b>TM${String(x.n).padStart(2, "0")} ${esc(sim.data.moves[x.id].name)}</b> to ${esc(name(x.species))}${x.out ? `, in place of ${esc(sim.data.moves[x.out].name)}` : ""}<small>${esc(x.src.place)} · ${esc(x.src.how)}${x.src.buy ? "" : " · there's only one"}. Why: you need fewer levels for this battle.</small></div></div>`).join("")}` : ""}
      ${p.evos.length ? `<h3>Evolve</h3><p class="places">${p.evos.map((x) => `${esc(name(x.to))}: ${x.stone ? `use a ${esc(STONE_NAMES[x.stone] || "stone")} at Lv ${x.at} or later` : `at Lv ${x.at}`}`).join(" · ")}</p>` : ""}
      <h3>Your team: train them to Lv ${p.level}</h3><table class="mons">${p.mine.map((m) => `<tr${m === p.star ? ' class="star"' : ""}><td>${icon(m.species)}</td><td><b>${esc(name(m.species))}</b>${m === p.star ? "<small>does most of the work</small>" : ""}</td><td class="num">Lv ${m.level}</td><td class="mv">${moves(m)}</td></tr>`).join("")}</table>
      <div class="win ${cls(p.win)}"><b>${pc(p.win)}</b><div><p>You win this ${odds(p.win)}.</p>
        <small>${p.lower ? `At Lv ${p.level - 3}: ${pc(p.lower.win)}. ` : ""}At Lv ${p.level + 3}: ${pc(p.higher.win)}.</small></div></div>
      ${p.notes.map((n) => `<p class="note">${esc(n)}</p>`).join("")}
    </section>`;
  };
  return `<!DOCTYPE html><html lang="en" data-game="${document.documentElement.dataset.game}" data-time="day"><head><meta charset="utf-8">
    <base href="${location.origin}/"><title>My ${esc(game)} guide</title>
    <link rel="stylesheet" href="vendor/vt323/vt323.css"><link rel="stylesheet" href="css/tokens.css"><link rel="stylesheet" href="css/guide.css"></head><body>
    <section class="page cover"><div class="title"><small>Pokémon ${esc(game)}</small><h1>My battle plan</h1>
      <p>With <b>${esc(starter)}</b>${wishText}: the ${pages.length} battles that count, in the order you meet them.</p></div>
      <table class="ladder"><tr><th></th><th></th><th>Battle</th><th>Your level</th><th>Win</th><th>Catch</th></tr>${ladder}</table>
      <p class="fine">Win chances come from ${GUIDE.sure.toLocaleString()} simulated battles each, with the trainer thinking the way the game's own AI does. You are played by a simple rule and use no items, so in your hands it's usually a bit easier. Levels assume your whole team is trained that far; moves are the ones they learn by levelling, plus HMs and the TMs this plan teaches.</p></section>
    ${pages.map(page).join("")}</body></html>`;
}

async function openGuide(story = false) {
  const box = $("#sim-run");
  box.hidden = false;
  box.innerHTML = `<div class="dex-sec">${story ? "My story" : "My battle plan"}</div><p class="sim-empty">Planning…</p>`;
  const win = window.open("", "_blank"); // now, while it's still your click: later, browsers block it
  if (win) win.document.write("<p style='font:16px sans-serif;padding:24px'>Writing your book… this takes a minute or two.</p>");
  const first = +Object.keys(sim.data.species).find((k) => sim.data.species[k].name === sim.starter), mine = familyOf(first);
  const wishes = [...new Set(sim.team.map((m) => m.species).filter((sp) => !mine.has(sp)))].slice(0, 5);
  const opts = { starter: sim.starter, wishes, progress: (t) => { box.lastChild.textContent = `Planning battle ${t}…`; } };
  const pages = await planGuide(opts);
  if (!win) { box.lastChild.textContent = "Your browser blocked the new window. Allow pop-ups for this site and try again."; return; }
  const html = story ? await storyHtml(pages, opts, (t) => { box.lastChild.textContent = `${t}…`; }) : guideHtml(pages, opts);
  win.document.open();
  win.document.write(html);
  win.document.close();
  box.lastChild.textContent = `Your ${story ? "story" : "battle plan"} is open in a new tab. Print it, or save it as a PDF from there.`;
}
