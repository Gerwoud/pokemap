//! The Pokédex of Gold, Silver and Crystal: base stats, types, evolutions, learnsets, TMs and HMs,
//! egg moves, held items, the dex entries and the front pictures. A port of backend/gbc/dex.py.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::rom::GbcRom;
use super::things::Things;
use crate::gb1::text::nice_name;
use crate::pyrandom::round1;

const COUNT: i64 = 251;
const NUM_MOVES: i64 = 251;
const BASE_SIZE: usize = 32;
const MOVE_SIZE: usize = 7;
const NUM_TMS: usize = 50;
const NUM_HMS: usize = 7;
const UNOWN: i64 = 201;
const GROWTH: [&str; 6] = ["Medium Fast", "Slightly Fast", "Slightly Slow", "Medium Slow", "Fast", "Slow"];
const EGG_GROUPS: [&str; 16] = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
    "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"];
const NEXT_LINE: u8 = 0x4E;
const END: u8 = 0x50;

fn rgb555(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c & 31) as u8, ((c >> 5) & 31) as u8, ((c >> 10) & 31) as u8);
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// Python's format(x, "g"): six significant digits, no trailing zeros.
pub fn fmt_g(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let exp = format!("{:.5e}", x);
    let e: i32 = exp.split('e').nth(1).unwrap().parse().unwrap();
    if (-4..6).contains(&e) {
        let s = format!("{:.*}", (5 - e) as usize, x);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        s
    } else {
        let (m, e) = exp.split_once('e').unwrap();
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        let e: i32 = e.parse().unwrap();
        format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    }
}

pub struct Dex {
    type_names: Vec<String>,
    tmhm_moves: Vec<u8>,
    johto: HashMap<i64, i64>,
    evos: HashMap<i64, (Vec<(u8, u8, u8, u8)>, Vec<(u8, u8)>)>,
    pre: HashMap<i64, Value>,
}

impl Dex {
    pub fn new(rom: &GbcRom, t: &Things) -> Self {
        let d = &rom.data;
        let (bank, tn) = (rom.bank("TypeNames"), rom.at("TypeNames"));
        let type_names = (0..28).map(|k| nice_name(&rom.text(rom.ptr(bank, tn + 2 * k), 12))).collect();
        let o = rom.at("TMHMMoves");
        let tmhm_moves = d[o..o + NUM_TMS + NUM_HMS].to_vec();
        let o = rom.at("NewPokedexOrder");
        let mut johto = HashMap::new();
        for k in 0..COUNT as usize {
            johto.insert(d[o + k] as i64, k as i64 + 1);
        }
        let mut dex = Dex { type_names, tmhm_moves, johto, evos: HashMap::new(), pre: HashMap::new() };
        for sp in 1..=COUNT {
            let e = dex.read_evos(rom, sp);
            dex.evos.insert(sp, e);
        }
        for sp in 1..=COUNT {
            for e in dex.evo_list(t, sp) {
                let target = e["species"].as_i64().unwrap();
                dex.pre.entry(target).or_insert_with(|| json!({"species": sp, "name": t.species(sp), "how": e["how"]}));
            }
        }
        dex
    }

    fn b(rom: &GbcRom, sp: i64) -> usize {
        rom.at("BaseData") + (sp as usize - 1) * BASE_SIZE
    }

    fn type_name(&self, k: u8) -> String {
        self.type_names.get(k as usize).cloned().unwrap_or_else(|| "???".into())
    }

    fn types(&self, rom: &GbcRom, sp: i64) -> Vec<String> {
        let (t1, t2) = (rom.data[Self::b(rom, sp) + 7], rom.data[Self::b(rom, sp) + 8]);
        let mut out = vec![self.type_name(t1)];
        if t2 != t1 {
            out.push(self.type_name(t2));
        }
        out
    }

    pub fn move_name(t: &Things, mv: usize) -> String {
        if 1 <= mv && mv <= t.move_names.len() { t.move_names[mv - 1].clone() } else if mv == 0 { String::new() } else { format!("Move {mv}") }
    }

    fn mv(&self, rom: &GbcRom, t: &Things, mv: u8) -> Map<String, Value> {
        let o = (rom.at("Moves") as i64 + (mv as i64 - 1) * MOVE_SIZE as i64) as usize;
        let d = &rom.data;
        let (power, mtype, acc, pp) = (d[o + 2], d[o + 3], d[o + 4], d[o + 5]);
        json!({"id": mv, "name": Self::move_name(t, mv as usize), "type": self.type_name(mtype), "power": power,
               "accuracy": crate::gb1::dex::py_round(acc as f64 * 100.0 / 255.0), "pp": pp}).as_object().unwrap().clone()
    }

