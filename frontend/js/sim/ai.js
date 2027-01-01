"use strict";
// How trainers choose, the way the game does it. Scoring moves runs the game's own scripts, read
// from the ROM (backend/gba/data/battle_ai.py); switching and using items follow the game's rules,
// odd ones included. Loaded after battle.js, by the page and the worker.
//
// In the scripts 0 is the target (you) and 1 the trainer's own Pokémon; 2 and 3 are their partners in a
// double battle. Emerald's trainers then weigh every move against everyone else on the field, their own
// partner too. In the other games they pick one of your two at random first.

const TrainerAI = (() => {
  const { AB, moveBase, typeStep, speedOf } = BT.parts;
  const floor = Math.floor;
  // Effects whose power says little: Explosion, two-turn moves, Focus Punch, Overheat...
  const ODD_POWER = new Set([7, 8, 39, 75, 80, 145, 151, 161, 170, 182, 190, 204]);
  const NO_MOVE = 0xffff;
  const WEATHER = { sun: 0, rain: 1, sand: 2, hail: 3 };

  // ---------- the game's status bits ----------
  function status1(m) {
    return m.status === "slp" ? Math.max(1, m.sleep & 7) : { psn: 8, brn: 16, frz: 32, par: 64, tox: 128 }[m.status] || 0;
  }
  function status2(m) {
    const v = m.vol;
    return ((v.confused ? 7 : 0) | (v.uproar ? 0x10 : 0) | (v.trap ? 0xe000 : 0) | (v.love ? 0xf0000 : 0) | (v.focus ? 0x100000 : 0) | (m.asWas ? 0x200000 : 0)
      | (v.sub ? 0x1000000 : 0) | (v.bond ? 0x2000000 : 0) | (v.meanLook ? 0x4000000 : 0) | (v.nightmare ? 0x8000000 : 0) | (v.curse ? 0x10000000 : 0)
      | (v.foresight ? 0x20000000 : 0) | (v.curl ? 0x40000000 : 0) | (v.torment ? 0x80000000 : 0)) >>> 0;
  }
  function status3(m) {
    const v = m.vol;
    return (v.seeded ? 4 : 0) | (v.lockOn ? 8 : 0) | (v.perish ? 0x20 : 0) | (v.away ? { fly: 0x40, dig: 0x80, dive: 0x40000 }[v.away] : 0) | (v.minimized ? 0x100 : 0)
      | (v.charged ? 0x200 : 0) | (v.ingrain ? 0x400 : 0) | (v.yawn ? 0x800 : 0) | (v.mudSport ? 0x10000 : 0) | (v.waterSport ? 0x20000 : 0);
  }
  function sideBits(s) {
    return (s.reflect ? 1 : 0) | (s.lightScreen ? 2 : 0) | (s.spikes ? 0x10 : 0) | (s.safeguard ? 0x20 : 0) | (s.future ? 0x40 : 0) | (s.mist ? 0x100 : 0);
  }
  // Which way a move's type works on a Pokémon: 2 super effective, 1 normal, 0.5 not very, 0 nothing.
  // Only the direction, as the game's switching rules see it.
  function against(data, id, types, ability) {
    const mv = data.moves[id];
    if (!mv || id === 165) return 1;
    if (ability === AB.LEVITATE && mv.type === 4) return 0;
    let x = 1;
    for (const [t, on, m] of data.chart) {
      if (t !== mv.type) continue;
      if (types[0] === on) x *= m / 10;
      if (types[1] === on && types[1] !== types[0]) x *= m / 10;
    }
    if (ability === AB.WONDER_GUARD && x <= 1 && mv.power) return 0;
    return !x ? 0 : !mv.power || x === 1 ? 1 : x > 1 ? 2 : 0.5; // status moves are never super effective
  }

  // ---------- scoring moves with the game's scripts ----------
  class Scorer {
    constructor(b, target = b.act(0)) {
      this.b = b; this.data = b.data; this.code = b.data.ai.code;
      this.st = b.field();
      this.mons = [target, b.act(1), b.partner(target), b.partner(b.act(1))];
      this.luck = [0, 1, 2, 3].map(() => 100 - b.rnd(16));
      this.damage = [];
      this.r = 0; // the last answer: the game keeps it from one move to the next
    }
    // Effect, power and type of a move number, also for "none" and "couldn't move".
    facts(id) { const m = this.data.moves[id]; return m ? [m.effect, m.power, m.type] : id === NO_MOVE ? this.data.ai.noMove : [0, 0, 0]; }
    // Damage as the AI guesses it: the plain formula, blind to most special rules.
    guess(k) {
      if (this.damage[k] === undefined) this.damage[k] = this.hit(this.mons[1].moves[k]);
      return this.damage[k];
    }
    hit(id) { return typeStep(this.data, id, this.mons[1], this.mons[0], moveBase(this.data, id, this.mons[1], this.mons[0], this.st)).dmg; }
    rolled(k) { return floor((this.guess(k) * this.luck[k]) / 100) || 1; }
    counts(id) { const mv = this.data.moves[id]; return !!mv && mv.power > 1 && !ODD_POWER.has(mv.effect); }
    howPowerful(k) {
      const moves = this.mons[1].moves;
      if (!this.counts(moves[k])) return 0;
      return moves.every((id, j) => !this.counts(id) || this.rolled(j) <= this.rolled(k)) ? 2 : 1;
    }
    effectiveness(id) {
      const { dmg } = typeStep(this.data, id, this.mons[1], this.mons[0], 40); // it misses "doesn't affect" when the other type makes it 1
      return { 120: 80, 240: 160, 30: 20, 15: 10 }[dmg] || dmg;
    }
    // Its own ability it knows. Yours it has seen, can feel (Shadow Tag...), or guesses.
    ability(who) {
      const m = this.mons[who], all = this.data.species[m.species].abilities;
      if (who === 1) return m.ability;
      const { shown } = this.b.memo(m);
      if (shown) return shown;
      if ([AB.SHADOW_TAG, AB.MAGNET_PULL, AB.ARENA_TRAP].includes(m.ability)) return m.ability;
      return all.length > 1 ? all[this.b.rnd(65536) & 1 ? 0 : 1] : all[0] || 0;
    }
    // 1 yes, 0 no, 2 can't tell
    hasAbility(who, id) {
      const m = this.mons[who];
      if (!m) return 0;
      const shown = who & 1 ? 0 : this.b.memo(m).shown;
      if (shown) return shown === id ? 1 : 0;
      if (who & 1 || [AB.SHADOW_TAG, AB.MAGNET_PULL, AB.ARENA_TRAP].includes(m.ability)) return m.ability === id ? 1 : 0;
      const all = this.data.species[m.species].abilities;
      return all.length > 1 ? (all.includes(id) ? 2 : 0) : all[0] === id ? 1 : 0;
    }
    knows(who, id) { return who & 1 ? this.mons[who].hp > 0 && this.mons[who].moves.includes(id) : this.b.memo(this.mons[0]).seen.includes(id); }
    // Does it have a move with this effect? About you it goes by the first four moves it saw.
    knowsEffect(who, e) {
      if (who & 1) return this.mons[1].moves.some((x) => this.data.moves[x].effect === e);
      return this.data.ai.kanto || this.b.memo(this.mons[0]).seen.some((x) => this.facts(x)[0] === e);
    }
    goesFirst() { // 0 the trainer, 1 you, 2 you by a coin flip on equal speed
      const mine = speedOf(this.mons[1], this.st), yours = speedOf(this.mons[0], this.st);
      if (mine === yours) return this.b.rnd(65536) & 1 ? 2 : 0;
      return mine > yours ? 0 : 1;
    }

    // One script for one move; returns the new score.
    run(at, k, score) {
      const { b, data, code, mons } = this, sideOf = (who) => mons[who & 1].side, id = mons[1].moves[k], mv = data.moves[id], back = [];
      for (let steps = 0; at >= 0 && steps < 2000; steps++) {
        const [op, a, c, d, e] = code[at];
        const m = a < 4 ? mons[a] : null; // who it is about, for most commands
        at++;
        switch (op) {
          case 0x00: if (b.rnd(256) < a) at = c; break;
          case 0x01: if (b.rnd(256) > a) at = c; break;
          case 0x02: if (b.rnd(256) === a) at = c; break;
          case 0x03: if (b.rnd(256) !== a) at = c; break;
          case 0x04: score = Math.max(0, score + (a > 127 ? a - 256 : a)); break;
          case 0x05: if (floor((100 * m.hp) / m.max) < c) at = d; break;
          case 0x06: if (floor((100 * m.hp) / m.max) > c) at = d; break;
          case 0x07: if (floor((100 * m.hp) / m.max) === c) at = d; break;
          case 0x08: if (floor((100 * m.hp) / m.max) !== c) at = d; break;
          case 0x09: if (m && status1(m) & c) at = d; break;
          case 0x0a: if (!m || !(status1(m) & c)) at = d; break;
          case 0x0b: if (m && status2(m) & c) at = d; break;
          case 0x0c: if (!m || !(status2(m) & c)) at = d; break;
          case 0x0d: if (m && status3(m) & c) at = d; break;
          case 0x0e: if (!m || !(status3(m) & c)) at = d; break;
          case 0x0f: if (sideBits(sideOf(a)) & c) at = d; break;
          case 0x10: if (!(sideBits(sideOf(a)) & c)) at = d; break;
          case 0x11: if (this.r < a) at = c; break;
          case 0x12: if (this.r > a) at = c; break;
          case 0x13: case 0x26: if (this.r === a) at = c; break;
          case 0x14: case 0x27: if (this.r !== a) at = c; break;
          case 0x19: if (id === a) at = c; break;
          case 0x1a: if (id !== a) at = c; break;
          case 0x1b: case 0x1d: if (a.includes(this.r)) at = c; break;
          case 0x1c: case 0x1e: if (!a.includes(this.r)) at = c; break;
          case 0x1f: if (mons[1].moves.some((x) => data.moves[x].power)) at = a; break;
          case 0x20: if (!mons[1].moves.some((x) => data.moves[x].power)) at = a; break;
          case 0x21: this.r = Math.min(255, b.turn - 1); break;
          case 0x22: this.r = a === 4 ? mv.type : mons[a & 1].types[a >> 1]; break;
          case 0x23: this.r = mv.power; break;
          case 0x24: this.r = this.howPowerful(k); break;
          case 0x25: this.r = m.vol.last || 0; break;
          case 0x28: if (this.goesFirst() === a) at = c; break;
          case 0x29: if (this.goesFirst() !== a) at = c; break;
          case 0x2c: this.r = b.bench(mons[a & 1].mine ? 0 : 1, true).length; break;
          case 0x2d: this.r = id; break;
          case 0x2e: this.r = mv.effect; break;
          case 0x2f: this.r = this.ability(a & 1); break;
          case 0x30: this.r = Math.max(...mons[1].moves.map((x) => this.effectiveness(x))); break;
          case 0x31: if (this.effectiveness(id) === a) at = c; break;
          case 0x34: if (sideOf(a).mons.some((x) => x.hp > 0 && status1(x) === c)) at = d; break;
          case 0x35: if (!sideOf(a).mons.some((x) => x.hp > 0 && status1(x) === c)) at = d; break;
          case 0x36: if (b.st.weather) this.r = WEATHER[b.st.weather]; break;
          case 0x37: if (mv.effect === a) at = c; break;
          case 0x38: if (mv.effect !== a) at = c; break;
          case 0x39: if (m.stages[c] + 6 < d) at = e; break;
          case 0x3a: if (m.stages[c] + 6 > d) at = e; break;
          case 0x3b: if (m.stages[c] + 6 === d) at = e; break;
          case 0x3c: if (m.stages[c] + 6 !== d) at = e; break;
          case 0x3d: if (mv.power > 1 && mons[0].hp <= this.rolled(k)) at = a; break;
          case 0x3e: if (mv.power > 1 && mons[0].hp > this.rolled(k)) at = a; break;
          case 0x3f: if (m && this.knows(a, c)) at = d; break;
          case 0x40: if (!m || !this.knows(a, c)) at = d; break;
          case 0x41: if (m && this.knowsEffect(a, c)) at = d; break;
          case 0x42: if (!m || !this.knowsEffect(a, c)) at = d; break;
          case 0x43: if (c === 1 && m.vol.encore) at = d; break; // 0 = Disable, which battle.js leaves out
          case 0x44: if (a === 1 && mons[1].vol.encore && mons[1].vol.encore.id === id) at = c; break;
          case 0x48: this.r = data.holds[m.item] || 0; break;
          case 0x49: this.r = { m: 0, f: 0xfe }[m.gender] ?? 0xff; break;
          case 0x4a: this.r = b.isNew(m) ? 1 : 0; break;
          case 0x4b: this.r = m.vol.stock || 0; break;
          case 0x4c: this.r = b.double ? 1 : 0; break;
          case 0x4d: this.r = b.memo(mons[a & 1]).usedItem || 0; break;
          case 0x4e: this.r = this.facts(this.r)[2]; break;
          case 0x4f: this.r = this.facts(this.r)[1]; break;
          case 0x50: this.r = this.facts(this.r)[0]; break;
          case 0x51: this.r = m.vol.shield || 0; break;
          case 0x58: back.push(at); at = a; break;
          case 0x59: at = a; break;
          case 0x5a: if (!back.length) return score; at = back.pop(); break;
          case 0x5b: { const n = mons[1].level - mons[0].level; if (a === 0 ? n > 0 : a === 1 ? n < 0 : n === 0) at = c; break; }
          case 0x5c: if (mons[0].vol.taunt) at = a; break;
          case 0x5d: if (!mons[0].vol.taunt) at = a; break;
          case 0x5e: if (!mons[0].mine) at = a; break; // the target is its own partner
          case 0x5f: this.r = m && m.types.includes(c) ? 1 : 0; break;
          case 0x60: this.r = this.hasAbility(a, c); break;
          case 0x61: if (m && m.vol.flashFire) at = c; break;
          case 0x62: if (m && m.item === c) at = d; break;
          case 0x45: case 0x46: case 0x47: return score; // Safari Zone and roaming Pokémon
        }
      }
      return score;
    }
  }
  // The game remembers the first four moves it sees from you, over the whole battle. The
  // games before Emerald fill the list with repeats too.
  function remember(b, target) {
    const { seen } = b.memo(target), last = target.vol.last;
    if (last && seen.length < 4 && ((b.data.ai && b.data.ai.kanto) || !seen.includes(last))) seen.push(last);
  }

  // The score of each move slot. `can`: the slots it may pick.
  function scores(b, can, target = b.act(0), flags = b.ai) {
    if (target.mine) remember(b, target);
    const me = b.act(1), out = me.moves.map((_, k) => (can.has(k) ? 100 : 0)), s = b.data.ai && new Scorer(b, target);
    if (!s) return out;
    for (let flag = 0; flag < 29; flag++) { // the last three are for the Safari Zone and roaming Pokémon
      if (!((flags >>> flag) & 1)) continue;
      for (let k = 0; k < me.moves.length; k++) out[k] = me.pp[k] > 0 ? s.run(b.data.ai.start[flag], k, out[k]) : 0;
    }
    return out;
  }

  // ---------- switching ----------
  // The party slot to switch to, or -1 to stay in.
  function switchTo(b) {
    const { data } = b, me = b.act(1), foes = b.foes(), mons = b.sides[1].mons, bench = b.bench(1);
    if (!bench.length || !b.canSwitch(1)) return -1;
    if (me.vol.perish === 1) return next(b);
    // By your species' own types, even after Conversion or Camouflage.
    const hits = (m, foe) => m.moves.filter((id) => against(data, id, data.species[foe.species].types, foe.ability) === 2);
    const good = foes.reduce((n, foe) => n + hits(me, foe).length, 0), [foe] = foes;
    if (!b.double && foe.ability === AB.WONDER_GUARD && !good) {
      for (const k of bench) for (let n = hits(mons[k], foe).length; n > 0; n--) if (b.rnd(3) < 2) return k;
    }
    const got = data.moves[me.vol.landed], power = got ? got.power : 0;
    // Someone who drinks in the move it was just hit by
    if (power && !(good && b.rnd(3))) {
      const drinks = { 10: AB.FLASH_FIRE, 11: AB.WATER_ABSORB, 13: AB.VOLT_ABSORB }[got.type];
      if (drinks && me.ability !== drinks) for (const k of bench) if (mons[k].ability === drinks && b.rnd(65536) & 1) return k;
    }
    // Someone the last move barely touches, who hits you hard: one in `odds` per move that does
    const safer = (most, odds) => {
      if (!power) return -1;
      for (const k of bench) {
        if (against(data, me.vol.landed, mons[k].types, mons[k].ability) !== most) continue;
        for (let n = hits(mons[k], b.lastHitter(me)).length; n > 0; n--) if (b.rnd(odds) === 0) return k;
      }
      return -1;
    };
    if (me.status === "slp" && me.ability === AB.NATURAL_CURE && me.hp >= floor(me.max / 2)) {
      if (!power && b.rnd(65536) & 1) return next(b);
      for (const most of [0, 0.5]) { const k = safer(most, 1); if (k >= 0) return k; }
      if (b.rnd(65536) & 1) return next(b);
    }
    for (let n = good; n > 0; n--) if (b.rnd(10)) return -1; // it can hurt you well enough
    if (me.stages.reduce((sum, s) => sum + Math.max(0, s), 0) > 3) return -1;
    const k = safer(0, 2);
    return k >= 0 ? k : safer(0.5, 3);
  }

  // Who comes in when the game doesn't already know. It looks for the Pokémon your types hurt
  // MOST that also has a super effective move. That looks like a mistake, but it's what it does.
  function next(b) {
    const { data } = b, foe = b.facing(), out = b.act(1), mons = b.sides[1].mons, bench = b.bench(1), left = new Set(bench);
    if (foe.hp > 0 || foe.types) {
      while (left.size) {
        let best = 0, pick = -1;
        for (const k of left) {
          let x = 10;
          for (const a of [foe.types[0], foe.types[1]]) {
            for (const [t, on, m] of data.chart) {
              if (t !== a) continue;
              if (mons[k].types[0] === on) x = floor((x * m) / 10) & 255;
              if (mons[k].types[1] === on && mons[k].types[1] !== mons[k].types[0]) x = floor((x * m) / 10) & 255;
            }
          }
          if (x > best) { best = x; pick = k; }
        }
        if (pick < 0) break;
        if (mons[pick].moves.some((id) => against(data, id, foe.types, foe.ability) === 2)) return pick;
        left.delete(pick);
      }
    }
    // Otherwise the hardest hitter, or so it means to: it uses the stats of the one leaving and the
    // power of the last move anyone used, so only the types of its own moves count.
    const base = moveBase(data, b.lastMove, out, foe, b.field());
    let most = 0, pick = bench[0];
    for (const k of bench) for (const id of mons[k].moves) {
      if (data.moves[id].power === 1) continue;
      const { dmg } = typeStep(data, id, out, foe, base);
      if (dmg > most) { most = dmg; pick = k; }
    }
    return pick;
  }

  // ---------- items ----------
  const HEALS = { 13: 20, 22: 50, 21: 200, 20: 255, 26: 50, 27: 60, 28: 80, 29: 100 }; // Potions, drinks and MooMoo Milk
  const CURES = { 14: ["psn", "tox"], 15: ["brn"], 16: ["frz"], 17: ["slp"], 18: ["par"], 23: ["psn", "tox", "brn", "frz", "slp", "par"] };
  const FULL_RESTORE = 19, GUARD_SPEC = 73, DIRE_HIT = 74, X_ITEMS = new Set([75, 76, 77, 78, 79]);
  // The bag slot to use, or -1.
  function useItem(b) {
    const { items } = b.sides[1], me = b.act(1), alive = b.sides[1].mons.filter((m) => m.hp > 0).length, fresh = b.isNew(me);
    for (const [i, item] of items.entries()) {
      if (!item || (i && alive > items.length - i + 1)) continue; // later ones wait until fewer Pokémon are left
      if (item === FULL_RESTORE ? me.hp < floor(me.max / 4)
        : HEALS[item] ? me.hp < floor(me.max / 4) || me.max - me.hp > HEALS[item]
        : CURES[item] ? CURES[item].includes(me.status) || (item === 23 && me.vol.confused)
        : item === GUARD_SPEC ? fresh && !me.side.mist
        : (X_ITEMS.has(item) || item === DIRE_HIT) && fresh) return i;
    }
    return -1;
  }

  // What the trainer does this turn, in the game's order: switch, item, move.
  function choose(b) {
    const opts = b.options(1);
    if (opts[0].forced) return opts[0];
    const to = switchTo(b);
    if (to >= 0) return { to };
    const slot = useItem(b);
    if (slot >= 0) return { item: b.sides[1].items[slot], slot };
    if (opts[0].slot < 0) return opts[0];
    const can = new Set(opts.map((o) => o.slot));
    if (b.double) return chooseTarget(b, can);
    const { k } = best(b, scores(b, can));
    return { move: b.act(1).moves[k], slot: k };
  }
  // The highest of a list, by luck when there are more: {k, top}
  function best(b, list) {
    const top = Math.max(...list), all = list.map((_, k) => k).filter((k) => list[k] === top);
    return { k: all[b.rnd(all.length)], top };
  }

  // Double battles: a move and who it's for.
  const ASKS_ALLY = 0x5e, DOUBLES_FLAG = 1 << 7;
  function chooseTarget(b, can) {
    const me = b.act(1), ally = b.partner(me), act = (k, target) => ({ move: me.moves[k], slot: k, target: b.place(target) });
    if (!b.data.ai || !b.data.ai.code.some(([op]) => op === ASKS_ALLY)) { const foe = b.facing(); return act(best(b, scores(b, can, foe)).k, foe); }
    // Emerald: the best move for each, and then who gets the best score. Its partner only for a move that
    // is fine to use on a friend.
    const picks = [...b.foes(), ally].filter((m) => m.hp > 0).map((target) => ({ target, ...best(b, scores(b, can, target, b.ai | DOUBLES_FLAG)) }))
      .map((x) => (x.target === ally && x.top < 100 ? { ...x, top: -1 } : x));
    const { k, target } = picks[best(b, picks.map((x) => x.top)).k];
    return act(k, target);
  }
  return { choose, next, scores, switchTo, useItem };
})();
