//! What's on Red, Blue and Yellow's maps: trainers with their parties, people and signs with what
//! they say, items on the ground and hidden, the Pokémon you're given or battle once, trades, Game
//! Corner prizes, fossils, HM obstacles and the save file's flags for each.
//!
//! A port of backend/gb1/things.py, people.py, scripts.py, obstacles.py and savedata.py, step for
//! step and in the same order, so every list comes out the same. The map scripts are machine
//! code: they're read by looking for the instruction patterns the Python reader looks for.

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Map, Value};

use super::maps::{palette_of, MapInfo, Maps};
use super::render::Renderer;
use super::rom::Gb1Rom;
use super::text::{chars, names, nice_name, text_at};
use super::wild;

const OPP_ID_OFFSET: u8 = 200;
const WALK: u8 = 0xFE;
const TM01: u8 = 0xC9;
const HM01: u8 = 0xC4;
const SPRITE_BLUE: u8 = 2;
const SPRITE_OAK: u8 = 3;
const STARTER_COUNTERS: [([u8; 3], u8); 3] = [([7, 8, 9], 4), ([1, 2, 3], 7), ([4, 5, 6], 1)];
const EEVEELUTIONS: [u8; 3] = [134, 135, 136];
const GIVE_ITEM_SIZE: u16 = 0x1A;
const AIDE_WANTS: u8 = 0xDB; // $FFDB: how many kinds Oak's aide asks for; the next byte: what you get
const TX_ASM: u8 = 0x08;
const TRADE_SIZE: usize = 3 + 11;
const TX_SCRIPT_PRIZE_VENDOR: u8 = 0xF7;
// obstacles
const CUT_TREE_TILES: [(u8, u8); 2] = [(0, 0x3D), (7, 0x50)];
const BOULDER_MOVEMENT_BYTE_2: u8 = 0x10;
const CUT: usize = 1;
const STRENGTH: usize = 4;
const HM_BADGE: [u8; 6] = [0, 2, 3, 5, 4, 1];
const LEADER_CLASS: [u8; 9] = [0, 0x22, 0x23, 0x24, 0x25, 0x26, 0x28, 0x27, 0x1D];
const TOGGLE_STATE_SIZE: usize = 3;

pub struct Things {
    pub dex_of: [u8; 191],
    pub species_names: HashMap<u8, String>,
    pub item_names: Vec<(u8, String)>, // in the Python dict's order
    pub move_names: Vec<String>,
    pub hm_moves: Vec<u8>,
    pub class_names: Vec<String>,
    regions: HashMap<u8, (usize, usize)>,
    rival_value: Vec<((u8, u8), u8)>,
    sprite_maps: HashMap<u8, BTreeSet<u8>>,
    pub trainers_by_map: Map<String, Value>,
    pub items_by_map: Map<String, Value>,
    pub npcs_by_map: Map<String, Value>,
    pub events_by_map: Map<String, Value>,
    pub ball_sprite: Option<u8>,
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or(-1)
}

impl Things {
    pub fn new(rom: &Gb1Rom, maps: &Maps, drawing: &Renderer, dex_of: [u8; 191], species_names: HashMap<u8, String>) -> Self {
        let d = &rom.data;
        let mut item_names: Vec<(u8, String)> = names(rom, rom.at("ItemNames"), 97).iter().enumerate().map(|(k, n)| ((k + 1) as u8, nice_name(n))).collect();
        let move_names: Vec<String> = names(rom, rom.at("MoveNames"), 165).iter().map(|n| crate::names::unjoin(&nice_name(n))).collect();
        let tms = &d[rom.at("TechnicalMachines")..rom.at("TechnicalMachines") + 55];
        let hm_moves = tms[50..55].to_vec();
        let mv = |k: usize| if 1 <= tms[k] as usize && tms[k] as usize <= move_names.len() { format!(" {}", move_names[tms[k] as usize - 1]) } else { String::new() };
        for k in 0..5 {
            item_names.push((HM01 + k as u8, format!("HM{:02}{}", k + 1, mv(50 + k))));
        }
        for k in 0..50 {
            item_names.push((TM01 + k as u8, format!("TM{:02}{}", k + 1, mv(k))));
        }
        let class_names = names(rom, rom.at("TrainerNames"), 47).iter().map(|n| nice_name(n).trim_end_matches(['1', '2', '3']).to_string()).collect();
        let mut sprite_maps: HashMap<u8, BTreeSet<u8>> = HashMap::new();
        for m in maps.values() {
            for p in &m.people {
                sprite_maps.entry(p.sprite).or_default().insert(m.id);
            }
        }
        let mut t = Things {
            dex_of, species_names, item_names, move_names, hm_moves, class_names, regions: HashMap::new(), rival_value: vec![],
            sprite_maps, trainers_by_map: Map::new(), items_by_map: Map::new(), npcs_by_map: Map::new(),
            events_by_map: Map::new(), ball_sprite: None,
        };
        let balls: Vec<u8> = maps.values().flat_map(|m| m.people.iter().filter(|p| p.kind == "item").map(|p| p.sprite)).collect();
        // max(set(balls), key=balls.count): the commonest (ties: Python's set order, here the lowest)
        t.ball_sprite = balls.iter().copied().collect::<BTreeSet<u8>>().into_iter().max_by_key(|s| (balls.iter().filter(|b| *b == s).count(), std::cmp::Reverse(*s)));
        t.regions = t.code_regions(maps);
        let cx = Cx { rom, maps, drawing };
        for m in maps.values() {
            t.people(&cx, m);
        }
        t.hidden_items(&cx);
        for m in maps.values() {
            t.scripts(&cx, m);
        }
        t.far_gifts(&cx);
        for m in maps.values() {
            t.extras(&cx, m);
        }
        for m in maps.values() {
            t.gifts(&cx, m);
        }
        t.far_items(&cx);
        t.label_by_evolution(&cx);
        t.obstacles(&cx);
        t.save_flags(&cx);
        t
    }

    pub fn item_name(&self, item: u8) -> String {
        self.item_names.iter().rev().find(|(k, _)| *k == item).map(|(_, n)| n.clone()).unwrap_or_else(|| format!("Item {item}"))
    }

    fn species_name(&self, sp: u8) -> String {
        self.species_names.get(&sp).cloned().unwrap_or_default()
    }

    fn dex(&self, internal: u8) -> u8 {
        *self.dex_of.get(internal as usize).unwrap_or(&0)
    }

    // ----- people.py -----
    fn texts(rom: &Gb1Rom, m: &MapInfo) -> Vec<usize> {
        let n = m.people.iter().map(|p| p.text).chain(m.signs.iter().map(|s| s.text)).max().unwrap_or(0).max(0) as usize;
        (0..n).map(|k| rom.ptr(m.bank, m.texts + 2 * k)).collect()
    }

