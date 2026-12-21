// The battle plan told as a story: each hard battle a chapter, with the place as the game shows it,
// what the trainer says, and moments of one won battle on the game's own battle screen.
// The facts all come from planGuide (guide.js); only the sentences around them are fixed text.
"use strict";

const STORY_SHOTS = { w: 15, h: 10, scale: 2 }; // one GBA screen of map: 15 by 10 tiles

const storyPick = (k, list) => list[k % list.length]; // vary the wording, the same each time
function storyPic(url) {
  return new Promise((ok) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => ok(null); i.src = url; });
}

// Where a trainer stands: {t, key} from the trainers on the maps.
function trainerSpot(id) {
  for (const [key, list] of Object.entries(state.trainers.maps)) {
    for (const t of list) if ([t.trainerId, ...(t.variants || []).map((v) => v.trainerId)].includes(id)) return { t, key };
  }
  return null;
}

// A map as the full world knows it ({w, m}: where it lies), and which of its tiles you can walk on.
const storyWorlds = new Map(), storyTiles = new Map();
async function storyMap(key) {
  const w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === key));
  if (!w) return null;
  const m = (await getWorld(w.id)).maps.find((x) => x.key === key); // the full world knows where each map lies
  if (!storyTiles.has(key)) storyTiles.set(key, api(`/api/${state.rom.id}/tileinfo/${encodeURIComponent(key)}`).catch(() => null));
  return m ? { w, m, info: await storyTiles.get(key) } : null;
}
// Can you stand on this tile (world coordinates)? Without tile data, anywhere on the map.
function storyWalk({ m, info }, x, y) {
  const lx = x - (m.x || 0), ly = y - (m.y || 0);
  if (lx < 0 || ly < 0 || lx >= m.w || ly >= m.h) return false;
  return !info || !info.collision[ly * info.w + lx];
}
const STEPS = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] };
const BACK = { down: "up", up: "down", left: "right", right: "left" };

// Where you stand to face someone at (x, y): up to `near` tiles away, their way first, on tiles you can walk.
function storyFace(at, x, y, facing, near) {
  for (const dir of [facing, "down", "left", "right", "up"]) {
    const [sx, sy] = STEPS[dir] || STEPS.down;
    let best = 0;
    for (let d = 1; d <= near && storyWalk(at, x + sx * d, y + sy * d); d++) best = d;
    if (best) return { x: x + sx * best, y: y + sy * best, face: BACK[dir] };
  }
  return null;
}

// One screen of a map around (fx, fy), with people on it: [{gfx, face, x, y}], as a picture.
async function storyScreen({ w, m }, fx, fy, people) {
  if (!storyWorlds.has(w.id)) storyWorlds.set(w.id, storyPic(`/api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`));
  const img = await storyWorlds.get(w.id);
  if (!img) return null;
  const { w: tw, h: th, scale } = STORY_SHOTS;
  // A small room is centred on black, like a building in the game; a big map is cut to one screen
  // that stays inside the map, so no black from beyond its edge shows.
  const iw = img.width / 16, ih = img.height / 16, mx = m.x || 0, my = m.y || 0;
  const fit = (f, from, size, screen) => (size <= screen ? from - Math.floor((screen - size) / 2) : Math.max(from, Math.min(from + size - screen, Math.round(f) - Math.floor(screen / 2))));
  const x0 = fit(fx, mx, m.w, tw), y0 = fit(fy, my, m.h, th);
  const c = Object.assign(document.createElement("canvas"), { width: tw * 16 * scale, height: th * 16 * scale }), g = c.getContext("2d");
  g.imageSmoothingEnabled = false;
  g.scale(scale, scale);
  g.fillStyle = tok("cave");
  g.fillRect(0, 0, tw * 16, th * 16);
  const sx = Math.max(0, x0), sy = Math.max(0, y0), sw = Math.min(iw, x0 + tw) - sx, sh = Math.min(ih, y0 + th) - sy;
  g.drawImage(img, sx * 16, sy * 16, sw * 16, sh * 16, (sx - x0) * 16, (sy - y0) * 16, sw * 16, sh * 16);
  const person = async (gfx, face, x, y) => {
    const s = gfx === null || gfx === undefined ? null : await storyPic(`/api/${state.rom.id}/npc/${gfx}/${face}.png`);
    if (s) g.drawImage(s, (x - x0) * 16 + 8 - s.width / 2, (y - y0 + 1) * 16 - s.height);
  };
  for (const p of people) await person(p.gfx, p.face, p.x, p.y);
  return c.toDataURL();
}

