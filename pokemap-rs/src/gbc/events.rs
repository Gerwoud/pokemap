//! Gold, Silver and Crystal's map scripts, walked command by command down every branch: the
//! special Pokémon (one-time battles, gifts, eggs, prizes) and what they wait for, the people whose
//! script battles you, the phone calls that start swarms, which sprite a variable person starts as,
//! people only there on some days, and the roaming dogs. A port of backend/gbc/events.py.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Value};

use super::maps::{new_game, read_events, MapInfo, Maps, Person, ENDS, SPRITE_VARS};
use super::rom::GbcRom;
use crate::pyrandom::round1;

const SCALL: u8 = 0x00;
const FARSCALL: u8 = 0x01;
const SJUMP: u8 = 0x03;
const FARSJUMP: u8 = 0x04;
const IF_BYTE: [u8; 4] = [0x06, 0x07, 0x0A, 0x0B];
const IF_FLAG: [u8; 2] = [0x08, 0x09];
const GIVEPOKE: u8 = 0x2D;
const GIVEEGG: u8 = 0x2E;
const LOADWILDMON: u8 = 0x5C;
const LOADTRAINER: u8 = 0x5D;
const LOADVAR: u8 = 0x1E;
const SPECIAL: u8 = 0x0F;
const CHECKVER: u8 = 0x18;
const CHECKCOINS: u8 = 0x27;
const TAKECOINS: u8 = 0x26;
const CATCHTUTORIAL: u8 = 0x60;
const IFFALSE: u8 = 0x08;
const IFTRUE: u8 = 0x09;
const WRITETEXT: u8 = 0x4C;
const WINLOSSTEXT: u8 = 0x63;
const APPLYMOVEMENT: u8 = 0x68;
const APPEAR: u8 = 0x6E;
const SETLASTTALKED: u8 = 0x67;
const DISAPPEAR: u8 = 0x6D;
const READVAR: u8 = 0x1C;
const VAR_WEEKDAY: u8 = 0x0B;
const ODD_EGG_SIZE: usize = 59;
const ODD_EGG_DVS: usize = 0x15;
const ODD_EGG_LEVEL: usize = 0x1F;
const CHECKITEM: u8 = 0x21;
const GIVEITEM: u8 = 0x1F;
const VERBOSEGIVEITEM: u8 = 0x9D;
const TAKEMONEY: u8 = 0x23;
const CHECKMONEY: u8 = 0x24;
const MOST_MONEY: i64 = 999_999;
const CLEAREVENT: u8 = 0x32;
const SETVAL: u8 = 0x15;
const GETMONNAME: u8 = 0x40;
const SWARM: u8 = 0x9E;
const PHONE_CONTACT_SIZE: usize = 12;
const SPECIALPHONECALL: u8 = 0x9B;
const VAR_SPECIALPHONECALL: u8 = 0x14;
const IFEQUAL: u8 = 0x06;
const IFNOTEQUAL: u8 = 0x07;
pub const NO_FLAG: u16 = 0xFFFF;
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const STOPANDSJUMP: u8 = 0x8E;
const SDEFER: u8 = 0x8C;
const VAR_BATTLETYPE: u8 = 3;
const BATTLETYPE_SHINY: u8 = 7;
const OBJECT_SCRIPT: u8 = 0;
const OBJECT_TRAINER: u8 = 2;
const VARIABLESPRITE: u8 = 0x6C;
const MAX_STEPS: usize = 2000;
pub const SHINY_SPRITE: i64 = 0x100;

/// What one command of a script does (the Python reader's dicts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub kind: &'static str,
    pub species: i64,
    pub level: i64,
    pub item: i64,
    pub coins: Option<i64>,
    pub price: Option<i64>,
    pub group: u8,
    pub id: i64,
    pub at: usize,
    pub flag: u16,
    pub map: String,
    pub value: u8,
    pub var: u8,
    pub sprite: u8,
    pub chance: f64,
    pub shiny_chance: f64,
    pub shiny: bool,
}

fn f(kind: &'static str) -> Found {
    Found { kind, ..Default::default() }
}

fn shiny_dvs(atk_def: u8, spd_spc: u8) -> bool {
    atk_def & 0x0F == 10 && spd_spc == 0xAA && [2, 3, 6, 7, 10, 11, 14, 15].contains(&(atk_def >> 4))
}

/// {2, 4, 6} -> "Tuesdays, Thursdays and Saturdays only".
pub fn days_text(days: &[u8]) -> String {
    let mut d = days.to_vec();
    d.sort();
    let names: Vec<String> = d.iter().map(|&i| format!("{}s", DAYS[i as usize])).collect();
    let body = if names.len() > 1 { format!("{} and {}", names[..names.len() - 1].join(", "), names[names.len() - 1]) } else { names[0].clone() };
    format!("{body} only")
}