    fn text_of(rom: &Gb1Rom, m: &MapInfo, text_id: u8) -> Vec<String> {
        let d = &rom.data;
        let texts = Self::texts(rom, m);
        if !(1..=texts.len()).contains(&(text_id as usize)) {
            return vec![];
        }
        let o = texts[text_id as usize - 1];
        if d[o] == 0x00 || d[o] == 0x17 {
            let t = text_at(rom, o, 0, None);
            return if t.is_empty() { vec![] } else { vec![t] };
        }
        if d[o] == 0x08 {
            for k in o + 1..o + 24 {
                if d[k] == 0x21 {
                    let at = Gb1Rom::offset(m.bank, rom.u16(k + 1));
                    if d[at] == 0x00 || d[at] == 0x17 {
                        let t = text_at(rom, at, 0, None);
                        if !t.is_empty() {
                            return vec![t];
                        }
                    }
                }
            }
        }
        vec![]
    }

    fn trainer_header(rom: &Gb1Rom, m: &MapInfo, text_id: u8) -> Option<usize> {
        let d = &rom.data;
        let texts = Self::texts(rom, m);
        if !(1..=texts.len()).contains(&(text_id as usize)) {
            return None;
        }
        let o = texts[text_id as usize - 1];
        (d[o] == 0x08 && d[o + 1] == 0x21 && d[o + 4] == 0xCD && rom.u16(o + 5) == rom.addr("TalkToTrainer")).then(|| Gb1Rom::offset(m.bank, rom.u16(o + 2)))
    }

    pub fn party(&self, rom: &Gb1Rom, cls: u8, n: u8) -> Vec<Value> {
        let d = &rom.data;
        // Python's arithmetic: class 0 reads the pointer just before the table
        let mut o = rom.ptr(rom.bank("TrainerDataPointers"), (rom.at("TrainerDataPointers") as i64 + 2 * (cls as i64 - 1)) as usize);
        for _ in 1..n {
            while d[o] != 0 {
                o += 1;
            }
            o += 1;
        }
        let mut out = Vec::new();
        if d[o] == 0xFF {
            o += 1;
            while d[o] != 0 {
                out.push((d[o], d[o + 1]));
                o += 2;
            }
        } else {
            let level = d[o];
            o += 1;
            while d[o] != 0 {
                out.push((level, d[o]));
                o += 1;
            }
        }
        out.iter()
            .map(|&(lv, sp)| {
                let dex = self.dex(sp);
                json!({"species": dex, "name": self.species_names.get(&dex).cloned().unwrap_or_else(|| "?".into()), "level": lv})
            })
            .collect()
    }

    fn money(rom: &Gb1Rom, cls: u8) -> i64 {
        let o = (rom.at("TrainerPicAndMoneyPointers") as i64 + 5 * (cls as i64 - 1) + 2) as usize;
        format!("{:02x}{:02x}{:02x}", rom.data[o], rom.data[o + 1], rom.data[o + 2]).parse().unwrap_or(0)
    }

    fn trainer(&self, rom: &Gb1Rom, cls: u8, n: u8) -> Value {
        let name = if cls > 0 && (cls as usize) <= self.class_names.len() { self.class_names[cls as usize - 1].clone() } else { String::new() };
        let party = self.party(rom, cls, n);
        let last = party.last().map(|p| i(&p["level"])).unwrap_or(0);
        json!({"trainerId": cls as i64 * 256 + n as i64, "class": name, "name": if name.contains("Rival") { "(your rival)" } else { "" },
               "pic": cls, "double": false, "items": [], "party": party, "money": Self::money(rom, cls) * last, "intro": "", "defeat": ""})
    }

    fn gfx(cx: &Cx, m: &MapInfo, sprite: u8) -> i64 {
        let outside = cx.drawing.outside.get(&m.id).and_then(|o| cx.maps.get(o));
        sprite as i64 | (palette_of(m, outside) as i64) << 8
    }

    fn looks(p: &super::maps::Person) -> (&'static str, Vec<&'static str>) {
        if p.movement == WALK {
            let looks: Vec<&str> = match p.facing {
                0 => vec!["down", "up", "left", "right"],
                1 => vec!["down", "up"],
                2 => vec!["left", "right"],
                _ => vec!["down"],
            };
            return (looks[0], looks);
        }
        let f = match p.facing {
            0xD0 => "down",
            0xD1 => "up",
            0xD2 => "left",
            0xD3 => "right",
            _ => "down",
        };
        (f, vec![f])
    }