    /// A move for its own window: what it does (MoveDescriptions) and its effect's chance.
    pub fn move_detail(&self, rom: &GbcRom, t: &Things, mv: i64) -> Option<Value> {
        if !(1..=NUM_MOVES).contains(&mv) {
            return None;
        }
        let mut out = self.mv(rom, t, mv as u8);
        let cat = crate::moves::category(out["type"].as_str().unwrap_or(""), out["power"].as_i64().unwrap_or(0));
        out.insert("category".into(), json!(cat));
        let chance = rom.data[rom.at("Moves") + (mv as usize - 1) * MOVE_SIZE + 6];
        if chance != 0 {
            out.insert("chance".into(), json!(crate::gb1::dex::py_round(chance as f64 * 100.0 / 255.0)));
        }
        if rom.has("MoveDescriptions") {
            let o = rom.ptr(rom.bank("MoveDescriptions"), rom.at("MoveDescriptions") + 2 * (mv as usize - 1));
            out.insert("description".into(), json!(description_at(rom, o)));
        }
        Some(Value::Object(out))
    }

    pub fn valid(sp: i64) -> bool {
        (1..=COUNT).contains(&sp)
    }

    fn egg_groups(rom: &GbcRom, sp: i64) -> Vec<&'static str> {
        let g = rom.data[Self::b(rom, sp) + 23];
        let mut out = Vec::new();
        for x in [g >> 4, g & 15] {
            if x > 0 && (x as usize) < EGG_GROUPS.len() && !out.contains(&EGG_GROUPS[x as usize]) {
                out.push(EGG_GROUPS[x as usize]);
            }
        }
        out
    }

    fn read_evos(&self, rom: &GbcRom, sp: i64) -> (Vec<(u8, u8, u8, u8)>, Vec<(u8, u8)>) {
        let d = &rom.data;
        let mut o = rom.ptr(rom.bank("EvosAttacksPointers"), rom.at("EvosAttacksPointers") + 2 * (sp as usize - 1));
        let mut evos = Vec::new();
        while d[o] != 0 {
            if d[o] == 5 {
                evos.push((d[o], d[o + 1], d[o + 2], d[o + 3]));
                o += 4;
            } else {
                evos.push((d[o], d[o + 1], 0, d[o + 2]));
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

    fn evo_text(t: &Things, method: u8, param: u8, stat: u8) -> String {
        let item = t.item(param as i64);
        match method {
            1 => format!("Level {param}"),
            2 => format!("Use {item}"),
            3 => if param == 0xFF { "Trade".into() } else { format!("Trade holding {item}") },
            4 => match param { 2 => "High friendship (day)".into(), 3 => "High friendship (night)".into(), _ => "High friendship".into() },
            5 => format!("Level {param}, {}", match stat { 1 => "Atk > Def", 2 => "Atk < Def", 3 => "Atk = Def", _ => "" }),
            _ => format!("Method {method} ({param})"),
        }
    }

    fn evo_list(&self, t: &Things, sp: i64) -> Vec<Value> {
        self.evos.get(&sp).map(|e| e.0.clone()).unwrap_or_default().iter()
            .map(|&(m, p, s, target)| json!({"species": target, "name": t.species(target as i64), "how": Self::evo_text(t, m, p, s)}))
            .collect()
    }

    fn chain(&self, t: &Things, sp: i64) -> Vec<Vec<Value>> {
        let mut root = sp;
        let mut seen = std::collections::HashSet::from([root]); // a changed game can have Pokémon that evolve in a circle
        while let Some(p) = self.pre.get(&root).map(|p| p["species"].as_i64().unwrap()).filter(|p| seen.insert(*p)) {
            root = p;
        }
        let mut stages = vec![vec![json!({"species": root, "name": t.species(root), "how": ""})]];
        while stages.len() < 4 {
            let nxt: Vec<Value> = stages.last().unwrap().iter().flat_map(|m| self.evo_list(t, m["species"].as_i64().unwrap())).collect();
            if nxt.is_empty() {
                break;
            }
            stages.push(nxt);
        }
        stages
    }

    fn with_first(key: &str, v: Value, rest: Map<String, Value>) -> Value {
        let mut m = Map::new();
        m.insert(key.into(), v);
        m.extend(rest);
        Value::Object(m)
    }

    fn tmhm(&self, rom: &GbcRom, t: &Things, sp: i64) -> Vec<Value> {
        let bits = &rom.data[Self::b(rom, sp) + 24..Self::b(rom, sp) + 32];
        self.tmhm_moves.iter().enumerate().filter(|(k, _)| bits[k / 8] >> (k % 8) & 1 != 0).map(|(k, &m)| {
            let label = if k < NUM_TMS { format!("TM{:02}", k + 1) } else { format!("HM{:02}", k - NUM_TMS + 1) };
            Self::with_first("tm", json!(label), self.mv(rom, t, m))
        }).collect()
    }

    fn egg_moves(&self, rom: &GbcRom, t: &Things, sp: i64) -> Vec<Value> {
        let d = &rom.data;
        let mut o = rom.ptr(rom.bank("EggMovePointers"), rom.at("EggMovePointers") + 2 * (sp as usize - 1));
        let mut out = Vec::new();
        while d[o] != 0xFF && out.len() < 20 {
            out.push(Value::Object(self.mv(rom, t, d[o])));
            o += 1;
        }
        out
    }

    /// One wild Pokémon in four holds something: the first item, or 8% of the time the second.
    pub fn held_items(rom: &GbcRom, t: &Things, sp: i64) -> Vec<Value> {
        if !Self::valid(sp) {
            return vec![];
        }
        let (i1, i2) = (rom.data[Self::b(rom, sp) + 11], rom.data[Self::b(rom, sp) + 12]);
        if i1 != 0 && i1 == i2 {
            return vec![json!({"name": t.item(i1 as i64), "chance": 25})];
        }
        [(i1, 23), (i2, 2)].iter().filter(|(k, _)| *k != 0).map(|&(k, c)| json!({"name": t.item(k as i64), "chance": c})).collect()
    }

    pub fn index(&self, rom: &GbcRom, t: &Things) -> Vec<Value> {
        let d = &rom.data;
        (1..=COUNT).map(|sp| {
            let o = Self::b(rom, sp);
            json!({"species": sp, "no": sp, "reg": self.johto.get(&sp), "name": t.species(sp), "types": self.types(rom, sp),
                   "growth": d[o + 22], "hp": d[o + 1], "catchRate": d[o + 9], "abilities": [], "eggGroups": Self::egg_groups(rom, sp), "gen": 2})
        }).collect()
    }

    pub fn detail(&self, rom: &GbcRom, t: &Things, sp: i64) -> Value {
        let d = &rom.data;
        let o = Self::b(rom, sp);
        let (hp, atk, df, spe, spa, spd) = (d[o + 1], d[o + 2], d[o + 3], d[o + 4], d[o + 5], d[o + 6]);
        let (gender, steps, growth) = (d[o + 13], d[o + 15], d[o + 22]);
        let gender_text = match gender {
            255 => "Genderless".to_string(),
            0 => "Male only".into(),
            254 => "Female only".into(),
            g => format!("{}% female", fmt_g((g as f64 + 1.0) * 100.0 / 256.0)),
        };
        let learnset: Vec<Value> = self.evos[&sp].1.iter().map(|&(lv, m)| Self::with_first("level", json!(lv), self.mv(rom, t, m))).collect();
        let mut out = json!({
            "species": sp, "no": sp, "name": t.species(sp), "gen": 2, "types": self.types(rom, sp),
            "stats": {"HP": hp, "Atk": atk, "Def": df, "SpA": spa, "SpD": spd, "Spe": spe},
            "abilities": [], "catchRate": d[o + 9], "expYield": d[o + 10], "evYield": {}, "items": Self::held_items(rom, t, sp),
            "gender": gender_text, "eggCycles": steps, "friendship": 70,
            "growth": GROWTH.get(growth as usize).map(|s| s.to_string()).unwrap_or_else(|| growth.to_string()),
            "eggGroups": Self::egg_groups(rom, sp), "evolutions": self.evo_list(t, sp),
            "preEvolution": self.pre.get(&sp).cloned().unwrap_or(Value::Null), "learnset": learnset, "tmhm": self.tmhm(rom, t, sp),
        });
        let chain = self.chain(t, sp);
        let base = chain[0][0]["species"].as_i64().unwrap();
        out["chain"] = json!(chain);
        out["eggMoves"] = json!(self.egg_moves(rom, t, base));
        // the entry: category, height (feet and inches ×100), weight (tenths of a pound), two pages
        let bank = rom.dex_entry_bank(sp as usize);
        let mut e = rom.ptr(bank, rom.at("PokedexDataPointerTable") + 2 * (sp as usize - 1));
        let end = e + d[e..].iter().position(|&b| b == END).unwrap();
        let category = nice_name(&rom.text(e, end - e + 1));
        let (height, weight) = (rom.u16(end + 1) as i64, rom.u16(end + 3) as f64);
        e = end + 5;
        let mut pages = Vec::new();
        for _ in 0..2 {
            let end = e + d[e..].iter().position(|&b| b == END).unwrap();
            let text: String = d[e..end].iter().map(|&b| if b == NEXT_LINE { "\n" } else { super::rom::char_of(b) }).collect();
            pages.push(text.replace("-\n", "").replace('\n', " "));
            e = end + 1;
        }
        let (feet, inches) = (height.div_euclid(100), height.rem_euclid(100));
        let first = pages[0].trim_end().to_string();
        let rest = pages[1..].join(" ").trim_start().to_string();
        let joined = if first.ends_with('-') && rest.chars().next().is_some_and(|c| c.is_lowercase()) { format!("{}{}", &first[..first.len() - 1], rest) } else { format!("{first} {rest}") };
        out["category"] = json!(category);
        out["height"] = json!(round1((feet * 12 + inches) as f64 * 0.0254));
        out["weight"] = json!(round1(weight / 10.0 * 0.45359237));
        out["description"] = json!(joined.split_whitespace().collect::<Vec<_>>().join(" ").replace("POKéMON", "Pokémon"));
        out
    }

    /// 56×56: the front picture in the bottom middle (Unown as A), in its colours.
    pub fn pic(rom: &GbcRom, sp: i64, shiny: bool) -> Option<crate::gb1::pics::Rgba> {
        if !Self::valid(sp) {
            return None;
        }
        let d = &rom.data;
        let e = if sp == UNOWN { rom.at("UnownPicPointers") } else { rom.at("PokemonPicPointers") + 6 * (sp as usize - 1) };
        let bank = rom.pic_bank(d[e]);
        let size = d[Self::b(rom, sp) + 17];
        let (w, h) = ((size >> 4) as usize, (size & 15) as usize);
        let raw = rom.lz(GbcRom::offset(bank, rom.u16(e + 1)));
        let tiles = crate::gb1::render::decode_tiles(&raw[..raw.len().min(w * h * 16)]);
        let mut img = vec![0u8; 56 * 56];
        let (left, top) = ((8i64 - w as i64).div_euclid(2), 7 - h as i64);
        for i in 0..(w * h).min(tiles.len()) {
            let (x, y) = (left + (i / h) as i64, top + (i % h) as i64);
            for r in 0..8 {
                for c in 0..8 {
                    let (py, px) = (y * 8 + r, x * 8 + c);
                    if (0..56).contains(&py) && (0..56).contains(&px) {
                        img[py as usize * 56 + px as usize] = tiles[i][r as usize * 8 + c as usize];
                    }
                }
            }
        }
        let p = rom.at("PokemonPalettes") + sp as usize * 8 + if shiny { 4 } else { 0 };
        let (c1, c2) = (rgb555(rom.u16(p)), rgb555(rom.u16(p + 2)));
        let pal = [[248, 248, 248, 255], [c1[0], c1[1], c1[2], 255], [c2[0], c2[1], c2[2], 255], [16, 16, 24, 255]];
        let blank: Vec<bool> = img.iter().map(|&p| p == 0).collect();
        let clear = crate::gb1::pics::outside(&blank, 56, 56);
        let px = (0..56 * 56).flat_map(|i| { let mut c = pal[img[i] as usize]; if clear[i] { c[3] = 0; } c }).collect();
        Some((56, 56, px))
    }
}

/// A move's description: lines ended by "next", the whole by "@". A word broken over two lines
/// ("fore-" / "legs") is joined again (description_at in backend/gbc/text.py).
fn description_at(rom: &GbcRom, mut o: usize) -> String {
    let d = &rom.data;
    let mut lines = Vec::new();
    while lines.len() < 8 && o < d.len() {
        let mut end = o;
        while end < d.len() && d[end] != NEXT_LINE && d[end] != END {
            end += 1;
        }
        lines.push(rom.text(o, end - o));
        if end >= d.len() || d[end] == END {
            break;
        }
        o = end + 1;
    }
    let mut out = String::new();
    for line in lines {
        let c: Vec<char> = out.chars().collect();
        if out.ends_with('-') && c.len() > 1 && c[c.len() - 2].is_alphabetic() {
            out.pop();
            out.push_str(&line);
        } else if out.is_empty() {
            out = line;
        } else {
            out = format!("{out} {line}");
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").replace("POKéMON", "Pokémon")
}
