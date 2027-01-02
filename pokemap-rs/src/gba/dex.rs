//! Pokédex data: base stats, types, abilities, evolutions, learnsets, TMs, egg moves, dex entries
//! and front pictures, every table found by structure. A port of backend/gba/data/dex.py.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::rom::{decode_text, encode_text, find, lz77, Rom, ROM_BASE};
use super::sprites::{bgr555, decode_sprite};
use crate::gbc::dex::fmt_g;

const STATS_SIZE: usize = 28;
const EVO_SIZE: usize = 40;
const MOVE_SIZE: usize = 12;
const MOVES_COUNT: usize = 355; // move 0 (none) to Psycho Boost
const TYPE_NAME_LEN: usize = 7;
const ABILITY_NAME_LEN: usize = 13;
const NATIONAL_DEX_MAX: i64 = 386;
const NUM_TMS: usize = 50;
const NUM_HMS: usize = 8;
const MEW: usize = 151;
const EGG_SPECIES_BASE: u16 = 20000;
const MAX_MOVE: u16 = 354;
const SHINY_TAG: u32 = 500;
const GEN3_HM_MOVES: [u16; 8] = [15, 19, 57, 70, 148, 249, 127, 291];
const STAT_NAMES: [&str; 6] = ["HP", "Atk", "Def", "SpA", "SpD", "Spe"];
const GROWTH: [&str; 6] = ["Medium Fast", "Erratic", "Fluctuating", "Medium Slow", "Fast", "Slow"];
const EGG_GROUPS: [&str; 16] = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
                                "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"];

/// Where the tables are that a randomizer fills with other numbers, so their first rows can't be
/// searched for: base stats, learnsets, moves, evolutions, and which TMs a Pokémon learns.
struct Places {
    stats: usize,
    learnsets: usize,
    moves: usize,
    evolutions: usize,
    tmhm_compat: usize,
}

fn places(rom: &Rom) -> Option<Places> {
    let [stats, learnsets, moves, evolutions, tmhm_compat] = match (rom.code.as_str(), rom.version) {
        ("BPRE", 0) => [0x254784, 0x25D7B4, 0x250C04, 0x259754, 0x252BC8],
        ("BPGE", 1) => [0x2547D0, 0x25D804, 0x250C50, 0x2597A4, 0x252C14],
        ("BPEE", 0) => [0x3203CC, 0x32937C, 0x31C898, 0x32531C, 0x31E898],
        ("AXVE", 1) => [0x1FEC30, 0x207BE0, 0x1FB144, 0x203B80, 0x1FD108],
        ("AXPE", 2) => [0x1FEBC0, 0x207B70, 0x1FB0D4, 0x203B10, 0x1FD098],
        _ => return None,
    };
    Some(Places { stats, learnsets, moves, evolutions, tmhm_compat }).filter(|p| p.fits(rom))
}

impl Places {
    /// Whether the tables really are there (a hack may have moved them): every Pokémon has stats,
    /// types that exist and a list of moves, and the first two evolve into something.
    fn fits(&self, rom: &Rom) -> bool {
        self.learnsets + 412 * 4 <= rom.size()
            && self.stats + 412 * STATS_SIZE <= rom.size()
            && (1..=MEW).all(|sp| {
                let s = self.stats + sp * STATS_SIZE;
                (0..6).all(|k| rom.u8(s + k) > 0) && rom.u8(s + 6) < 18 && rom.u8(s + 7) < 18 && rom.ptr(self.learnsets + sp * 4).is_some()
            })
            && (1..=2).all(|sp| matches!(rom.u16(self.evolutions + sp * EVO_SIZE), 1..=15))
            && (1..=50).all(|m| rom.u8(self.moves + m * MOVE_SIZE + 2) < 18)
    }
}

/// Python's " ".join(w.capitalize() for w in s.split(" ")).
pub fn title_words(s: &str) -> String {
    s.split(' ').map(|w| {
        let mut c = w.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
            None => String::new(),
        }
    }).collect::<Vec<_>>().join(" ")
}

