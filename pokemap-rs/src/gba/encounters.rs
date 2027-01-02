//! Wild encounter tables, species names and Pokémon menu icons of the GBA games, all found by
//! their structure, and where wild Pokémon are drawn on a map. A port of backend/gba/data/encounters.py.

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use super::rom::{find, decode_text, py_title, MapInfo, Rom, ROM_BASE};

const NAME_LEN: usize = 11;
pub const MAX_SPECIES: usize = 411;
const LAND_RATES: [i64; 12] = [20, 20, 10, 10, 10, 10, 5, 5, 4, 4, 1, 1];
const WATER_RATES: [i64; 5] = [60, 30, 5, 4, 1];
const FISH_RODS: [(&str, usize, &[i64]); 3] = [("old_rod", 0, &[70, 30]), ("good_rod", 2, &[60, 20, 20]), ("super_rod", 5, &[40, 40, 15, 4, 1])];

/// "FARFETCH'D" -> "Farfetch'd" (common/names.py: title_name).
pub fn title_name(s: &str) -> String {
    py_title(s).replace("'D", "'d").replace("'S", "'s").replace("’D", "’d")
}

pub struct Encounters {
    pub species_names: Vec<String>, // by species number (0 unused)
    icon_table: Option<usize>,
    icon_pal_idx: Vec<u8>,
    icon_palettes: Option<Vec<Vec<[u8; 3]>>>,
    pub by_map: Map<String, Value>,
}


impl Encounters {
    pub fn new(rom: &Rom) -> Self {
        let mut e = Encounters { species_names: Self::load_names(rom), icon_table: None, icon_pal_idx: vec![], icon_palettes: None, by_map: Map::new() };
        e.load_icons(rom);
        e.load_wild(rom);
        e.add_feebas(rom);
        e
    }

    pub fn name(&self, sp: i64) -> String {
        if (1..=MAX_SPECIES as i64).contains(&sp) { self.species_names[sp as usize].clone() } else { format!("#{sp}") }
    }

    fn load_names(rom: &Rom) -> Vec<String> {
        let d = &rom.data;
        let needle: Vec<u8> = vec![0xBC, 0xCF, 0xC6, 0xBC, 0xBB, 0xCD, 0xBB, 0xCF, 0xCC]; // BULBASAUR
        let mut p = find(d, &needle, 0);
        while let Some(at) = p {
            if decode_text(d, at + NAME_LEN, NAME_LEN, false).as_deref() == Some("IVYSAUR") {
                let base = at - NAME_LEN;
                let mut names = vec![String::new()];
                for sp in 1..=MAX_SPECIES {
                    let n = decode_text(d, base + sp * NAME_LEN, NAME_LEN, false);
                    names.push(match n {
                        Some(n) if !n.trim_matches('?').is_empty() => title_name(&n),
                        _ => format!("#{sp}"),
                    });
                }
                return names;
            }
            p = find(d, &needle, at + 1);
        }
        (0..=MAX_SPECIES).map(|sp| format!("#{sp}")).collect()
    }

    fn load_icons(&mut self, rom: &Rom) {
        let d = &rom.data;
        // the icon palettes: {pointer, tag 0xDAC0 + i} for i 0..3
        let at = (0..d.len().saturating_sub(24)).find(|&i| d[i + 3] == 0x08 && d[i + 4] == 0xC0 && d[i + 5] == 0xDA
            && d[i + 11] == 0x08 && d[i + 12] == 0xC1 && d[i + 13] == 0xDA && d[i + 19] == 0x08 && d[i + 20] == 0xC2 && d[i + 21] == 0xDA);
        if let Some(at) = at {
            self.icon_palettes = (0..3).map(|k| rom.ptr(at + k * 8).map(|pp| (0..16).map(|c| {
                let v = rom.u16(pp + 2 * c) as u32;
                let f = |x: u32| ((x * 255 + 15) / 31) as u8;
                [f(v & 0x1F), f((v >> 5) & 0x1F), f((v >> 10) & 0x1F)]
            }).collect())).collect();
        }
        // the icon table: a run of 400 or more pointers followed by one palette number (0-2) each.
        // Other pointers can come right before it (Ruby and Sapphire): it's as long as its numbers.
        let n = rom.size() / 4;
        let mut i = 0;
        while i < n {
            if !rom.is_ptr(rom.word(i)) {
                i += 1;
                continue;
            }
            let first = i;
            while i < n && rom.is_ptr(rom.word(i)) {
                i += 1;
            }
            let run = i - first;
            if run >= 400 {
                let end = (first + run) * 4;
                let idx = &d[end..(end + run).min(d.len())];
                let count = idx.iter().position(|&b| b >= 3).unwrap_or(idx.len());
                if count >= 400 {
                    self.icon_table = Some(end - count * 4);
                    self.icon_pal_idx = idx[..count].to_vec();
                    break;
                }
            }
        }
    }

