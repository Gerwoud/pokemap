// The team simulator: your team against any trainer, by numbers and by playing it out.
"use strict";

const SIM_BATTLES = 1000;
const SIM_LINE = 1300; // ms each line of a replay stays

// ---------- the worker that plays the battles ----------
let simWorker = null, simJob = 0;
const simWaiting = new Map();
function simRun(job, id, extra = {}) {
  if (!simWorker) {
    simWorker = new Worker(`js/sim/worker.js${window.POKEMAP_VERSION}`);
    simWorker.onmessage = (e) => { const done = simWaiting.get(e.data.id); simWaiting.delete(e.data.id); if (done) done(e.data.result); };
  }
  const msg = { id: ++simJob, job, mine: extra.mine || sim.team, theirs: sim.data.trainers[id], opts: { badges: sim.badges, ...extra, mine: undefined } };
  if (simWorker.rom !== sim.rom) { msg.data = sim.data; simWorker.rom = sim.rom; }
  return new Promise((ok) => { simWaiting.set(msg.id, ok); simWorker.postMessage(msg); });
}

// ---------- opening and closing ----------
async function openSim(foe) {
  if (!state.rom.battle) return;
  const panel = $("#sim");
  try { await loadSim(); } catch { return; }
  closeDex();
  sim.foe = foe || sim.foe || mainBattles().find((b) => b.badges >= sim.badges).id;
  document.body.classList.remove("sidebar-open");
  panel.hidden = false;
  simReplay.stop();
  renderSim();
  panel.scrollTop = 0;
}
function closeSim() {
  $("#sim").hidden = true;
  simReplay.stop();
}

// ---------- what it looks like ----------
const moveName = (id) => sim.data.moves[id].name;
function renderSim() {
  const foe = simFoe(sim.foe), main = mainBattles();
  const inMain = main.some((b) => b.id === sim.foe);
  $("#sim").innerHTML = `<div class="dex-top"><b>Can my team win?</b><button type="button" class="sim-close" title="Close">×</button></div>
    <div class="sim-cols">
      <section class="sim-side">
        <div class="dex-sec">Your team<small>${sim.before ? `<button type="button" data-sim="back">Back to my own team</button>` : state.save ? `<button type="button" data-sim="save">Use my save's party</button>` : "Pick them here, or load your save"}</small></div>
        <div class="sim-team">${Array.from({ length: 6 }, (_, i) => simSlot(sim.team[i], i)).join("")}</div>
        <div id="sim-edit">${sim.edit >= 0 ? simEditor() : ""}</div>
        <div class="sim-set">
          <label title="Badges raise your Pokémon's stats a little">Badges <select data-set="badges">${Array.from({ length: 9 }, (_, n) => `<option${n === sim.badges ? " selected" : ""}>${n}</option>`).join("")}</select></label>
          <label title="Decides the rival's team">Your starter <select data-set="starter">${starters().map((s) => `<option${s === sim.starter ? " selected" : ""}>${s}</option>`).join("")}</select></label>
        </div>
      </section>
      <section class="sim-side">
        <div class="dex-sec">Against<small>or press Battle on any trainer</small></div>
        <select data-set="foe" class="sim-foe-pick">${inMain ? "" : `<option value="${sim.foe}" selected>${esc(foe.title)} (Lv ${topLevel(sim.foe)})</option>`}
          ${main.map((b) => `<option value="${b.id}"${b.id === sim.foe ? " selected" : ""}>${esc(b.title)} (Lv ${b.level})</option>`).join("")}</select>
        ${foe.teams.length > 1 ? `<select data-set="foe">${foe.teams.map((t) => `<option value="${t.id}"${t.id === sim.foe ? " selected" : ""}>${esc(t.label)}</option>`).join("")}</select>` : ""}
        <div class="sim-foe"><img src="api/${state.rom.id}/trainerpic/${foe.pic}.png" alt="" width="64" height="64">
          <div>${sim.data.trainers[sim.foe].mons.map((m) => `<div class="sim-foe-mon"><img src="${iconUrl(m.species)}" alt="" width="32" height="32"><span><b>${esc(sim.data.species[m.species].name)}</b> Lv ${m.level}<small>${m.moves.map((id) => esc(moveName(id))).join(" · ")}</small></span></div>`).join("")}</div></div>
      </section>
    </div>
    <div id="sim-out"></div>`;
  if (sim.team.length) simResults(); else $("#sim-out").innerHTML = `<p class="sim-empty">Add a Pokémon to see how you'd do.</p>`;
}