    fn people(&mut self, cx: &Cx, m: &MapInfo) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let (mut trainers, mut items, mut npcs, mut events) = (vec![], vec![], vec![], vec![]);
        for (k, p) in m.people.iter().enumerate() {
            let (facing, looks) = Self::looks(p);
            if p.kind == "trainer" && p.trainer_class < OPP_ID_OFFSET {
                let sp = self.dex(p.trainer_class);
                if sp != 0 {
                    events.push(json!({"kind": "wild", "mons": [{"species": sp, "name": self.species_name(sp), "level": p.trainer_id}],
                                       "x": p.x, "y": p.y, "gfx": Self::gfx(cx, m, p.sprite), "facing": facing, "obj": k}));
                }
                continue;
            }
            if p.kind == "trainer" {
                let mut t = self.trainer(rom, p.trainer_class - OPP_ID_OFFSET, p.trainer_id);
                let mut sight = 0;
                if let Some(h) = Self::trainer_header(rom, m, p.text) {
                    sight = d[h + 1] >> 4;
                    t["flag"] = json!(Self::trainer_flag(rom, h));
                    t["intro"] = json!(text_at(rom, Gb1Rom::offset(m.bank, rom.u16(h + 4)), 0, None));
                    t["defeat"] = json!(text_at(rom, Gb1Rom::offset(m.bank, rom.u16(h + 8)), 0, None));
                    t["after"] = json!(text_at(rom, Gb1Rom::offset(m.bank, rom.u16(h + 6)), 0, None));
                } else {
                    let said = Self::text_of(rom, m, p.text);
                    t["intro"] = json!(said.first().cloned().unwrap_or_default());
                }
                let reach: Map<String, Value> = looks.iter().map(|f| (f.to_string(), json!(sight))).collect();
                for (key, v) in [("x", json!(p.x)), ("y", json!(p.y)), ("gfx", json!(Self::gfx(cx, m, p.sprite))), ("facing", json!(facing)),
                                 ("looks", json!(looks)), ("sight", json!(sight)), ("reach", Value::Object(reach)), ("obj", json!(k))] {
                    t[key] = v;
                }
                trainers.push(t);
            } else if p.kind == "item" {
                items.push(json!({"item": p.item, "name": self.item_name(p.item), "qty": 1, "hidden": false, "desc": "", "x": p.x, "y": p.y, "flag": null}));
            } else {
                npcs.push(json!({"x": p.x, "y": p.y, "gfx": Self::gfx(cx, m, p.sprite), "facing": facing, "texts": Self::text_of(rom, m, p.text), "hidden": false, "obj": k}));
            }
        }
        let signs: Vec<Value> = m.signs.iter().map(|s| json!({"x": s.x, "y": s.y, "texts": Self::text_of(rom, m, s.text)})).collect();
        if !trainers.is_empty() {
            self.trainers_by_map.insert(m.key(), json!(trainers));
        }
        if !items.is_empty() {
            self.items_by_map.insert(m.key(), json!(items));
        }
        if !npcs.is_empty() || !signs.is_empty() {
            self.npcs_by_map.insert(m.key(), json!({"npcs": npcs, "signs": signs, "obstacles": []}));
        }
        if !events.is_empty() {
            self.events_by_map.insert(m.key(), json!(events));
        }
    }

    fn hidden_items(&mut self, cx: &Cx) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let bank = rom.bank("HiddenEventMaps");
        let mut o = rom.at("HiddenEventMaps");
        let mut lists = Vec::new();
        if rom.int("HiddenEventMapsWithPointers") != 0 {
            while d[o] != 0xFF {
                lists.push((d[o], rom.ptr(bank, o + 1)));
                o += 3;
            }
        } else {
            let mut ids = Vec::new();
            while d[o] != 0xFF {
                ids.push(d[o]);
                o += 1;
            }
            lists = ids.iter().enumerate().map(|(k, &id)| (id, rom.ptr(bank, o + 1 + 2 * k))).collect();
        }
        let (item_fn, coin_fn) = (rom.layout.addr("HiddenItems").unwrap(), rom.layout.addr("HiddenCoins").unwrap());
        let coin = self.item_names.iter().find(|(_, n)| n == "Coin").map(|(k, _)| *k);
        for (map_id, mut e) in lists {
            let Some(m) = cx.maps.get(&map_id) else { continue };
            while d[e] != 0xFF {
                let (y, x, arg, fb, fa) = (d[e], d[e + 1], d[e + 2], d[e + 3], rom.u16(e + 4));
                let entry = if (fb, fa) == item_fn {
                    Some(json!({"item": arg, "name": self.item_name(arg), "qty": 1, "hidden": true, "desc": "", "x": x, "y": y, "flag": null}))
                } else if (fb, fa) == coin_fn {
                    coin.map(|c| json!({"item": c, "name": "Coins", "qty": arg as i64 - c as i64, "hidden": true, "desc": "", "x": x, "y": y, "flag": null}))
                } else {
                    None
                };
                if let Some(entry) = entry {
                    self.items_by_map.entry(m.key()).or_insert_with(|| json!([])).as_array_mut().unwrap().push(entry);
                }
                e += 6;
            }
        }
    }

    // ----- scripts.py -----
    fn code_regions(&self, maps: &Maps) -> HashMap<u8, (usize, usize)> {
        let mut starts: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        for m in maps.values() {
            for o in [m.script, m.texts, m.header, m.objects] {
                starts.entry(o / 0x4000).or_default().insert(o);
            }
        }
        maps.values()
            .map(|m| {
                let own = [m.script, m.texts];
                let (lo, hi) = (own[0].min(own[1]), own[0].max(own[1]));
                let end = starts[&(lo / 0x4000)].iter().copied().filter(|s| *s > hi && !own.contains(s)).min().unwrap_or(hi + 0x800);
                (m.id, (lo, end.min(hi + 0x1000).min((lo / 0x4000 + 1) * 0x4000)))
            })
            .collect()
    }

    fn scripts(&mut self, cx: &Cx, m: &MapInfo) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let (lo, hi) = self.regions[&m.id];
        let opp = rom.addr("wCurOpponent");
        let mut battles: Vec<(u8, Vec<u8>)> = Vec::new();
        for k in lo..hi.saturating_sub(5) {
            if d[k] == 0x3E && d[k + 2] == 0xEA && rom.u16(k + 3) == opp {
                let v = d[k + 1];
                if v >= OPP_ID_OFFSET {
                    let parties = self.party_numbers(cx, m, k + 5, v - OPP_ID_OFFSET);
                    if !parties.is_empty() {
                        battles.push((v - OPP_ID_OFFSET, parties));
                    }
                } else {
                    self.script_mon(cx, m, k, v, lo, hi);
                }
            } else if d[k] == 0x01 && d[k + 3] == 0xCD && rom.u16(k + 4) == rom.addr("GivePokemon") {
                let (sp, level) = (self.dex(d[k + 2]), d[k + 1]);
                if sp != 0 && (1..=100).contains(&level) {
                    let mons = json!([{"species": sp, "name": self.species_name(sp), "level": level}]);
                    self.attach(cx, m, k, json!({"kind": "gift", "mons": mons}));
                }
            }
        }
        if !battles.is_empty() {
            self.script_battles(cx, m, battles);
        }
    }

    fn far_gifts(&mut self, cx: &Cx) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let give = rom.addr("GivePokemon");
        let inside: Vec<(usize, usize)> = self.regions.values().copied().collect();
        for k in 0x4000..d.len().saturating_sub(6) {
            if !(d[k] == 0x01 && d[k + 3] == 0xCD && rom.u16(k + 4) == give) {
                continue;
            }
            if inside.iter().any(|&(lo, hi)| lo <= k && k < hi) {
                continue;
            }
            let (sp, level) = (self.dex(d[k + 2]), d[k + 1]);
            if sp == 0 || !(1..=100).contains(&level) {
                continue;
            }
            let (bank, addr) = ((k / 0x4000) as u8, (0x4000 + k % 0x4000) as i64);
            let target = |j: usize| -> Option<i64> {
                if d[j] == 0x06 && d[j + 1] == bank && d[j + 2] == 0x21 {
                    Some(rom.u16(j + 3) as i64)
                } else if d[j] == 0x21 && d[j + 3] == 0x06 && d[j + 4] == bank {
                    Some(rom.u16(j + 1) as i64)
                } else {
                    None
                }
            };
            let mut best: Option<(i64, u8, usize)> = None; // min by distance; first one on ties
            for m in cx.maps.values() {
                let (lo, hi) = self.regions[&m.id];
                for j in lo..hi {
                    if let Some(t) = target(j) {
                        let dist = addr - t;
                        if (0..0x100).contains(&dist) && best.is_none_or(|b| dist < b.0) {
                            best = Some((dist, m.id, j));
                        }
                    }
                }
            }
            if let Some((_, mid, j)) = best {
                let mons = json!([{"species": sp, "name": self.species_name(sp), "level": level}]);
                self.attach(cx, &cx.maps[&mid], j, json!({"kind": "gift", "mons": mons}));
            }
        }
    }

    fn all_texts(&self, rom: &Gb1Rom, m: &MapInfo) -> Vec<usize> {
        let (lo, hi) = self.regions[&m.id];
        let mut out = Self::texts(rom, m);
        for k in out.len()..64 {
            let o = rom.ptr(m.bank, m.texts + 2 * k);
            if !(lo <= o && o < hi) {
                break;
            }
            out.push(o);
        }
        out
    }

    fn person_at(&self, rom: &Gb1Rom, m: &MapInfo, at: usize) -> Option<usize> {
        let texts = self.all_texts(rom, m);
        let best = texts.iter().copied().filter(|&o| o <= at).max()?;
        if at - best > 0x200 {
            return None;
        }
        let ids: Vec<u8> = texts.iter().enumerate().filter(|(_, &o)| o == best).map(|(k, _)| (k + 1) as u8).collect();
        m.people.iter().position(|p| ids.contains(&p.text) && p.kind == "person")
    }

    fn mon(&self, internal: u8, level: u8, more: &[(&str, Value)]) -> Option<Value> {
        let sp = self.dex(internal);
        if sp == 0 || !(1..=100).contains(&level) {
            return None;
        }
        let mut v = json!({"species": sp, "name": self.species_name(sp), "level": level});
        for (k, x) in more {
            v[*k] = x.clone();
        }
        Some(v)
    }

    fn npc_mut<'a>(npcs_by_map: &'a mut Map<String, Value>, m: &MapInfo, k: usize) -> Option<&'a mut Value> {
        npcs_by_map.get_mut(&m.key())?.get_mut("npcs")?.as_array_mut()?.iter_mut().find(|n| i(&n["obj"]) == k as i64)
    }

    fn extras(&mut self, cx: &Cx, m: &MapInfo) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let (lo, hi) = self.regions[&m.id];
        let a = |n: &str| rom.addr(n);
        let gives_at = |k: usize| d[k] == 0xCD && rom.u16(k + 1) == a("GivePokemon");
        let mut balls: Vec<(usize, Value)> = Vec::new();
        for k in lo..hi.saturating_sub(8) {
            if d[k] == 0x3E && d[k + 2] == 0xEA && rom.u16(k + 3) == a("wWhichTrade") && self.predef_next(rom, k + 5) {
                self.trade(cx, m, k, d[k + 1]);
            } else if d[k] == 0xAF && d[k + 1] == 0xEA && rom.u16(k + 2) == a("wWhichTrade") && self.predef_next(rom, k + 4) {
                self.trade(cx, m, k, 0);
            } else if d[k] == 0xFA && rom.u16(k + 1) == a("wFossilMon") && d[k + 3] == 0x47 && d[k + 4] == 0x0E && gives_at(k + 6) {
                self.fossils(cx, m, k, d[k + 5]);
            } else if d[k] == 0x3E && d[k + 2] == 0xCD && rom.u16(k + 3) == a("DisplayPokedex") {
                for j in k + 5..(hi - 8).min(k + 48) {
                    if d[j] == 0xFA && rom.u16(j + 1) == a("wCurPartySpecies") && d[j + 3] == 0x47 && d[j + 4] == 0x0E && gives_at(j + 6) {
                        if let (Some(who), Some(mon)) = (self.person_at(rom, m, k), self.mon(d[k + 1], d[j + 5], &[])) {
                            balls.push((who, mon));
                        }
                        break;
                    }
                }
            } else if d[k] == 0x3E && d[k + 2] == 0x06 && 1 <= d[k + 3] as usize && d[k + 3] as usize <= m.people.len() {
                let who = self.person_at(rom, m, k);
                if who == Some(d[k + 3] as usize - 1) {
                    if let Some(level) = self.party_level(rom, lo, hi) {
                        if let Some(mon) = self.mon(d[k + 1], level, &[]) {
                            balls.push((who.unwrap(), mon));
                        }
                    }
                }
            }
        }
        self.party_gifts(cx, m, lo, hi);
        let n = balls.len();
        for (who, mon) in balls {
            let mut e = json!({"kind": "gift", "mons": [mon]});
            if n > 1 {
                let word = if n <= 3 { ["two", "three"][n - 2].to_string() } else { n.to_string() };
                e["when"] = json!(format!("Pick one of the {word}"));
            }
            self.put_event(cx, m, who, e);
        }
        self.prizes(cx, m);
    }

    /// The items people and Gym Leaders hand over: `lb bc, item, count` and `call GiveItem`, and
    /// Oak's aides, who want to see enough kinds of Pokémon first. Python doesn't read these.
    fn gifts(&mut self, cx: &Cx, m: &MapInfo) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let give = rom.addr("GivePokemon") - GIVE_ITEM_SIZE; // GiveItem stands right before it
        let (lo, hi) = self.regions[&m.id];
        for k in lo..hi.saturating_sub(8) {
            let (item, qty, kinds) = if d[k] == 0x01 && d[k + 3] == 0xCD && rom.u16(k + 4) == give {
                (d[k + 2], d[k + 1].max(1), None)
            } else if d[k] == 0x3E && d[k + 2..k + 5] == [0xE0, AIDE_WANTS, 0x3E] && d[k + 6..k + 8] == [0xE0, AIDE_WANTS + 1] {
                (d[k + 5], 1, Some(d[k + 1]))
            } else {
                continue;
            };
            self.hand_over(cx, m, k, item, qty, kinds);
        }
    }

    /// Yellow keeps some of this code in other banks: the text there is jumped to with
    /// `ld hl, routine` and `ld b, bank`, and the person is the one whose text does.
    fn far_items(&mut self, cx: &Cx) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let give = rom.addr("GivePokemon") - GIVE_ITEM_SIZE;
        let inside: Vec<(usize, usize)> = self.regions.values().copied().collect();
        for k in 0x4000..d.len() - 8 {
            if !(d[k] == 0x01 && d[k + 3] == 0xCD && rom.u16(k + 4) == give) || inside.iter().any(|&(lo, hi)| lo <= k && k < hi) {
                continue;
            }
            let (bank, addr) = ((k / 0x4000) as u8, (0x4000 + k % 0x4000) as i64);
            let mut best: Option<(i64, u8, usize)> = None; // the nearest routine before it that a map calls
            for m in cx.maps.values() {
                let (lo, hi) = self.regions[&m.id];
                for j in lo..hi {
                    let to = if d[j] == 0x06 && d[j + 1] == bank && d[j + 2] == 0x21 {
                        rom.u16(j + 3)
                    } else if d[j] == 0x21 && d[j + 3] == 0x06 && d[j + 4] == bank {
                        rom.u16(j + 1)
                    } else {
                        continue;
                    };
                    let dist = addr - to as i64;
                    if (0..0x100).contains(&dist) && best.is_none_or(|b| dist < b.0) {
                        best = Some((dist, m.id, j));
                    }
                }
            }
            if let Some((_, mid, j)) = best {
                self.hand_over(cx, &cx.maps[&mid], j, d[k + 2], d[k + 1].max(1), None);
            }
        }
    }

    /// The person whose text is running at `at` gives you this.
    fn hand_over(&mut self, cx: &Cx, m: &MapInfo, at: usize, item: u8, qty: u8, kinds: Option<u8>) {
        let Some(text) = self.text_running(cx.rom, m, at).filter(|_| item != 0) else { return };
        let Some(who) = m.people.iter().position(|p| p.text == text) else { return };
        let gift = json!({"item": item, "name": self.item_name(item), "qty": qty});
        let key = m.key();
        let one = self.npcs_by_map.get_mut(&key).and_then(|v| v["npcs"].as_array_mut()).into_iter().flatten()
            .chain(self.trainers_by_map.get_mut(&key).and_then(|v| v.as_array_mut()).into_iter().flatten())
            .find(|n| n.get("obj").is_some_and(|o| i(o) == who as i64));
        let Some(one) = one else { return };
        if let Some(n) = kinds {
            one["when"] = json!(format!("Gives it once you've caught {n} kinds of Pokémon"));
        }
        match one.get_mut("gives").and_then(|g| g.as_array_mut()) {
            Some(g) => if !g.iter().any(|x| x["item"] == item) { g.push(gift) },
            None => one["gives"] = json!([gift]),
        }
    }

    /// Which text's code is running at `at`: the text it stands in, or the one that calls the
    /// routine it stands in (a Gym Leader's badge and TM).
    fn text_running(&self, rom: &Gb1Rom, m: &MapInfo, at: usize) -> Option<u8> {
        let d = &rom.data;
        let texts = self.all_texts(rom, m);
        let mut best: Option<(usize, u8)> = None; // where the routine starts, and its text
        let mut nearer = |start: usize, n: usize| {
            if start <= at && at - start < 0x200 && best.is_none_or(|b| start > b.0) {
                best = Some((start, (n + 1) as u8));
            }
        };
        for (n, &o) in texts.iter().enumerate() {
            nearer(o, n);
            if d[o] != TX_ASM {
                continue;
            }
            let end = texts.iter().copied().filter(|&x| x > o).min().unwrap_or(o + 0x100).min(o + 0x100);
            for j in o..end {
                if [0xCD, 0xCC, 0xC4, 0xC3].contains(&d[j]) && (0x4000..0x8000).contains(&rom.u16(j + 1)) {
                    nearer(Gb1Rom::offset(m.bank, rom.u16(j + 1)), n);
                }
            }
        }
        best.map(|b| b.1)
    }

    fn party_gifts(&mut self, cx: &Cx, m: &MapInfo, lo: usize, hi: usize) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let a = |n: &str| rom.addr(n);
        for k in lo..hi.saturating_sub(3) {
            if !(d[k] == 0xCD && rom.u16(k + 1) == a("AddPartyMon")) {
                continue;
            }
            let back: Vec<usize> = (lo.max(k.saturating_sub(16))..k).collect();
            let level = back.iter().find(|&&j| d[j] == 0x3E && d[j + 2] == 0xEA && rom.u16(j + 3) == a("wCurEnemyLevel")).map(|&j| d[j + 1]);
            let sets: Vec<usize> = back.iter().copied().filter(|&j| d[j] == 0xEA && rom.u16(j + 1) == a("wCurPartySpecies")).collect();
            let species = back.iter().rev().find(|&&j| !sets.is_empty() && j < sets[0] && d[j] == 0x3E && d[j + 2] == 0xEA && rom.u16(j + 3) != a("wCurEnemyLevel")).map(|&j| d[j + 1]);
            let mon = match (level, species) {
                (Some(l), Some(s)) if l != 0 && s != 0 => self.mon(s, l, &[]),
                _ => None,
            };
            let Some(mon) = mon else { continue };
            let who = self.person_at(rom, m, k).or_else(|| m.people.iter().position(|p| p.sprite == SPRITE_OAK && p.kind == "person"));
            if let Some(who) = who {
                self.put_event(cx, m, who, json!({"kind": "gift", "mons": [mon]}));
            }
        }
    }

    fn predef_next(&self, rom: &Gb1Rom, mut o: usize) -> bool {
        let d = &rom.data;
        if d[o] == 0x18 {
            o = (o as i64 + 2 + rom.s8(o + 1) as i64) as usize;
        }
        d[o] == 0x3E && d[o + 2] == 0xCD
    }

    fn party_level(&self, rom: &Gb1Rom, lo: usize, hi: usize) -> Option<u8> {
        let d = &rom.data;
        for k in lo..hi.saturating_sub(5) {
            if d[k] == 0x3E && d[k + 2] == 0xEA && rom.u16(k + 3) == rom.addr("wCurEnemyLevel")
                && (k + 5..k + 24).any(|j| d[j] == 0xCD && rom.u16(j + 1) == rom.addr("AddPartyMon")) {
                return Some(d[k + 1]);
            }
        }
        None
    }

    fn trade(&mut self, cx: &Cx, m: &MapInfo, at: usize, n: u8) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let Some(who) = self.person_at(rom, m, at) else { return };
        if n > 16 || Self::npc_mut(&mut self.npcs_by_map, m, who).is_none() {
            return;
        }
        let o = rom.at("TradeMons") + TRADE_SIZE * n as usize;
        let (give, get, dialog) = (self.dex(d[o]), self.dex(d[o + 1]), d[o + 2]);
        if give == 0 || get == 0 || dialog > 2 {
            return;
        }
        let nick = chars(rom, o + 3, 11);
        let trade = json!({"species": get, "name": self.species_name(get), "request": give, "requestName": self.species_name(give),
                           "nickname": nick, "ot": "TRAINER", "otId": null, "ivs": null, "itemName": ""});
        let mut ram = HashMap::new();
        ram.insert(rom.addr("wInGameTradeGiveMonName"), chars(rom, rom.at("MonsterNames") + 10 * (d[o] as usize).wrapping_sub(1), 10));
        ram.insert(rom.addr("wInGameTradeReceiveMonName"), chars(rom, rom.at("MonsterNames") + 10 * (d[o + 1] as usize).wrapping_sub(1), 10));
        let bank = rom.bank("InGameTradeTextPointers");
        let texts = rom.ptr(bank, rom.at("InGameTradeTextPointers") + 2 * dialog as usize);
        let said: Vec<String> = [0, 3].iter().map(|k| text_at(rom, rom.ptr(bank, texts + 2 * k), 0, Some(&ram))).filter(|t| !t.is_empty()).collect();
        let npc = Self::npc_mut(&mut self.npcs_by_map, m, who).unwrap();
        npc["trade"] = trade;
        npc["texts"] = json!(said);
    }

    fn fossils(&mut self, cx: &Cx, m: &MapInfo, at: usize, level: u8) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let o = rom.at("GiveFossilToCinnabarLab");
        let Some(first) = (o..o + 0x80).find(|&k| d[k] == 0xFE && d[k + 2] == 0x28) else { return };
        let mut chose: Vec<(u8, usize)> = Vec::new();
        let mut k = first;
        while d[k] == 0xFE && d[k + 2] == 0x28 {
            let target = (k as i64 + 4 + rom.s8(k + 3) as i64) as usize;
            match chose.iter_mut().find(|c| c.0 == d[k + 1]) {
                Some(c) => c.1 = target,
                None => chose.push((d[k + 1], target)),
            }
            k += 4;
        }
        let fall = k;
        let mut found: Vec<(u8, u8)> = chose.iter().filter(|(_, t)| d[*t] == 0x06).map(|(item, t)| (*item, d[t + 1])).collect();
        let (lo, hi) = self.regions[&m.id];
        let chosen: BTreeSet<u8> = chose.iter().map(|c| c.0).collect();
        let mut rest = None;
        for j in lo..hi.saturating_sub(4) {
            let three: BTreeSet<u8> = d[j..j + 3].iter().copied().collect();
            if d[j + 3] == 0 && three.len() == 3 && chosen.is_subset(&three) && chosen != three {
                rest = three.difference(&chosen).next().copied();
                break;
            }
        }
        if let (0x06, Some(r)) = (d[fall], rest) {
            found.insert(0, (r, d[fall + 1]));
        }
        let mut mons: Vec<Value> = found.iter().filter_map(|&(item, sp)| self.mon(sp, level, &[("needs", json!(self.item_name(item)))])).collect();
        if let (false, Some(who)) = (mons.is_empty(), self.person_at(rom, m, at)) {
            mons.sort_by_key(|x| i(&x["species"]));
            self.put_event(cx, m, who, json!({"kind": "gift", "mons": mons, "when": "Revives a fossil you bring"}));
        }
    }

    fn prizes(&mut self, cx: &Cx, m: &MapInfo) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let texts = Self::texts(rom, m);
        let vendor_ids: Vec<u8> = texts.iter().enumerate().filter(|(_, &o)| d[o] == TX_SCRIPT_PRIZE_VENDOR).map(|(k, _)| (k + 1) as u8).collect();
        if vendor_ids.is_empty() {
            return;
        }
        let bank = rom.bank("PrizeDifferentMenuPtrs");
        let lv_at = rom.at("PrizeMonLevelDictionary");
        let mut levels: Vec<(u8, u8)> = Vec::new();
        for k in 0..12 {
            let (sp, lv) = (d[lv_at + 2 * k], d[lv_at + 2 * k + 1]);
            if self.dex(sp) == 0 || !(1..=100).contains(&lv) {
                break;
            }
            match levels.iter_mut().find(|l| l.0 == sp) {
                Some(l) => l.1 = lv,
                None => levels.push((sp, lv)),
            }
        }
        let level_of = |sp: u8| levels.iter().find(|l| l.0 == sp).map(|l| l.1);
        let bcd = |o: usize| format!("{:02x}{:02x}", d[o], d[o + 1]).parse::<i64>().unwrap_or(0);
        for (menu, &text_id) in vendor_ids.iter().take(3).enumerate() {
            let names_at = rom.ptr(bank, rom.at("PrizeDifferentMenuPtrs") + 4 * menu);
            let cost_at = rom.ptr(bank, rom.at("PrizeDifferentMenuPtrs") + 4 * menu + 2);
            let mut prizes = Vec::new();
            for k in 0..3 {
                if d[names_at + k] == 0x50 {
                    break;
                }
                prizes.push((d[names_at + k], bcd(cost_at + 2 * k)));
            }
            let Some(k) = m.signs.iter().position(|s| s.text == text_id) else { continue };
            let Some(sign) = self.npcs_by_map.get(&m.key()).and_then(|v| v["signs"].get(k)).cloned() else { continue };
            if prizes.iter().all(|(x, _)| level_of(*x).is_some()) {
                let mons: Vec<Value> = prizes.iter().filter_map(|&(x, coins)| self.mon(x, level_of(x).unwrap(), &[("coins", json!(coins))])).collect();
                if !mons.is_empty() {
                    self.events_by_map.entry(m.key()).or_insert_with(|| json!([])).as_array_mut().unwrap()
                        .push(json!({"kind": "prize", "mons": mons, "x": sign["x"], "y": sign["y"], "gfx": null, "facing": "down"}));
                }
            } else {
                let gives: Vec<Value> = prizes.iter().map(|&(x, coins)| json!({"item": x, "name": self.item_name(x), "qty": 1, "coins": coins})).collect();
                self.npcs_by_map[&m.key()]["signs"][k]["gives"] = json!(gives);
            }
        }
    }

    fn party_numbers(&mut self, cx: &Cx, m: &MapInfo, o: usize, cls: u8) -> Vec<u8> {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let (tn, rs) = (rom.addr("wTrainerNo"), rom.addr("wRivalStarter"));
        let mut found: Vec<u8> = Vec::new();
        for k in o..o + 48 {
            if d[k] == 0xC9 {
                break;
            }
            if d[k] == 0x3E && (d[k + 2] == 0x18 || (d[k + 2] == 0xEA && rom.u16(k + 3) == tn)) {
                found.push(d[k + 1]);
            } else if d[k] == 0xFA && rom.u16(k + 1) == rs && d[k + 3] == 0xC6 && d[k + 5] == 0xEA && rom.u16(k + 6) == tn {
                for j in 1..=3u8 {
                    found.push(d[k + 4].wrapping_add(j));
                }
                for j in 1..=3u8 {
                    let key = (cls, d[k + 4].wrapping_add(j));
                    match self.rival_value.iter_mut().find(|e| e.0 == key) {
                        Some(e) => e.1 = j,
                        None => self.rival_value.push((key, j)),
                    }
                }
            } else if d[k] == 0x21 && d[k + 3] == 0xCD {
                let t = Gb1Rom::offset(m.bank, rom.u16(k + 1));
                for j in 0..3 {
                    found.push(d[t + 2 * j + 1]);
                }
            }
            if !found.is_empty() && d[k] == 0xEA && rom.u16(k + 1) == tn {
                break;
            }
        }
        let mut seen = Vec::new();
        for n in found {
            if !seen.contains(&n) {
                seen.push(n);
            }
        }
        seen.into_iter().filter(|n| (1..=64).contains(n)).collect()
    }

    fn script_mon(&mut self, cx: &Cx, m: &MapInfo, k: usize, internal: u8, lo: usize, hi: usize) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let sp = self.dex(internal);
        if sp == 0 {
            return;
        }
        let near = lo.max(k.saturating_sub(24))..(hi - 5).min(k + 24);
        if near.clone().any(|j| d[j] == 0xEA && rom.u16(j + 1) == rom.addr("wBattleType")) {
            return;
        }
        let Some(level) = near.clone().find(|&j| d[j] == 0x3E && d[j + 2] == 0xEA && rom.u16(j + 3) == rom.addr("wCurEnemyLevel")).map(|j| d[j + 1]) else { return };
        if level == 0 {
            return;
        }
        let entry = json!({"kind": "wild", "mons": [{"species": sp, "name": self.species_name(sp), "level": level}]});
        let tog = (k..(hi - 5).min(k + 24)).find(|&j| d[j] == 0x3E && d[j + 2] == 0xEA && rom.u16(j + 3) == rom.addr("wToggleableObjectIndex")).map(|j| d[j + 1]);
        if let Some(tog) = tog {
            let o = rom.at("ToggleableObjectStates") + 3 * tog as usize;
            if d[o] == m.id && 1 <= d[o + 1] as usize && d[o + 1] as usize <= m.people.len() {
                self.put_event(cx, m, d[o + 1] as usize - 1, entry);
                return;
            }
        }
        self.attach(cx, m, k, entry);
    }

    fn attach(&mut self, cx: &Cx, m: &MapInfo, at: usize, entry: Value) {
        if let Some(who) = self.person_at(cx.rom, m, at) {
            self.put_event(cx, m, who, entry);
        }
    }

    fn put_event(&mut self, cx: &Cx, m: &MapInfo, k: usize, entry: Value) {
        let p = &m.people[k];
        let found = self.events_by_map.entry(m.key()).or_insert_with(|| json!([])).as_array_mut().unwrap();
        if found.iter().any(|e| i(&e["obj"]) == k as i64) {
            return;
        }
        let (facing, _) = Self::looks(p);
        let mut e = entry;
        for (key, v) in [("x", json!(p.x)), ("y", json!(p.y)), ("gfx", json!(Self::gfx(cx, m, p.sprite))), ("facing", json!(facing)), ("obj", json!(k))] {
            e[key] = v;
        }
        found.push(e);
        if let Some(people) = self.npcs_by_map.get_mut(&m.key()) {
            people["npcs"].as_array_mut().unwrap().retain(|n| i(&n["obj"]) != k as i64);
        }
    }

    fn script_battles(&mut self, cx: &Cx, m: &MapInfo, battles: Vec<(u8, Vec<u8>)>) {
        let rom = cx.rom;
        let mut groups: Vec<(usize, Vec<Vec<Value>>)> = Vec::new();
        for (cls, parties) in battles {
            let Some(who) = self.who(m, cls) else { continue };
            let have: Vec<i64> = self.trainers_by_map.get(&m.key()).and_then(|v| v.as_array()).map(|l| l.iter().filter(|t| i(&t["obj"]) != who as i64).map(|t| i(&t["trainerId"])).collect()).unwrap_or_default();
            let teams: Vec<Value> = parties.iter().map(|&n| self.trainer(rom, cls, n)).filter(|t| !t["party"].as_array().unwrap().is_empty() && !have.contains(&i(&t["trainerId"]))).collect();
            let already: Vec<i64> = groups.iter().filter(|g| g.0 == who).flat_map(|g| g.1.iter().flatten().map(|x| i(&x["trainerId"]))).collect();
            if !teams.is_empty() && !teams.iter().any(|t| already.contains(&i(&t["trainerId"]))) {
                match groups.iter_mut().find(|g| g.0 == who) {
                    Some(g) => g.1.push(teams),
                    None => groups.push((who, vec![teams])),
                }
            }
        }
        for (who, battle_list) in groups {
            let p = &m.people[who];
            let mut variants = Vec::new();
            for (k, teams) in battle_list.iter().enumerate() {
                let labels = self.labels(teams);
                let first = if battle_list.len() > 1 { format!("Battle {}", k + 1) } else { String::new() };
                for (t, label) in teams.iter().zip(labels) {
                    let joined = [first.as_str(), label.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ");
                    let mut v = t.clone();
                    v["label"] = json!(if joined.is_empty() { "Battle".to_string() } else { joined });
                    variants.push(v);
                }
            }
            let (facing, _) = Self::looks(p);
            let mut entry = variants[0].clone();
            for (key, v) in [("x", json!(p.x)), ("y", json!(p.y)), ("gfx", json!(Self::gfx(cx, m, p.sprite))), ("facing", json!(facing)),
                             ("looks", json!([facing])), ("sight", json!(0)), ("reach", json!({})), ("scripted", json!(true)), ("obj", json!(who))] {
                entry[key] = v;
            }
            entry.as_object_mut().unwrap().shift_remove("label");
            if variants.len() > 1 {
                entry["variants"] = json!(variants);
            }
            let list = self.trainers_by_map.get(&m.key()).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if let Some(own) = list.iter().find(|t| i(&t["obj"]) == who as i64) {
                entry["intro"] = own["intro"].clone();
                entry["defeat"] = own["defeat"].clone();
            }
            let mut kept: Vec<Value> = list.into_iter().filter(|t| i(&t["obj"]) != who as i64).collect();
            kept.push(entry);
            self.trainers_by_map.insert(m.key(), json!(kept));
            if let Some(people) = self.npcs_by_map.get_mut(&m.key()) {
                people["npcs"].as_array_mut().unwrap().retain(|n| i(&n["obj"]) != who as i64);
            }
        }
    }

    fn label_by_evolution(&mut self, cx: &Cx) {
        let mut becomes: Vec<(u8, String)> = Vec::new();
        for &((cls, n), v) in &self.rival_value {
            for mon in self.party(cx.rom, cls, n) {
                if EEVEELUTIONS.contains(&(i(&mon["species"]) as u8)) {
                    let name = mon["name"].as_str().unwrap().to_string();
                    match becomes.iter_mut().find(|b| b.0 == v) {
                        Some(b) => b.1 = name,
                        None => becomes.push((v, name)),
                    }
                }
            }
        }
        let rival_value = self.rival_value.clone();
        for (_, lst) in self.trainers_by_map.iter_mut() {
            for t in lst.as_array_mut().unwrap() {
                let Some(vars) = t.get_mut("variants").and_then(|v| v.as_array_mut()) else { continue };
                for var in vars {
                    let id = i(&var["trainerId"]);
                    let key = ((id / 256) as u8, (id % 256) as u8);
                    let Some(v) = rival_value.iter().find(|e| e.0 == key).map(|e| e.1) else { continue };
                    let Some(name) = becomes.iter().find(|b| b.0 == v).map(|b| b.1.clone()) else { continue };
                    let label = var["label"].as_str().unwrap().to_string();
                    let parts: Vec<&str> = label.split(" · ").collect();
                    if parts.last().unwrap().starts_with("Team") {
                        let mut head: Vec<String> = parts[..parts.len() - 1].iter().map(|s| s.to_string()).collect();
                        head.push(format!("If his Eevee becomes {name}"));
                        var["label"] = json!(head.join(" · "));
                    }
                }
            }
        }
    }

    fn who(&self, m: &MapInfo, cls: u8) -> Option<usize> {
        if self.class_names[cls as usize - 1].contains("Rival") {
            return m.people.iter().position(|p| p.sprite == SPRITE_BLUE && p.kind != "item");
        }
        // the sprites from the item ball on are things: Yellow's fossils are as rare as Jessie and James
        m.people.iter().enumerate().filter(|(_, p)| p.kind == "person" && self.ball_sprite.is_none_or(|b| p.sprite < b))
            .min_by_key(|(k, p)| (self.sprite_maps.get(&p.sprite).map(|s| s.len()).unwrap_or(0), *k))
            .map(|(k, _)| k)
    }

    fn labels(&self, teams: &[Value]) -> Vec<String> {
        if teams.len() == 1 {
            return vec![String::new()];
        }
        let out: Vec<Option<String>> = teams.iter().map(|t| {
            let mut label = None;
            for mon in t["party"].as_array().unwrap() {
                let sp = i(&mon["species"]) as u8;
                for (fam, yours) in STARTER_COUNTERS {
                    if fam.contains(&sp) {
                        label = Some(format!("If you chose {}", self.species_name(yours)));
                    }
                }
                if EEVEELUTIONS.contains(&sp) {
                    label = Some(format!("With {}", mon["name"].as_str().unwrap()));
                }
            }
            label
        }).collect();
        let all: Vec<String> = out.iter().flatten().cloned().collect();
        let unique: BTreeSet<&String> = all.iter().collect();
        if all.len() == out.len() && unique.len() == all.len() {
            return all;
        }
        (1..=teams.len()).map(|k| format!("Team {k}")).collect()
    }

    // ----- obstacles.py -----
    pub fn hm(&self, hm: usize) -> Value {
        let mv = self.hm_moves[hm - 1];
        let badge = HM_BADGE[hm];
        let cls = LEADER_CLASS[badge as usize];
        json!({"hm": hm, "hmItem": HM01 as usize + hm - 1, "move": mv,
               "moveName": if mv > 0 && (mv as usize) <= self.move_names.len() { self.move_names[mv as usize - 1].clone() } else { String::new() },
               "badge": badge, "leader": if cls > 0 && (cls as usize) <= self.class_names.len() { self.class_names[cls as usize - 1].clone() } else { String::new() }})
    }

    fn obstacles(&mut self, cx: &Cx) {
        for m in cx.maps.values() {
            let mut found = self.cut_trees(cx.rom, m);
            if let Some(people) = self.npcs_by_map.get_mut(&m.key()) {
                let pushable = |n: &Value| n.get("obj").is_some_and(|o| m.people[i(o) as usize].facing == BOULDER_MOVEMENT_BYTE_2);
                let npcs = people["npcs"].as_array_mut().unwrap();
                let boulders: Vec<Value> = npcs.iter().filter(|n| pushable(n)).cloned().collect();
                npcs.retain(|n| !pushable(n));
                let strength = self.hm(STRENGTH);
                for n in boulders {
                    let mut o = json!({"x": n["x"], "y": n["y"], "name": "Boulder", "gfx": n["gfx"], "hidden": false});
                    for (k, v) in strength.as_object().unwrap() {
                        o[k.as_str()] = v.clone();
                    }
                    found.push(o);
                }
            }
            if !found.is_empty() {
                let people = self.npcs_by_map.entry(m.key()).or_insert_with(|| json!({"npcs": [], "signs": [], "obstacles": []}));
                people["obstacles"].as_array_mut().unwrap().extend(found);
            }
        }
    }

    fn cut_trees(&self, rom: &Gb1Rom, m: &MapInfo) -> Vec<Value> {
        let Some(&(_, tile)) = CUT_TREE_TILES.iter().find(|(t, _)| *t == m.tileset) else { return vec![] };
        let tiles = wild::tiles_of(rom, m);
        let tw = m.blocks_w * 4;
        let cut = self.hm(CUT);
        let mut out = Vec::new();
        for y in 0..m.height() as usize {
            for x in 0..m.width() as usize {
                if tiles[(2 * y + 1) * tw + 2 * x] == tile {
                    let mut o = json!({"x": x, "y": y, "name": "Small tree", "gfx": null, "hidden": false});
                    for (k, v) in cut.as_object().unwrap() {
                        o[k.as_str()] = v.clone();
                    }
                    out.push(o);
                }
            }
        }
        out
    }

    // ----- savedata.py -----
    fn save(rom: &Gb1Rom, name: &str) -> usize {
        rom.layout.save.iter().find(|(k, _)| *k == name).map(|(_, v)| *v as usize).unwrap()
    }

    fn trainer_flag(rom: &Gb1Rom, header: usize) -> i64 {
        (rom.u16(header + 2) as i64 - Self::save(rom, "EventFlagsRam") as i64) * 8 + rom.data[header] as i64
    }

    fn save_flags(&mut self, cx: &Cx) {
        let (rom, d) = (cx.rom, &cx.rom.data);
        let toggle_base = Self::save(rom, "EventFlagsSize") * 8;
        let hidden_base = toggle_base + Self::save(rom, "ToggleableObjectFlagsSize") * 8;
        let coin_base = hidden_base + Self::save(rom, "HiddenItemsSize") * 8;
        let mut toggles: HashMap<(u8, i64), usize> = HashMap::new();
        let (mut o, mut k) = (rom.at("ToggleableObjectStates"), 0);
        while d[o] != 0xFF {
            toggles.insert((d[o], d[o + 1] as i64 - 1), toggle_base + k);
            o += TOGGLE_STATE_SIZE;
            k += 1;
        }
        let mut coords: HashMap<(u8, i64, i64), usize> = HashMap::new();
        for (table, base) in [("HiddenItemCoords", hidden_base), ("HiddenCoinCoords", coin_base)] {
            let (mut o, mut k) = (rom.at(table), 0);
            while d[o] != 0xFF {
                coords.entry((d[o], d[o + 2] as i64, d[o + 1] as i64)).or_insert(base + k);
                o += 3;
                k += 1;
            }
        }
        for (key, items) in self.items_by_map.iter_mut() {
            let m = &cx.maps[&key.parse::<u8>().unwrap()];
            let mut balls: HashMap<(i64, i64), i64> = HashMap::new();
            for (k, p) in m.people.iter().enumerate() {
                if p.kind == "item" {
                    balls.insert((p.x as i64, p.y as i64), k as i64);
                }
            }
            for it in items.as_array_mut().unwrap() {
                let (x, y) = (i(&it["x"]), i(&it["y"]));
                if it["hidden"] == true {
                    it["flag"] = coords.get(&(m.id, x, y)).map(|f| json!(f)).unwrap_or(Value::Null);
                } else if let Some(b) = balls.get(&(x, y)) {
                    it["flag"] = toggles.get(&(m.id, *b)).map(|f| json!(f)).unwrap_or(Value::Null);
                }
            }
        }
        for (key, events) in self.events_by_map.iter_mut() {
            let m = &cx.maps[&key.parse::<u8>().unwrap()];
            for e in events.as_array_mut().unwrap() {
                if let Some(obj) = e.get("obj").map(i) {
                    if let Some(f) = toggles.get(&(m.id, obj)) {
                        e["flag"] = json!(f);
                    }
                }
            }
        }
    }
}

/// What every step reads from: the ROM, its maps and how they're drawn.
pub struct Cx<'a> {
    pub rom: &'a Gb1Rom,
    pub maps: &'a Maps,
    pub drawing: &'a Renderer,
}
