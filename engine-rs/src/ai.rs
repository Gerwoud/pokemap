//! How trainers choose: a port of frontend/js/sim/ai.js. Scoring moves runs the game's own AI
//! scripts; switching and items follow the game's rules. In the scripts 0 is the target (you) and 1
//! the trainer's own Pokémon.

use crate::battle::{ab, move_base, speed_of, type_step, Act, Battle, Field, Status, Weather, R};
use crate::data::Data;

fn odd_power(e: i64) -> bool {
    matches!(e, 7 | 8 | 39 | 75 | 80 | 145 | 151 | 161 | 170 | 182 | 190 | 204)
}
const NO_MOVE: i64 = 0xffff;

// ---------- the game's status bits ----------
fn status1(b: &Battle, r: R) -> i64 {
    let m = b.mon(r);
    match m.status {
        Status::Slp => 1.max(m.sleep & 7),
        Status::Psn => 8,
        Status::Brn => 16,
        Status::Frz => 32,
        Status::Par => 64,
        Status::Tox => 128,
        Status::None => 0,
    }
}
fn status2(b: &Battle, r: R) -> i64 {
    let m = b.mon(r);
    let v = &m.vol;
    let mut x: u32 = 0;
    if v.confused != 0 {
        x |= 7;
    }
    if v.uproar {
        x |= 0x10;
    }
    if v.trap != 0 {
        x |= 0xe000;
    }
    if v.love {
        x |= 0xf0000;
    }
    if v.focus {
        x |= 0x100000;
    }
    if m.as_was.is_some() {
        x |= 0x200000;
    }
    if v.sub != 0 {
        x |= 0x1000000;
    }
    if v.bond {
        x |= 0x2000000;
    }
    if v.mean_look {
        x |= 0x4000000;
    }
    if v.nightmare {
        x |= 0x8000000;
    }
    if v.curse {
        x |= 0x10000000;
    }
    if v.foresight {
        x |= 0x20000000;
    }
    if v.curl {
        x |= 0x40000000;
    }
    if v.torment {
        x |= 0x80000000;
    }
    x as i64
}
fn status3(b: &Battle, r: R) -> i64 {
    use crate::battle::Away;
    let v = &b.mon(r).vol;
    let mut x = 0i64;
    if v.seeded {
        x |= 4;
    }
    if v.lock_on != 0 {
        x |= 8;
    }
    if v.perish != 0 {
        x |= 0x20;
    }
    x |= match v.away {
        Away::Fly => 0x40,
        Away::Dig => 0x80,
        Away::Dive => 0x40000,
        Away::None => 0,
    };
    if v.minimized {
        x |= 0x100;
    }
    if v.charged {
        x |= 0x200;
    }
    if v.ingrain {
        x |= 0x400;
    }
    if v.yawn != 0 {
        x |= 0x800;
    }
    if v.mud_sport {
        x |= 0x10000;
    }
    if v.water_sport {
        x |= 0x20000;
    }
    x
}
fn side_bits(b: &Battle, i: usize) -> i64 {
    let s = &b.sides[i];
    (if s.reflect != 0 { 1 } else { 0 })
        | (if s.light_screen != 0 { 2 } else { 0 })
        | (if s.spikes != 0 { 0x10 } else { 0 })
        | (if s.safeguard != 0 { 0x20 } else { 0 })
        | (if s.future.is_some() { 0x40 } else { 0 })
        | (if s.mist != 0 { 0x100 } else { 0 })
}

/// Which way a move's type works: 2 super effective, 1 normal, 0.5 not very, 0 nothing.
fn against(data: &Data, id: i64, types: [i64; 2], ability: i64) -> f64 {
    let mv = match data.mv(id) {
        Some(m) if id != 165 => m,
        _ => return 1.0,
    };
    if ability == ab::LEVITATE && mv.ty == 4 {
        return 0.0;
    }
    let mut x = 1.0f64;
    for &(t, on, m) in &data.chart {
        if t != mv.ty {
            continue;
        }
        if types[0] == on {
            x *= m as f64 / 10.0;
        }
        if types[1] == on && types[1] != types[0] {
            x *= m as f64 / 10.0;
        }
    }
    if ability == ab::WONDER_GUARD && x <= 1.0 && mv.power != 0 {
        return 0.0;
    }
    if x == 0.0 {
        0.0
    } else if mv.power == 0 || x == 1.0 {
        1.0
    } else if x > 1.0 {
        2.0
    } else {
        0.5
    }
}

