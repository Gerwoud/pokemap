//! A small Gen 3 event-script walker: steps through a script command by command, follows every
//! goto and call, and reports what matters (wild battles, gifts, eggs, shops, trainer battles,
//! items given, flags, texts...). Unknown commands stop that branch. A port of backend/gba/scripts.py.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::rom::Rom;

pub fn cmd_len(op: u8) -> Option<usize> {
    Some(match op {
        0x00 | 0x01 | 0x0C | 0x27 | 0x2D | 0x2E | 0x30 | 0x32 | 0x35 | 0x43 | 0x5A | 0x5D | 0x5E | 0x5F | 0x66 | 0x68..=0x6D | 0x76 | 0xA0
        | 0xA3 | 0xA5 | 0xAE | 0xB7 | 0xC9 | 0xCA | 0xC5 | 0xCB | 0x94 | 0xCF => 1,
        0x08 | 0x09 | 0x0E | 0x37 | 0x38 | 0x7E | 0x97 | 0x9A | 0xA6 | 0xC7 | 0xC3 => 2,
        0x0A | 0x0B | 0x10 | 0x14 | 0x1B | 0x1C | 0x25 | 0x28..=0x2B | 0x2F | 0x31 | 0x34 | 0x36 | 0x48 | 0x51 | 0x53 | 0x55 | 0x60..=0x62
        | 0x64 | 0x6E | 0x7C | 0x8F | 0x96 | 0x98 | 0x99 | 0x9C | 0x9E | 0x9F | 0xA4 | 0xA7 | 0xB3..=0xB5 | 0xCD | 0xCE | 0xD0 | 0x3C
        | 0xC0..=0xC2 => 3,
        0x33 | 0x5B | 0x65 | 0x7D | 0x7F | 0x80 | 0x82..=0x84 | 0x93 | 0x9D | 0x95 | 0xC6 | 0xD2 => 4,
        0x16..=0x1A | 0x21..=0x23 | 0x26 | 0x2C | 0x42 | 0x44..=0x47 | 0x49 | 0x4A | 0x52 | 0x54 | 0x56 | 0x58 | 0x59 | 0x67 | 0x6F | 0x75
        | 0x7B | 0x9B | 0xA1 | 0xAC | 0xAD | 0xAF | 0xB0 | 0xC8 | 0xD3 => 5,
        0x0F | 0x11..=0x13 | 0x1D..=0x1F | 0x70 | 0x71 | 0x85 | 0x90..=0x92 | 0xCC | 0xD4 => 6,
        0x4F | 0x57 | 0x63 => 7,
        0x39..=0x3B | 0x3D..=0x41 | 0xC4 | 0xD1 => 8,
        0x15 | 0x20 | 0x50 | 0xA2 => 9,
        _ => return None,
    })
}

const VAR_ITEM: i64 = 0x8000;
const VAR_QTY: i64 = 0x8001;
const VAR_START: i64 = 0x4000;

/// What one command does (the Python reader's dicts; fields it doesn't set stay at their default).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub kind: &'static str,
    pub species: i64,
    pub level: i64,
    pub item: i64,
    pub qty: i64,
    pub coins: Option<i64>,
    pub price: Option<i64>,
    pub trainer: i64,
    pub battle: i64,
    pub intro: Option<usize>,
    pub defeat: Option<usize>,
    pub after: Option<usize>,
    pub ptr: usize,
    pub id: i64,
    pub var: i64,
    pub value: i64,
    pub from: i64,
    pub flag: i64,
    pub mv: i64,
    pub weather: i64,
    pub items: Vec<i64>,
}

#[derive(Clone, Default)]
struct State {
    vars: BTreeMap<i64, i64>,
    cmp: Option<(i64, i64)>,
    checkcoins: Option<i64>,
    coins: Option<i64>,
    money: Option<i64>,
    copies: BTreeMap<i64, i64>, // var -> the var its unknown value (a menu's answer) was copied from
    picked: Option<(i64, i64)>, // the menu answer this path is for: (its var, the answer)
}

