//! What's on Gold, Silver and Crystal's maps: trainers (also those a script battles, the rival by
//! your starter, rematches), items on the ground and hidden, people and signs with what they say,
//! HM obstacles, swarms, and the people whose sprite or presence depends on the story or the day.
//! A port of backend/gbc/things.py, people.py, obstacles.py, the swarms of wild.py and the
//! assembly in web/gbc_game.py, in the same order.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Map, Value};

use super::events::{days_text, Events, Found};
use super::maps::{self, MapInfo, Maps, Person};
use super::rom::GbcRom;
use super::wild::{Grid, Wild, COLL_CUT_TREE, COLL_WATER, COLL_WATERFALL, COLL_WHIRLPOOL};
use crate::gb1::text::nice_name;

const STARTER_COUNTERS: [([i64; 3], i64); 3] = [([152, 153, 154], 155), ([155, 156, 157], 158), ([158, 159, 160], 152)];
const OBJ_ITEMBALL: u8 = 1;
const OBJ_TRAINER: u8 = 2;
const BG_ITEM: u8 = 7;
const FIRST_UNSET_SPRITE: u8 = 0xE0;
const SMASHABLE_ROCK: u8 = 0x18;
const STRENGTH_BOULDER: u8 = 0x19;
const NUM_TMS: usize = 50;
const CUT: usize = 1;
const STRENGTH: usize = 4;
const WHIRLPOOL: usize = 6;
const WATERFALL: usize = 7;
const ROCK_SMASH_TM: usize = 8;

fn facing(movement: u8) -> &'static str {
    match movement { 6 => "down", 7 => "up", 8 | 5 => "left", 9 => "right", _ => "down" }
}

fn looks(movement: u8) -> Vec<&'static str> {
    if movement == 3 || movement == 10 { vec!["down", "up", "left", "right"] } else { vec![facing(movement)] }
}

fn hm_badge(hm: usize) -> Option<u8> {
    match hm { 1 => Some(2), 2 => Some(5), 3 => Some(4), 4 => Some(3), 5 => Some(1), 6 => Some(7), 7 => Some(8), _ => None }
}

fn leader_class(badge: u8) -> u8 {
    [0, 1, 3, 2, 4, 7, 6, 5, 8][badge as usize]
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or(-1)
}

fn xy(v: &Value) -> (i64, i64) {
    (i(&v["x"]), i(&v["y"]))
}

