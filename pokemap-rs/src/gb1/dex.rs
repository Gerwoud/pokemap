//! The Pokédex of Red, Blue and Yellow: base stats, types, evolutions, learnsets, TMs and HMs and
//! the dex entries, in the shape the other games' Pokédex has (what Gen 1 lacks stays empty).
//! A port of backend/gb1/dex.py.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::rom::Gb1Rom;
use super::text::{chars, names, nice_name, text_at};
use crate::pyrandom::round1;

const COUNT: u8 = 151;
const BASE_SIZE: usize = 28;
const MOVE_SIZE: usize = 6;
const NUM_TMS: usize = 50;
const NUM_HMS: usize = 5;
pub const NUM_MOVES: usize = 165;
const NUM_TYPES: usize = 0x1B;
const GROWTH: [&str; 6] = ["Medium Fast", "Slightly Fast", "Slightly Slow", "Medium Slow", "Fast", "Slow"];
const EVOLVE_LEVEL: u8 = 1;
const EVOLVE_ITEM: u8 = 2;

pub struct Dex {
    pub move_names: Vec<String>,
    type_names: Vec<String>,
    tmhm_moves: Vec<u8>,
    evos: HashMap<u8, (Vec<(u8, u8, u8)>, Vec<(u8, u8)>)>,
    pre: HashMap<u8, Value>,
    pub internal_of: HashMap<u8, u8>,
}

/// Python's round() to an integer: ties to even.
pub fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 { (r - x.signum()) as i64 } else { r as i64 }
}

pub struct Ctx<'a> {
    pub rom: &'a Gb1Rom,
    pub dex_of: &'a [u8; 191],
    pub species_names: &'a HashMap<u8, String>,
    pub item_name: &'a dyn Fn(u8) -> String,
}

impl Dex {
    pub fn new(c: &Ctx) -> Self {
        let rom = c.rom;
        let move_names = names(rom, rom.at("MoveNames"), NUM_MOVES).iter().map(|n| crate::names::unjoin(&nice_name(n))).collect();
        let (bank, tn) = (rom.bank("TypeNames"), rom.at("TypeNames"));
        let type_names = (0..NUM_TYPES).map(|t| nice_name(&chars(rom, rom.ptr(bank, tn + 2 * t), 12))).collect();
        let o = rom.at("TechnicalMachines");
        let tmhm_moves = rom.data[o..o + NUM_TMS + NUM_HMS].to_vec();
        // internal number for each Pokédex number: the lowest one that has it
        let mut internal_of = HashMap::new();
        for k in (1..=190u8).rev() {
            let dex = c.dex_of[k as usize];
            if dex != 0 {
                internal_of.insert(dex, k);
            }
        }
        let mut dex = Dex { move_names, type_names, tmhm_moves, evos: HashMap::new(), pre: HashMap::new(), internal_of };
        for sp in 1..=COUNT {
            let e = dex.read_evos_moves(c, sp);
            dex.evos.insert(sp, e);
        }
        for sp in 1..=COUNT {
            for e in dex.evo_list(c, sp) {
                let target = e["species"].as_u64().unwrap() as u8;
                dex.pre.entry(target).or_insert_with(|| json!({"species": sp, "name": Self::name(c, sp), "how": e["how"]}));
            }
        }
        dex
    }

    fn name(c: &Ctx, sp: u8) -> String {
        c.species_names.get(&sp).cloned().unwrap_or_else(|| format!("#{sp}"))
    }

    fn b(rom: &Gb1Rom, sp: u8) -> usize {
        if sp == 151 && rom.has("MewBaseStats") { rom.at("MewBaseStats") } else { rom.at("BaseStats") + (sp as usize - 1) * BASE_SIZE }
    }

    fn type_name(&self, t: u8) -> String {
        self.type_names.get(t as usize).cloned().unwrap_or_else(|| "???".into())
    }

    fn types(&self, rom: &Gb1Rom, sp: u8) -> Vec<String> {
        let (t1, t2) = (rom.data[Self::b(rom, sp) + 6], rom.data[Self::b(rom, sp) + 7]);
        let mut out = vec![self.type_name(t1)];
        if t2 != t1 {
            out.push(self.type_name(t2));
        }
        out
    }