// The map around a trainer, with the trainer and you in front of them.
async function mapShot(id) {
  const spot = trainerSpot(id);
  if (!spot || spot.t.x === undefined) return null;
  const at = await storyMap(spot.key);
  if (!at) return null;
  const t = spot.t, tx = (at.m.x || 0) + t.x, ty = (at.m.y || 0) + t.y;
  const me = storyFace(at, tx, ty, t.facing, Math.max(2, Math.min(3, t.sight || 2)));
  const people = [{ gfx: t.gfx, face: t.facing, x: tx, y: ty }];
  if (me) people.push({ gfx: 0, ...me }); // you
  return storyScreen(at, me ? (tx + me.x) / 2 : tx, me ? (ty + me.y) / 2 : ty, people);
}

const WATER_HOW = /surf|rod|fish/i;
// Where a Pokémon was caught: you in its grass, at the water's edge, or in front of whoever gives it.
async function catchShot(spot) {
  const at = await storyMap(spot.key);
  if (!at) return null;
  const { m, info } = at, ox = m.x || 0, oy = m.y || 0;
  if (spot.gift) {
    const ev = (state.events.maps[spot.key] || []).find((e) => (e.mons || []).some((x) => x.species === spot.species));
    if (!ev) return storyScreen(at, ox + m.w / 2, oy + m.h / 2, []);
    const ex = ox + ev.x, ey = oy + ev.y, me = storyFace(at, ex, ey, "down", 1);
    const people = [{ gfx: ev.gfx, face: me ? BACK[me.face] : "down", x: ex, y: ey }];
    if (me) people.push({ gfx: 0, ...me });
    return storyScreen(at, ex, ey, people);
  }
  if (!info) return storyScreen(at, ox + m.w / 2, oy + m.h / 2, []);
  // the tiles where it can appear; you stand in the middle one (land) or on the shore next to it (water)
  const water = WATER_HOW.test(spot.how), want = water ? 2 : 1, tiles = [];
  for (let i = 0; i < info.encounter.length; i++) if (info.encounter[i] === want) tiles.push([i % info.w, Math.floor(i / info.w)]);
  if (!tiles.length) return storyScreen(at, ox + m.w / 2, oy + m.h / 2, []);
  const cx = tiles.reduce((s, t) => s + t[0], 0) / tiles.length, cy = tiles.reduce((s, t) => s + t[1], 0) / tiles.length;
  const near = (t) => (t[0] - cx) ** 2 + (t[1] - cy) ** 2;
  if (!water) {
    const [x, y] = tiles.filter((t) => !info.collision[t[1] * info.w + t[0]]).sort((a, b) => near(a) - near(b))[0] || tiles[0];
    return storyScreen(at, ox + x, oy + y, [{ gfx: 0, face: "down", x: ox + x, y: oy + y }]);
  }
  const shore = [];
  for (const [x, y] of tiles) {
    for (const [dir, [sx, sy]] of Object.entries(STEPS)) {
      const lx = x + sx, ly = y + sy, i = ly * info.w + lx;
      if (lx >= 0 && ly >= 0 && lx < info.w && ly < m.h && !info.collision[i] && info.encounter[i] !== 2) shore.push({ x: lx, y: ly, face: BACK[dir], d: near([x, y]) });
    }
  }
  const s = shore.sort((a, b) => a.d - b.d)[0];
  if (!s) return storyScreen(at, ox + cx, oy + cy, []);
  return storyScreen(at, ox + s.x, oy + s.y, [{ gfx: 0, face: s.face, x: ox + s.x, y: oy + s.y }]);
}