/// A special Pokémon or gift, with the script it came from.
pub struct Entry {
    pub v: Value,
    pub script: Option<(u8, usize, Option<Person>)>,
}

type Ctx = (&'static str, CtxWhat);
#[derive(Clone, PartialEq)]
pub enum CtxWhat {
    Beat(u8, u8),
    Map(String),
}

pub struct Events<'a> {
    rom: &'a GbcRom,
    maps: &'a Maps,
    species: &'a dyn Fn(i64) -> String,
    item: &'a dyn Fn(i64) -> String,
    trainer_name: &'a dyn Fn(u8, u8) -> String,
    version: i64,
    specials: HashMap<u16, Vec<Found>>,
    pub by_map: Vec<(String, Vec<Entry>)>,
    pub script_trainers: Vec<(String, Vec<(Person, Option<(bool, Option<[i32; 2]>)>, Vec<Found>)>)>,
    callers: HashMap<u16, Vec<Ctx>>,
    reveals: HashMap<u16, Vec<Ctx>>,
    pub sprite_sets: BTreeMap<u8, Vec<(String, u8)>>,
    var_sprites: BTreeMap<u8, u8>,
    hidden: HashSet<u16>,
}

impl<'a> Events<'a> {
    pub fn new(rom: &'a GbcRom, maps: &'a Maps, species: &'a dyn Fn(i64) -> String, item: &'a dyn Fn(i64) -> String,
               trainer_name: &'a dyn Fn(u8, u8) -> String) -> Self {
        let (var_sprites, hidden) = new_game(rom);
        let mut e = Events {
            rom, maps, species, item, trainer_name, version: rom.int("Version").unwrap_or(0), specials: HashMap::new(),
            by_map: vec![], script_trainers: vec![], callers: HashMap::new(), reveals: HashMap::new(), sprite_sets: BTreeMap::new(),
            var_sprites, hidden,
        };
        e.specials = e.gift_specials();
        for m in maps.values() {
            let found = e.map_events(m);
            if !found.is_empty() {
                e.by_map.push((m.key.clone(), found));
            }
        }
        e.sprite_sets = e.sprite_sets(maps);
        e.phone_reveals();
        e.add_story(maps);
        e
    }

    fn events(&self, m: &MapInfo) -> super::maps::Events {
        read_events(self.rom, m, &self.var_sprites)
    }

    fn special_number(&self, name: &str) -> Option<u16> {
        let (rom, d) = (self.rom, &self.rom.data);
        if !rom.has(name) {
            return None;
        }
        let (bank, addr) = rom.addr_of(name);
        let table = rom.at("SpecialsPointers");
        (0..256).find(|&i| d[table + 3 * i] == bank && rom.u16(table + 3 * i + 1) == addr).map(|i| i as u16)
    }

    fn gift_specials(&self) -> HashMap<u16, Vec<Found>> {
        let (rom, d) = (self.rom, &self.rom.data);
        let mut out = HashMap::new();
        let table = rom.at("SpecialsPointers");
        let number = |key: (u8, u16)| (0..256usize).rev().find(|&i| (d[table + 3 * i], rom.u16(table + 3 * i + 1)) == key).map(|i| i as u16);
        if let Some(i) = number(rom.addr_of("GiveShuckle")) {
            let o = rom.at("GiveShuckle");
            let loads: Vec<i64> = (o..o + 24).filter(|&j| d[j] == 0x3E && d[j + 2] == 0xEA).map(|j| d[j + 1] as i64).collect();
            if loads.len() >= 2 {
                out.insert(i, vec![Found { kind: "gift", species: loads[0], level: loads[1], ..Default::default() }]);
            }
        }
        if rom.has("GiveOddEgg") {
            if let Some(i) = number(rom.addr_of("GiveOddEgg")) {
                let mut eggs: Vec<Found> = Vec::new();
                let mut prev = 0i64;
                for k in 0..rom.int("OddEggCount").unwrap() as usize {
                    let cum = rom.u16(rom.at("OddEggProbabilities") + 2 * k) as i64;
                    let o = rom.at("OddEggs") + ODD_EGG_SIZE * k;
                    let (sp, level) = (d[o] as i64, d[o + ODD_EGG_LEVEL] as i64);
                    let pct = round1((cum - prev) as f64 * 100.0 / 0xFFFF as f64);
                    prev = cum;
                    let idx = match eggs.iter().position(|e| e.species == sp) {
                        Some(p) => p,
                        None => {
                            eggs.push(Found { kind: "egg", species: sp, level, ..Default::default() });
                            eggs.len() - 1
                        }
                    };
                    let e = &mut eggs[idx];
                    e.chance = round1(e.chance + pct);
                    if shiny_dvs(d[o + ODD_EGG_DVS], d[o + ODD_EGG_DVS + 1]) {
                        e.shiny_chance = round1(e.shiny_chance + pct);
                    }
                }
                out.insert(i, eggs);
            }
        }
        out
    }