fn species_types(data: &Data, sp: i64) -> [i64; 2] {
    let t = &data.species(sp).types;
    [t[0], t[1]]
}

// ---------- scoring moves with the game's scripts ----------
struct Scorer {
    st: Field,
    mons: [R; 2],
    luck: [i64; 4],
    damage: [Option<i64>; 4],
    r: i64,
}

impl Scorer {
    fn new(b: &mut Battle) -> Scorer {
        let st = b.field();
        let mons = [b.act(0), b.act(1)];
        let mut luck = [0i64; 4];
        for l in luck.iter_mut() {
            *l = 100 - b.rnd(16) as i64;
        }
        Scorer { st, mons, luck, damage: [None; 4], r: 0 }
    }
    fn facts(&self, b: &Battle, id: i64) -> [i64; 3] {
        match b.data.mv(id) {
            Some(m) => [m.effect, m.power, m.ty],
            None => {
                if id == NO_MOVE {
                    b.data.ai.as_ref().unwrap().no_move
                } else {
                    [0, 0, 0]
                }
            }
        }
    }
    fn hit(&self, b: &Battle, id: i64) -> i64 {
        let (a, d) = (b.mon(self.mons[1]), b.mon(self.mons[0]));
        let base = move_base(b.data, id, a, d, b.walls(self.mons[0]), &self.st);
        type_step(b.data, id, a, d, base).0
    }
    fn guess(&mut self, b: &Battle, k: usize) -> i64 {
        if self.damage[k].is_none() {
            let id = b.mon(self.mons[1]).moves[k];
            self.damage[k] = Some(self.hit(b, id));
        }
        self.damage[k].unwrap()
    }
    fn rolled(&mut self, b: &Battle, k: usize) -> i64 {
        let x = (self.guess(b, k) * self.luck[k]) / 100;
        if x != 0 {
            x
        } else {
            1
        }
    }
    fn counts(b: &Battle, id: i64) -> bool {
        matches!(b.data.mv(id), Some(m) if m.power > 1 && !odd_power(m.effect))
    }
    fn how_powerful(&mut self, b: &Battle, k: usize) -> i64 {
        let moves = b.mon(self.mons[1]).moves.clone();
        if !Scorer::counts(b, moves[k]) {
            return 0;
        }
        for (j, &id) in moves.iter().enumerate() {
            if !Scorer::counts(b, id) {
                continue;
            }
            let (rj, rk) = (self.rolled(b, j), self.rolled(b, k));
            if rj > rk {
                return 1;
            }
        }
        2
    }
    fn effectiveness(&self, b: &Battle, id: i64) -> i64 {
        let (dmg, _) = type_step(b.data, id, b.mon(self.mons[1]), b.mon(self.mons[0]), 40);
        match dmg {
            120 => 80,
            240 => 160,
            30 => 20,
            15 => 10,
            x => x,
        }
    }
    fn ability(&self, b: &mut Battle, who: usize) -> i64 {
        let r = self.mons[who];
        let m = b.mon(r);
        if who == 1 {
            return m.ability;
        }
        let shown = b.sides[r.0].shown;
        if shown != 0 {
            return shown;
        }
        if [ab::SHADOW_TAG, ab::MAGNET_PULL, ab::ARENA_TRAP].contains(&m.ability) {
            return m.ability;
        }
        let all = b.data.species(m.species).abilities.clone();
        if all.len() > 1 {
            let k = if b.rnd(65536) & 1 != 0 { 0 } else { 1 };
            all[k]
        } else {
            all.first().copied().unwrap_or(0)
        }
    }
    fn has_ability(&self, b: &Battle, who: i64, id: i64) -> i64 {
        if who > 1 || who < 0 {
            return 0;
        }
        let r = self.mons[who as usize];
        let m = b.mon(r);
        let shown = b.sides[r.0].shown;
        if who == 0 && shown != 0 {
            return if shown == id { 1 } else { 0 };
        }
        if who == 1 || [ab::SHADOW_TAG, ab::MAGNET_PULL, ab::ARENA_TRAP].contains(&m.ability) {
            return if m.ability == id { 1 } else { 0 };
        }
        let all = &b.data.species(m.species).abilities;
        if all.len() > 1 {
            if all.contains(&id) {
                2
            } else {
                0
            }
        } else if all.first() == Some(&id) {
            1
        } else {
            0
        }
    }
    fn knows(&self, b: &Battle, who: i64, id: i64) -> bool {
        if who & 1 != 0 {
            b.mon(self.mons[who as usize]).moves.contains(&id)
        } else {
            b.sides[0].seen.contains(&id)
        }
    }
    fn knows_effect(&self, b: &Battle, who: i64, e: i64) -> bool {
        if who & 1 != 0 {
            return b.mon(self.mons[who as usize]).moves.iter().any(|&x| b.data.m(x).effect == e);
        }
        b.data.ai.as_ref().unwrap().kanto || b.sides[0].seen.iter().any(|&x| self.facts(b, x)[0] == e)
    }
    /// 0 the trainer, 1 you, 2 you by a coin flip on equal speed
    fn goes_first(&self, b: &mut Battle) -> i64 {
        let mine = speed_of(b.mon(self.mons[1]), &self.st);
        let yours = speed_of(b.mon(self.mons[0]), &self.st);
        if mine == yours {
            return if b.rnd(65536) & 1 != 0 { 2 } else { 0 };
        }
        if mine > yours {
            0
        } else {
            1
        }
    }