/// Python's text_at for Gen 2 (gbc/text.py).
pub fn text_at(rom: &GbcRom, mut o: usize, limit: usize) -> String {
    let d = &rom.data;
    if d[o] == 0x00 {
        o += 1;
    }
    let mut out: Vec<String> = Vec::new();
    for &b in d.iter().skip(o).take(limit) {
        if matches!(b, 0x50 | 0x57 | 0x58) {
            break;
        }
        if (b == 0x4F || b == 0x55) && !out.is_empty() && out[out.len() - 1] == "-" && out.len() > 1
            && !out[out.len() - 2].is_empty() && out[out.len() - 2].chars().all(char::is_alphabetic) {
            out.pop();
            continue;
        }
        let t = match b {
            0x4F | 0x55 => "\n", 0x51 => "\n\n", 0x52 => "PLAYER", 0x53 => "RIVAL", 0x54 => "POKé", 0x56 => "……", 0x5B => "PC",
            0x5C => "TM", 0x5D => "TRAINER", 0x5E => "ROCKET", 0x5F => ".", 0x4A => "Pk Mn", 0x49 => "POKéMON",
            _ => super::rom::char_of(b),
        };
        out.push(t.to_string());
    }
    let s = out.concat().replace("\n\n", "\x00").replace('\n', " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('\x00', "\n")
}

/// A list of names, each ended by "@" (gbc/text.py: names_list).
pub fn names_list(rom: &GbcRom, at: usize, count: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut o = at;
    for _ in 0..count {
        let end = o + rom.data[o..].iter().position(|&b| b == 0x50).unwrap();
        out.push(rom.text(o, end - o + 1));
        o = end + 1;
    }
    out
}

pub struct Things {
    pub species_names: Vec<String>,
    pub item_names: Vec<String>, // by item number - 1
    pub class_names: Vec<String>,
    pub move_names: Vec<String>,
    pub events: HashMap<String, maps::Events>,
    pub tmhm_moves: Vec<u8>,
    pub trainers_by_map: Map<String, Value>,
    pub items_by_map: Map<String, Value>,
    pub npcs_by_map: Map<String, Value>,
    pub events_by_map: Map<String, Value>,
    pub roamers: Value,
    pub wild: Map<String, Value>,
}

impl Things {
    pub fn species(&self, sp: i64) -> String {
        if (1..=251).contains(&sp) { self.species_names[sp as usize - 1].clone() } else { format!("#{sp}") }
    }
    pub fn item(&self, it: i64) -> String {
        if (1..=self.item_names.len() as i64).contains(&it) { self.item_names[it as usize - 1].clone() } else { format!("Item {it}") }
    }
    fn item_or(&self, it: i64, or: &str) -> String {
        if (1..=self.item_names.len() as i64).contains(&it) { self.item_names[it as usize - 1].clone() } else { or.to_string() }
    }

    /// Trainer class `group`'s party number `tid`: its name and team; None where it isn't one.
    pub fn trainer_party(&self, rom: &GbcRom, group: i64, tid: i64) -> Option<(String, Vec<Value>)> {
        let d = &rom.data;
        let bank = rom.bank("TrainerGroups");
        let at = rom.at("TrainerGroups") as i64 + 2 * (group - 1);
        let mut o = GbcRom::offset(bank, rom.u16(at as usize));
        let find_end = |o: usize| d.get(o..)?.iter().position(|&b| b == 0x50).map(|p| o + p);
        for _ in 0..(tid - 1).max(0) {
            o = find_end(o)? + 1;
            let kind = *d.get(o)?;
            o += 1;
            let size = 2 + if kind & 2 != 0 { 1 } else { 0 } + if kind & 1 != 0 { 4 } else { 0 };
            while *d.get(o)? != 0xFF {
                o += size;
            }
            o += 1;
        }
        let name = rom.text(o, 12);
        o = find_end(o)? + 1;
        let kind = *d.get(o)?;
        o += 1;
        let mut party = Vec::new();
        while *d.get(o)? != 0xFF {
            let (level, sp) = (d[o], d[o + 1] as i64);
            let mut mon = json!({"species": sp, "name": self.species(sp), "level": level});
            let mut p = o + 2;
            if kind & 2 != 0 {
                mon["item"] = json!(self.item_or(d[p] as i64, ""));
                p += 1;
            }
            if kind & 1 != 0 {
                let moves: Vec<String> = d[p..p + 4].iter().filter(|&&m| m != 0).map(|&m| self.move_names.get(m as usize - 1).cloned()).collect::<Option<Vec<_>>>()?;
                mon["moves"] = json!(moves);
                p += 4;
            }
            party.push(mon);
            o = p;
        }
        Some((nice_name(&name), party))
    }

    /// "Falkner", "Black Belt Kiyo": the class, then the name unless it's the same.
    pub fn trainer_label(&self, rom: &GbcRom, group: u8, tid: u8) -> String {
        let cls = if group > 0 && (group as usize) <= self.class_names.len() { self.class_names[group as usize - 1].clone() } else { String::new() };
        match self.trainer_party(rom, group as i64, tid as i64) {
            None => if cls.is_empty() { "a trainer".into() } else { cls },
            Some((name, _)) => if name.to_lowercase() == cls.to_lowercase() { cls } else { format!("{cls} {name}").trim().to_string() },
        }
    }

    fn script_texts(rom: &GbcRom, m: &MapInfo, mut o: usize) -> Vec<String> {
        let d = &rom.data;
        for _ in 0..4 {
            let op = rom.op(o).0;
            if rom.crystal && d[o] == 0x52 {
                return vec![text_at(rom, rom.far(o + 1), 600)];
            }
            if op == 0x51 || op == 0x52 || op == 0x4C {
                return vec![text_at(rom, GbcRom::offset(m.scripts_bank, rom.u16(o + 1)), 600)];
            }
            if op == 0x47 || op == 0x6A {
                o += 1;
                continue;
            }
            break;
        }
        vec![]
    }

    fn people(&mut self, rom: &GbcRom, m: &MapInfo) {
        let d = &rom.data;
        let ev = &self.events[&m.key];
        let (mut trainers, mut items, mut npcs, mut signs) = (vec![], vec![], vec![], vec![]);
        for p in &ev.people {
            let (f, lk) = (facing(p.movement), looks(p.movement));
            if p.kind == OBJ_TRAINER {
                let o = p.script;
                let (group, tid) = (d[o + 2] as i64, d[o + 3] as i64);
                let Some((name, party)) = self.trainer_party(rom, group, tid) else { continue };
                let cls = if group > 0 && (group as usize) <= self.class_names.len() { self.class_names[group as usize - 1].clone() } else { String::new() };
                let seen = GbcRom::offset(m.scripts_bank, rom.u16(o + 4));
                let win = GbcRom::offset(m.scripts_bank, rom.u16(o + 6));
                let reach: Map<String, Value> = lk.iter().map(|x| (x.to_string(), json!(p.sight))).collect();
                trainers.push(json!({"trainerId": group * 256 + tid, "class": cls, "name": name, "pic": group, "double": false, "items": [],
                                     "party": party, "intro": text_at(rom, seen, 600), "defeat": text_at(rom, win, 600), "x": p.x, "y": p.y,
                                     "gfx": p.sprite, "facing": f, "looks": lk, "sight": p.sight, "reach": reach, "flag": rom.u16(o)}));
            } else if p.kind == OBJ_ITEMBALL {
                let (item, qty) = (d[p.script] as i64, d[p.script + 1]);
                items.push(json!({"item": item, "name": self.item(item), "qty": if qty == 0 { 1 } else { qty }, "hidden": false, "desc": "",
                                  "x": p.x, "y": p.y, "flag": p.flag}));
            } else if p.sprite < FIRST_UNSET_SPRITE {
                npcs.push(json!({"x": p.x, "y": p.y, "gfx": p.sprite, "facing": f, "texts": Self::script_texts(rom, m, p.script), "hidden": false}));
            }
        }
        for s in &ev.signs {
            if s.kind == BG_ITEM {
                let o = s.script;
                let (flag, item) = (rom.u16(o), d[o + 2] as i64);
                items.push(json!({"item": item, "name": self.item(item), "qty": 1, "hidden": true, "desc": "", "x": s.x, "y": s.y, "flag": flag}));
            } else if s.kind <= 4 {
                signs.push(json!({"x": s.x, "y": s.y, "texts": Self::script_texts(rom, m, s.script)}));
            }
        }
        if !trainers.is_empty() {
            self.trainers_by_map.insert(m.key.clone(), json!(trainers));
        }
        if !items.is_empty() {
            self.items_by_map.insert(m.key.clone(), json!(items));
        }
        if !npcs.is_empty() || !signs.is_empty() {
            self.npcs_by_map.insert(m.key.clone(), json!({"npcs": npcs, "signs": signs, "obstacles": []}));
        }
    }

    /// What each person and sign hands over, with the coins or money it costs: (map, is it a sign,
    /// where, items). Python doesn't read these.
    fn gifts(&self, maps: &Maps, ev: &Events) -> Vec<(String, bool, (i64, i64), Vec<Value>)> {
        let mut out = Vec::new();
        for m in maps.values() {
            let e = &self.events[&m.key];
            let people = e.people.iter().filter(|p| p.kind != OBJ_TRAINER && p.kind != OBJ_ITEMBALL).map(|p| (false, (p.x as i64, p.y as i64), p.script));
            let signs = e.signs.iter().filter(|s| s.kind != BG_ITEM && s.kind <= 4).map(|s| (true, (s.x as i64, s.y as i64), s.script));
            for (sign, at, script) in people.chain(signs) {
                let mut gives: Vec<Value> = Vec::new();
                for f in ev.walk(m.scripts_bank, script).iter().filter(|f| f.kind == "giveitem") {
                    let mut g = json!({"item": f.item, "name": self.item(f.item), "qty": f.value});
                    if let Some(c) = f.coins {
                        g["coins"] = json!(c);
                    } else if let Some(p) = f.price {
                        g["price"] = json!(p);
                    }
                    if !gives.iter().any(|x| x["item"] == g["item"]) {
                        gives.push(g);
                    }
                }
                if !gives.is_empty() {
                    out.push((m.key.clone(), sign, at, gives));
                }
            }
        }
        out
    }

    fn hand_out(&mut self, gifts: Vec<(String, bool, (i64, i64), Vec<Value>)>) {
        for (key, sign, at, gives) in gifts {
            let lists = [
                self.npcs_by_map.get_mut(&key).and_then(|v| v.get_mut(if sign { "signs" } else { "npcs" })),
                self.trainers_by_map.get_mut(&key).filter(|_| !sign), // a Gym Leader
            ];
            for one in lists.into_iter().flatten().filter_map(|l| l.as_array_mut()).flatten() {
                if xy(one) == at && one.get("gives").is_none() {
                    one["gives"] = json!(gives);
                }
            }
        }
    }

    // ----- obstacles.py -----
    fn item_named(&self, prefix: &str) -> usize {
        self.item_names.iter().position(|n| n.starts_with(prefix)).map(|k| k + 1).unwrap_or(0)
    }

    pub fn needs(&self, rom: &GbcRom, hm: usize, tm: usize) -> Map<String, Value> {
        let k = if hm != 0 { NUM_TMS + hm - 1 } else { tm - 1 };
        let mv = self.tmhm_moves[k];
        let mut out = Map::new();
        out.insert("hm".into(), json!(hm));
        out.insert("hmItem".into(), json!(self.item_named(&if hm != 0 { format!("HM{hm:02}") } else { format!("TM{tm:02}") })));
        out.insert("move".into(), json!(mv));
        out.insert("moveName".into(), json!(if mv > 0 && (mv as usize) <= self.move_names.len() { self.move_names[mv as usize - 1].clone() } else { String::new() }));
        if let Some(badge) = hm_badge(hm) {
            out.insert("badge".into(), json!(badge));
            out.insert("leader".into(), json!(self.trainer_party(rom, leader_class(badge) as i64, 1).map(|p| p.0).unwrap_or_default()));
        }
        out
    }

    fn with(base: Value, extra: &Map<String, Value>) -> Value {
        let mut v = base;
        for (k, x) in extra {
            v[k.as_str()] = x.clone();
        }
        v
    }

    fn tops(g: &Grid, value: u8) -> Vec<(i64, i64)> {
        let mask = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < g.w && (y as usize) < g.h && g.coll[y as usize * g.w + x as usize] == value;
        let mut seen = vec![false; g.w * g.h];
        let mut out = Vec::new();
        for y in 0..g.h as i64 {
            for x in 0..g.w as i64 {
                if !mask(x, y) || seen[y as usize * g.w + x as usize] {
                    continue;
                }
                out.push((x, y));
                let mut todo = vec![(y, x)];
                while let Some((cy, cx)) = todo.pop() {
                    if mask(cx, cy) && !seen[cy as usize * g.w + cx as usize] {
                        seen[cy as usize * g.w + cx as usize] = true;
                        todo.extend([(cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)]);
                    }
                }
            }
        }
        out
    }

    fn obstacles(&mut self, rom: &GbcRom, maps: &Maps, grids: &HashMap<String, Grid>) {
        let o = rom.at("TMHMMoves");
        self.tmhm_moves = rom.data[o..o + NUM_TMS + 7].to_vec();
        for m in maps.values() {
            let g = &grids[&m.key];
            let cut = self.needs(rom, CUT, 0);
            let mut found: Vec<Value> = Vec::new();
            for y in 0..g.h {
                for x in 0..g.w {
                    if g.coll[y * g.w + x] == COLL_CUT_TREE {
                        found.push(Self::with(json!({"x": x, "y": y, "name": "Small tree", "gfx": null, "hidden": false}), &cut));
                    }
                }
            }
            for (value, name, hm) in [(COLL_WHIRLPOOL, "Whirlpool", WHIRLPOOL), (COLL_WATERFALL, "Waterfall", WATERFALL)] {
                let n = self.needs(rom, hm, 0);
                for (x, y) in Self::tops(g, value) {
                    found.push(Self::with(json!({"x": x, "y": y, "name": name, "gfx": null, "hidden": false}), &n));
                }
            }
            let mut moving: HashMap<(i64, i64), u8> = HashMap::new();
            for p in &self.events[&m.key].people {
                moving.insert((p.x as i64, p.y as i64), p.movement);
            }
            let (strength, smash) = (self.needs(rom, STRENGTH, 0), self.needs(rom, 0, ROCK_SMASH_TM));
            if let Some(people) = self.npcs_by_map.get_mut(&m.key) {
                let kind = |n: &Value| moving.get(&xy(n)).copied();
                for n in people["npcs"].as_array().unwrap() {
                    if kind(n) == Some(STRENGTH_BOULDER) {
                        found.push(Self::with(json!({"x": n["x"], "y": n["y"], "name": "Boulder", "gfx": n["gfx"], "hidden": false}), &strength));
                    } else if kind(n) == Some(SMASHABLE_ROCK) {
                        found.push(Self::with(json!({"x": n["x"], "y": n["y"], "name": "Cracked rock", "gfx": n["gfx"], "hidden": false}), &smash));
                    }
                }
                people["npcs"].as_array_mut().unwrap().retain(|n| !matches!(kind(n), Some(STRENGTH_BOULDER) | Some(SMASHABLE_ROCK)));
            }
            if !found.is_empty() {
                let people = self.npcs_by_map.entry(m.key.clone()).or_insert_with(|| json!({"npcs": [], "signs": [], "obstacles": []}));
                people["obstacles"].as_array_mut().unwrap().extend(found);
            }
        }
    }

    // ----- swarms (wild.py: add_swarms) -----
    fn add_swarms(&mut self, rom: &GbcRom, maps: &Maps, calls: &[Value]) {
        let name_of = |sp: u8| if (1..=251).contains(&sp) { self.species_names[sp as usize - 1].clone() } else { format!("#{sp}") };
        let w = Wild { rom, maps, species: &name_of };
        let grass = w.swarm_grass();
        let water = w.swarm_water();
        let mut adds: Vec<(String, Vec<Value>)> = Vec::new();
        for call in calls {
            let home = maps.get(call["home"].as_str().unwrap());
            let c = call["caller"].as_array().unwrap();
            let mut caller = self.trainer_label(rom, i(&c[0]) as u8, i(&c[1]) as u8);
            if let Some(h) = home.filter(|h| !h.name.is_empty()) {
                caller = format!("{caller} ({})", h.name);
            }
            let sp = i(&call["species"]);
            let spn = if (1..=251).contains(&sp) { self.species_names[sp as usize - 1].clone() } else { String::new() };
            let note = format!("Only on a day {caller} phones to say {spn} are swarming here. Those calls come at random once you've registered the number.");
            let (tables, places): (Vec<Value>, Vec<String>) = if let Some(key) = call.get("map").and_then(|k| k.as_str()) {
                let mut t: Vec<Value> = grass.iter().find(|e| e.0 == key).map(|e| e.1.clone()).unwrap_or_default();
                for x in water.iter().find(|e| e.0 == key).map(|e| e.1.clone()).unwrap_or_default() {
                    let mut x = x;
                    x["label"] = json!("Surfing (swarm)");
                    t.push(x);
                }
                (t, vec![key.to_string()])
            } else {
                let fish = i(&call["fish"]);
                let (normal, swarm) = match fish { 1 => (11u8, 6u8), 2 => (12, 7), _ => continue };
                let t: Vec<Value> = w.fishing(swarm).into_iter().map(|mut t| {
                    let l = format!("{} (swarm)", t["label"].as_str().unwrap());
                    t["label"] = json!(l);
                    t
                }).collect();
                let places: Vec<String> = self.wild.iter().filter(|(key, e)| maps.get(key).is_some_and(|m| m.fish_group == normal)
                    && e["methods"].as_array().unwrap().iter().any(|t| t["method"] == "old_rod")).map(|(k, _)| k.clone()).collect();
                (t, places)
            };
            for key in places {
                if maps.get(&key).is_some() && !tables.is_empty() {
                    let extra: Vec<Value> = tables.iter().map(|t| {
                        let mut t = t.clone();
                        t["note"] = json!(note);
                        t["swarm"] = json!(true);
                        t
                    }).collect();
                    adds.push((key, extra));
                }
            }
            for (key, extra) in adds.drain(..) {
                let e = self.wild.entry(key).or_insert_with(|| json!({"methods": []}));
                e["methods"].as_array_mut().unwrap().extend(extra);
            }
        }
    }

    // ----- people.py: script trainers, variable sprites -----
    fn script_teams(&self, rom: &GbcRom, walked: &[Found]) -> Vec<Value> {
        let text = walked.iter().find(|f| f.kind == "text").map(|f| f.at);
        let win = walked.iter().find(|f| f.kind == "win").map(|f| f.at);
        let ok = |mon: &Value| (1..=251).contains(&i(&mon["species"])) && (1..=100).contains(&i(&mon["level"]));
        let mut teams: Vec<Value> = Vec::new();
        let mut seen: Vec<(u8, i64)> = Vec::new();
        for tr in walked.iter().filter(|f| f.kind == "trainer") {
            if seen.contains(&(tr.group, tr.id)) || !(tr.group > 0 && (tr.group as usize) <= self.class_names.len()) {
                continue;
            }
            seen.push((tr.group, tr.id));
            let Some((name, party)) = self.trainer_party(rom, tr.group as i64, tr.id) else { continue };
            if party.is_empty() || !party.iter().all(ok) {
                continue;
            }
            teams.push(json!({"trainerId": tr.group as i64 * 256 + tr.id, "class": self.class_names[tr.group as usize - 1],
                              "name": if name == "?" { "(your rival)".to_string() } else { name }, "pic": tr.group, "double": false, "items": [],
                              "party": party, "intro": text.map(|t| text_at(rom, t, 600)).unwrap_or_default(),
                              "defeat": win.map(|t| text_at(rom, t, 600)).unwrap_or_default()}));
        }
        teams.sort_by_key(|t| i(&t["trainerId"]));
        teams
    }

    fn team_labels(&self, teams: &[Value]) -> Vec<String> {
        let labels: Vec<Option<String>> = teams.iter().map(|t| {
            let mut mine = None;
            for mon in t["party"].as_array().unwrap() {
                for (fam, yours) in STARTER_COUNTERS {
                    if fam.contains(&i(&mon["species"])) {
                        mine = Some(self.species(yours));
                    }
                }
            }
            mine.map(|m| format!("If you chose {m}"))
        }).collect();
        let all: Vec<String> = labels.iter().flatten().cloned().collect();
        let mut uniq = all.clone();
        uniq.sort();
        uniq.dedup();
        if all.len() == labels.len() && uniq.len() == all.len() {
            return all;
        }
        (1..=teams.len()).map(|k| format!("Battle {k}")).collect()
    }

    fn add_script_trainers(&mut self, rom: &GbcRom, script_trainers: &[(String, Vec<(Person, Option<(bool, Option<[i32; 2]>)>, Vec<Found>)>)]) {
        for (key, found) in script_trainers {
            let mut spots: Vec<(i64, i64)> = Vec::new();
            let mut have: Vec<i64> = self.trainers_by_map.get(key).and_then(|v| v.as_array()).map(|l| l.iter().map(|t| i(&t["trainerId"])).collect()).unwrap_or_default();
            for (p, scripted, walked) in found {
                let teams: Vec<Value> = self.script_teams(rom, walked).into_iter().filter(|t| !have.contains(&i(&t["trainerId"]))).collect();
                if teams.is_empty() {
                    continue;
                }
                have.extend(teams.iter().map(|t| i(&t["trainerId"])));
                let pxy = (p.x as i64, p.y as i64);
                let list = self.trainers_by_map.entry(key.clone()).or_insert_with(|| json!([]));
                let same = list.as_array_mut().unwrap().iter_mut().find(|t| xy(t) == pxy && t["class"] == teams[0]["class"] && t.get("scripted").is_some_and(|s| s.as_bool() == Some(true)));
                if let Some(same) = same {
                    let first: Vec<Value> = match same.get("variants").and_then(|v| v.as_array()).filter(|v| !v.is_empty()) {
                        Some(v) => v.clone(),
                        None => {
                            let mut f = same.clone();
                            f.as_object_mut().unwrap().shift_remove("variants");
                            f["label"] = json!("Battle 1");
                            vec![f]
                        }
                    };
                    let n = first.len();
                    let mut all = first;
                    for (k, t) in teams.iter().enumerate() {
                        let mut t = t.clone();
                        t["label"] = json!(format!("Battle {}", n + k + 1));
                        all.push(t);
                    }
                    same["variants"] = json!(all);
                    continue;
                }
                let f = facing(p.movement);
                let mut entry = teams[0].clone();
                for (k, v) in [("x", json!(p.x)), ("y", json!(p.y)), ("gfx", json!(p.sprite)), ("facing", json!(f)), ("looks", json!([f])), ("sight", json!(0)), ("reach", json!({}))] {
                    entry[k] = v;
                }
                if let Some((true, tile)) = scripted {
                    if let Some(t) = tile {
                        entry["trigger"] = json!(t);
                    }
                    entry["scripted"] = json!(true);
                    let kept: Vec<Value> = self.trainers_by_map.get(key).and_then(|v| v.as_array()).cloned().unwrap_or_default().into_iter()
                        .filter(|t| t.get("scripted").is_some_and(|s| s.as_bool() == Some(true)) || xy(t) != pxy).collect();
                    self.trainers_by_map.insert(key.clone(), json!(kept));
                }
                if teams.len() > 1 {
                    let labels = self.team_labels(&teams);
                    entry["variants"] = json!(teams.iter().zip(labels).map(|(t, l)| { let mut t = t.clone(); t["label"] = json!(l); t }).collect::<Vec<_>>());
                }
                self.trainers_by_map.entry(key.clone()).or_insert_with(|| json!([])).as_array_mut().unwrap().push(entry);
                spots.push(pxy);
            }
            if let Some(people) = self.npcs_by_map.get_mut(key) {
                if !spots.is_empty() {
                    people["npcs"].as_array_mut().unwrap().retain(|n| !spots.contains(&xy(n)));
                }
            }
        }
    }

    fn pick_variable_sprites(&mut self, rom: &GbcRom, maps: &Maps, sets: &BTreeMap<u8, Vec<(String, u8)>>) {
        let d = &rom.data;
        let (start, hidden) = maps::new_game(rom);
        // trainer class -> sprites where they're fixed, in a Counter's most_common order
        let mut usual: HashMap<u8, Vec<(u8, usize)>> = HashMap::new();
        for m in maps.values() {
            for p in &self.events[&m.key].people {
                if p.kind == OBJ_TRAINER && p.var.is_none() {
                    let c = usual.entry(d[p.script + 2]).or_default();
                    match c.iter_mut().find(|e| e.0 == p.sprite) {
                        Some(e) => e.1 += 1,
                        None => c.push((p.sprite, 1)),
                    }
                }
            }
        }
        for m in maps.values() {
            let key = m.key.clone();
            let n = self.events[&key].people.len();
            for k in 0..n {
                let p = self.events[&key].people[k].clone();
                let Some(v) = p.var else { continue };
                let now = p.sprite;
                let mut options: Vec<Option<u8>> = sets.get(&v).map(|l| l.iter().map(|(_, s)| Some(*s)).collect()).unwrap_or_default();
                options.push(start.get(&v).copied());
                let elsewhere: Vec<u8> = sets.get(&v).map(|l| l.iter().filter(|(mk, _)| *mk != key).map(|(_, s)| *s).collect()).unwrap_or_default();
                let mut pick = now;
                if p.kind == OBJ_TRAINER {
                    let mut common = usual.get(&d[p.script + 2]).cloned().unwrap_or_default();
                    common.sort_by(|a, b| b.1.cmp(&a.1)); // stable: ties keep the order first seen
                    pick = common.iter().map(|e| e.0).find(|s| options.contains(&Some(*s))).unwrap_or(now);
                } else if hidden.contains(&p.flag) && !elsewhere.is_empty() {
                    pick = elsewhere[0];
                }
                if pick == now {
                    continue;
                }
                self.events.get_mut(&key).unwrap().people[k].sprite = pick;
                let spot = (p.x as i64, p.y as i64);
                let fix = |list: Option<&mut Value>| {
                    if let Some(arr) = list.and_then(|l| l.as_array_mut()) {
                        for e in arr {
                            if e.get("x").is_some() && xy(e) == spot && e.get("gfx").and_then(|g| g.as_i64()) == Some(now as i64) {
                                e["gfx"] = json!(pick);
                            }
                        }
                    }
                };
                fix(self.trainers_by_map.get_mut(&key));
                fix(self.npcs_by_map.get_mut(&key).and_then(|v| v.get_mut("npcs")));
                fix(self.events_by_map.get_mut(&key));
            }
        }
    }

    pub fn new(rom: &GbcRom, maps: &Maps, grids: &HashMap<String, Grid>, wild: Map<String, Value>, species_names: Vec<String>, var_sprites: &BTreeMap<u8, u8>) -> Self {
        let item_names: Vec<String> = names_list(rom, rom.at("ItemNames"), 255).iter().map(|n| nice_name(n)).collect();
        let class_names = names_list(rom, rom.at("TrainerClassNames"), rom.int("TrainerClasses").unwrap() as usize).iter().map(|n| nice_name(n)).collect();
        let move_names = names_list(rom, rom.at("MoveNames"), 251).iter().map(|n| crate::names::unjoin(&nice_name(n))).collect();
        let events = maps.values().map(|m| (m.key.clone(), maps::read_events(rom, m, var_sprites))).collect();
        let mut t = Things {
            species_names, item_names, class_names, move_names, events, tmhm_moves: vec![], trainers_by_map: Map::new(),
            items_by_map: Map::new(), npcs_by_map: Map::new(), events_by_map: Map::new(), roamers: Value::Null, wild,
        };
        for m in maps.values() {
            t.people(rom, m);
        }
        t.obstacles(rom, maps, grids);
        // GbcEvents, then the assembly in web/gbc_game.py
        let (sets, by_map, script_trainers, calls, weekdays, gifts) = {
            let species = |sp: i64| t.species(sp);
            let item = |it: i64| t.item(it);
            let label = |g: u8, n: u8| t.trainer_label(rom, g, n);
            let ev = Events::new(rom, maps, &species, &item, &label);
            let weekdays: Vec<(String, BTreeMap<u8, Vec<u8>>)> = maps.values().map(|m| (m.key.clone(), ev.weekdays(m))).collect();
            let by_map: Vec<(String, Vec<Value>)> = ev.by_map.iter().map(|(k, es)| (k.clone(), es.iter().map(|e| e.v.clone()).collect())).collect();
            (ev.sprite_sets.clone(), by_map, ev.script_trainers.clone(), ev.swarm_calls(), weekdays, t.gifts(maps, &ev))
        };
        t.events_by_map = by_map.into_iter().map(|(k, v)| (k, json!(v))).collect();
        t.roamers = super::events::read_roamers(rom, maps);
        t.add_swarms(rom, maps, &calls);
        t.add_script_trainers(rom, &script_trainers);
        t.pick_variable_sprites(rom, maps, &sets);
        t.hand_out(gifts);
        // people only there on some days: say when (gbc_game.py: _weekday_people)
        for (key, days) in &weekdays {
            if days.is_empty() || !t.npcs_by_map.contains_key(key) {
                continue;
            }
            let fresh = maps::read_events(rom, &maps[key.as_str()], var_sprites);
            let mut spots: Vec<((i64, i64), String)> = Vec::new();
            for (obj, ds) in days {
                let obj = *obj as usize;
                if 2 <= obj && obj < fresh.people.len() + 2 {
                    let p = &fresh.people[obj - 2];
                    let s = ((p.x as i64, p.y as i64), days_text(ds));
                    match spots.iter_mut().find(|e| e.0 == s.0) {
                        Some(e) => e.1 = s.1,
                        None => spots.push(s),
                    }
                }
            }
            for n in t.npcs_by_map[key]["npcs"].as_array_mut().unwrap() {
                if let Some(s) = spots.iter().find(|e| e.0 == xy(n)) {
                    n["when"] = json!(s.1);
                }
            }
        }
        // standing on water: you have to Surf there
        for (key, found) in t.events_by_map.iter_mut() {
            let g = &grids[key];
            for e in found.as_array_mut().unwrap() {
                let (x, y) = xy(e);
                let trigger = e.get("trigger").is_some_and(|v| v.as_bool() == Some(true));
                if !trigger && 0 <= y && (y as usize) < g.h && 0 <= x && (x as usize) < g.w && g.coll[y as usize * g.w + x as usize] == COLL_WATER {
                    let when = match e.get("when").and_then(|w| w.as_str()).filter(|w| !w.is_empty()) {
                        Some(w) => format!("Needs Surf · {w}"),
                        None => "Needs Surf".into(),
                    };
                    e["when"] = json!(when);
                }
            }
        }
        // drawn by the special-Pokémon layer, not twice
        let spots_by: Vec<(String, Vec<(i64, i64)>)> = t.events_by_map.iter().map(|(k, found)| (k.clone(), found.as_array().unwrap().iter()
            .filter(|e| !e.get("trigger").is_some_and(|v| v.as_bool() == Some(true))).map(xy).collect())).collect();
        for (key, spots) in spots_by {
            if let Some(people) = t.npcs_by_map.get_mut(&key) {
                people["npcs"].as_array_mut().unwrap().retain(|n| !spots.contains(&xy(n)));
            }
        }
        t
    }
}