    pub fn walk(&self, bank: u8, start: usize) -> Vec<Found> {
        let (rom, d) = (self.rom, &self.rom.data);
        let mut out = Vec::new();
        let mut seen: HashSet<(u8, usize)> = HashSet::new();
        let mut todo = vec![(bank, start)];
        let mut steps = 0;
        let (mut coins, mut price): (Option<i64>, Option<i64>) = (None, None);
        while let Some((b, mut o)) = todo.pop() {
            if steps >= MAX_STEPS {
                break;
            }
            let mut version_check = false;
            while steps < MAX_STEPS {
                steps += 1;
                if seen.contains(&(b, o)) || o >= d.len() {
                    break;
                }
                seen.insert((b, o));
                let (op, mut size) = rom.op(o);
                if op == 0xFF {
                    break;
                }
                if version_check && (op == IFTRUE || op == IFFALSE) {
                    if (op == IFTRUE) == (self.version != 0) {
                        todo.push((b, GbcRom::offset(b, rom.u16(o + 1))));
                        break;
                    }
                    o += 1 + size;
                    version_check = false;
                    continue;
                }
                version_check = op == CHECKVER;
                let u = rom.u16(o + 1);
                if op == CHECKCOINS || op == TAKECOINS {
                    coins = Some(u as i64);
                } else if op == CHECKMONEY || op == TAKEMONEY {
                    price = Some((d[o + 2] as i64) << 16 | (d[o + 3] as i64) << 8 | d[o + 4] as i64);
                } else if (op == GIVEITEM || op == VERBOSEGIVEITEM) && (1..=250).contains(&d[o + 1]) {
                    // Crystal's verbosegiveitemvar takes how many from a variable
                    let qty = if rom.crystal && d[o] == 0x9F { 1 } else { d[o + 2].max(1) };
                    let cost = price.take();
                    if cost.is_none_or(|p| p <= MOST_MONEY) { // Route 45 would sell you something nobody can pay
                        out.push(Found { kind: "giveitem", item: d[o + 1] as i64, value: qty, coins, price: cost, ..Default::default() });
                    }
                } else if op == SPECIAL && self.specials.contains_key(&u) {
                    out.extend(self.specials[&u].iter().cloned());
                } else if op == CATCHTUTORIAL {
                    out.push(f("tutorial"));
                } else if op == GIVEPOKE {
                    out.push(Found { kind: "gift", species: d[o + 1] as i64, level: d[o + 2] as i64, item: d[o + 3] as i64, coins, ..Default::default() });
                    size += if d[o + 4] != 0 { 4 } else { 0 };
                } else if op == GIVEEGG {
                    out.push(Found { kind: "egg", species: d[o + 1] as i64, level: d[o + 2] as i64, ..Default::default() });
                } else if op == LOADWILDMON {
                    out.push(Found { kind: "wild", species: d[o + 1] as i64, level: d[o + 2] as i64, ..Default::default() });
                } else if op == LOADTRAINER {
                    out.push(Found { kind: "trainer", group: d[o + 1], id: d[o + 2] as i64, ..Default::default() });
                } else if op == WRITETEXT {
                    out.push(Found { kind: "text", at: GbcRom::offset(b, u), ..Default::default() });
                } else if op == APPEAR || op == APPLYMOVEMENT {
                    out.push(Found { kind: "actor", id: d[o + 1] as i64, ..Default::default() });
                    if op == APPEAR {
                        out.push(Found { kind: "appear", id: d[o + 1] as i64, ..Default::default() });
                    }
                } else if op == DISAPPEAR {
                    out.push(Found { kind: "hide", id: d[o + 1] as i64, ..Default::default() });
                } else if op == SETLASTTALKED {
                    out.push(Found { kind: "talked", id: d[o + 1] as i64, ..Default::default() });
                } else if op == WINLOSSTEXT {
                    out.push(Found { kind: "win", at: GbcRom::offset(b, u), ..Default::default() });
                } else if op == LOADVAR && d[o + 1] == VAR_BATTLETYPE && d[o + 2] == BATTLETYPE_SHINY {
                    out.push(f("shiny"));
                } else if op == CHECKITEM {
                    out.push(Found { kind: "checkitem", item: d[o + 1] as i64, ..Default::default() });
                } else if op == CLEAREVENT {
                    out.push(Found { kind: "clearevent", flag: u, ..Default::default() });
                } else if op == SPECIAL {
                    out.push(Found { kind: "special", id: u as i64, ..Default::default() });
                } else if op == GETMONNAME {
                    out.push(Found { kind: "monname", species: d[o + 1] as i64, ..Default::default() });
                } else if op == SETVAL {
                    out.push(Found { kind: "setval", value: d[o + 1], ..Default::default() });
                } else if op == SWARM {
                    out.push(Found { kind: "swarm", map: format!("{}.{}", d[o + size - 1], d[o + size]), ..Default::default() });
                } else if op == SPECIALPHONECALL {
                    out.push(Found { kind: "call", id: u as i64, ..Default::default() });
                } else if op == VARIABLESPRITE {
                    out.push(Found { kind: "varsprite", var: SPRITE_VARS.wrapping_add(d[o + 1]), sprite: d[o + 2], ..Default::default() });
                }
                let nxt = o + 1 + size;
                if op == SDEFER {
                    todo.push((b, GbcRom::offset(b, u)));
                } else if op == SCALL || op == SJUMP || op == STOPANDSJUMP {
                    todo.push((b, GbcRom::offset(b, u)));
                    if op != SCALL {
                        break;
                    }
                } else if op == FARSCALL || op == FARSJUMP {
                    todo.push((d[o + 1], GbcRom::offset(d[o + 1], rom.u16(o + 2))));
                    if op == FARSJUMP {
                        break;
                    }
                } else if IF_FLAG.contains(&op) {
                    todo.push((b, GbcRom::offset(b, u)));
                } else if IF_BYTE.contains(&op) {
                    todo.push((b, GbcRom::offset(b, rom.u16(o + 2))));
                } else if ENDS.contains(&op) {
                    break;
                }
                o = nxt;
            }
        }
        out
    }

