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

// The map around a trainer, with the trainer and you in front of them, as a picture.
const storyWorlds = new Map();
async function mapShot(id) {
  const at = trainerSpot(id);
  if (!at || at.t.x === undefined) return null;
  const w = state.rom.worlds.find((x) => x.maps.some((m) => m.key === at.key));
  if (!w) return null;
  const m = (await getWorld(w.id)).maps.find((x) => x.key === at.key); // the full world knows where each map lies
  if (!m) return null;
  if (!storyWorlds.has(w.id)) storyWorlds.set(w.id, storyPic(`/api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`));
  const img = await storyWorlds.get(w.id);
  if (!img) return null;
  const { w: tw, h: th, scale } = STORY_SHOTS, tx = (m.x || 0) + at.t.x, ty = (m.y || 0) + at.t.y;
  const step = { down: [0, 1], up: [0, -1], left: [-1, 0], right: [1, 0] }[at.t.facing] || [0, 1];
  const near = Math.max(2, Math.min(3, at.t.sight || 2)), px = tx + step[0] * near, py = ty + step[1] * near;
  const back = { down: "up", up: "down", left: "right", right: "left" }[at.t.facing] || "up";
  // A small room is centred on black, like a building in the game; a big map is cut to one screen.
  const iw = img.width / 16, ih = img.height / 16;
  const x0 = iw <= tw ? -Math.floor((tw - iw) / 2) : Math.max(0, Math.min(iw - tw, Math.round((tx + px) / 2) - 7));
  const y0 = ih <= th ? -Math.floor((th - ih) / 2) : Math.max(0, Math.min(ih - th, Math.round((ty + py) / 2) - 5));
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
  await person(at.t.gfx, at.t.facing, tx, ty);
  await person(0, back, px, py); // you
  return c.toDataURL();
}

// One won battle, and three moments of it on the battle screen: {shots: [{src, text}], r}
async function battleShots(p) {
  const t = sim.data.trainers[p.battle.id], named = p.mine.map((m) => ({ ...m, name: sim.data.species[m.species].name }));
  let r = null;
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
      ]) : storyPick(k, [`The road goes on to ${esc(p.place)}.`, `Next stop: ${esc(p.place)}.`, `Your steps take you to ${esc(p.place)}.`]);
      text.push(road);
    }
    for (const c of p.caught) {
      const how = `${esc(c.spot.how.toLowerCase())} ${/^Route|Road|Bridge|Beach|Island/.test(c.spot.place) ? "on" : "in"} ${esc(c.spot.place)}`;
      text.push(c.why === "you asked for it"
        ? storyPick(k, [`You find the ${esc(name(c.species))} you were hoping for: ${how}${c.spot.chance ? `, where about ${c.spot.chance} in 100 encounters is one` : ""}.`, `Your wish comes true ${how}: a wild <b>${esc(name(c.species))}</b> joins the team.`])
        : c.why.startsWith("the Elite Four")
          ? `Before the last road, you think ahead. Once the doors of the League close behind you, there's no going back to catch anything. So you bring <b>${esc(name(c.species))}</b> along, ${how}.`
          : storyPick(k, [`This battle needs a helper, so you catch a <b>${esc(name(c.species))}</b> (${how}).`, `A <b>${esc(name(c.species))}</b> ${how} turns out to be just the Pokémon for this.`]));
    }
    for (const x of p.evos) text.push(x.stone ? `With a ${esc(STONE_NAMES[x.stone] || "stone")}, it's time: your Pokémon becomes <b>${esc(name(x.to))}</b>.` : `Training pays off: one of yours evolves into <b>${esc(name(x.to))}</b>.`);
    const grew = before === null ? "" : p.level > before ? ` After some training, your team is at level ${p.level}.` : "";
    text.push(`${grew} ${title} waits ${p.place ? `in ${esc(p.place)}` : "at the end of the road"}, with ${p.theirs.length === 1 ? "one Pokémon" : `${p.theirs.length} Pokémon`}. The strongest is ${esc(name(strongest.species))}, level ${strongest.level}.`);
    // the battle
    const r = fight.r, lead = p.mine[0], star = p.star;
    const tale = [];
    if (r) {
      tale.push(storyPick(k, [`You send out ${esc(name(lead.species))}.`, `${esc(name(lead.species))} goes first.`, `It starts with ${esc(name(lead.species))}.`]));
      if (fight.big > 0) tale.push(`The turning point: “${esc(r.log[fight.big].text)}”`);
      if (fight.down > 0) tale.push(storyPick(k, [`Not everything goes your way: ${esc(r.log[fight.down].mons[0][5] || "one of yours")} goes down.`, `${esc(r.log[fight.down].mons[0][5] || "One of yours")} faints, but the others carry on.`]));
      tale.push(`${esc(name(star.species))} does most of the work, and after ${r.turns} turns it's over.`);
    }
    chapters.push({ p, k, map, fight, t, text, tale });
    before = p.level;
  }
  const talk = (s) => (s ? `<div class="talk-box">${esc(s.split("\n\n")[0])}</div>` : "");
  const chapter = ({ p, k, map, fight, t, text, tale }) => `<section class="story-ch">
    <header class="ch-head"><small>Chapter ${k + 1}</small><h2>${esc(p.battle.title)}</h2><span>${esc(p.place)}</span></header>
    ${map ? `<figure class="shot"><img src="${map}" alt=""><figcaption>${esc(p.place)}</figcaption></figure>` : ""}
    ${text.map((s) => `<p>${s}</p>`).join("")}
    ${talk(t && t.intro)}
    ${fight.shots[0] ? `<div class="shots">${fight.shots.slice(0, 2).map((s) => `<figure class="shot"><img src="${s.src}" alt=""><figcaption>${esc(s.text)}</figcaption></figure>`).join("")}</div>` : ""}
    ${tale.length ? `<p>${tale.join(" ")}</p>` : ""}
    ${fight.shots.length > 2 ? `<figure class="shot one"><img src="${fight.shots.at(-1).src}" alt=""><figcaption>${esc(fight.shots.at(-1).text)}</figcaption></figure>` : ""}
    ${talk(t && t.defeat)}
    <aside class="ch-facts"><b>To play it like this</b> train your team to level ${p.level}: ${p.mine.map((m) => esc(name(m.species))).join(", ")}.
      In ${GUIDE.sure.toLocaleString()} tries, that wins ${percent(p.win)}.</aside>
  </section>`;
  const cover = chapters.find((c) => c.map);
  return `<!DOCTYPE html><html lang="en" data-game="${document.documentElement.dataset.game}" data-time="day"><head><meta charset="utf-8">
    <base href="${location.origin}/"><title>The journey of ${esc(starter)}</title>
    <link rel="stylesheet" href="vendor/vt323/vt323.css"><link rel="stylesheet" href="css/tokens.css"><link rel="stylesheet" href="css/guide.css"></head><body class="story">
    <section class="page cover"><div class="title"><small>Pokémon ${esc(game)}</small><h1>The journey of ${esc(starter)}</h1>
      <p>${pages.length} battles, from the lab to the Champion${wishes.length ? `, with ${list(wishes.map((sp) => esc(name(sp))))} at your side` : ""}.</p></div>
      ${cover ? `<figure class="shot cover-shot"><img src="${cover.map}" alt=""></figure>` : ""}
      <p class="fine">Every battle in this book was played out by the PokéMap simulator, with the trainers thinking the way the game's own AI does. The places, people and battle screens come from your own copy of the game.</p></section>
    ${chapters.map(chapter).join("")}</body></html>`;
}