    /// One script for one move; returns the new score.
    fn run(&mut self, b: &mut Battle, start: i64, k: usize, mut score: i64) -> i64 {
        let data = b.data;
        let code = &data.ai.as_ref().unwrap().code;
        let id = b.mon(self.mons[1]).moves[k];
        let mv = data.m(id);
        let mut back: Vec<i64> = Vec::new();
        let mut at = start;
        let mut steps = 0;
        let lt = |x: i64, y: Option<i64>| y.map(|y| x < y).unwrap_or(false);
        let gt = |x: i64, y: Option<i64>| y.map(|y| x > y).unwrap_or(false);
        let eq = |x: i64, y: Option<i64>| y.map(|y| x == y).unwrap_or(false);
        let tgt = |y: Option<i64>| y.unwrap_or(-1);
        while at >= 0 && steps < 2000 {
            steps += 1;
            let cmd = match code.get(at as usize) {
                Some(c) => c.clone(),
                None => break,
            };
            let (a, c, d, e) = (cmd.a, cmd.c, cmd.d, cmd.e);
            let m: Option<R> = match a {
                Some(x) if (0..2).contains(&x) => Some(self.mons[x as usize]),
                _ => None,
            };
            let ai = a.unwrap_or(0);
            at += 1;
            let pct = |b: &Battle, r: Option<R>| {
                let mm = b.mon(r.expect("a Pokémon"));
                (100 * mm.hp) / mm.max
            };
            match cmd.op {
                0x00 => {
                    if lt(b.rnd(256) as i64, a) {
                        at = tgt(c)
                    }
                }
                0x01 => {
                    if gt(b.rnd(256) as i64, a) {
                        at = tgt(c)
                    }
                }
                0x02 => {
                    if eq(b.rnd(256) as i64, a) {
                        at = tgt(c)
                    }
                }
                0x03 => {
                    let r = b.rnd(256) as i64;
                    if !eq(r, a) {
                        at = tgt(c)
                    }
                }
                0x04 => score = 0.max(score + if ai > 127 { ai - 256 } else { ai }),
                0x05 => {
                    if lt(pct(b, m), c) {
                        at = tgt(d)
                    }
                }
                0x06 => {
                    if gt(pct(b, m), c) {
                        at = tgt(d)
                    }
                }
                0x07 => {
                    if eq(pct(b, m), c) {
                        at = tgt(d)
                    }
                }
                0x08 => {
                    if !eq(pct(b, m), c) {
                        at = tgt(d)
                    }
                }
                0x09 => {
                    if let Some(r) = m {
                        if status1(b, r) & c.unwrap_or(0) != 0 {
                            at = tgt(d)
                        }
                    }
                }
                0x0a => {
                    if m.map(|r| status1(b, r) & c.unwrap_or(0) == 0).unwrap_or(true) {
                        at = tgt(d)
                    }
                }
                0x0b => {
                    if let Some(r) = m {
                        if status2(b, r) & c.unwrap_or(0) != 0 {
                            at = tgt(d)
                        }
                    }
                }
                0x0c => {
                    if m.map(|r| status2(b, r) & c.unwrap_or(0) == 0).unwrap_or(true) {
                        at = tgt(d)
                    }
                }
                0x0d => {
                    if let Some(r) = m {
                        if status3(b, r) & c.unwrap_or(0) != 0 {
                            at = tgt(d)
                        }
                    }
                }
                0x0e => {
                    if m.map(|r| status3(b, r) & c.unwrap_or(0) == 0).unwrap_or(true) {
                        at = tgt(d)
                    }
                }
                0x0f => {
                    if side_bits(b, (ai & 1) as usize) & c.unwrap_or(0) != 0 {
                        at = tgt(d)
                    }
                }
                0x10 => {
                    if side_bits(b, (ai & 1) as usize) & c.unwrap_or(0) == 0 {
                        at = tgt(d)
                    }
                }
                0x11 => {
                    if lt(self.r, a) {
                        at = tgt(c)
                    }
                }
                0x12 => {
                    if gt(self.r, a) {
                        at = tgt(c)
                    }
                }
                0x13 | 0x26 => {
                    if eq(self.r, a) {
                        at = tgt(c)
                    }
                }
                0x14 | 0x27 => {
                    if !eq(self.r, a) {
                        at = tgt(c)
                    }
                }
                0x19 => {
                    if eq(id, a) {
                        at = tgt(c)
                    }
                }
                0x1a => {
                    if !eq(id, a) {
                        at = tgt(c)
                    }
                }
                0x1b | 0x1d => {
                    if cmd.list.as_ref().map(|l| l.contains(&self.r)).unwrap_or(false) {
                        at = tgt(c)
                    }
                }
                0x1c | 0x1e => {
                    if !cmd.list.as_ref().map(|l| l.contains(&self.r)).unwrap_or(false) {
                        at = tgt(c)
                    }
                }
                0x1f => {
                    if b.mon(self.mons[1]).moves.iter().any(|&x| data.m(x).power != 0) {
                        at = tgt(a)
                    }
                }
                0x20 => {
                    if !b.mon(self.mons[1]).moves.iter().any(|&x| data.m(x).power != 0) {
                        at = tgt(a)
                    }
                }
                0x21 => self.r = 255.min(b.turn - 1),
                0x22 => {
                    self.r = if ai == 4 { mv.ty } else { b.mon(self.mons[(ai & 1) as usize]).types[(ai >> 1) as usize] };
                }
                0x23 => self.r = mv.power,
                0x24 => self.r = self.how_powerful(b, k),
                0x25 => self.r = m.map(|r| b.mon(r).vol.last).unwrap_or(0),
                0x28 => {
                    let g = self.goes_first(b);
                    if eq(g, a) {
                        at = tgt(c)
                    }
                }
                0x29 => {
                    let g = self.goes_first(b);
                    if !eq(g, a) {
                        at = tgt(c)
                    }
                }
                0x2c => self.r = b.bench((ai & 1) as usize).len() as i64,
                0x2d => self.r = id,
                0x2e => self.r = mv.effect,
                0x2f => self.r = self.ability(b, (ai & 1) as usize),
                0x30 => {
                    let moves = b.mon(self.mons[1]).moves.clone();
                    self.r = moves.iter().map(|&x| self.effectiveness(b, x)).max().unwrap_or(i64::MIN);
                }
                0x31 => {
                    if eq(self.effectiveness(b, id), a) {
                        at = tgt(c)
                    }
                }
                0x34 => {
                    let s = (ai & 1) as usize;
                    if (0..b.sides[s].mons.len()).any(|x| b.sides[s].mons[x].hp > 0 && eq(status1(b, (s, x)), c)) {
                        at = tgt(d)
                    }
                }
                0x35 => {
                    let s = (ai & 1) as usize;
                    if !(0..b.sides[s].mons.len()).any(|x| b.sides[s].mons[x].hp > 0 && eq(status1(b, (s, x)), c)) {
                        at = tgt(d)
                    }
                }
                0x36 => {
                    if b.weather != Weather::None {
                        self.r = match b.weather {
                            Weather::Sun => 0,
                            Weather::Rain => 1,
                            Weather::Sand => 2,
                            Weather::Hail => 3,
                            Weather::None => 0,
                        }
                    }
                }
                0x37 => {
                    if eq(mv.effect, a) {
                        at = tgt(c)
                    }
                }
                0x38 => {
                    if !eq(mv.effect, a) {
                        at = tgt(c)
                    }
                }
                0x39..=0x3c => {
                    let st = b.mon(m.expect("a Pokémon")).stages[c.unwrap_or(0) as usize] + 6;
                    let ok = match cmd.op {
                        0x39 => lt(st, d),
                        0x3a => gt(st, d),
                        0x3b => eq(st, d),
                        _ => !eq(st, d),
                    };
                    if ok {
                        at = tgt(e)
                    }
                }
                0x3d => {
                    if mv.power > 1 {
                        let rk = self.rolled(b, k);
                        if b.mon(self.mons[0]).hp <= rk {
                            at = tgt(a)
                        }
                    }
                }
                0x3e => {
                    if mv.power > 1 {
                        let rk = self.rolled(b, k);
                        if b.mon(self.mons[0]).hp > rk {
                            at = tgt(a)
                        }
                    }
                }
                0x3f => {
                    if m.is_some() && self.knows(b, ai, c.unwrap_or(-1)) {
                        at = tgt(d)
                    }
                }
                0x40 => {
                    if m.is_none() || !self.knows(b, ai, c.unwrap_or(-1)) {
                        at = tgt(d)
                    }
                }
                0x41 => {
                    if m.is_some() && self.knows_effect(b, ai, c.unwrap_or(-1)) {
                        at = tgt(d)
                    }
                }
                0x42 => {
                    if m.is_none() || !self.knows_effect(b, ai, c.unwrap_or(-1)) {
                        at = tgt(d)
                    }
                }
                0x43 => {
                    if c == Some(1) && b.mon(m.expect("a Pokémon")).vol.encore.is_some() {
                        at = tgt(d)
                    }
                }
                0x44 => {
                    if a == Some(1) && b.mon(self.mons[1]).vol.encore.map(|en| en.0 == id).unwrap_or(false) {
                        at = tgt(c)
                    }
                }
                0x48 => self.r = data.holds.get(&b.mon(m.expect("a Pokémon")).item).copied().unwrap_or(0),
                0x49 => {
                    self.r = match b.mon(m.expect("a Pokémon")).gender {
                        b'm' => 0,
                        b'f' => 0xfe,
                        _ => 0xff,
                    }
                }
                0x4a => self.r = if b.is_new(m.expect("a Pokémon")) { 1 } else { 0 },
                0x4b => self.r = b.mon(m.expect("a Pokémon")).vol.stock,
                0x4c => self.r = 0,
                0x4d => self.r = b.sides[(ai & 1) as usize].used_item,
                0x4e => self.r = self.facts(b, self.r)[2],
                0x4f => self.r = self.facts(b, self.r)[1],
                0x50 => self.r = self.facts(b, self.r)[0],
                0x51 => self.r = b.mon(m.expect("a Pokémon")).vol.shield,
                0x58 => {
                    back.push(at);
                    at = tgt(a);
                }
                0x59 => at = tgt(a),
                0x5a => match back.pop() {
                    Some(x) => at = x,
                    None => return score,
                },
                0x5b => {
                    let n = b.mon(self.mons[1]).level - b.mon(self.mons[0]).level;
                    let ok = match a {
                        Some(0) => n > 0,
                        Some(1) => n < 0,
                        _ => n == 0,
                    };
                    if ok {
                        at = tgt(c)
                    }
                }
                0x5c => {
                    if b.mon(self.mons[0]).vol.taunt != 0 {
                        at = tgt(a)
                    }
                }
                0x5d => {
                    if b.mon(self.mons[0]).vol.taunt == 0 {
                        at = tgt(a)
                    }
                }
                0x5e => {}
                0x5f => self.r = m.map(|r| if c.map(|c| b.mon(r).types.contains(&c)).unwrap_or(false) { 1 } else { 0 }).unwrap_or(0),
                0x60 => self.r = self.has_ability(b, ai, c.unwrap_or(-1)),
                0x61 => {
                    if m.map(|r| b.mon(r).vol.flash_fire).unwrap_or(false) {
                        at = tgt(c)
                    }
                }
                0x62 => {
                    if m.map(|r| Some(b.mon(r).item) == c).unwrap_or(false) {
                        at = tgt(d)
                    }
                }
                0x45..=0x47 => return score,
                _ => {}
            }
        }
        score
    }
}