fn u16s(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub struct Dex {
    species: Vec<String>,
    items: BTreeMap<i64, String>,
    pub move_names_base: Option<usize>,
    pub stats: Option<usize>,
    types: Option<usize>,
    abilities: Option<usize>,
    pub(crate) moves: Option<usize>,
    learnsets: Option<usize>,
    tmhm_compat: Option<usize>,
    pub(crate) tmhm_moves: Vec<u16>,
    egg_moves: BTreeMap<i64, Vec<i64>>,
    pub(crate) evolutions: Option<usize>,
    national: Option<usize>,
    pub(crate) entry_size: usize,
    pub(crate) entries: Option<usize>,
    pub(crate) pics: Option<usize>,
    pub(crate) pals: Option<usize>,
    shiny_pals: Option<usize>,
    pub count: i64,
    pre: Option<BTreeMap<i64, Value>>,
    descriptions: Option<Option<usize>>, // found when a move's window first asks
}

impl Dex {
    pub fn new(rom: &Rom, species: Vec<String>, items: BTreeMap<i64, String>, move_names_base: Option<usize>) -> Self {
        let d = &rom.data;
        let names = |list: &[&str], len: usize| -> Option<usize> {
            let first = encode_text(list[0]);
            let mut i = find(d, &first, 0);
            while let Some(at) = i {
                if list.iter().enumerate().all(|(k, n)| decode_text(d, at + k * len, len, false).as_deref() == Some(*n)) {
                    return Some(at);
                }
                i = find(d, &first, at + 1);
            }
            None
        };
        let known = places(rom);
        let at = |found: Option<usize>, place: fn(&Places) -> usize| found.or_else(|| known.as_ref().map(place));
        let count = species.len() as i64; // names 1..=411 and the unused 0: max + 1
        let mut dex = Dex {
            descriptions: None,
            stats: at(find(d, &[45, 49, 49, 45, 65, 65, 12, 3], 0).and_then(|i| i.checked_sub(STATS_SIZE)), |p| p.stats),
            types: names(&["NORMAL", "FIGHT"], TYPE_NAME_LEN),
            abilities: names(&["-------", "STENCH", "DRIZZLE"], ABILITY_NAME_LEN),
            moves: at(Self::find_moves(d), |p| p.moves),
            learnsets: at(Self::find_learnsets(d), |p| p.learnsets),
            tmhm_compat: at(Self::find_tmhm_compat(rom), |p| p.tmhm_compat),
            tmhm_moves: vec![],
            egg_moves: Self::find_egg_moves(rom),
            evolutions: at(Self::find_evolutions(d), |p| p.evolutions),
            national: Self::find_national(rom),
            entry_size: if rom.emerald { 32 } else { 36 },
            entries: None,
            pics: None, pals: None, shiny_pals: None,
            species, items, move_names_base, count, pre: None,
        };
        if dex.tmhm_compat.is_some() {
            dex.tmhm_moves = Self::find_tmhm_moves(rom);
        }
        dex.entries = dex.find_entries(rom);
        dex.pics = Self::first_table(rom, 0x800, 0x10800, true, 0);
        dex.pals = Self::first_table(rom, 0, 1, false, 0);
        dex.shiny_pals = Self::first_table(rom, SHINY_TAG, SHINY_TAG + 1, false, SHINY_TAG);
        dex
    }

    fn find_moves(d: &[u8]) -> Option<usize> {
        let (pound, karate) = ([0u8, 40, 0, 100, 35, 0, 0, 0], [43u8, 50, 1, 100, 25, 0, 0, 0]);
        let mut i = find(d, &pound, 0);
        while let Some(at) = i {
            if d.get(at + MOVE_SIZE..at + MOVE_SIZE + 8) == Some(&karate[..]) {
                return at.checked_sub(MOVE_SIZE);
            }
            i = find(d, &pound, at + 1);
        }
        None
    }

    fn find_learnsets(d: &[u8]) -> Option<usize> {
        let i = find(d, &u16s(&[1 << 9 | 33, 4 << 9 | 45, 7 << 9 | 73, 10 << 9 | 22]), 0)?;
        let p = (i as u32 + ROM_BASE).to_le_bytes();
        find(d, &[p, p].concat(), 0)
    }

    fn find_tmhm_compat(rom: &Rom) -> Option<usize> {
        let d = &rom.data;
        let everything = ((1u64 << (NUM_TMS + NUM_HMS)) - 1).to_le_bytes();
        let mut i = find(d, &everything, 0);
        while let Some(at) = i {
            if at >= MEW * 8 && (at - MEW * 8) % 4 == 0 {
                let start = at - MEW * 8;
                let rows: Vec<u64> = (0..=MEW).map(|k| u64::from_le_bytes(d[start + k * 8..start + k * 8 + 8].try_into().unwrap())).collect();
                if rows[0] == 0 && rows.iter().all(|r| r >> (NUM_TMS + NUM_HMS) == 0) && rows.iter().filter(|&&r| r != 0).count() as f64 > MEW as f64 * 0.8 {
                    return Some(start);
                }
            }
            i = find(d, &everything, at + 1);
        }
        None
    }

    fn find_tmhm_moves(rom: &Rom) -> Vec<u16> {
        Self::find_tms(rom).map(|at| (0..NUM_TMS + NUM_HMS).map(|k| rom.u16(at + k * 2)).collect()).unwrap_or_default()
    }

    /// Where the moves of the TMs and HMs are listed: the HMs close the list, whatever the TMs are.
    pub fn find_tms(rom: &Rom) -> Option<usize> {
        let d = &rom.data;
        let hms = u16s(&GEN3_HM_MOVES);
        let mut i = find(d, &hms, 0);
        while let Some(at) = i {
            if at >= NUM_TMS * 2 && at % 2 == 0 {
                let start = at - NUM_TMS * 2;
                let table: Vec<u16> = (0..NUM_TMS + NUM_HMS).map(|k| rom.u16(start + k * 2)).collect();
                let mut sorted = table.clone();
                sorted.sort();
                sorted.dedup();
                if table.iter().all(|&m| (1..=MAX_MOVE).contains(&m)) && sorted.len() == table.len() {
                    return Some(start);
                }
            }
            i = find(d, &hms, at + 1);
        }
        None
    }

    fn find_egg_moves(rom: &Rom) -> BTreeMap<i64, Vec<i64>> {
        let n = rom.size() / 2;
        let mut best: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for i in (0..n).filter(|&i| rom.u16(i * 2) == EGG_SPECIES_BASE + 1) {
            let mut out: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
            let mut sp: Option<i64> = None;
            for k in i..(i + 4000).min(n) {
                let v = rom.u16(k * 2);
                if v == 0xFFFF {
                    break;
                }
                if v > EGG_SPECIES_BASE {
                    let s = (v - EGG_SPECIES_BASE) as i64;
                    if s > 500 || out.contains_key(&s) {
                        out.clear();
                        break;
                    }
                    out.insert(s, vec![]);
                    sp = Some(s);
                } else if (1..=MAX_MOVE).contains(&v) && sp.is_some() {
                    out.get_mut(&sp.unwrap()).unwrap().push(v as i64);
                } else {
                    out.clear();
                    break;
                }
            }
            if out.len() > best.len() {
                best = out;
            }
        }
        best
    }

    fn find_evolutions(d: &[u8]) -> Option<usize> {
        let pat = u16s(&[4, 16, 2, 0]);
        let next = u16s(&[4, 32, 3, 0]);
        let mut i = find(d, &pat, 0);
        while let Some(at) = i {
            if at >= EVO_SIZE {
                let base = at - EVO_SIZE;
                if d[base..base + EVO_SIZE].iter().all(|&b| b == 0) && d.get(base + 2 * EVO_SIZE..base + 2 * EVO_SIZE + 8) == Some(&next[..]) {
                    return Some(base);
                }
            }
            i = find(d, &pat, at + 1);
        }
        None
    }

    fn find_national(rom: &Rom) -> Option<usize> {
        let seq = u16s(&(1..12).collect::<Vec<u16>>());
        let mut i = find(&rom.data, &seq, 0);
        while let Some(at) = i {
            if at + 276 * 2 + 2 <= rom.size() && rom.u16(at + 276 * 2) == 252 {
                return Some(at);
            }
            i = find(&rom.data, &seq, at + 1);
        }
        None
    }

    fn find_entries(&self, rom: &Rom) -> Option<usize> {
        let seed = encode_text("SEED");
        let mut i = find(&rom.data, &seed, 0);
        while let Some(at) = i {
            if (rom.u16(at + 12), rom.u16(at + 14)) == (7, 69) && rom.is_ptr(rom.u32(at + 16)) {
                return at.checked_sub(self.entry_size);
            }
            i = find(&rom.data, &seed, at + 1);
        }
        None
    }

    fn first_table(rom: &Rom, size0: u32, size1: u32, pic: bool, tag: u32) -> Option<usize> {
        let run_length = |o: usize| -> usize {
            let mut n = 0;
            while o + n * 8 + 8 <= rom.size() {
                let at = o + n * 8;
                let (ptr, a, b) = (rom.u32(at), rom.u16(at + 4) as u32, rom.u16(at + 6) as u32);
                if !rom.is_ptr(ptr) || rom.data[(ptr - ROM_BASE) as usize] != 0x10 {
                    break;
                }
                if (pic && (a, b) != (0x800, n as u32)) || (!pic && (a, b) != (n as u32 + tag, 0)) {
                    break;
                }
                n += 1;
            }
            n
        };
        let nw = rom.size() / 4;
        (0..nw.saturating_sub(3)).filter(|&i| rom.is_ptr(rom.word(i)) && rom.word(i + 1) == size0 && rom.word(i + 3) == size1)
            .map(|i| i * 4).find(|&o| run_length(o) >= 400)
    }

    // ---------- lookups ----------
    fn name(&self, sp: i64) -> String {
        if sp >= 1 && sp < self.count { self.species[sp as usize].clone() } else { format!("#{sp}") }
    }

    fn item_name(&self, i: i64) -> String {
        self.items.get(&i).cloned().unwrap_or_else(|| format!("Item {i}"))
    }

    pub(crate) fn type_name(&self, rom: &Rom, t: u8) -> String {
        let Some(base) = self.types.filter(|_| t <= 17) else { return "???".into() };
        let n = decode_text(&rom.data, base + t as usize * TYPE_NAME_LEN, TYPE_NAME_LEN, false).filter(|n| !n.is_empty()).unwrap_or_else(|| "???".into());
        match n.as_str() {
            "FIGHT" => "Fighting".into(),
            "ELECTR" => "Electric".into(),
            "PSYCHC" => "Psychic".into(),
            _ => {
                let mut c = n.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
            }
        }
    }

    pub(crate) fn ability_name(&self, rom: &Rom, a: u8) -> String {
        let Some(base) = self.abilities.filter(|_| a != 0) else { return String::new() };
        crate::names::unjoin(&title_words(&decode_text(&rom.data, base + a as usize * ABILITY_NAME_LEN, ABILITY_NAME_LEN, true).unwrap_or_default().to_lowercase()))
    }

    pub fn move_name(&self, rom: &Rom, mv: i64) -> String {
        super::npcs::move_name(rom, self.move_names_base, mv)
    }

    fn mv(&self, rom: &Rom, mv: i64) -> Value {
        let mut out = json!({"id": mv, "name": self.move_name(rom, mv)});
        if let Some(base) = self.moves {
            let o = base + mv as usize * MOVE_SIZE;
            let b = &rom.data[o..o + 5];
            out["type"] = json!(self.type_name(rom, b[2]));
            out["power"] = json!(b[1]);
            out["accuracy"] = json!(b[3]);
            out["pp"] = json!(b[4]);
        }
        out
    }

    /// A move for its own window: what it does, its effect's chance and its priority.
    pub fn move_detail(&mut self, rom: &Rom, mv: i64) -> Option<Value> {
        let moves = self.moves?;
        if !(1..MOVES_COUNT as i64).contains(&mv) {
            return None;
        }
        let mut out = self.mv(rom, mv);
        let cat = crate::moves::category(out["type"].as_str().unwrap_or(""), out["power"].as_i64().unwrap_or(0));
        out["category"] = json!(cat);
        let o = moves + mv as usize * MOVE_SIZE;
        let (chance, priority) = (rom.data[o + 5], rom.data[o + 7] as i8);
        if chance != 0 {
            out["chance"] = json!(chance);
        }
        if priority != 0 {
            out["priority"] = json!(priority);
        }
        if self.descriptions.is_none() {
            self.descriptions = Some(Self::find_move_descriptions(rom));
        }
        if let Some(Some(t)) = self.descriptions {
            let text = rom.ptr(t + (mv as usize - 1) * 4).and_then(|p| decode_text(&rom.data, p, 200, true));
            if let Some(text) = text.filter(|s| !s.is_empty()) {
                out["description"] = json!(Self::clean_text(&text));
            }
        }
        Some(out)
    }

    /// gMoveDescriptionPointers: a pointer for every move but the first to what it does. The texts
    /// sit one after the other just before the table, so each pointer is a short text past the one
    /// before, and the last text ends where the table starts.
    fn find_move_descriptions(rom: &Rom) -> Option<usize> {
        let n = MOVES_COUNT - 1;
        let words = rom.size() / 4;
        let mut run = 0usize;
        for j in 0..words.saturating_sub(1) {
            let (a, b) = (rom.word(j), rom.word(j + 1));
            let step = b as i64 - a as i64;
            if !(rom.is_ptr(a) && rom.is_ptr(b) && (2..=120).contains(&step)) {
                run = 0;
                continue;
            }
            run += 1;
            if run < n - 1 {
                continue;
            }
            let i = j + 2 - n;
            let t = i * 4;
            let last = (rom.word(i + n - 1) - ROM_BASE) as usize;
            if last < t && t <= last + 124 && rom.data[last..t].contains(&0xFF)
                && (1..n).all(|k| rom.data[(rom.word(i + k) - ROM_BASE) as usize - 1] == 0xFF) {
                return Some(t);
            }
        }
        None
    }

    pub(crate) fn national_no(&self, rom: &Rom, sp: i64) -> i64 {
        match self.national {
            Some(n) if sp >= 1 => rom.u16(n + (sp as usize - 1) * 2) as i64,
            _ => sp,
        }
    }

    fn regional_no(&self, rom: &Rom, sp: i64) -> Option<i64> {
        if rom.frlg {
            let n = self.national_no(rom, sp);
            return (n <= 151).then_some(n);
        }
        let nat = self.national?;
        let n = rom.u16(nat - (self.count as usize - 1) * 2 + (sp as usize - 1) * 2) as i64;
        (1..=202).contains(&n).then_some(n)
    }

    pub fn valid(&self, rom: &Rom, sp: i64) -> bool {
        1 <= sp && sp < self.count && (1..=NATIONAL_DEX_MAX).contains(&self.national_no(rom, sp))
    }

    fn types_of(&self, rom: &Rom, o: usize) -> Vec<String> {
        let (t1, t2) = (rom.data[o + 6], rom.data[o + 7]);
        let mut t = vec![self.type_name(rom, t1)];
        if t2 != t1 {
            t.push(self.type_name(rom, t2));
        }
        t
    }

    fn abilities_of(&self, rom: &Rom, o: usize) -> Vec<String> {
        [rom.data[o + 22], rom.data[o + 23]].iter().map(|&a| self.ability_name(rom, a)).filter(|a| !a.is_empty()).collect()
    }

    fn egg_groups_of(rom: &Rom, o: usize) -> Vec<&'static str> {
        let (a, b) = (rom.data[o + 20], rom.data[o + 21]);
        let mut gs = vec![a];
        if b != a {
            gs.push(b);
        }
        gs.into_iter().filter(|&g| 0 < g && (g as usize) < EGG_GROUPS.len()).map(|g| EGG_GROUPS[g as usize]).collect()
    }

    // ---------- output ----------
    pub fn index(&self, rom: &Rom) -> Vec<Value> {
        let Some(stats) = self.stats else { return vec![] };
        let mut out: Vec<(i64, Value)> = Vec::new();
        for sp in 1..self.count {
            if !self.valid(rom, sp) {
                continue;
            }
            let o = stats + sp as usize * STATS_SIZE;
            let no = self.national_no(rom, sp);
            out.push((no, json!({"species": sp, "no": no, "reg": self.regional_no(rom, sp), "name": self.name(sp),
                                  "types": self.types_of(rom, o), "growth": rom.data[o + 19], "hp": rom.data[o], "catchRate": rom.data[o + 8],
                                  "abilities": self.abilities_of(rom, o), "eggGroups": Self::egg_groups_of(rom, o)})));
        }
        out.sort_by_key(|e| e.0);
        out.into_iter().map(|e| e.1).collect()
    }

    pub fn held_items(&self, rom: &Rom, sp: i64) -> Vec<Value> {
        match self.stats {
            Some(stats) if self.valid(rom, sp) => {
                let o = stats + sp as usize * STATS_SIZE;
                self.held(rom.u16(o + 12) as i64, rom.u16(o + 14) as i64)
            }
            _ => vec![],
        }
    }

    fn held(&self, common: i64, rare: i64) -> Vec<Value> {
        if common != 0 && common == rare {
            return vec![json!({"name": self.item_name(common), "chance": 100})];
        }
        [(common, 50), (rare, 5)].iter().filter(|e| e.0 != 0).map(|&(i, c)| json!({"name": self.item_name(i), "chance": c})).collect()
    }

    fn evo_text(&self, method: u16, param: u16) -> String {
        let item = self.item_name(param as i64);
        match method {
            1 => "High friendship".into(), 2 => "High friendship (day)".into(), 3 => "High friendship (night)".into(),
            4 | 13 => format!("Level {param}"), 5 => "Trade".into(), 6 => format!("Trade holding {item}"), 7 => format!("Use {item}"),
            8 => format!("Level {param}, Atk > Def"), 9 => format!("Level {param}, Atk = Def"), 10 => format!("Level {param}, Atk < Def"),
            11 | 12 => format!("Level {param} (random)"),
            14 => format!("Level {param}, empty party slot"), 15 => format!("Beauty {param}"),
            _ => format!("Method {method} ({param})"),
        }
    }

    pub(crate) fn evo_list(&self, rom: &Rom, sp: i64) -> Vec<Value> {
        let Some(base) = self.evolutions else { return vec![] };
        (0..5).filter_map(|k| {
            let o = base + sp as usize * EVO_SIZE + k * 8;
            let (method, param, target) = (rom.u16(o), rom.u16(o + 2), rom.u16(o + 4) as i64);
            (method != 0 && target != 0).then(|| json!({"species": target, "name": self.name(target), "how": self.evo_text(method, param)}))
        }).collect()
    }

    fn pre_evolution(&mut self, rom: &Rom, sp: i64) -> Option<Value> {
        if self.pre.is_none() {
            let mut pre = BTreeMap::new();
            for s in 1..self.count {
                for e in self.evo_list(rom, s) {
                    pre.entry(e["species"].as_i64().unwrap()).or_insert_with(|| json!({"species": s, "name": self.name(s), "how": e["how"]}));
                }
            }
            self.pre = Some(pre);
        }
        self.pre.as_ref().unwrap().get(&sp).cloned()
    }

    fn chain(&mut self, rom: &Rom, sp: i64) -> Vec<Vec<Value>> {
        let mut root = sp;
        let mut seen = std::collections::HashSet::from([root]); // a changed game can have Pokémon that evolve in a circle
        while let Some(p) = self.pre_evolution(rom, root).and_then(|p| p["species"].as_i64()).filter(|p| seen.insert(*p)) {
            root = p;
        }
        let mut stages = vec![vec![json!({"species": root, "name": self.name(root), "how": ""})]];
        while stages.len() < 4 {
            let nxt: Vec<Value> = stages.last().unwrap().iter().flat_map(|m| self.evo_list(rom, m["species"].as_i64().unwrap())).collect();
            if nxt.is_empty() {
                break;
            }
            stages.push(nxt);
        }
        stages
    }

    pub(crate) fn learnset(&self, rom: &Rom, sp: i64) -> Vec<Value> {
        let Some(ptr) = self.learnsets.and_then(|l| rom.ptr(l + sp as usize * 4)) else { return vec![] };
        let mut out = Vec::new();
        for k in 0..64 {
            let v = rom.u16(ptr + k * 2);
            if v == 0xFFFF {
                break;
            }
            let mut e = json!({"level": v >> 9});
            for (key, val) in self.mv(rom, (v & 0x1FF) as i64).as_object().unwrap() {
                e[key.as_str()] = val.clone();
            }
            out.push(e);
        }
        out
    }

    pub(crate) fn tmhm(&self, rom: &Rom, sp: i64) -> Vec<Value> {
        let Some(compat) = self.tmhm_compat.filter(|_| !self.tmhm_moves.is_empty()) else { return vec![] };
        let o = compat + sp as usize * 8;
        let bits = u64::from_le_bytes(rom.data[o..o + 8].try_into().unwrap());
        self.tmhm_moves.iter().enumerate().filter(|(k, _)| bits >> k & 1 == 1).map(|(k, &mv)| {
            let label = if k < NUM_TMS { format!("TM{:02}", k + 1) } else { format!("HM{:02}", k - NUM_TMS + 1) };
            let mut e = json!({"tm": label});
            for (key, val) in self.mv(rom, mv as i64).as_object().unwrap() {
                e[key.as_str()] = val.clone();
            }
            e
        }).collect()
    }

    fn clean_text(text: &str) -> String {
        // " ".join(text.split()), then re.sub(r"(?<=\w)- (?=[a-z])", "-")
        let joined: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < joined.len() {
            let c = joined[i];
            if c == '-' && i > 0 && (joined[i - 1].is_alphanumeric() || joined[i - 1] == '_') && joined.get(i + 1) == Some(&' ')
                && joined.get(i + 2).is_some_and(|n| n.is_ascii_lowercase()) {
                out.push('-');
                i += 2;
                continue;
            }
            out.push(c);
            i += 1;
        }
        out.replace("POKéMON", "Pokémon")
    }

    pub fn detail(&mut self, rom: &Rom, sp: i64) -> Option<Value> {
        let stats = self.stats?;
        if !self.valid(rom, sp) {
            return None;
        }
        let d = &rom.data;
        let o = stats + sp as usize * STATS_SIZE;
        let b = &d[o..o + 24];
        let ev = rom.u16(o + 10);
        let mut evs = Map::new();
        for (k, name) in ["HP", "Atk", "Def", "Spe", "SpA", "SpD"].iter().enumerate() {
            let v = (ev >> (k * 2)) & 3;
            if v != 0 {
                evs.insert(name.to_string(), json!(v));
            }
        }
        let st: Map<String, Value> = STAT_NAMES.iter().zip([b[0], b[1], b[2], b[4], b[5], b[3]]).map(|(k, v)| (k.to_string(), json!(v))).collect();
        let gender = b[16];
        let no = self.national_no(rom, sp);
        let mut out = json!({
            "species": sp, "no": no, "name": self.name(sp), "types": self.types_of(rom, o), "stats": st,
            "abilities": self.abilities_of(rom, o), "catchRate": b[8], "expYield": b[9], "evYield": evs,
            "items": self.held(rom.u16(o + 12) as i64, rom.u16(o + 14) as i64),
            "gender": match gender { 255 => "Genderless".to_string(), 0 => "Male only".into(), 254 => "Female only".into(),
                                     g => format!("{}% female", fmt_g((g as f64 + 1.0) * 100.0 / 256.0)) },
            "eggCycles": b[17], "friendship": b[18],
            "growth": GROWTH.get(b[19] as usize).map(|s| s.to_string()).unwrap_or_else(|| b[19].to_string()),
            "eggGroups": Self::egg_groups_of(rom, o), "evolutions": self.evo_list(rom, sp), "preEvolution": null,
            "learnset": self.learnset(rom, sp), "tmhm": self.tmhm(rom, sp), "eggMoves": [],
        });
        if let Some(pre) = self.pre_evolution(rom, sp) {
            out["preEvolution"] = pre;
        }
        let chain = self.chain(rom, sp);
        let root = chain[0][0]["species"].as_i64().unwrap();
        out["chain"] = json!(chain);
        let eggs = self.egg_moves.get(&root).or_else(|| self.egg_moves.get(&sp)).cloned().unwrap_or_default();
        out["eggMoves"] = json!(eggs.iter().map(|&m| self.mv(rom, m)).collect::<Vec<_>>());
        if let Some(entries) = self.entries.filter(|_| (1..=NATIONAL_DEX_MAX).contains(&no)) {
            let e = entries + no as usize * self.entry_size;
            let cat = decode_text(d, e, 12, true).unwrap_or_default();
            let (height, weight) = (rom.u16(e + 12), rom.u16(e + 14));
            let mut desc = rom.ptr(e + 16).and_then(|p| decode_text(d, p, 400, true)).unwrap_or_default();
            if !rom.frlg && !rom.emerald {
                if let Some(p2) = rom.ptr(e + 20) {
                    desc = format!("{desc}\n{}", decode_text(d, p2, 400, true).unwrap_or_default());
                }
            }
            out["category"] = json!(title_words(&cat.to_lowercase()));
            out["height"] = json!(height as f64 / 10.0);
            out["weight"] = json!(weight as f64 / 10.0);
            out["description"] = json!(Self::clean_text(&desc));
        }
        Some(out)
    }

    /// A Pokémon's front picture, 64×64 RGBA.
    pub fn pic_rgba(&self, rom: &Rom, sp: i64, shiny: bool) -> Option<Vec<u8>> {
        let pals = if shiny { self.shiny_pals } else { self.pals }?;
        let pics = self.pics?;
        if !self.valid(rom, sp) {
            return None;
        }
        let (gp, pp) = (rom.ptr(pics + sp as usize * 8)?, rom.ptr(pals + sp as usize * 8)?);
        let raw = lz77(&rom.data, gp)?;
        decode_sprite(&raw[..raw.len().min(0x800)], &bgr555(&lz77(&rom.data, pp)?), 64, 64)
    }
}