    /// A menu icon: 32×32, or 32×64 (both frames) for frames=2.
    pub fn icon(&self, rom: &Rom, species: i64, frames: usize) -> Option<(usize, usize, Vec<u8>)> {
        let (table, pals) = (self.icon_table?, self.icon_palettes.as_ref()?);
        if !(0..self.icon_pal_idx.len() as i64).contains(&species) {
            return None;
        }
        let ptr = rom.ptr(table + species as usize * 4)?;
        let raw = rom.data.get(ptr..ptr + 512 * frames)?;
        let pix: Vec<u8> = raw.iter().flat_map(|&b| [b & 0xF, b >> 4]).collect();
        let h = 32 * frames;
        let pal = &pals[self.icon_pal_idx[species as usize] as usize];
        let mut out = vec![0u8; h * 32 * 4];
        for ty in 0..h / 8 {
            for tx in 0..4 {
                for y in 0..8 {
                    for x in 0..8 {
                        let c = pix[((ty * 4 + tx) * 8 + y) * 8 + x];
                        let o = ((ty * 8 + y) * 32 + tx * 8 + x) * 4;
                        out[o..o + 3].copy_from_slice(&pal[c as usize]);
                        out[o + 3] = if c == 0 { 0 } else { 255 };
                    }
                }
            }
        }
        Some((32, h, out))
    }

    fn info_ok(rom: &Rom, ptr: u32, slots: usize) -> bool {
        if !rom.is_ptr(ptr) {
            return false;
        }
        let o = (ptr - ROM_BASE) as usize;
        if o + 8 > rom.size() || rom.data[o] > 100 {
            return false;
        }
        let Some(mons) = rom.ptr(o + 4) else { return false };
        if mons + slots * 4 > rom.size() {
            return false;
        }
        (0..slots).all(|k| {
            let (lo, hi, sp) = (rom.data[mons + k * 4], rom.data[mons + k * 4 + 1], rom.u16(mons + k * 4 + 2) as usize);
            1 <= lo && lo <= hi && hi <= 100 && (1..=MAX_SPECIES).contains(&sp)
        })
    }

    fn entry_ok(rom: &Rom, o: i64, keys: &HashSet<(u8, u8)>) -> bool {
        let d = &rom.data;
        if o < 0 || o as usize + 20 > d.len() {
            return false;
        }
        let o = o as usize;
        if !keys.contains(&(rom.u8(o), rom.u8(o + 1))) || rom.u8(o + 2) != 0 || rom.u8(o + 3) != 0 {
            return false;
        }
        let ptrs: Vec<u32> = (0..4).map(|k| rom.u32(o + 4 + 4 * k)).collect();
        if ptrs.iter().all(|&p| p == 0) {
            return false;
        }
        ptrs.iter().zip([12, 5, 5, 10]).all(|(&p, n)| p == 0 || Self::info_ok(rom, p, n))
    }