function simSlot(m, i) {
  if (!m) return i === sim.team.length ? `<button type="button" class="sim-slot add" data-slot="${i}">+ Add</button>` : `<span class="sim-slot none"></span>`;
  return `<button type="button" class="sim-slot${i === sim.edit ? " on" : ""}" data-slot="${i}" title="Change"><img src="${iconUrl(m.species)}" alt="" width="32" height="32"><b>${esc(simName(m))}</b><small>Lv ${m.level}</small></button>`;
}

function simEditor() {
  const m = sim.team[sim.edit];
  const names = `<datalist id="sim-names">${state.dex.map((d) => `<option>${esc(d.name)}</option>`).join("")}</datalist>`;
  if (!m) return `<div class="sim-edit"><label>Pokémon <input data-mon="species" list="sim-names" placeholder="Type a name" autocomplete="off"></label>${names}</div>`;
  const sp = sim.data.species[m.species], can = movesFor(m.species, m.level);
  const known = new Set([...can.now, ...can.later, ...can.other]);
  const opts = (ids, label, now) => ids.length ? `<optgroup label="${label}">${ids.map((id) => [id, moveName(id)]).sort((a, b) => a[1].localeCompare(b[1])).map(([id, n]) => `<option value="${id}"${id === now ? " selected" : ""}>${esc(n)}</option>`).join("")}</optgroup>` : "";
  const items = Object.entries(state.itemNames).filter(([id]) => id >= 133 && id <= 225).sort((a, b) => a[1].localeCompare(b[1]));
  return `<div class="sim-edit">${names}
    <div class="sim-row"><label>Pokémon <input data-mon="species" list="sim-names" value="${esc(sp.name)}" autocomplete="off"></label>
      <label class="short">Level <input data-mon="level" type="number" min="1" max="100" value="${m.level}"></label></div>
    <div class="sim-moves">${[0, 1, 2, 3].map((k) => { const now = m.moves[k]; return `<select data-move="${k}" aria-label="Move ${k + 1}"><option value="0">no move</option>${now && !known.has(now) ? opts([now], "Known", now) : ""}${opts(can.now, "Learned by now", now)}${opts(can.other, "TMs, tutors and eggs", now)}${opts(can.later, "Learned later", now)}</select>`; }).join("")}</div>
    <div class="sim-row"><label>Nature <select data-mon="nature">${BT.NATURES.map((n, i) => `<option value="${i}"${i === m.nature ? " selected" : ""}>${n}</option>`).join("")}</select></label>
      <label>Holds <select data-mon="item"><option value="0">nothing</option>${items.map(([id, n]) => `<option value="${id}"${+id === m.item ? " selected" : ""}>${esc(n)}</option>`).join("")}</select></label>
      ${sp.abilities.length > 1 ? `<label>Ability <select data-mon="ability">${sp.abilities.map((a) => `<option value="${a}"${a === m.ability ? " selected" : ""}>${esc(sim.data.abilities[a])}</option>`).join("")}</select></label>` : ""}</div>
    <div class="sim-row"><button type="button" data-sim="usual">Moves it would know</button><button type="button" data-sim="remove">Remove</button><button type="button" data-sim="done">Done</button></div></div>`;
}

// ---------- the answer ----------
async function simResults() {
  const out = $("#sim-out"), id = sim.foe, team = sim.team;
  out.innerHTML = `<div class="sim-answer"><div id="sim-rate" class="sim-rate">Playing ${SIM_BATTLES.toLocaleString("en")} battles…</div>
      <div class="sim-buttons"><button type="button" data-sim="watch">Watch a battle</button><button type="button" data-sim="catch">What should I catch?</button><button type="button" data-sim="tms">Which TM should I teach?</button><button type="button" data-sim="run">Check the whole game</button><button type="button" data-sim="guide" title="Every hard battle in order, with the level and catches you need: a booklet to print">My battle plan</button><button type="button" data-sim="story" title="Your journey through the game as a story book, with pictures from your game">My story</button></div></div>
    <div id="sim-watch" hidden></div><div id="sim-catch" hidden></div><div id="sim-tms" hidden></div><div id="sim-run" hidden></div>
    ${simWarnings()}${simGrid()}
    <p class="sim-note">An estimate: the trainer picks moves the way the game's trainers do, but you're played by a simple rule (hit hard, switch out of bad matchups) and never use items from the bag. It's best for comparing teams.${simLeftOut()}</p>`;
  const r = await simRun("rate", id, { n: SIM_BATTLES });
  if (sim.foe !== id || sim.team !== team || !$("#sim-rate")) return;
  const pct = r.wins / r.n, best = r.mons.map((m, i) => ({ ...m, i })).sort((a, b) => b.dealt - a.dealt)[0];
  const words = pct >= 0.95 ? "You should win this." : pct >= 0.7 ? "You'll probably win." : pct >= 0.4 ? "It could go either way." : pct >= 0.1 ? "You'll need some luck." : "You're not ready for this one yet.";
  $("#sim-rate").innerHTML = `<b class="${pct >= 0.7 ? "good" : pct >= 0.4 ? "mid" : "bad"}">${pct > 0 && pct < 0.01 ? "under 1" : pct < 1 && pct > 0.99 ? "over 99" : Math.round(pct * 100)}%</b>
    <span><strong>${words}</strong><small>${r.wins ? `On a win, ${r.left.toFixed(1)} of ${team.length} still standing.` : "Not one win."}${team.length > 1 ? ` ${esc(simName(team[best.i]))} does the most work.` : ""}</small>${simFaints(r, team)}</span>`;
}