impl State {
    fn source(&self, var: i64) -> i64 {
        self.copies.get(&var).copied().unwrap_or(var)
    }
}

pub struct ScriptWalker {
    pub max_species: i64,
    pub max_item: i64,
    cache: HashMap<(usize, usize), Vec<Found>>,
}

impl ScriptWalker {
    pub fn new(max_species: i64, max_item: i64) -> Self {
        ScriptWalker { max_species, max_item, cache: HashMap::new() }
    }

    pub fn walk(&mut self, rom: &Rom, start: usize, max_steps: usize) -> Vec<Found> {
        if let Some(f) = self.cache.get(&(start, max_steps)) {
            return f.clone();
        }
        let f = self.walk_now(rom, start, max_steps);
        self.cache.insert((start, max_steps), f.clone());
        f
    }

    fn species_ok(&self, s: i64) -> bool {
        1 <= s && s <= self.max_species && s < VAR_START
    }

    fn condition(cond: u8, st: &State) -> Option<bool> {
        let (var, b) = st.cmp?;
        let a = *st.vars.get(&var)?;
        match cond { 0 => Some(a < b), 1 => Some(a == b), 2 => Some(a > b), 3 => Some(a <= b), 4 => Some(a >= b), 5 => Some(a != b), _ => None }
    }

    /// The money a script checks for or takes right at `at`. Hoenn's vending machines call a script of their own for it.
    fn price_at(rom: &Rom, at: usize) -> Option<i64> {
        if at + 5 > rom.size() || !matches!(rom.data[at], 0x91 | 0x92) {
            return None;
        }
        Some(rom.u32(at + 1) as i64).filter(|a| (1..=999999).contains(a))
    }

    fn add_item(&self, found: &mut Vec<Found>, item: i64, qty: i64, st: &State) {
        if 0 < item && item <= self.max_item && !found.iter().any(|f| f.kind == "giveitem" && f.item == item) {
            let mut e = Found { kind: "giveitem", item, qty: if 0 < qty && qty < 100 { qty } else { 1 }, ..Default::default() };
            if st.coins.is_some() {
                e.coins = st.coins;
            } else if st.money.is_some() {
                e.price = st.money;
            }
            found.push(e);
        }
    }

    fn add_text(found: &mut Vec<Found>, ptr: Option<usize>) {
        if let Some(p) = ptr {
            if !found.iter().any(|f| f.kind == "text" && f.ptr == p) {
                found.push(Found { kind: "text", ptr: p, ..Default::default() });
            }
        }
    }

    fn push_unique(found: &mut Vec<Found>, e: Found) {
        if !found.contains(&e) {
            found.push(e);
        }
    }

    fn mart_items(&self, rom: &Rom, ptr: Option<usize>) -> Vec<i64> {
        let Some(ptr) = ptr else { return vec![] };
        let mut items = Vec::new();
        for k in 0..64 {
            if ptr + k * 2 + 2 > rom.size() {
                return vec![];
            }
            let item = rom.u16(ptr + k * 2) as i64;
            if item == 0 {
                return items;
            }
            if item > self.max_item {
                return vec![];
            }
            items.push(item);
        }
        vec![]
    }