/// The game remembers the first four moves it sees from you, over the whole battle.
fn remember(b: &mut Battle) {
    let last = b.mon(b.act(0)).vol.last;
    let kanto = b.data.ai.as_ref().map(|a| a.kanto).unwrap_or(false);
    let seen = &mut b.sides[0].seen;
    if last != 0 && seen.len() < 4 && (kanto || !seen.contains(&last)) {
        seen.push(last);
    }
}

fn scores(b: &mut Battle, can: &[i64]) -> Vec<i64> {
    remember(b);
    let me = b.act(1);
    let n = b.mon(me).moves.len();
    let mut out: Vec<i64> = (0..n).map(|k| if can.contains(&(k as i64)) { 100 } else { 0 }).collect();
    if b.data.ai.is_none() {
        return out;
    }
    let mut s = Scorer::new(b);
    for flag in 0..29u32 {
        if (b.ai as u32 >> flag) & 1 == 0 {
            continue;
        }
        let start = b.data.ai.as_ref().unwrap().start.get(flag as usize).copied().unwrap_or(-1);
        for k in 0..n {
            out[k] = if b.mon(me).pp[k] > 0 { s.run(b, start, k, out[k]) } else { 0 };
        }
    }
    out
}

// ---------- switching ----------
fn hits(b: &Battle, mon: R) -> usize {
    let foe = b.mon(b.act(0));
    let types = species_types(b.data, foe.species);
    b.mon(mon).moves.iter().filter(|&&id| against(b.data, id, types, foe.ability) == 2.0).count()
}