    fn mon(&self, f: &Found) -> Value {
        let mut out = json!({"species": f.species, "name": (self.species)(f.species), "level": f.level});
        if f.item != 0 {
            out["item"] = json!((self.item)(f.item));
        }
        if f.shiny {
            out["shiny"] = json!(true);
        }
        if let Some(c) = f.coins {
            out["coins"] = json!(c);
        }
        if f.chance != 0.0 {
            out["chance"] = json!(f.chance);
        }
        if f.shiny_chance != 0.0 {
            out["shinyChance"] = json!(f.shiny_chance);
        }
        out
    }

    fn entry(&self, found: &[Found]) -> Option<Value> {
        let mut mons: Vec<Found> = found.iter().filter(|f| matches!(f.kind, "wild" | "gift" | "egg") && (1..=251).contains(&f.species) && (1..=100).contains(&f.level)).cloned().collect();
        if found.iter().any(|f| f.kind == "trainer" || f.kind == "tutorial") {
            mons.retain(|f| f.kind != "wild");
        }
        if mons.is_empty() {
            return None;
        }
        if found.iter().any(|f| f.kind == "shiny") {
            for m in mons.iter_mut() {
                if m.kind == "wild" {
                    m.shiny = true;
                }
            }
        }
        let kinds: Vec<&str> = mons.iter().map(|f| f.kind).collect();
        let mut kind = if kinds.contains(&"wild") { "wild" } else if kinds.iter().all(|k| *k == "egg") { "egg" } else { "gift" };
        if kind == "gift" && mons.iter().all(|f| f.coins.is_some()) {
            kind = "prize";
        }
        let picked: Vec<&Found> = mons.iter().filter(|f| f.kind != "wild" || kind == "wild").collect();
        // {(species, level): f} keeps the first key's place and the last value
        let mut unique: Vec<((i64, i64), &Found)> = Vec::new();
        for f in picked {
            match unique.iter_mut().find(|u| u.0 == (f.species, f.level)) {
                Some(u) => u.1 = f,
                None => unique.push(((f.species, f.level), f)),
            }
        }
        Some(json!({"kind": kind, "mons": unique.iter().map(|u| self.mon(u.1)).collect::<Vec<_>>()}))
    }

    fn sprite_species(&self, sprite: u8) -> i64 {
        if (0x80..0xE0).contains(&sprite) { self.rom.data[self.rom.at("SpriteMons") + sprite as usize - 0x80] as i64 } else { 0 }
    }

    fn callbacks(&self, m: &MapInfo) -> Vec<usize> {
        let d = &self.rom.data;
        if m.scripts == 0 || d[m.scripts] > 15 {
            return vec![];
        }
        let o = m.scripts + 1 + 4 * d[m.scripts] as usize;
        (0..(d[o] as usize).min(8)).map(|i| GbcRom::offset(m.scripts_bank, self.rom.u16(o + 2 + 3 * i))).collect()
    }