    pub fn move_name(&self, mv: usize) -> String {
        if 1 <= mv && mv <= self.move_names.len() { self.move_names[mv - 1].clone() } else if mv == 0 { String::new() } else { format!("Move {mv}") }
    }

    fn mv(&self, rom: &Gb1Rom, mv: u8) -> serde_json::Map<String, Value> {
        let o = (rom.at("Moves") as i64 + (mv as i64 - 1) * MOVE_SIZE as i64) as usize;
        let (power, mtype, acc, pp) = (rom.data[o + 2], rom.data[o + 3], rom.data[o + 4], rom.data[o + 5]);
        let v = json!({"id": mv, "name": self.move_name(mv as usize), "type": self.type_name(mtype), "power": power,
                       "accuracy": py_round(acc as f64 * 100.0 / 255.0), "pp": pp});
        v.as_object().unwrap().clone()
    }

    /// A move for its own window: no descriptions in Red, Blue and Yellow.
    pub fn move_detail(&self, rom: &Gb1Rom, mv: i64) -> Option<Value> {
        if !(1..=NUM_MOVES as i64).contains(&mv) {
            return None;
        }
        let mut out = self.mv(rom, mv as u8);
        let cat = crate::moves::category(out["type"].as_str().unwrap_or(""), out["power"].as_i64().unwrap_or(0));
        out.insert("category".into(), json!(cat));
        Some(Value::Object(out))
    }

    pub fn valid(rom: &Gb1Rom, sp: i64) -> bool {
        (1..=COUNT as i64).contains(&sp) && rom.data[Self::b(rom, sp as u8)] as i64 == sp
    }

    fn read_evos_moves(&self, c: &Ctx, sp: u8) -> (Vec<(u8, u8, u8)>, Vec<(u8, u8)>) {
        let (rom, d) = (c.rom, &c.rom.data);
        let dex = |i: u8| *c.dex_of.get(i as usize).unwrap_or(&0);
        let internal = self.internal_of[&sp] as usize;
        let mut o = rom.ptr(rom.bank("EvosMovesPointerTable"), rom.at("EvosMovesPointerTable") + 2 * (internal - 1));
        let mut evos = Vec::new();
        while d[o] != 0 {
            if d[o] == EVOLVE_ITEM {
                evos.push((d[o], d[o + 1], dex(d[o + 3])));
                o += 4;
            } else if d[o] == EVOLVE_LEVEL {
                evos.push((d[o], d[o + 1], dex(d[o + 2])));
                o += 3;
            } else {
                evos.push((d[o], 0, dex(d[o + 2])));
                o += 3;
            }
        }
        o += 1;
        let mut moves = Vec::new();
        while d[o] != 0 {
            moves.push((d[o], d[o + 1]));
            o += 2;
        }
        (evos, moves)
    }

    fn evo_text(c: &Ctx, method: u8, param: u8) -> String {
        match method {
            EVOLVE_LEVEL => format!("Level {param}"),
            EVOLVE_ITEM => format!("Use {}", (c.item_name)(param)),
            _ => "Trade".into(),
        }
    }

    fn evo_list(&self, c: &Ctx, sp: u8) -> Vec<Value> {
        self.evos.get(&sp).map(|e| e.0.clone()).unwrap_or_default().iter().filter(|e| e.2 != 0)
            .map(|&(m, p, t)| json!({"species": t, "name": Self::name(c, t), "how": Self::evo_text(c, m, p)}))
            .collect()
    }

    fn chain(&self, c: &Ctx, sp: u8) -> Vec<Vec<Value>> {
        let mut root = sp;
        let mut seen = std::collections::HashSet::from([root]); // a changed game can have Pokémon that evolve in a circle
        while let Some(p) = self.pre.get(&root).map(|p| p["species"].as_u64().unwrap() as u8).filter(|p| seen.insert(*p)) {
            root = p;
        }
        let mut stages = vec![vec![json!({"species": root, "name": Self::name(c, root), "how": ""})]];
        while stages.len() < 4 {
            let nxt: Vec<Value> = stages.last().unwrap().iter().flat_map(|mon| self.evo_list(c, mon["species"].as_u64().unwrap() as u8)).collect();
            if nxt.is_empty() {
                break;
            }
            stages.push(nxt);
        }
        stages
    }