// The wild battle where it was caught: it appears, and it's yours. [{src, text}]
async function catchBattle(spot, lead) {
  const at = await storyMap(spot.key);
  const scene = WATER_HOW.test(spot.how) ? 4 : at && at.m.mapType === 4 ? 7 : 0; // water, cave, grass
  const canvas = Object.assign(document.createElement("canvas"), { width: 240, height: 160 });
  const screen = await BattleScreen.make(canvas, { scene, team: [lead.species], foes: [spot.species] }).catch(() => null);
  if (!screen) return [];
  const sp = sim.data.species[spot.species], hp = BT.makeMon(sim.data, { species: spot.species, level: spot.level }).stats[0];
  const me = BT.makeMon(sim.data, { species: lead.species, level: lead.level }), mine = [lead.species, me.stats[0], me.stats[0], "", lead.level, sim.data.species[lead.species].name];
  const snap = (text, mons) => {
    screen.show(text, mons, { still: true, time: 1e9 });
    screen.stop();
    const big = Object.assign(document.createElement("canvas"), { width: 480, height: 320 }), g = big.getContext("2d");
    g.imageSmoothingEnabled = false;
    g.drawImage(canvas, 0, 0, 480, 320);
    return { src: big.toDataURL(), text };
  };
  return [snap(`Wild ${sp.name} appeared!`, [null, [spot.species, hp, hp, "", spot.level, sp.name]]),
    snap(`Gotcha! ${sp.name} was caught!`, [mine, [spot.species, Math.max(1, Math.round(hp / 5)), hp, "", spot.level, sp.name]])];
}

// One won battle, and three moments of it on the battle screen: {shots: [{src, text}], r}
async function battleShots(p) {
  const t = sim.data.trainers[p.battle.id], named = p.mine.map((m) => ({ ...m, name: sim.data.species[m.species].name }));
  // the closest win out of a few hundred makes the best story; else the first win there is
  let r = await simRun("drama", p.battle.id, { n: 300, mine: named, badges: p.battle.badges, names: ["You", p.battle.title] });
  for (let seed = 1; seed <= 12 && !(r && r.win); seed++) r = await simRun("replay", p.battle.id, { seed, mine: named, badges: p.battle.badges, names: ["You", p.battle.title] });
  const canvas = Object.assign(document.createElement("canvas"), { width: 240, height: 160 });
  const screen = await BattleScreen.make(canvas, { trainer: p.battle.id, trainerPic: `/api/${state.rom.id}/trainerpic/${t.pic}.png`, team: p.mine.map((m) => m.species), foes: t.mons.map((m) => m.species) }).catch(() => null);
  if (!screen) return { shots: [], r };
  const snap = (text, mons, trainer = false) => {
    screen.show(text, mons, { still: true, trainer, time: 1e9 });
    screen.stop();
    const big = Object.assign(document.createElement("canvas"), { width: 480, height: 320 }), g = big.getContext("2d");
    g.imageSmoothingEnabled = false;
    g.drawImage(canvas, 0, 0, 480, 320);
    return { src: big.toDataURL(), text };
  };
  const log = r.log, go = Math.max(0, log.findIndex((l) => l.text.startsWith("Go! ")));
  const shots = [snap(`${p.battle.title} would like to battle!`, null, true)];
  // the turn that mattered: a super effective hit or a critical one, else one of yours going down
  const big = log.findIndex((l, i) => i > go && /super effective|critical hit/i.test(l.text));
  const down = log.findIndex((l, i) => i > go && l.mons[0] && l.mons[0][1] === 0);
  const mid = big > 0 ? big : down > 0 ? down : Math.floor((go + log.length) / 2);
  if (mid > 0 && mid < log.length - 1) shots.push(snap(log[mid].text, log[mid].mons));
  const last = log.at(-1);
  shots.push(snap(last.text, last.mons));
  return { shots, r, big, down };
}