    /// {object number: the days it's there} for people a map's callbacks only show on some days.
    pub fn weekdays(&self, m: &MapInfo) -> BTreeMap<u8, Vec<u8>> {
        let (rom, d) = (self.rom, &self.rom.data);
        let mut shows: BTreeMap<u8, HashSet<u8>> = BTreeMap::new();
        let mut hides: BTreeMap<u8, HashSet<u8>> = BTreeMap::new();
        for start in self.callbacks(m) {
            let mut todo: Vec<(usize, HashSet<u8>, bool)> = vec![(start, (0..7).collect(), false)];
            let mut steps = 0;
            while let Some((mut o, mut days, mut day_var)) = todo.pop() {
                if steps >= 400 {
                    break;
                }
                while steps < 400 && o < d.len() {
                    steps += 1;
                    let (op, size) = rom.op(o);
                    if op == 0xFF {
                        break;
                    }
                    let nxt = o + 1 + size;
                    if op == READVAR {
                        day_var = d[o + 1] == VAR_WEEKDAY;
                    } else if (op == 0x06 || op == 0x07) && day_var {
                        let (v, target) = (d[o + 1], GbcRom::offset(m.scripts_bank, rom.u16(o + 2)));
                        let same: HashSet<u8> = days.iter().copied().filter(|x| *x == v).collect();
                        let other: HashSet<u8> = days.iter().copied().filter(|x| *x != v).collect();
                        todo.push((target, if op == 0x06 { same.clone() } else { other.clone() }, day_var));
                        days = if op == 0x06 { other } else { same };
                    } else if IF_BYTE.contains(&op) || IF_FLAG.contains(&op) {
                        let at = if IF_BYTE.contains(&op) { 2 } else { 1 };
                        todo.push((GbcRom::offset(m.scripts_bank, rom.u16(o + at)), days.clone(), day_var));
                    } else if op == APPEAR || op == DISAPPEAR {
                        (if op == APPEAR { &mut shows } else { &mut hides }).entry(d[o + 1]).or_default().extend(days.iter().copied());
                    } else if op == SJUMP {
                        o = GbcRom::offset(m.scripts_bank, rom.u16(o + 1));
                        continue;
                    } else if ENDS.contains(&op) {
                        break;
                    }
                    o = nxt;
                }
            }
        }
        let mut out = BTreeMap::new();
        for (obj, days) in shows {
            if hides.contains_key(&obj) && !days.is_empty() && days.len() != 7 {
                let mut v: Vec<u8> = days.into_iter().collect();
                v.sort();
                out.insert(obj, v);
            }
        }
        out
    }

    fn add_trainer(&mut self, key: &str, p: Person, scripted: Option<(bool, Option<[i32; 2]>)>, walked: Vec<Found>) {
        match self.script_trainers.iter_mut().find(|e| e.0 == key) {
            Some(e) => e.1.push((p, scripted, walked)),
            None => self.script_trainers.push((key.to_string(), vec![(p, scripted, walked)])),
        }
    }