pub fn switch_to(b: &mut Battle) -> i64 {
    let data = b.data;
    let me = b.act(1);
    let bench = b.bench(1);
    if bench.is_empty() || !b.can_switch(1) {
        return -1;
    }
    if b.mon(me).vol.perish == 1 {
        return next(b) as i64;
    }
    let foe_ab = b.mon(b.act(0)).ability;
    if foe_ab == ab::WONDER_GUARD && hits(b, me) == 0 {
        for &k in &bench {
            let mut n = hits(b, (1, k));
            while n > 0 {
                if b.rnd(3) < 2 {
                    return k as i64;
                }
                n -= 1;
            }
        }
    }
    let landed = b.mon(me).vol.landed;
    let got = data.mv(landed).cloned();
    let power = got.as_ref().map(|g| g.power).unwrap_or(0);
    if power != 0 {
        let h = hits(b, me);
        let skip = h != 0 && b.rnd(3) != 0;
        if !skip {
            let drinks = match got.as_ref().unwrap().ty {
                10 => ab::FLASH_FIRE,
                11 => ab::WATER_ABSORB,
                13 => ab::VOLT_ABSORB,
                _ => 0,
            };
            if drinks != 0 && b.mon(me).ability != drinks {
                for &k in &bench {
                    if b.sides[1].mons[k].ability == drinks && b.rnd(65536) & 1 != 0 {
                        return k as i64;
                    }
                }
            }
        }
    }
    let safer = |b: &mut Battle, most: f64, odds: u32| -> i64 {
        if power == 0 {
            return -1;
        }
        for &k in &bench {
            let m = &b.sides[1].mons[k];
            if against(data, landed, m.types, m.ability) != most {
                continue;
            }
            let mut n = hits(b, (1, k));
            while n > 0 {
                if b.rnd(odds) == 0 {
                    return k as i64;
                }
                n -= 1;
            }
        }
        -1
    };
    let mm = b.mon(me);
    if mm.status == Status::Slp && mm.ability == ab::NATURAL_CURE && mm.hp >= mm.max / 2 {
        if power == 0 && b.rnd(65536) & 1 != 0 {
            return next(b) as i64;
        }
        for most in [0.0, 0.5] {
            let k = safer(b, most, 1);
            if k >= 0 {
                return k;
            }
        }
        if b.rnd(65536) & 1 != 0 {
            return next(b) as i64;
        }
    }
    let mut n = hits(b, me);
    while n > 0 {
        if b.rnd(10) != 0 {
            return -1;
        }
        n -= 1;
    }
    if b.mon(me).stages.iter().map(|&s| 0.max(s)).sum::<i64>() > 3 {
        return -1;
    }
    let k = safer(b, 0.0, 2);
    if k >= 0 {
        k
    } else {
        safer(b, 0.5, 3)
    }
}