// How often each of them faints, won or lost: a good chance to win can still cost you someone.
function simFaints(r, team) {
  const near = (x) => (x < 0.03 ? "hardly ever" : x > 0.97 ? "nearly always" : `about ${Math.max(5, Math.round(x * 20) * 5)}%`);
  const all = r.mons.map((m, i) => ({ name: simName(team[i]), faints: 1 - m.alive })).sort((a, b) => b.faints - a.faints);
  return `<small class="sim-faints"><b>Who faints</b>, if played simply: ${all.map((m) => `${esc(m.name)} ${near(m.faints)}`).join(" · ")}.
    You win without losing anyone: ${near(r.safe / r.n)}.</small>`;
}

// The two that would face each other, ready for battle with everything at full health.
function simPairs() {
  const mine = sim.team.map((m) => Object.assign(BT.makeMon(sim.data, m), { mine: true, name: simName(m) }));
  const theirs = sim.data.trainers[sim.foe].mons.map((m) => BT.makeMon(sim.data, m));
  return { mine, theirs, st: { badges: sim.badges } };
}
function bestMove(a, b, st) {
  let top = { id: 0, dmg: 0 };
  for (const id of a.moves) { const dmg = BT.expected(sim.data, id, a, b, st); if (dmg > top.dmg) top = { id, dmg }; }
  return { ...top, hits: top.dmg ? Math.ceil(b.hp / top.dmg) : Infinity };
}

function simGrid() {
  const { mine, theirs, st } = simPairs();
  const times = (n) => (n === Infinity ? "can't" : n > 9 ? "10+" : n);
  return `<div class="dex-sec">One on one<small>hits you need · hits they need</small></div><div class="sim-scroll"><table class="sim-grid"><tr><th></th>${theirs.map((t) => `<th title="${esc(t.name)}"><img src="${iconUrl(t.species)}" alt="${esc(t.name)}" width="32" height="32"><small>${t.level}</small></th>`).join("")}</tr>
    ${mine.map((m) => `<tr><th title="${esc(m.name)}"><img src="${iconUrl(m.species)}" alt="${esc(m.name)}" width="32" height="32"><small>${m.level}</small></th>${theirs.map((t) => {
      const me = bestMove(m, t, st), they = bestMove(t, m, st), first = BT.speedOf(m, st) > BT.speedOf(t, st);
      const ahead = me.hits === Infinity && they.hits === Infinity ? 0 : me.hits < they.hits || (me.hits === they.hits && first) ? 1 : -1;
      const tip = `${me.id ? `${m.name} needs ${times(me.hits)} with ${moveName(me.id)}` : `${m.name} can't hurt ${t.name}`}.\n${they.id ? `${t.name} needs ${times(they.hits)} with ${moveName(they.id)}` : `${t.name} can't hurt ${m.name}`}.\n${first ? m.name : t.name} moves first.`;
      return `<td class="${ahead > 0 ? "good" : ahead < 0 ? "bad" : ""}" title="${esc(tip)}"><b>${first ? "▸" : ""}${times(me.hits)}</b><i>${first ? "" : "▸"}${times(they.hits)}</i></td>`;
    }).join("")}</tr>`).join("")}</table></div><p class="sim-key"><span class="good">✓ you win it</span> · <span class="bad">✕ they do</span> · ▸ moves first</p>`;
}