// The moments of a battle worth telling, as short lines: who comes in, the hits that matter, who goes
// down, and how it ends. A move and what it did become one line. At most `most` lines.
const STORY_BIG = /critical hit|super effective|fainted|hung on|paralyzed|burned|poisoned|fell asleep|froze|confused|sharply|healing item|was trapped|protected itself|missed/i;
function battleMoments(log, most = 18) {
  const out = [];
  for (let i = 0; i < log.length; i++) {
    const t = log[i].text, next = log[i + 1] && log[i + 1].text;
    if (/^Go! |sent out|come back|withdrew/.test(t)) out.push({ turn: log[i].turn, text: t, big: false });
    else if (/ used .+!$/.test(t) && next && STORY_BIG.test(next) && !/ used /.test(next)) {
      out.push({ turn: log[i].turn, text: `${t} ${next}`, big: true });
      i++;
    } else if (STORY_BIG.test(t)) out.push({ turn: log[i].turn, text: t, big: true });
  }
  const last = log.at(-1);
  if (last && (!out.length || out.at(-1).text !== last.text)) out.push({ turn: last.turn, text: last.text, big: true });
  if (out.length <= most) return out;
  // keep the start, every big moment, and the end
  const keep = new Set([0, 1, 2, out.length - 3, out.length - 2, out.length - 1]);
  out.forEach((m, i) => { if (m.big && /fainted|critical|hung on/i.test(m.text)) keep.add(i); });
  return out.filter((_, i) => keep.has(i)).slice(-most);
}

// Everything a writer may use for one chapter, and nothing else: the facts as plain data.
function chapterFacts(c, { game, name }) {
  const { p, k, fight, t, catches } = c, r = fight.r, end = r && r.log.at(-1);
  const standing = end && end.mons[0] ? { species: end.mons[0][5], hp: end.mons[0][1], max: end.mons[0][2] } : null;
  return {
    chapter: k + 1, game, trainer: p.battle.title, place: p.place || null, badges: p.battle.badges,
    newPlaces: p.newPlaces.slice(0, 5),
    caught: catches.map((x) => ({ species: name(x.species), where: x.place, how: x.how, level: x.level, why: x.why })),
    evolved: p.evos.map((x) => ({ into: name(x.to), stone: x.stone ? STONE_NAMES[x.stone] || "a stone" : null })),
    team: p.mine.map((m) => ({ species: name(m.species), level: m.level })),
    theirTeam: p.theirs.map((m) => ({ species: name(m.species), level: m.level })),
    trainerSaysBefore: t && t.intro ? t.intro.split("\n\n")[0] : null,
    trainerSaysAfter: t && t.defeat ? t.defeat.split("\n\n")[0] : null,
    battle: r ? battleMoments(r.log).map((m) => `Turn ${m.turn}: ${m.text}`) : [],
    turns: r ? r.turns : null,
    lastStanding: standing,
    closeness: r && r.tries ? `the closest of ${r.wins} wins out of ${r.tries} simulated battles` : null,
    winChance: `${percent(p.win)} at level ${p.level}`,
  };
}