    fn walk_now(&self, rom: &Rom, start: usize, max_steps: usize) -> Vec<Found> {
        let d = &rom.data;
        let mut found: Vec<Found> = Vec::new();
        let mut seen: HashSet<(usize, Vec<(i64, i64)>)> = HashSet::new();
        let mut stack: Vec<(usize, State)> = vec![(start, State::default())];
        let mut steps = 0;
        let u16at = |o: usize| rom.u16(o) as i64;
        while let Some((mut pc, state)) = stack.pop() {
            if steps >= max_steps {
                break;
            }
            let mut st = state;
            while steps < max_steps {
                steps += 1;
                let key = (pc, st.vars.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>());
                if seen.contains(&key) || pc >= rom.size() {
                    break;
                }
                seen.insert(key);
                let op = d[pc];
                match op {
                    0x02 | 0x03 | 0x0D => break,
                    0x05 => match rom.ptr(pc + 1) {
                        Some(t) => { pc = t; continue; }
                        None => break,
                    },
                    0x04 => {
                        if let Some(t) = rom.ptr(pc + 1) {
                            stack.push((t, st.clone()));
                            st.money = Self::price_at(rom, t).or(st.money);
                        }
                        pc += 5;
                        continue;
                    }
                    0x06 | 0x07 => {
                        let target = rom.ptr(pc + 2);
                        let taken = Self::condition(d[pc + 1], &st);
                        if let (Some(t), true) = (target, taken != Some(false)) {
                            if op == 0x06 && taken == Some(true) {
                                pc = t;
                                continue;
                            }
                            let equal = st.cmp.filter(|_| d[pc + 1] == 1).map(|(var, b)| (st.source(var), b));
                            let mut there = st.clone();
                            if op == 0x06 && taken.is_none() && equal.is_some() {
                                there.picked = equal;
                            }
                            stack.push((t, there));
                            if op == 0x07 && (taken == Some(true) || (equal.is_some() && equal == st.picked)) {
                                st.money = Self::price_at(rom, t).or(st.money);
                            }
                        }
                        pc += 6;
                        continue;
                    }
                    0x5C => {
                        let (kind, tid) = (d[pc + 1] as i64, u16at(pc + 2));
                        if kind <= 9 {
                            let mut e = Found { kind: "trainer", trainer: tid, battle: kind, ..Default::default() };
                            if kind == 3 {
                                e.defeat = rom.ptr(pc + 6);
                            } else if kind != 9 {
                                e.intro = rom.ptr(pc + 6);
                                e.defeat = rom.ptr(pc + 10);
                            }
                            if kind == 1 || kind == 2 {
                                e.after = rom.ptr(pc + 14);
                            } else if kind == 6 || kind == 8 {
                                e.after = rom.ptr(pc + 18);
                            } else if kind == 3 {
                                e.after = Some(pc + 10);
                            }
                            match found.iter_mut().find(|f| f.kind == "trainer" && f.trainer == tid) {
                                None => found.push(e),
                                Some(same) => if e.after.is_some() && same.after.is_none() { same.after = e.after; },
                            }
                        }
                        break;
                    }
                    0x0F if d[pc + 1] == 0 => {
                        Self::add_text(&mut found, rom.ptr(pc + 2));
                        pc += 6;
                        continue;
                    }
                    0x67 => {
                        Self::add_text(&mut found, rom.ptr(pc + 1));
                        pc += 5;
                        continue;
                    }
                    0x4F => {
                        let obj = u16at(pc + 1);
                        if obj < 0x7F {
                            found.push(Found { kind: "move", id: obj, ..Default::default() });
                        }
                        pc += 7;
                        continue;
                    }
                    0x55 => {
                        found.push(Found { kind: "addobject", id: u16at(pc + 1), ..Default::default() });
                        pc += 3;
                        continue;
                    }
                    0x16 | 0x19 | 0x1A => {
                        let (var, arg) = (u16at(pc + 1), u16at(pc + 3));
                        if op == 0x16 || (op == 0x1A && arg < VAR_START) {
                            st.vars.insert(var, arg);
                            st.copies.remove(&var);
                            if (0x8000..=0x800F).contains(&var) {
                                Self::push_unique(&mut found, Found { kind: "setvar", var, value: arg, ..Default::default() });
                            }
                        } else {
                            if op == 0x19 && (0x8000..=0x800F).contains(&var) {
                                Self::push_unique(&mut found, Found { kind: "copyvar", var, from: arg, ..Default::default() });
                            }
                            let source = st.source(arg);
                            st.copies.insert(var, source);
                            match st.vars.get(&arg).copied() {
                                Some(v) => { st.vars.insert(var, v); }
                                None => { st.vars.remove(&var); }
                            }
                        }
                        pc += 5;
                        continue;
                    }
                    0x17 | 0x18 => {
                        st.vars.remove(&u16at(pc + 1));
                        pc += 5;
                        continue;
                    }
                    0x21 => {
                        st.cmp = Some((u16at(pc + 1), u16at(pc + 3)));
                        pc += 5;
                        continue;
                    }
                    0x22 => {
                        let (a, b) = (u16at(pc + 1), u16at(pc + 3));
                        st.cmp = None;
                        if st.checkcoins == Some(a) {
                            if let Some(&v) = st.vars.get(&b) {
                                st.coins = Some(v);
                            }
                        }
                        pc += 5;
                        continue;
                    }
                    0x09 | 0x08 if (d[pc + 1] == 0 || d[pc + 1] == 9) && st.vars.contains_key(&VAR_ITEM) => {
                        let (item, qty) = (st.vars[&VAR_ITEM], st.vars.get(&VAR_QTY).copied().unwrap_or(1));
                        self.add_item(&mut found, item, qty, &st);
                        if op == 0x08 {
                            break;
                        }
                        pc += 2;
                        continue;
                    }
                    0x44 => {
                        let (item, qty) = (u16at(pc + 1), u16at(pc + 3));
                        let (item, qty) = (st.vars.get(&item).copied().unwrap_or(item), st.vars.get(&qty).copied().unwrap_or(qty));
                        self.add_item(&mut found, item, qty, &st);
                        pc += 5;
                        continue;
                    }
                    0x29 | 0x2B => {
                        Self::push_unique(&mut found, Found { kind: if op == 0x29 { "setflag" } else { "checkflag" }, flag: u16at(pc + 1), ..Default::default() });
                        pc += 3;
                        continue;
                    }
                    0x7C => {
                        Self::push_unique(&mut found, Found { kind: "fieldmove", mv: u16at(pc + 1), ..Default::default() });
                        pc += 3;
                        continue;
                    }
                    0xA4 => {
                        Self::push_unique(&mut found, Found { kind: "weather", weather: u16at(pc + 1), ..Default::default() });
                        pc += 3;
                        continue;
                    }
                    0x91 | 0x92 => {
                        st.money = Self::price_at(rom, pc).or(st.money);
                        pc += 6;
                        continue;
                    }
                    0xB3 => {
                        st.checkcoins = Some(u16at(pc + 1));
                        pc += 3;
                        continue;
                    }
                    0xB6 | 0x79 => {
                        let (species, level, item) = (u16at(pc + 1), d[pc + 3] as i64, u16at(pc + 4));
                        let species = st.vars.get(&species).copied().unwrap_or(species);
                        if self.species_ok(species) && (1..=100).contains(&level) {
                            let mut e = Found { kind: if op == 0xB6 { "wild" } else { "gift" }, species, level,
                                                item: if 0 < item && item <= self.max_item { item } else { 0 }, ..Default::default() };
                            if op == 0x79 && st.coins.is_some() {
                                e.coins = st.coins;
                            }
                            Self::push_unique(&mut found, e);
                        }
                        pc += if op == 0xB6 { 6 } else { 15 };
                        continue;
                    }
                    0x7A => {
                        let raw = u16at(pc + 1);
                        let species = st.vars.get(&raw).copied().unwrap_or(raw);
                        let e = Found { kind: "egg", species, ..Default::default() };
                        if self.species_ok(species) && !found.contains(&e) {
                            found.push(e);
                        }
                        pc += 3;
                        continue;
                    }
                    0x86 => {
                        let items = self.mart_items(rom, rom.ptr(pc + 1));
                        if !items.is_empty() {
                            found.push(Found { kind: "mart", items, ..Default::default() });
                        }
                        pc += 5;
                        continue;
                    }
                    _ => match cmd_len(op) {
                        Some(n) => pc += n,
                        None => break,
                    },
                }
            }
        }
        found
    }
}