/// Who comes in when the game doesn't already know.
pub fn next(b: &mut Battle) -> usize {
    let data = b.data;
    let foe = b.act(0);
    let out = b.act(1);
    let bench = b.bench(1);
    let mut left: Vec<usize> = bench.clone();
    let ftypes = b.mon(foe).types;
    let fab = b.mon(foe).ability;
    while !left.is_empty() {
        let mut best = 0i64;
        let mut pick: Option<usize> = None;
        for &k in &left {
            let mt = b.sides[1].mons[k].types;
            let mut x = 10i64;
            for a in [ftypes[0], ftypes[1]] {
                for &(t, on, m) in &data.chart {
                    if t != a {
                        continue;
                    }
                    if mt[0] == on {
                        x = ((x * m) / 10) & 255;
                    }
                    if mt[1] == on && mt[1] != mt[0] {
                        x = ((x * m) / 10) & 255;
                    }
                }
            }
            if x > best {
                best = x;
                pick = Some(k);
            }
        }
        let p = match pick {
            Some(p) => p,
            None => break,
        };
        if b.sides[1].mons[p].moves.iter().any(|&id| against(data, id, ftypes, fab) == 2.0) {
            return p;
        }
        left.retain(|&k| k != p);
    }
    let st = b.field();
    let base = move_base(data, b.last_move, b.mon(out), b.mon(foe), b.walls(foe), &st);
    let mut most = 0i64;
    let mut pick = bench[0];
    for &k in &bench {
        for &id in &b.sides[1].mons[k].moves {
            if data.m(id).power == 1 {
                continue;
            }
            let (dmg, _) = type_step(data, id, b.mon(out), b.mon(foe), base);
            if dmg > most {
                most = dmg;
                pick = k;
            }
        }
    }
    pick
}