    fn map_events(&mut self, m: &MapInfo) -> Vec<Entry> {
        let ev = self.events(m);
        let days = self.weekdays(m);
        let bank = m.scripts_bank;
        let mut out = Vec::new();
        for (k, ob) in ev.people.iter().enumerate() {
            if ob.kind != OBJECT_SCRIPT {
                continue;
            }
            let walked = self.walk(bank, ob.script);
            if walked.iter().any(|f| f.kind == "trainer") {
                self.add_trainer(&m.key, ob.clone(), None, walked.clone());
            }
            if let Some(mut entry) = self.entry(&walked) {
                let shiny = entry["mons"].as_array().unwrap().iter().any(|x| x.get("shiny").is_some());
                // ev["people"].index(ob) + 2: the first person equal to this one
                let first = ev.people.iter().position(|q| same_person(q, ob)).unwrap_or(k);
                let obj = (first + 2) as u8;
                if let Some(ds) = days.get(&obj) {
                    entry["days"] = json!(ds);
                    entry["when"] = json!(days_text(ds));
                }
                entry["x"] = json!(ob.x);
                entry["y"] = json!(ob.y);
                entry["gfx"] = json!(ob.sprite as i64 + if shiny { SHINY_SPRITE } else { 0 });
                entry["facing"] = json!("down");
                if ob.flag != NO_FLAG {
                    entry["flag"] = json!(ob.flag);
                }
                out.push(Entry { v: entry, script: Some((bank, ob.script, Some(ob.clone()))) });
            }
        }
        for sg in &ev.signs {
            if sg.kind <= 4 {
                if let Some(mut entry) = self.entry(&self.walk(bank, sg.script)) {
                    entry["x"] = json!(sg.x);
                    entry["y"] = json!(sg.y);
                    entry["gfx"] = Value::Null;
                    entry["facing"] = json!("down");
                    entry["trigger"] = json!(true);
                    out.push(Entry { v: entry, script: Some((bank, sg.script, None)) });
                }
            }
        }
        let d = &self.rom.data;
        let mut seen: Vec<Vec<i64>> = Vec::new();
        let mut battles: Vec<Vec<(u8, i64)>> = Vec::new();
        let n_scenes = if m.scripts != 0 && d[m.scripts] < 16 { d[m.scripts] as usize } else { 0 };
        let mut starts: Vec<(u16, Option<(i32, i32)>)> = (0..n_scenes).map(|i| (self.rom.u16(m.scripts + 1 + 4 * i), None)).collect();
        starts.extend(ev.coords.iter().map(|c| (c.script, Some((c.x, c.y)))));
        for (script, spot) in starts {
            let walked = self.walk(bank, GbcRom::offset(bank, script));
            let mut sig: Vec<(u8, i64)> = walked.iter().filter(|f| f.kind == "trainer").map(|f| (f.group, f.id)).collect();
            sig.sort();
            sig.dedup();
            if !sig.is_empty() && !battles.contains(&sig) {
                battles.push(sig);
                let people = &ev.people;
                let ids: Vec<i64> = walked.iter().filter(|f| f.kind == "talked").map(|f| f.id).chain(walked.iter().filter(|f| f.kind == "actor").map(|f| f.id)).collect();
                let actor = ids.iter().find(|&&i| 2 <= i && (i as usize) < people.len() + 2).map(|&i| people[i as usize - 2].clone());
                if let Some(actor) = actor {
                    let tile = spot.map(|(x, y)| [x, y]);
                    self.add_trainer(&m.key, actor, Some((true, tile)), walked.clone());
                }
            }
            let entry = self.entry(&walked);
            let mut standing: Option<Person> = None;
            if let (Some(e), None) = (&entry, spot) {
                let species0 = e["mons"][0]["species"].as_i64().unwrap();
                standing = ev.people.iter().find(|p| e["kind"] == "wild" && self.sprite_species(p.sprite) == species0).cloned();
                if standing.is_none() && e["kind"] == "wild" {
                    let first = walked.iter().position(|f| f.kind == "wild").unwrap();
                    let ids: Vec<i64> = walked[..first].iter().filter(|f| f.kind == "actor").map(|f| f.id).collect();
                    if let Some(&last) = ids.last() {
                        if 2 <= last && (last as usize) < ev.people.len() + 2 {
                            standing = Some(ev.people[last as usize - 2].clone());
                        }
                    }
                }
                if standing.is_none() {
                    continue;
                }
            }
            let Some(mut entry) = entry else { continue };
            let sig: Vec<i64> = entry["mons"].as_array().unwrap().iter().map(|x| x["species"].as_i64().unwrap()).collect();
            if seen.contains(&sig) {
                continue;
            }
            seen.push(sig);
            match &standing {
                Some(s) => {
                    entry["x"] = json!(s.x);
                    entry["y"] = json!(s.y);
                    entry["gfx"] = json!(s.sprite);
                    entry["facing"] = json!("down");
                }
                None => {
                    let (x, y) = spot.unwrap();
                    entry["x"] = json!(x);
                    entry["y"] = json!(y);
                    entry["gfx"] = Value::Null;
                    entry["facing"] = json!("down");
                    entry["trigger"] = json!(true);
                }
            }
            out.push(Entry { v: entry, script: Some((bank, GbcRom::offset(bank, script), standing)) });
        }
        out
    }

    fn sprite_sets(&mut self, maps: &Maps) -> BTreeMap<u8, Vec<(String, u8)>> {
        let (rom, d) = (self.rom, &self.rom.data);
        let mut out: BTreeMap<u8, Vec<(String, u8)>> = BTreeMap::new();
        for m in maps.values() {
            let bank = m.scripts_bank;
            let visit: Ctx = ("visit", CtxWhat::Map(m.key.clone()));
            let mut starts: Vec<(usize, Ctx, bool)> = Vec::new();
            if m.scripts != 0 && d[m.scripts] <= 15 {
                let n = d[m.scripts] as usize;
                starts.extend((0..n).map(|i| (GbcRom::offset(bank, rom.u16(m.scripts + 1 + 4 * i)), visit.clone(), false)));
                let o = m.scripts + 1 + 4 * n;
                starts.extend((0..(d[o] as usize).min(8)).map(|i| (GbcRom::offset(bank, rom.u16(o + 2 + 3 * i)), visit.clone(), true)));
            }
            let ev = self.events(m);
            let people = &ev.people;
            starts.extend(people.iter().filter(|p| p.kind == OBJECT_SCRIPT).map(|p| (p.script, ("talk", CtxWhat::Map(m.key.clone())), false)));
            starts.extend(people.iter().filter(|p| p.kind == OBJECT_TRAINER).map(|p| (GbcRom::offset(bank, rom.u16(p.script + 10)), ("beat", CtxWhat::Beat(d[p.script + 2], d[p.script + 3])), false)));
            starts.extend(ev.signs.iter().filter(|s| s.kind <= 4).map(|s| (s.script, visit.clone(), false)));
            starts.extend(ev.coords.iter().map(|c| (GbcRom::offset(bank, c.script), visit.clone(), false)));
            for (start, mut ctx, callback) in starts {
                let walked = self.walk(bank, start);
                if ctx.0 == "talk" {
                    ctx = match walked.iter().find(|f| f.kind == "trainer") {
                        Some(tr) => ("beat", CtxWhat::Beat(tr.group, tr.id as u8)),
                        None => visit.clone(),
                    };
                }
                for f in &walked {
                    if f.kind == "varsprite" {
                        let list = out.entry(f.var).or_default();
                        if !list.contains(&(m.key.clone(), f.sprite)) {
                            list.push((m.key.clone(), f.sprite));
                        }
                    } else if f.kind == "call" {
                        self.callers.entry(f.id as u16).or_default().push(ctx.clone());
                    } else if callback {
                        continue;
                    } else if f.kind == "clearevent" {
                        self.reveals.entry(f.flag).or_default().push(ctx.clone());
                    } else if f.kind == "appear" && 2 <= f.id && (f.id as usize) < people.len() + 2 {
                        self.reveals.entry(people[f.id as usize - 2].flag).or_default().push(ctx.clone());
                    }
                }
            }
        }
        out
    }