async function storyHtml(pages, { starter, wishes }, progress = () => {}) {
  const rom = state.rom.id, name = (sp) => sim.data.species[sp].name, game = state.rom.game || state.rom.title;
  const list = (xs) => (xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs.at(-1)}`);
  const chapters = [];
  let before = null;
  for (const [k, p] of pages.entries()) {
    progress(`Writing chapter ${k + 1} of ${pages.length}`);
    const [map, fight] = await Promise.all([mapShot(p.battle.id), battleShots(p)]);
    const at = trainerSpot(p.battle.id), t = at && at.t, title = esc(p.battle.title);
    const strongest = [...p.theirs].sort((a, b) => b.level - a.level)[0];
    const text = [];
    // the road there
    if (k === 0) text.push(`Your journey starts the way every journey in ${esc(game)} does: with a choice. You pick <b>${esc(starter)}</b>, and before you've even left the lab, your rival wants to see what it can do.`);
    else {
      const road = p.newPlaces.length ? storyPick(k, [
        `With ${p.battle.badges === 1 ? "your first badge" : `${p.battle.badges} badges`} in your case, new roads open: ${list(p.newPlaces.slice(0, 4).map(esc))}${p.newPlaces.length > 4 ? " and more" : ""}.`,
        `The world gets bigger. ${list(p.newPlaces.slice(0, 3).map(esc))} are waiting for you now.`,
      ]) : !p.place ? "One last door opens. Behind it, someone is waiting for you." : storyPick(k, [`The road goes on to ${esc(p.place)}.`, `Next stop: ${esc(p.place)}.`, `Your steps take you to ${esc(p.place)}.`]);
      text.push(road);
    }
    const catches = [];
    for (const c of p.caught) {
      const s = c.spot, where = `${/^Route|Road|Bridge|Beach|Island/.test(s.place) ? "on" : "in"} ${esc(s.place)}`;
      const way = s.gift ? (s.how === "Gift" ? "as a gift" : s.how === "One only" ? "the only one there is" : "as a prize")
        : /grass/i.test(s.how) ? "in the tall grass" : /surf/i.test(s.how) ? "while surfing" : /rod/i.test(s.how) ? `with the ${esc(s.how)}` : /cave|inside/i.test(s.how) ? "deep inside" : `by ${esc(s.how.toLowerCase())}`;
      const odds = !s.gift && s.chance ? ` About ${s.chance} in 100 Pokémon you meet there are one.` : "";
      const mon = `<b>${esc(name(c.species))}</b>`;
      const line = c.why === "you asked for it"
        ? storyPick(k, [`You find the ${mon} you were hoping for ${where}, ${way}.${odds}`, `Your wish comes true ${where}: ${s.gift ? `you get ${mon} ${way}` : `a wild ${mon} turns up ${way}`}, and it joins the team.${odds}`])
        : c.why.startsWith("the Elite Four")
          ? `Before the last road, you think ahead. Once the doors of the League close behind you, there's no going back to catch anything. So you bring ${mon} along: you find it ${where}, ${way}.`
          : storyPick(k, [`This battle needs a helper, so you catch a ${mon} ${where}, ${way}.`, `A ${mon} ${where} turns out to be just the Pokémon for this. You find it ${way}.`]);
      const [shot, wild] = await Promise.all([catchShot(s), s.gift && s.how !== "One only" ? [] : catchBattle(s, p.mine[0])]);
      catches.push({ line, shot, place: s.place, wild, species: c.species, how: s.how, level: s.level, why: c.why });
    }
    const after = [];
    for (const x of p.evos) after.push(x.stone ? `With a ${esc(STONE_NAMES[x.stone] || "stone")}, it's time: your Pokémon becomes <b>${esc(name(x.to))}</b>.` : `Training pays off: one of yours evolves into <b>${esc(name(x.to))}</b>.`);
    const grew = before === null ? "" : p.level > before ? ` After some training, your team is at level ${p.level}.` : "";
    after.push(`${grew} ${title} waits ${p.place ? `in ${esc(p.place)}` : "at the end of the road"}, with ${p.theirs.length === 1 ? "one Pokémon" : `${p.theirs.length} Pokémon`}. The strongest is ${esc(name(strongest.species))}, level ${strongest.level}.`);
    // the battle
    const r = fight.r, lead = p.mine[0], star = p.star;
    const tale = [];
    if (r) {
      tale.push(storyPick(k, [`You send out ${esc(name(lead.species))}.`, `${esc(name(lead.species))} goes first.`, `It starts with ${esc(name(lead.species))}.`]));
      if (fight.big > 0) tale.push(`The turning point: “${esc(r.log[fight.big].text)}”`);
      if (fight.down > 0) tale.push(storyPick(k, [`Not everything goes your way: ${esc(r.log[fight.down].mons[0][5] || "one of yours")} goes down.`, `${esc(r.log[fight.down].mons[0][5] || "One of yours")} faints, but the others carry on.`]));
      tale.push(`${esc(name(star.species))} does most of the work, and after ${r.turns} turns it's over.`);
    }
    chapters.push({ p, k, map, fight, t, text, catches, after, tale });
    before = p.level;
  }
  const talk = (s) => (s ? `<div class="talk-box">${esc(s.split("\n\n")[0])}</div>` : "");
  const pic = (src, text) => `<figure class="shot"><img src="${src}" alt=""><figcaption>${esc(text)}</figcaption></figure>`;
  const caught = ({ line, shot, place, wild }) => `<p>${line}</p>${shot || wild.length ? `<div class="shots">${shot ? pic(shot, place) : ""}${wild.slice(0, shot ? 1 : 2).map((w) => pic(w.src, w.text)).join("")}</div>` : ""}`;
  const shots2 = (fight) => (fight.shots[0] ? `<div class="shots">${fight.shots.slice(0, 2).map((s) => pic(s.src, s.text)).join("")}</div>` : "");
  const shotEnd = (fight) => (fight.shots.length > 2 ? `<figure class="shot one"><img src="${fight.shots.at(-1).src}" alt=""><figcaption>${esc(fight.shots.at(-1).text)}</figcaption></figure>` : "");
  const factBox = ({ p, catches }) => `<aside class="ch-facts"><b>To play it like this</b>
      ${catches.map((x) => `catch ${esc(name(x.species))} ${/^Route|Road|Bridge|Beach|Island/.test(x.place) ? "on" : "in"} ${esc(x.place)} (${esc(x.how.toLowerCase())}), then `).join("")}train your team to level ${p.level}: ${p.mine.map((m) => esc(name(m.species))).join(", ")}.
      In ${GUIDE.sure.toLocaleString()} tries, that wins ${percent(p.win)}.</aside>`;
  // with a writer: its paragraphs, with the pictures between them where the story gets there
  const written = ({ p, k, map, fight, t, catches, prose }) => {
    const n = prose.length, a = Math.max(1, Math.ceil(n / 3)), b = Math.max(a, Math.ceil((2 * n) / 3));
    const para = (xs) => xs.map((x) => `<p>${esc(x)}</p>`).join("");
    const caughtPics = catches.map(({ shot, place, wild }) => (shot || wild.length ? `<div class="shots">${shot ? pic(shot, place) : ""}${wild.slice(0, shot ? 1 : 2).map((w) => pic(w.src, w.text)).join("")}</div>` : "")).join("");
    return `<section class="story-ch">
    <header class="ch-head"><small>Chapter ${k + 1}</small><h2>${esc(p.battle.title)}</h2><span>${esc(p.place)}</span></header>
    ${para(prose.slice(0, a))}${caughtPics}${map ? pic(map, p.place) : ""}${talk(t && t.intro)}
    ${para(prose.slice(a, b))}${shots2(fight)}
    ${para(prose.slice(b))}${shotEnd(fight)}${talk(t && t.defeat)}
    ${factBox({ p, catches })}
  </section>`;
  };
  const chapter = (c) => (c.prose ? written(c) : fixed(c));
  const fixed = ({ p, k, map, fight, t, text, catches, after, tale }) => `<section class="story-ch">
    <header class="ch-head"><small>Chapter ${k + 1}</small><h2>${esc(p.battle.title)}</h2><span>${esc(p.place)}</span></header>
    ${text.map((s) => `<p>${s}</p>`).join("")}
    ${catches.map(caught).join("")}
    ${map ? pic(map, p.place) : ""}
    ${after.map((s) => `<p>${s}</p>`).join("")}
    ${talk(t && t.intro)}
    ${fight.shots[0] ? `<div class="shots">${fight.shots.slice(0, 2).map((s) => `<figure class="shot"><img src="${s.src}" alt=""><figcaption>${esc(s.text)}</figcaption></figure>`).join("")}</div>` : ""}
    ${tale.length ? `<p>${tale.join(" ")}</p>` : ""}
    ${fight.shots.length > 2 ? `<figure class="shot one"><img src="${fight.shots.at(-1).src}" alt=""><figcaption>${esc(fight.shots.at(-1).text)}</figcaption></figure>` : ""}
    ${talk(t && t.defeat)}
    <aside class="ch-facts"><b>To play it like this</b> train your team to level ${p.level}: ${p.mine.map((m) => esc(name(m.species))).join(", ")}.
      In ${GUIDE.sure.toLocaleString()} tries, that wins ${percent(p.win)}.</aside>
  </section>`;
  // The Hall of Fame: the team that beat the Champion, where each one joined, its moves and what it did.
  const last = pages.at(-1), types = (sp) => [...new Set(sim.data.species[sp].types)].map((t) => typeTag(sim.data.types[t])).join(" ");
  const fame = (await Promise.all(last.mine.map(async (m, i) => {
    const k = pages.findIndex((p) => p.mine.length > i), prev = k > 0 ? pages[k - 1].mine.length : 0;
    const c = k > 0 ? pages[k].caught[i - prev] : null;
    const from = !c ? "Your first partner, from the lab" : `Joined before ${esc(pages[k].battle.title)}: ${c.spot.how === "Gift" ? "a gift" : c.spot.how === "One only" ? "the only one, met" : c.spot.gift ? "a prize" : "caught"} ${/^Route|Road|Bridge|Beach|Island/.test(c.spot.place) ? "on" : "in"} ${esc(c.spot.place)}`;
    const stars = pages.filter((p) => p.mine.indexOf(p.star) === i).length;
    const moves = m.moves.map((id) => sim.data.moves[id]).filter(Boolean)
      .map((mv) => `<li>${esc(mv.name)} ${typeTag(sim.data.types[mv.type])}${mv.power > 1 ? ` <small>power ${mv.power}</small>` : ""}</li>`).join("");
    const did = `${from}.${stars ? ` Did the most work in ${stars === 1 ? "one battle" : `${stars} battles`}.` : ""}`;
    // the game's own summary screen, with the trainer memo saying where it was met
    const met = !c ? "Received in PALLET TOWN at Lv5." : `${c.spot.how === "Gift" ? "Received" : "Met"} in ${c.spot.place.toUpperCase()} at Lv${c.spot.level}.`;
    const screens = await SummaryScreen.make(m, `HARDY nature. ${met}`).catch(() => null);
    if (screens) {
      return `<div class="fame-row"><div class="fame-shots">${screens.map((cv) => `<img src="${cv.toDataURL()}" alt="">`).join("")}</div>
        <p class="from"><b>${esc(name(m.species))}</b>. ${did}</p></div>`;
    }
    return `<div class="fame-mon"><img src="${pokePicUrl(m.species)}" alt=""><div><h3>${esc(name(m.species))} <small>Lv ${m.level}</small></h3>
      <p>${types(m.species)}</p><p class="from">${did}</p><ul>${moves}</ul></div></div>`;
  }))).join("");
  const hall = `<section class="story-ch hof"><header class="ch-head"><small>The end</small><h2>Hall of Fame</h2><span>${pages.length} battles won</span></header>
    <p>${esc(last.battle.title)} is beaten. These are the Pokémon that made it to the end.</p><div class="fame">${fame}</div></section>`;
  // the facts of each chapter, kept in the page for a writer to turn into prose
  const all = chapters.map((c) => chapterFacts(c, { game, name }));
  // a writer on the server turns each chapter's facts into prose; without one, the fixed sentences stay
  const writer = await fetch("/api/writer").then((r) => r.json()).catch(() => ({}));
  if (writer.model) {
    for (const [i, c] of chapters.entries()) {
      progress(`The writer (${writer.model}) is writing chapter ${i + 1} of ${chapters.length}`);
      const r = await fetch("/api/write", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ facts: all[i] }) })
        .then((x) => x.json()).catch(() => ({}));
      if (r.text) c.prose = r.text.split(/\n\s*\n/).map((x) => x.replace(/\s+/g, " ").trim()).filter(Boolean);
    }
  }
  const facts = JSON.stringify(all).replace(/</g, "\\u003c");
  const cover = chapters.find((c) => c.map);
  return `<!DOCTYPE html><html lang="en" data-game="${document.documentElement.dataset.game}" data-time="day"><head><meta charset="utf-8">
    <base href="${location.origin}/"><title>The journey of ${esc(starter)}</title>
    <link rel="stylesheet" href="vendor/vt323/vt323.css"><link rel="stylesheet" href="css/tokens.css"><link rel="stylesheet" href="css/guide.css"></head><body class="story">
    <section class="page cover"><div class="title"><small>Pokémon ${esc(game)}</small><h1>The journey of ${esc(starter)}</h1>
      <p>${pages.length} battles, from the lab to the Champion${wishes.length ? `, with ${list(wishes.map((sp) => esc(name(sp))))} at your side` : ""}.</p></div>
      ${cover ? `<figure class="shot cover-shot"><img src="${cover.map}" alt=""></figure>` : ""}
      <p class="fine">Every battle in this book was played out by the PokéMap simulator, with the trainers thinking the way the game's own AI does. The places, people and battle screens come from your own copy of the game.</p></section>
    ${chapters.map(chapter).join("")}${hall}<script type="application/json" id="story-facts">${facts}</script></body></html>`;
}