    fn find_table(rom: &Rom) -> Option<usize> {
        let keys: HashSet<(u8, u8)> = rom.maps_in_order().map(|m| (m.group as u8, m.num as u8)).collect();
        let n = rom.size() / 4;
        let blank = |i: usize| { let w = rom.word(i); w == 0 || rom.is_ptr(w) };
        let ptr = |i: usize| rom.is_ptr(rom.word(i));
        for i in 0..n.saturating_sub(4) {
            if rom.word(i) < 0x10000 && (1..5).all(|k| blank(i + k)) && (1..5).any(|k| ptr(i + k)) && Self::entry_ok(rom, (i * 4) as i64, &keys) {
                let mut o = (i * 4) as i64;
                while Self::entry_ok(rom, o - 20, &keys) {
                    o -= 20;
                }
                return Some(o as usize);
            }
        }
        None
    }

    fn slots(&self, rom: &Rom, info: u32, rates: &[i64], first: usize) -> Vec<Value> {
        let mons = rom.ptr((info - ROM_BASE) as usize + 4).unwrap();
        let mut order: Vec<i64> = Vec::new();
        let mut by: std::collections::HashMap<i64, (i64, i64, i64, Vec<Value>)> = Default::default();
        for (k, &pct) in rates.iter().enumerate() {
            let o = mons + (first + k) * 4;
            let (lo, hi, sp) = (rom.data[o] as i64, rom.data[o + 1] as i64, rom.u16(o + 2) as i64);
            let e = by.entry(sp).or_insert_with(|| {
                order.push(sp);
                (lo, hi, 0, vec![])
            });
            e.0 = e.0.min(lo);
            e.1 = e.1.max(hi);
            e.2 += pct;
            e.3.push(json!([lo.min(hi), lo.max(hi), pct]));
        }
        let mut out: Vec<(i64, i64, Value)> = order.iter().map(|sp| {
            let (lo, hi, c, s) = by.remove(sp).unwrap();
            (c, *sp, json!({"species": sp, "name": self.name(*sp), "min": lo, "max": hi, "chance": c, "slots": s}))
        }).collect();
        out.sort_by_key(|x| (-x.0, x.1));
        out.into_iter().map(|x| x.2).collect()
    }

    fn load_wild(&mut self, rom: &Rom) {
        let Some(mut o) = Self::find_table(rom) else { return };
        let d = &rom.data;
        while rom.u8(o) != 0xFF && o + 20 <= d.len() {
            let key = format!("{}.{}", rom.u8(o), rom.u8(o + 1));
            let (land, water, rock, fish) = (rom.u32(o + 4), rom.u32(o + 8), rom.u32(o + 12), rom.u32(o + 16));
            o += 20;
            if self.by_map.contains_key(&key) {
                continue;
            }
            let mut methods = Vec::new();
            let mut add = |method: &str, ptr: u32, rates: &[i64], first: usize| {
                let mut label = match method {
                    "land" => "Grass", "water" => "Surfing", "rock_smash" => "Rock Smash", "old_rod" => "Old Rod", "good_rod" => "Good Rod", _ => "Super Rod",
                };
                if method == "land" {
                    if let Some(m) = rom.map(&key) {
                        label = match m.map_type { 4 => "Cave", 5 => "Seaweed", 8 => "Inside", _ => label };
                    }
                }
                methods.push(json!({"method": method, "label": label, "rate": d[(ptr - ROM_BASE) as usize], "mons": self.slots(rom, ptr, rates, first)}));
            };
            if land != 0 {
                add("land", land, &LAND_RATES, 0);
            }
            if water != 0 {
                add("water", water, &WATER_RATES, 0);
            }
            if rock != 0 {
                add("rock_smash", rock, &WATER_RATES, 0);
            }
            if fish != 0 {
                for (method, first, rates) in FISH_RODS {
                    add(method, fish, rates, first);
                }
            }
            self.by_map.insert(key, json!({"methods": methods}));
        }
    }