    fn phone_reveals(&mut self) {
        let (rom, d) = (self.rom, &self.rom.data);
        if !rom.has("SpecialPhoneCallList") {
            return;
        }
        let base = rom.at("SpecialPhoneCallList");
        for n in 1..=rom.int("SpecialPhoneCalls").unwrap_or(0) as usize {
            let mut o = rom.far(base + 6 * (n - 1) + 3);
            let bank = d[base + 6 * (n - 1) + 3];
            for _ in 0..16 {
                let op = rom.op(o).0;
                if op == READVAR && d[o + 1] == VAR_SPECIALPHONECALL {
                    o += 2;
                } else if op == IFEQUAL || op == IFNOTEQUAL {
                    if (d[o + 1] as usize == n) == (op == IFEQUAL) {
                        o = GbcRom::offset(bank, rom.u16(o + 2));
                    } else {
                        o += 4;
                    }
                } else {
                    break;
                }
            }
            for f in self.walk(bank, o) {
                if f.kind == "clearevent" {
                    let callers = self.callers.get(&(n as u16)).cloned().unwrap_or_default();
                    self.reveals.entry(f.flag).or_default().extend(callers);
                }
            }
        }
    }

    /// The phone calls that start a swarm: who calls, their map, the Pokémon and where.
    pub fn swarm_calls(&self) -> Vec<Value> {
        let (rom, d) = (self.rom, &self.rom.data);
        let fish = self.special_number("ActivateFishingSwarm");
        let mut out: Vec<Value> = Vec::new();
        let base = rom.at("PhoneContacts");
        for i in 0..rom.int("PhoneContactCount").unwrap() as usize {
            let o = base + PHONE_CONTACT_SIZE * i;
            let (caller, home) = ([d[o], d[o + 1]], format!("{}.{}", d[o + 2], d[o + 3]));
            for at in [o + 5, o + 9] {
                let (mut mon, mut value) = (0i64, 0u8);
                for f in self.walk(d[at], rom.far(at)) {
                    if f.kind == "monname" {
                        mon = f.species;
                    } else if f.kind == "setval" {
                        value = f.value;
                    } else if f.kind == "swarm" || (f.kind == "special" && Some(f.id as u16) == fish) {
                        let mut call = json!({"caller": caller, "home": home, "species": mon});
                        if f.kind == "swarm" {
                            call["map"] = json!(f.map);
                        } else {
                            call["fish"] = json!(value);
                        }
                        if !out.contains(&call) {
                            out.push(call);
                        }
                    }
                }
            }
        }
        out
    }