    fn learnset(&self, rom: &Gb1Rom, sp: u8) -> Vec<Value> {
        let o = Self::b(rom, sp);
        let mut out: Vec<Value> = rom.data[o + 15..o + 19].iter().filter(|&&m| m != 0).map(|&m| {
            let mut v = serde_json::Map::new();
            v.insert("level".into(), json!(1));
            v.extend(self.mv(rom, m));
            Value::Object(v)
        }).collect();
        for &(lv, m) in &self.evos[&sp].1 {
            let mut v = serde_json::Map::new();
            v.insert("level".into(), json!(lv));
            v.extend(self.mv(rom, m));
            out.push(Value::Object(v));
        }
        out
    }

    fn tmhm(&self, rom: &Gb1Rom, sp: u8) -> Vec<Value> {
        let bits = &rom.data[Self::b(rom, sp) + 20..Self::b(rom, sp) + 27];
        let mut out = Vec::new();
        for (k, &m) in self.tmhm_moves.iter().enumerate() {
            if bits[k / 8] >> (k % 8) & 1 != 0 {
                let label = if k < NUM_TMS { format!("TM{:02}", k + 1) } else { format!("HM{:02}", k - NUM_TMS + 1) };
                let mut v = serde_json::Map::new();
                v.insert("tm".into(), json!(label));
                v.extend(self.mv(rom, m));
                out.push(Value::Object(v));
            }
        }
        out
    }

    pub fn index(&self, c: &Ctx) -> Vec<Value> {
        let (rom, d) = (c.rom, &c.rom.data);
        (1..=COUNT).filter(|&sp| Self::valid(rom, sp as i64)).map(|sp| {
            let o = Self::b(rom, sp);
            json!({"species": sp, "no": sp, "name": Self::name(c, sp), "types": self.types(rom, sp), "growth": d[o + 19],
                   "hp": d[o + 1], "catchRate": d[o + 8], "abilities": [], "eggGroups": [], "gen": 1})
        }).collect()
    }

    pub fn detail(&self, c: &Ctx, sp: u8) -> Value {
        let (rom, d) = (c.rom, &c.rom.data);
        let o = Self::b(rom, sp);
        let (hp, atk, df, spe, spc, growth) = (d[o + 1], d[o + 2], d[o + 3], d[o + 4], d[o + 5], d[o + 19]);
        let mut out = json!({
            "species": sp, "no": sp, "name": Self::name(c, sp), "gen": 1, "types": self.types(rom, sp),
            "stats": {"HP": hp, "Atk": atk, "Def": df, "Spc": spc, "Spe": spe},
            "abilities": [], "catchRate": d[o + 8], "expYield": d[o + 9], "evYield": {}, "items": [], "gender": "",
            "eggCycles": 0, "friendship": 0,
            "growth": GROWTH.get(growth as usize).map(|s| s.to_string()).unwrap_or_else(|| growth.to_string()),
            "eggGroups": [], "evolutions": self.evo_list(c, sp), "preEvolution": self.pre.get(&sp).cloned().unwrap_or(Value::Null),
            "learnset": self.learnset(rom, sp), "tmhm": self.tmhm(rom, sp), "eggMoves": [],
        });
        out["chain"] = json!(self.chain(c, sp));
        // the entry: category, height (feet and inches) and weight (tenths of a pound), then text_far
        let internal = self.internal_of[&sp] as usize;
        let e = rom.ptr(rom.bank("PokedexEntryPointers"), rom.at("PokedexEntryPointers") + 2 * (internal - 1));
        let end = e + d[e..].iter().position(|&b| b == 0x50).unwrap();
        let category = nice_name(&chars(rom, e, end - e + 1));
        let (feet, inches, weight) = (d[end + 1] as f64, d[end + 2] as f64, rom.u16(end + 3) as f64);
        let text = text_at(rom, end + 5, 0, None).replace('\n', " ");
        out["category"] = json!(category);
        out["height"] = json!(round1((feet * 12.0 + inches) * 0.0254));
        out["weight"] = json!(round1(weight / 10.0 * 0.45359237));
        out["description"] = json!(text.split_whitespace().collect::<Vec<_>>().join(" ").replace("POKéMON", "Pokémon"));
        out
    }
}