    fn add_feebas(&mut self, rom: &Rom) {
        if rom.frlg {
            return;
        }
        let Some(feebas) = (1..=MAX_SPECIES).find(|&sp| self.species_names[sp] == "Feebas") else { return };
        let Some(key) = rom.maps_in_order().find(|m| m.name == "Route 119").map(|m| m.key()) else { return };
        if !self.by_map.contains_key(&key) {
            return;
        }
        let d = &rom.data;
        let mut pat = vec![(feebas & 0xFF) as u8, (feebas >> 8) as u8];
        for v in [0u16, 45, 0, 46] {
            pat.extend_from_slice(&v.to_le_bytes());
        }
        let Some(i) = find(d, &pat, 0) else { return };
        if !(i >= 2 && 1 <= d[i - 2] && d[i - 2] <= d[i - 1] && d[i - 1] <= 100) {
            return;
        }
        let (lo, hi) = (d[i - 2], d[i - 1]);
        self.by_map[&key]["methods"].as_array_mut().unwrap().push(json!({
            "method": "feebas", "label": "Fishing on the Feebas tiles", "rate": 0,
            "note": "6 of Route 119's water tiles, different in every game: fish there with any rod and half the bites are Feebas",
            "mons": [{"species": feebas, "name": "Feebas", "min": lo, "max": hi, "chance": 50}]}));
    }

    pub fn to_json(&self) -> Value {
        let mut used: Vec<i64> = self.by_map.values().flat_map(|e| e["methods"].as_array().unwrap().iter().flat_map(|m| m["mons"].as_array().unwrap().iter().map(|x| x["species"].as_i64().unwrap()))).collect();
        used.sort();
        used.dedup();
        let species: Map<String, Value> = used.iter().map(|&sp| (sp.to_string(), json!(self.name(sp)))).collect();
        json!({"maps": self.by_map, "species": species})
    }
}

/// Each step's encounter type (0 none, 1 land, 2 water) and whether you can walk there.
pub fn map_grids(rom: &mut Rom, key: &str) -> (usize, usize, Vec<u8>, Vec<bool>) {
    let enc = rom.metatile_encounters(key);
    let m: &MapInfo = rom.map(key).unwrap();
    let (w, h) = (m.width as usize, m.height as usize);
    let blocks: Vec<u16> = (0..w * h).map(|k| rom.u16(m.blocks_ptr + 2 * k)).collect();
    (w, h, blocks.iter().map(|b| enc[(b & 0x3FF) as usize]).collect(), blocks.iter().map(|b| (b >> 10) & 3 == 0).collect())
}

fn cells(w: usize, mask: &[bool]) -> Vec<(i64, i64)> {
    (0..mask.len()).filter(|&i| mask[i]).map(|i| ((i % w) as i64, (i / w) as i64)).collect()
}

fn shore(w: usize, h: usize, grid: &[u8], walk: &[bool], water: &[bool]) -> Vec<bool> {
    let ground = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && { let i = y as usize * w + x as usize; walk[i] && grid[i] != 2 };
    (0..w * h).map(|i| {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        water[i] && (ground(x, y - 1) || ground(x, y + 1) || ground(x - 1, y) || ground(x + 1, y))
    }).collect()
}

pub fn tile_mask(rom: &mut Rom, key: &str, group: &str) -> Option<Vec<bool>> {
    let (w, h, grid, walk) = map_grids(rom, key);
    let water: Vec<bool> = (0..w * h).map(|i| grid[i] == 2 && walk[i]).collect();
    match group {
        "land" => Some((0..w * h).map(|i| grid[i] == 1 && walk[i]).collect()),
        "water" => Some(water),
        "fishing" => {
            let s = shore(w, h, &grid, &walk, &water);
            Some(if s.contains(&true) { s } else { water })
        }
        _ => None,
    }
}

pub fn spawns(rom: &mut Rom, key: &str, e: &Value) -> Vec<Value> {
    let (w, h, grid, walk) = map_grids(rom, key);
    let land: Vec<bool> = (0..w * h).map(|i| grid[i] == 1 && walk[i]).collect();
    let water: Vec<bool> = (0..w * h).map(|i| grid[i] == 2 && walk[i]).collect();
    let s = shore(w, h, &grid, &walk, &water);
    crate::spawns::place_spawns(key, e, &cells(w, &land), &cells(w, &water), &cells(w, &s))
}