    fn context_text(&self, ctx: &Ctx) -> String {
        match &ctx.1 {
            CtxWhat::Beat(g, t) if ctx.0 == "beat" => format!("after you beat {}", (self.trainer_name)(*g, *t)),
            CtxWhat::Map(k) => match self.maps.get(k) {
                Some(m) if !m.name.is_empty() => format!("after you've been to {}", m.name),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }

    fn callback_items(&self, m: &MapInfo) -> BTreeMap<i64, Vec<i64>> {
        let mut out: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for start in self.callbacks(m) {
            let walked = self.walk(m.scripts_bank, start);
            let items: Vec<i64> = walked.iter().filter(|f| f.kind == "checkitem").map(|f| f.item).collect();
            for f in &walked {
                if !items.is_empty() && (f.kind == "appear" || f.kind == "hide") {
                    let list = out.entry(f.id).or_default();
                    for x in &items {
                        if !list.contains(x) {
                            list.push(*x);
                        }
                    }
                }
            }
        }
        out
    }

    fn add_story(&mut self, maps: &Maps) {
        let snorlax = self.special_number("SnorlaxAwake");
        let keys: Vec<String> = self.by_map.iter().map(|e| e.0.clone()).collect();
        for key in keys {
            let m = &maps[key.as_str()];
            let ev = self.events(m);
            let gated = self.callback_items(m);
            let n = self.by_map.iter().find(|e| e.0 == key).unwrap().1.len();
            for i in 0..n {
                let (script, kind) = {
                    let e = &self.by_map.iter().find(|e| e.0 == key).unwrap().1[i];
                    (e.script.clone(), e.v["kind"].as_str().unwrap().to_string())
                };
                let Some((bank, script, p)) = script else { continue };
                let k = p.as_ref().and_then(|p| ev.people.iter().position(|q| same_person(q, p)));
                let walked = self.walk(bank, script);
                let mut notes: Vec<String> = Vec::new();
                let mut items: Vec<i64> = walked.iter().filter(|f| f.kind == "checkitem").map(|f| f.item).collect();
                if let Some(k) = k {
                    items.extend(gated.get(&((k + 2) as i64)).cloned().unwrap_or_default());
                }
                let mut uniq: Vec<i64> = Vec::new();
                for it in items {
                    if !uniq.contains(&it) {
                        uniq.push(it);
                    }
                }
                for it in uniq {
                    let name = if (1..=255).contains(&it) { (self.item)(it) } else { format!("item {it}") };
                    notes.push(format!("Needs the {name}"));
                }
                if snorlax.is_some() && walked.iter().any(|f| f.kind == "special" && Some(f.id as u16) == snorlax) {
                    notes.push("Wakes up to the Poké Flute channel on the radio (Expansion Card)".into());
                }
                if let Some(tr) = walked.iter().find(|f| f.kind == "trainer") {
                    if kind != "wild" {
                        notes.push(format!("After you beat {}", (self.trainer_name)(tr.group, tr.id as u8)));
                    }
                }
                if let Some(p) = &p {
                    let gate_empty = k.map(|k| gated.get(&((k + 2) as i64)).is_none_or(|g| g.is_empty())).unwrap_or(true);
                    if p.flag != NO_FLAG && self.hidden.contains(&p.flag) && gate_empty {
                        let mut texts: Vec<String> = Vec::new();
                        for c in self.reveals.get(&p.flag).cloned().unwrap_or_default() {
                            let t = self.context_text(&c);
                            if !t.is_empty() && !texts.contains(&t) {
                                texts.push(t);
                            }
                        }
                        if !texts.is_empty() {
                            notes.push(format!("Appears {}", texts[..texts.len().min(2)].join(" or ")));
                        }
                    }
                }
                if !notes.is_empty() {
                    let e = &mut self.by_map.iter_mut().find(|e| e.0 == key).unwrap().1[i].v;
                    let mut all: Vec<String> = e.get("when").and_then(|w| w.as_str()).filter(|w| !w.is_empty()).map(|w| vec![w.to_string()]).unwrap_or_default();
                    all.extend(notes);
                    e["when"] = json!(all.join(" · "));
                }
            }
        }
    }
}

/// Python's dict equality of two people.
fn same_person(a: &Person, b: &Person) -> bool {
    a.var == b.var && a.sprite == b.sprite && a.x == b.x && a.y == b.y && a.movement == b.movement && a.radius == b.radius
        && a.hours == b.hours && a.palette == b.palette && a.kind == b.kind && a.sight == b.sight && a.script == b.script && a.flag == b.flag
}

/// The dogs that roam after the Burned Tower: who, their level, and the routes they move between.
pub fn read_roamers(rom: &GbcRom, maps: &Maps) -> Value {
    let d = &rom.data;
    let o = rom.at("InitRoamMons");
    let (mut who, mut level) = (Vec::new(), 40u8);
    for i in o..o + 64 {
        if d[i] == 0x3E && d[i + 2] == 0xEA {
            if d[i + 5] == 0xEA {
                level = d[i + 1];
                break;
            }
            who.push(d[i + 1]);
        }
    }
    let mut routes = Vec::new();
    let mut o = rom.at("RoamMaps");
    while d[o] != 0xFF && routes.len() < 64 {
        let key = format!("{}.{}", d[o], d[o + 1]);
        if maps.get(&key).is_some() {
            routes.push(key);
        }
        o += 4 + 2 * d[o + 2] as usize;
    }
    let who_map: serde_json::Map<String, Value> = who.iter().filter(|&&sp| (1..=251).contains(&sp)).map(|sp| (sp.to_string(), json!(""))).collect();
    json!({"routes": routes, "who": who_map, "level": level, "when": "after you meet them in the Burned Tower's basement"})
}