function simWarnings() {
  const { mine, theirs, st } = simPairs(), out = [];
  for (const t of theirs) {
    const back = mine.map((m) => bestMove(t, m, st)), forth = mine.map((m) => bestMove(m, t, st));
    if (back.every((b) => b.hits <= 2)) { const b = back.reduce((x, y) => (y.dmg > x.dmg ? y : x)); out.push(`Nobody on your team takes more than two hits from <b>${esc(t.name)}</b> (${esc(moveName(b.id))}).`); }
    if (forth.every((f) => f.hits >= 5)) out.push(forth.some((f) => f.id) ? `You barely hurt <b>${esc(t.name)}</b>: it takes at least ${Math.min(...forth.map((f) => f.hits))} hits.` : `Nothing you have can hurt <b>${esc(t.name)}</b>.`);
  }
  for (const m of mine) if (theirs.every((t) => bestMove(m, t, st).hits === Infinity)) out.push(`<b>${esc(m.name)}</b> has no move that does anything here.`);
  if (sim.data.trainers[sim.foe].double) out.unshift(sim.team.length > 1 ? "This is a double battle: your first two Pokémon start together." : "This is a double battle: the game wants you to bring at least two Pokémon.");
  return out.length ? `<ul class="sim-warn">${[...new Set(out)].slice(0, 6).map((w) => `<li>${w}</li>`).join("")}</ul>` : "";
}
function simLeftOut() {
  const ids = new Set([...sim.team, ...sim.data.trainers[sim.foe].mons].flatMap((m) => m.moves).filter((id) => sim.data.moves[id] && BT.LEFT_OUT.has(sim.data.moves[id].effect)));
  return ids.size ? ` These moves do nothing here yet: ${[...ids].map((id) => esc(moveName(id))).join(", ")}.` : "";
}

// ---------- the whole game ----------
async function simWholeGame() {
  const box = $("#sim-run"), team = sim.team, list = mainBattles();
  box.hidden = false;
  box.innerHTML = `<div class="dex-sec">The whole game<small>this team as it is now: same moves, not evolved further</small></div><table class="sim-table"><tr><th>Battle</th><th>Their top level</th><th>Now</th><th title="If your whole team had this level">Level you'd need</th></tr>
    ${list.map((b) => `<tr data-foe="${b.id}"><td>${esc(b.title)}</td><td>${b.level}</td><td>…</td><td>…</td></tr>`).join("")}</table>`;
  for (const b of list) {
    const [r, need] = await Promise.all([simRun("rate", b.id, { n: 200, badges: b.badges }), simRun("level", b.id, { badges: b.badges })]);
    const row = box.querySelector(`[data-foe="${b.id}"]`);
    if (!row || sim.team !== team) return;
    const pct = r.wins / r.n;
    row.children[2].innerHTML = `<span class="${pct >= 0.7 ? "good" : pct >= 0.4 ? "mid" : "bad"}">${Math.round(pct * 100)}%</span>`;
    row.children[3].textContent = need === null ? "not even 100" : need;
  }
}

// ---------- watching one battle ----------
const simReplay = {
  timer: null, log: [], at: 0, screen: null,
  stop() { clearInterval(this.timer); this.timer = null; if (this.screen) this.screen.stop(); },
  async start() {
    this.stop();
    const foe = simFoe(sim.foe), id = sim.foe, team = sim.team, rom = sim.rom, foes = sim.data.trainers[id].mons;
    const named = team.map((m) => ({ ...m, name: simName(m) }));
    const r = await simRun("replay", id, { seed: 1 + Math.floor(Math.random() * 1e9), names: ["You", foe.title] });
    const canvas = Object.assign(document.createElement("canvas"), { width: 240, height: 160 });
    const screen = await BattleScreen.make(canvas, { trainer: id, trainerPic: `api/${rom}/trainerpic/${foe.pic}.png`, team: team.map((m) => m.species), foes: foes.map((m) => m.species) }).catch(() => null);
    const box = $("#sim-watch");
    if (!box || sim.rom !== rom || sim.foe !== id || sim.team !== team || !named.length) return;
    this.stop();
    this.screen = screen;
    const out = r.log.findIndex((l) => l.text.startsWith("Go! ")); // before that, yours is still in its ball
    // The trainer first, then what happened, then how it ended.
    this.log = [{ text: `${foe.title} would like to battle!`, trainer: true }, ...r.log.map((l, i) => (i < out ? { ...l, mons: l.mons.map((m, p) => (p & 1 ? m : null)) } : l)),
      { text: r.win ? `You won in ${r.turns} turn${r.turns === 1 ? "" : "s"}!` : `You lost to ${foe.title}.`, mons: r.log.at(-1).mons, trainer: !!r.win }];
    this.at = 0;
    box.hidden = false;
    box.innerHTML = `<p class="sim-say" aria-live="polite"></p>
      <div class="sim-buttons"><button type="button" data-sim="pause">Pause</button><button type="button" data-sim="skip">Skip to the end</button><button type="button" data-sim="watch">Another one</button></div>`;
    if (screen) box.prepend(canvas);
    box.classList.toggle("plain", !screen); // without the graphics the text still tells the story
    this.show();
    this.play();
    box.scrollIntoView({ block: "nearest" });
  },
  play() {
    this.stop();
    this.timer = setInterval(() => { if (this.at < this.log.length - 1) { this.at++; this.show(); } else { clearInterval(this.timer); this.timer = null; } }, SIM_LINE);
  },
  show(still = false) {
    const say = $("#sim-watch .sim-say"), step = this.log[this.at];
    if (!say || !step) return this.stop();
    say.textContent = step.text;
    if (this.screen) this.screen.show(step.text, step.mons, { time: SIM_LINE, trainer: step.trainer, still });
  },
};

