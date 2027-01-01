"use strict";
// Double battles: two Pokémon on each side, by the rules of the Game Boy Advance games. Everything
// one Pokémon does to another is battle.js, unchanged. This file decides who is out, in what order
// they act and who a move reaches, and then has battle.js play it for that pair.
//
// Places on the field are numbered like in the games: 0 your left, 1 their left, 2 your right,
// 3 their right. So place & 1 is the side, and place >> 1 the slot on that side. battle.js always looks
// at the one Pokémon that is `at` on each side; look() turns that to the two it is about.

BT.DoubleBattle = (() => {
  const { AB, CHARGES, FIXED, NO_STAGES, STEEL, ELECTRIC, hasType, fine, fixedDamage, speedOf } = BT.parts;
  const PLACES = [0, 1, 2, 3], ATTACK = 1, QUICK_CLAW = 183, PRESSURE = 46, GONE = -1;
  const TARGET = { CHOSEN: 0, DEPENDS: 1, RANDOM: 4, BOTH_FOES: 8, EVERYONE: 32, FOES_FIELD: 64 }; // the others are about the user
  const E = { EXPLOSION: 7, HAZE: 25, ROAR: 28, METRONOME: 83, COUNTER: 89, SLEEP_TALK: 97, PERISH_SONG: 114, BATON_PASS: 127, MAGNITUDE: 126, PURSUIT: 128, MIRROR_COAT: 144,
    SOLAR_BEAM: 151, FOCUS_PUNCH: 170, FOLLOW_ME: 172, HELPING_HAND: 176 };
  const TIES = ["trap", "meanLook", "love"]; // these end when the one who did it leaves
  // What belongs to a place on the field instead of a whole side.
  const PER_PLACE = { future: () => null, wish: () => 0, usedItem: () => 0, shown: () => 0, seen: () => [], switched: () => 0 };

  return class DoubleBattle extends BT.Battle {
    constructor(data, teams, opts = {}) {
      super(data, teams, opts);
      this.double = true;
      const forgetful = data.ai && data.ai.kanto;
      for (const side of this.sides) {
        side.slots = [0, 1].map(() => Object.fromEntries(Object.entries(PER_PLACE).map(([k, fresh]) => [k, fresh()])));
        // Before Emerald, trainers kept one ability in mind for your whole side.
        if (forgetful) Object.defineProperty(side.slots[1], "shown", { get: () => side.slots[0].shown, set: (x) => { side.slots[0].shown = x; } });
        side.now = 0;
        side.out = [0, side.mons.length > 1 ? 1 : GONE];
        // With only one Pokémon, the other place is taken by one that already fainted.
        if (side.mons.length < 2) side.mons[GONE] = { ...side.mons[0], hp: 0, item: 0, ability: 0, moves: [], pp: [], vol: {}, stages: NO_STAGES.slice() };
        Object.defineProperty(side, "at", { get: () => side.out[side.now], set: (k) => { side.out[side.now] = k; } });
        for (const key of Object.keys(PER_PLACE)) Object.defineProperty(side, key, { get: () => side.slots[side.now][key], set: (x) => { side.slots[side.now][key] = x; } });
      }
      this.coming = [[], []]; // who is already on their way in this turn
      this.follow = [null, null]; // the place that draws the moves (Follow Me)
      this.later = new Set(); // the places that still have to act this turn
      this.plans = [0, 0, 0, 0]; // damage your team already counts on this turn
      this.count();
    }

    // ---------- who is where ----------
    at(p) { const s = this.sides[p & 1]; return s.mons[s.out[p >> 1]]; }
    place(mon) { const i = mon.mine ? 0 : 1; return i + 2 * (this.at(i) === mon ? 0 : 1); }
    partner(mon) { return this.at(this.place(mon) ^ 2); }
    memo(mon) { return mon.side.slots[this.place(mon) >> 1]; }
    show(mon) { this.memo(mon).shown = mon.ability; }
    living(places = PLACES) { return places.filter((p) => this.at(p).hp > 0); }
    across(p) { return [p ^ 1, p ^ 3]; } // the one right across first
    look(p, q) { for (const x of [p, q]) this.sides[x & 1].now = x >> 1; }
    looking(i) { return i + 2 * this.sides[i].now; }
    // Does something with the view on other Pokémon, and then looks back.
    aside(todo) { const was = this.sides.map((s) => s.now), out = todo(); this.sides.forEach((s, i) => { s.now = was[i]; }); return out; }
    // Whether each side has both its Pokémon out. The games count this once for a whole move.
    count() { this.two = [0, 1].map((i) => this.at(i).hp > 0 && this.at(i + 2).hp > 0); }
    field() { return { ...super.field(), two: this.two }; }
    weather() {
      return this.living().some((p) => [AB.CLOUD_NINE, AB.AIR_LOCK].includes(this.at(p).ability)) ? "" : this.st.weather;
    }
    bench(i, all) {
      const { mons, out } = this.sides[i];
      return mons.map((_, k) => k).filter((k) => !out.includes(k) && mons[k].hp > 0 && (all || !this.coming[i].includes(k)));
    }
    say(text) {
      if (!this.log) return;
      const mons = PLACES.map((p) => { const m = this.at(p); return this.sides[p & 1].out[p >> 1] === GONE ? null : [m.species, m.hp, m.max, m.status, m.level, m.name]; });
      this.log.push({ turn: this.turn, text, mons });
    }

    // ---------- coming in and out ----------
    start() {
      for (const i of [1, 0]) {
        const names = this.living([i, i + 2]).map((p) => this.at(p).name).join(" and ");
        this.say(i ? `${this.who[1]} sent out ${names}!` : `Go! ${names}!`);
      }
      for (const p of this.bySpeed()) { this.look(p, p ^ 1); this.onEnter(p & 1); }
      this.count();
    }
    bySpeed() { const st = this.field(); return this.living().sort((a, b) => speedOf(this.at(b), st) - speedOf(this.at(a), st)); }
    onEnter(i) {
      const p = this.looking(i), mon = this.at(p), foes = this.living([i ^ 1, i ^ 3]);
      if (!foes.length) return;
      // Trace copies one of the two at random; Intimidate scares both.
      const first = mon.ability === AB.TRACE ? foes[this.rnd(foes.length)] : foes[0];
      this.aside(() => {
        this.look(p, first);
        super.onEnter(i);
        const other = foes.find((q) => q !== first);
        if (mon.hp > 0 && mon.ability === AB.INTIMIDATE && other !== undefined && !this.at(other).vol.sub) { this.show(mon); this.stage(this.at(other), ATTACK, -1, mon); }
      });
    }
    swap(i, to, baton) {
      const p = this.looking(i), out = this.at(p), seeder = (out.vol.by || {}).seeded;
      // battle.js frees whoever is across; here only the ones this Pokémon held come free.
      const held = this.across(p).map((q) => this.at(q)).map((m) => [m, Object.fromEntries(TIES.filter((k) => m.vol[k] && (m.vol.by || {})[k] !== out).map((k) => [k, m.vol[k]]))]);
      this.release(out);
      super.swap(i, to, baton);
      for (const [m, ties] of held) if (m.hp > 0) Object.assign(m.vol, ties);
      if (baton) this.at(p).vol.by = { seeded: seeder };
    }
    release(gone) {
      for (const p of PLACES) { const v = this.at(p).vol; for (const k of TIES) if (v.by && v.by[k] === gone) { delete v[k]; delete v.by[k]; } }
    }
    faint(mon) { super.faint(mon); this.release(mon); }
    canSwitch(i) {
      const p = this.looking(i), me = this.at(p), ally = this.at(p ^ 2), foes = this.living(this.across(p));
      if (ally.hp > 0 && ally.ability === AB.MAGNET_PULL && hasType(me, STEEL)) return false;
      return this.aside(() => (foes.length ? foes : [p ^ 1]).every((q) => { this.look(p, q); return super.canSwitch(i); }));
    }
    // Empty places are filled right after the move that emptied them, not at the end of the turn.
    refill() {
      for (let again = true; again && !this.over();) {
        again = false;
        for (const p of PLACES) {
          const i = p & 1;
          if (this.at(p).hp > 0 || !this.bench(i).length) continue;
          this.look(p, p ^ 1);
          this.swap(i, this.nextMon(i));
          this.later.delete(p);
          again = true; // Spikes can knock out the one that just came in
        }
      }
      this.count();
    }
    nextMon(i) { return this.aside(() => { const [q] = this.living([i ^ 1, i ^ 3]); if (q !== undefined) this.look(q, q); return super.nextMon(i); }); }

    // ---------- a turn ----------
    step() {
      this.turn++;
      this.lastMove = 0;
      this.coming = [[], []];
      this.follow = [null, null];
      this.plans = [0, 0, 0, 0];
      this.quake = 0;
      for (const p of this.living()) { const v = this.at(p).vol; v.hurt = 0; v.hurtBy = null; for (const k of ["took", "flinch", "protect", "endure", "focusing", "helped"]) delete v[k]; }
      const acts = [null, null, null, null];
      for (const p of this.living()) {
        const i = p & 1;
        this.look(p, this.living(this.across(p))[0]);
        acts[p] = { ...this.choose(i), mon: this.at(p) };
        if (acts[p].to !== undefined) this.coming[i].push(acts[p].to);
        if (acts[p].item) this.sides[i].items[acts[p].slot] = 0; // so its partner doesn't use the same one
      }
      const going = (p) => acts[p] && acts[p].move !== undefined && this.at(p) === acts[p].mon && acts[p].mon.hp > 0;
      const effect = (p) => this.data.moves[acts[p].move].effect;
      const order = this.order(acts);
      this.later = new Set(order);
      for (const p of PLACES) if (going(p) && effect(p) === E.FOCUS_PUNCH) { acts[p].mon.vol.focusing = true; this.say(`${this.name(acts[p].mon)} is tightening its focus!`); }
      const play = (p) => { this.later.delete(p); this.act2(p, acts[p]); this.berries(); this.refill(); };
      // Switches and items come first; Pursuit catches the one it was meant for on its way out.
      for (const p of PLACES) {
        const act = acts[p], i = p & 1;
        if (!act || act.move !== undefined || this.over()) continue;
        if (act.item) { this.look(p, p ^ 1); this.useItem(i, act.item, act.slot); continue; }
        act.mon.vol.leaving = true;
        for (const q of this.across(p)) if (this.later.has(q) && going(q) && effect(q) === E.PURSUIT && acts[q].target === p && act.mon.hp > 0) {
          this.later.delete(q);
          this.act2(q, acts[q]);
        }
        delete act.mon.vol.leaving;
        this.coming[i] = this.coming[i].filter((k) => k !== act.to);
        if (act.mon.hp > 0) {
          this.say(i ? `${this.who[1]} withdrew ${act.mon.name}!` : `${act.mon.name}, come back!`);
          this.look(p, this.living(this.across(p))[0] ?? p ^ 1);
          this.swap(i, act.to);
        }
        this.refill();
      }
      for (const p of order) if (!this.over() && this.later.has(p) && going(p)) play(p);
      if (!this.over()) this.endTurn();
      this.refill();
    }
    // The moves of this turn, fastest first. Quick Claw is one roll for everyone.
    order(acts) {
      const st = this.field(), claw = this.chance(20), moving = PLACES.filter((p) => acts[p] && acts[p].move !== undefined);
      const prio = (p) => this.data.moves[acts[p].move].prio, speed = (p) => (claw && this.at(p).item === QUICK_CLAW ? 1e6 : 0) + speedOf(this.at(p), st);
      const luck = new Map(moving.map((p) => [p, this.rnd(65536)]));
      return moving.sort((a, b) => prio(b) - prio(a) || speed(b) - speed(a) || luck.get(a) - luck.get(b));
    }
    endTurn() {
      for (const s of this.sides) { this.wallsEnd(s); for (s.now = 0; s.now < 2; s.now++) this.wishEnds(s); s.now = 0; }
      this.weatherEnds();
      const w = this.weather(), order = this.bySpeed();
      for (const p of order) { this.look(p, p ^ 1); this.weatherHurts(p & 1, w); }
      // Leech Seed feeds whoever stands where it came from.
      for (const p of order) { this.look(p, (this.at(p).vol.by || {}).seeded ?? p ^ 1); this.monEnds(p & 1, w); }
      for (const p of PLACES) { this.look(p, p ^ 1); this.futureEnds(p & 1); }
      this.berries();
      for (const p of PLACES) { const v = this.at(p).vol; v.old = v.here; v.here = true; }
    }
    berries() { this.aside(() => { for (const slot of [0, 1]) { this.look(slot * 2, slot * 2 + 1); super.berries(); } }); }
    canStatus(mon, s, by) {
      return super.canStatus(mon, s, by) && !(s === "slp" && this.living().some((p) => this.at(p).vol.uproar));
    }

    // ---------- moves ----------
    act2(p, act) {
      const me = act.mon, i = p & 1, mv = this.data.moves[act.move];
      this.count();
      // A move that goes on for turns keeps its target.
      const target = act.slot < 0 && me.vol.aim !== undefined ? me.vol.aim : act.target;
      me.vol.aim = target;
      const places = this.targets(p, act.move, target), q = places.find((x) => (x ^ p) & 1) ?? this.living(this.across(p))[0] ?? p ^ 1;
      this.look(p, q);
      // Pressure: battle.js counts the one it looks at, a move that reaches more pays for the others too.
      if (act.slot >= 0 && [TARGET.BOTH_FOES, TARGET.EVERYONE, TARGET.FOES_FIELD].includes(mv.target)) {
        act.pressure = this.living(mv.target === TARGET.EVERYONE ? [p ^ 2, ...this.across(p)] : this.across(p)).filter((x) => x !== q && this.at(x).ability === PRESSURE).length;
      }
      this.now = { p, places, act };
      super.useMove(i, act, false);
      me.vol.landed = 0; // what hit it before its own move doesn't count when it thinks about switching
    }
    // The places a move reaches, in the order it does. Empty for moves about the user itself.
    targets(p, id, chosen) {
      const mv = this.data.moves[id], foes = this.living([(p & 1) ^ 1, (p & 1) ^ 3]), side = (p & 1) ^ 1;
      const any = () => (foes.length ? foes[this.rnd(foes.length)] : p ^ 1);
      switch (mv.target) {
        case TARGET.BOTH_FOES: return foes;
        case TARGET.EVERYONE: return this.living().filter((q) => q !== p);
        case TARGET.FOES_FIELD: return foes.slice(0, 1);
        case TARGET.RANDOM: return [any()];
        case TARGET.DEPENDS: case TARGET.CHOSEN: break;
        default: return [];
      }
      const pulls = this.follow[side];
      if (mv.target === TARGET.CHOSEN && pulls !== null && this.at(pulls).hp > 0) return [pulls];
      let q = chosen ?? any();
      if (q === p) return [];
      // Lightning Rod draws Electric moves from its partner
      if (mv.type === ELECTRIC && this.at(q).ability !== AB.LIGHTNING_ROD) {
        const rod = foes.find((x) => x !== q && this.at(x).ability === AB.LIGHTNING_ROD);
        if (rod !== undefined) { this.show(this.at(rod)); return [rod]; }
      }
      if (this.at(q).hp <= 0) q = foes.length ? foes.find((x) => x === ((q ^ p) & 1 ? q ^ 2 : p ^ 1)) ?? foes[0] : q;
      return [q];
    }

    perform(i, id, me, foe, st) {
      const { now } = this, { p } = now, mv = this.data.moves[id], e = mv.effect, v = me.vol, slot = now.act.slot;
      if (now.act.pressure) { me.pp[slot] = Math.max(0, me.pp[slot] - now.act.pressure); now.act.pressure = 0; }
      // Metronome and Sleep Talk come back here with the move they turned into, which needs its own target.
      if (e === E.METRONOME || e === E.SLEEP_TALK) { now.places = null; return super.perform(i, id, me, foe, st, false); }
      const places = now.places || this.targets(p, id);
      if (e === E.FOLLOW_ME) { this.follow[i] = p; this.say(`${this.name(me)} became the center of attention!`); return true; }
      if (e === E.HELPING_HAND) {
        const ally = this.at(p ^ 2);
        if (ally.hp <= 0 || v.helped || ally.vol.helped) return this.fail();
        ally.vol.helped = true;
        this.say(`${this.name(me)} is ready to help ${this.name(ally)}!`);
        return true;
      }
      const charged = v.charging, waits = CHARGES.has(e) && !charged && !(e === E.SOLAR_BEAM && st.weather === "sun");
      // Protect needs someone to act after it; flinching, that the target hasn't acted yet.
      if (!places.length || waits) return super.perform(i, id, me, foe, st, this.later.size > 0);
      if (e === E.EXPLOSION) {
        const damp = this.living().find((q) => this.at(q).ability === AB.DAMP);
        if (damp !== undefined) { this.show(this.at(damp)); this.say(`${this.name(this.at(damp))}'s ability made it useless!`); return false; }
        this.holding = me; // it faints when everyone has been hit
      }
      if (e === E.COUNTER || e === E.MIRROR_COAT) {
        const by = (v.took || {})[e === E.COUNTER];
        v.hurtBy = by || null;
        if (by && by.from.hp > 0) places[0] = this.follow[i ^ 1] !== null && this.at(this.follow[i ^ 1]).hp > 0 ? this.follow[i ^ 1] : this.place(by.from);
      }
      this.quake = 0;
      let any = false;
      for (const q of places) {
        const mon = this.at(q), friend = !((q ^ p) & 1);
        if (me.hp <= 0 || (mon.hp <= 0 && places.length > 1)) continue;
        this.look(p, friend ? this.living(this.across(p))[0] ?? p ^ 1 : q);
        if (charged) v.charging = charged; // battle.js lets go of it at the first one
        const before = mon.vol.hurtBy, had = [mon, me].map((m) => TIES.concat("seeded").filter((k) => m.vol[k])), { dealt } = me;
        const done = super.perform(i, id, me, mon, st, this.later.has(q));
        any = done || any;
        if (friend) me.dealt = dealt;
        // Who did it: for Counter, for what ends when they leave, and for a trainer thinking about switching
        const blow = mon.vol.hurtBy;
        if (blow && blow !== before && !friend) (mon.vol.took ||= {})[blow.phys] = { ...blow, from: me };
        if (mon.hp > 0) { mon.vol.hitBy = me; if (done) mon.vol.landed = id; }
        [[mon, me], [me, mon]].forEach(([m, by], n) => { for (const k of TIES.concat("seeded")) if (m.vol[k] && !had[n].includes(k)) (m.vol.by ||= {})[k] = k === "seeded" ? this.place(by) : by; });
      }
      if (this.holding) { this.holding = null; if (me.hp > 0) this.hurt(me, me.hp); }
      return any;
    }
    hurt(mon, n, text) { return mon === this.holding ? 0 : super.hurt(mon, n, text); }
    // One number for everyone it shakes.
    magnitude() { return (this.quake ||= super.magnitude()); }
    support(i, id, mv, me, foe, st, first) {
      const all = this.living().map((p) => this.at(p));
      if (mv.effect === E.HAZE) { for (const m of all) m.stages = NO_STAGES.slice(); this.say("All stat changes were removed!"); return true; }
      if (mv.effect === E.PERISH_SONG) {
        const hear = all.filter((m) => !m.vol.perish && m.ability !== AB.SOUNDPROOF);
        if (!hear.length) return this.fail();
        for (const m of hear) m.vol.perish = 4;
        this.say("Everyone who heard it will faint in three turns!");
        return true;
      }
      return super.support(i, id, mv, me, foe, st, first);
    }
    useless(id, me, foe) {
      const e = this.data.moves[id].effect;
      if (e === E.FOLLOW_ME) return false;
      if (e === E.HELPING_HAND) return this.partner(me).hp <= 0;
      // The partner is already out, so it can't come in.
      if (e === E.BATON_PASS) return !this.bench(me.mine ? 0 : 1).length;
      if (e === E.ROAR) return !this.bench(foe.mine ? 0 : 1).length;
      return super.useless(id, me, foe);
    }

    // ---------- choosing ----------
    // What the trainers' AI asks: your Pokémon, the one across first; who hit it last; one of them at random.
    foes() { return this.living(this.across(this.looking(1))).map((q) => this.at(q)); }
    facing() { const q = 2 * this.rnd(2), mon = this.at(q); return mon.hp > 0 ? mon : this.at(q ^ 2); }
    lastHitter(mon) { return mon.vol.hitBy || this.act(0); }
    // Two foes can both go for the same Pokémon, and half the time the second one does.
    threat(a, b, st) {
      const top = super.threat(a, b, st), other = a.mine ? null : this.partner(a);
      return other && other.hp > 0 ? top + super.threat(other, b, st) / 2 : top;
    }
    // You: the move and target that take the most off their team, counting what your other Pokémon
    // is about to do, and not hitting your own. Switching, healing and status moves go by battle.js.
    playerChoice() {
      const p = this.looking(0), me = this.at(p), ally = this.at(p ^ 2), { data } = this, st = this.field(), opts = this.options(0);
      if (opts[0].forced) return opts[0];
      const worth = (move, mon, planned) => {
        if (this.useless(move, me, mon)) return { dmg: 0, value: 0 };
        const dmg = BT.expected(data, move, me, mon, st), left = mon.hp - planned, fixed = fixedDamage(data, move, me, mon);
        if (left <= 0) return { dmg, value: (0.05 * dmg) / mon.hp };
        const least = fixed ? fixed[0] : BT.damageRange(data, move, me, mon, st).min;
        return { dmg, value: Math.min(1, dmg / left) + (dmg && least >= left ? 0.6 * BT.chanceToHit(data, move, me, mon, st) : 0) };
      };
      let best = null;
      for (const { move, slot } of opts) {
        const mv = data.moves[move], foes = this.living(this.across(p)), wide = [TARGET.BOTH_FOES, TARGET.EVERYONE].includes(mv.target);
        for (const places of wide ? [foes] : foes.map((q) => [q])) {
          const hits = places.map((q) => [q, worth(move, this.at(q), this.plans[q])]);
          let value = hits.reduce((n, [, h]) => n + h.value, 0);
          if (mv.target === TARGET.EVERYONE && ally.hp > 0) value -= 1.5 * worth(move, ally, 0).value;
          if (mv.effect === E.EXPLOSION && fine(me) > 0.35) value -= 1;
          if (!best || value > best.value) best = { value, move, slot, hits, target: places[0] };
        }
      }
      this.look(p, best.target);
      const act = super.playerChoice(), mv = act.move !== undefined && data.moves[act.move];
      if (!mv) return act;
      if ((!mv.power && !FIXED.has(mv.effect)) || best.value <= 0) return { ...act, target: best.target };
      for (const [q, h] of best.hits) this.plans[q] += h.dmg;
      return { move: best.move, slot: best.slot, target: best.target };
    }
  };
})();