// ---------- items ----------
fn heals(item: i64) -> i64 {
    match item {
        13 => 20,
        22 => 50,
        21 => 200,
        20 => 255,
        26 => 50,
        27 => 60,
        28 => 80,
        29 => 100,
        _ => 0,
    }
}
fn cures(item: i64, s: Status) -> Option<bool> {
    let list: &[Status] = match item {
        14 => &[Status::Psn, Status::Tox],
        15 => &[Status::Brn],
        16 => &[Status::Frz],
        17 => &[Status::Slp],
        18 => &[Status::Par],
        23 => &[Status::Psn, Status::Tox, Status::Brn, Status::Frz, Status::Slp, Status::Par],
        _ => return None,
    };
    Some(list.contains(&s))
}
const FULL_RESTORE: i64 = 19;
const GUARD_SPEC: i64 = 73;
const DIRE_HIT: i64 = 74;

pub fn use_item(b: &Battle) -> i64 {
    let items = &b.sides[1].items;
    let me = b.mon(b.act(1));
    let alive = b.bench(1).len() + 1;
    let fresh = b.is_new(b.act(1));
    for (i, &item) in items.iter().enumerate() {
        if item == 0 || (i != 0 && alive > items.len() - i + 1) {
            continue;
        }
        let ok = if item == FULL_RESTORE {
            me.hp < me.max / 4
        } else if heals(item) != 0 {
            me.hp < me.max / 4 || me.max - me.hp > heals(item)
        } else if let Some(c) = cures(item, me.status) {
            c || (item == 23 && me.vol.confused != 0)
        } else if item == GUARD_SPEC {
            fresh && b.sides[1].mist == 0
        } else {
            ((75..=79).contains(&item) || item == DIRE_HIT) && fresh
        };
        if ok {
            return i as i64;
        }
    }
    -1
}

/// What the trainer does this turn, in the game's order: switch, item, move.
pub fn choose(b: &mut Battle) -> Act {
    let opts = b.options(1);
    if opts[0].2 {
        return Act::Move { mv: opts[0].0, slot: opts[0].1, forced: true };
    }
    let to = switch_to(b);
    if to >= 0 {
        return Act::Switch(to as usize);
    }
    let slot = use_item(b);
    if slot >= 0 {
        return Act::Item { item: b.sides[1].items[slot as usize], slot: slot as usize };
    }
    if opts[0].1 < 0 {
        return Act::Move { mv: opts[0].0, slot: opts[0].1, forced: false };
    }
    let can: Vec<i64> = opts.iter().map(|o| o.1).collect();
    let s = scores(b, &can);
    let mut top = s[0];
    let mut best = vec![0usize];
    for k in 1..s.len() {
        if s[k] > top {
            top = s[k];
            best = vec![k];
        } else if s[k] == top {
            best.push(k);
        }
    }
    let k = best[b.rnd(best.len() as u32) as usize];
    let me = b.act(1);
    Act::Move { mv: b.mon(me).moves[k], slot: k as i64, forced: false }
}