// ---------- clicks and changes ----------
function simChanged(redraw = true) {
  sim.team = sim.team.slice(); // a new list: results still on their way for the old one are dropped
  storeTeam();
  simReplay.stop();
  if (redraw) renderSim();
}
$("#sim-open").addEventListener("click", () => openSim());
document.addEventListener("click", (e) => { // before the trainer row itself, which would jump to the map
  const b = e.target.closest("[data-battle]");
  if (!b) return;
  e.stopPropagation();
  openSim(+b.dataset.battle);
}, true);
$("#sim").addEventListener("click", (e) => {
  if (e.target.closest(".sim-close")) return closeSim();
  const slot = e.target.closest("[data-slot]");
  if (slot) {
    sim.edit = sim.edit === +slot.dataset.slot ? -1 : +slot.dataset.slot;
    simReplay.stop();
    renderSim();
    const first = $('#sim-edit [data-mon="species"]');
    if (first && !sim.team[sim.edit]) first.focus();
    return;
  }
  const row = e.target.closest("tr[data-foe]");
  if (row) { sim.foe = +row.dataset.foe; simReplay.stop(); renderSim(); $("#sim").scrollTop = 0; return; }
  const b = e.target.closest("[data-sim]");
  if (!b) return;
  const m = sim.team[sim.edit];
  switch (b.dataset.sim) {
    case "save": teamFromSave(); return simChanged();
    case "back": sim.team = sim.before; sim.before = null; sim.edit = -1; return simChanged();
    case "remove": sim.team.splice(sim.edit, 1); sim.edit = -1; return simChanged();
    case "done": sim.edit = -1; return renderSim();
    case "usual": m.moves = usualMoves(m.species, m.level); m.own = false; return simChanged();
    case "watch": return simReplay.start();
    case "run": return simWholeGame();
    case "catch": return simCatch();
    case "tms": return simTms();
    case "guide": return openGuide();
    case "story": return openGuide(true);
    case "skip": simReplay.stop(); simReplay.at = simReplay.log.length - 1; return simReplay.show(true);
    case "pause": if (simReplay.timer) { simReplay.stop(); b.textContent = "Play"; } else { simReplay.play(); b.textContent = "Pause"; }
  }
});
$("#sim").addEventListener("change", (e) => {
  const { set, mon, move } = e.target.dataset, v = e.target.value;
  if (set === "foe") {
    sim.foe = +v;
    const b = mainBattles().find((x) => x.id === sim.foe);
    if (b && b.badges !== sim.badges) { sim.badges = b.badges; storeTeam(); } // what you'd have by then
    simReplay.stop(); return renderSim();
  }
  if (set === "badges") { sim.badges = +v; return simChanged(); }
  if (set === "starter") { sim.starter = v; return simChanged(); }
  const m = sim.team[sim.edit];
  if (move !== undefined && m) {
    const four = [0, 1, 2, 3].map((k) => (k === +move ? +v : m.moves[k] || 0));
    m.moves = [...new Set(four.filter(Boolean))];
    m.own = true;
    return simChanged();
  }
  if (mon === "species") {
    const d = state.dex.find((x) => fold(x.name) === fold(v.trim()));
    if (!d || !sim.data.species[d.species]) return;
    // A new one starts at the level of the rest of the team.
    const level = m ? m.level : sim.team.length ? Math.round(sim.team.reduce((a, x) => a + x.level, 0) / sim.team.length) : topLevel(sim.foe);
    sim.team[sim.edit] = newMon(d.species, level);
    return simChanged();
  }
  if (mon === "level") {
    m.level = Math.max(1, Math.min(100, parseInt(v, 10) || m.level));
    if (!m.own) m.moves = usualMoves(m.species, m.level);
    return simChanged();
  }
  if (mon) { m[mon] = +v; simChanged(); }
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("#sim").hidden) closeSim(); });
