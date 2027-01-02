//! Wild encounters, species names and menu icons of the DS games: a port of
//! backend/ds/encounters.py, with the same JSON as the GBA reader.

use std::collections::{BTreeMap, HashMap};

use regex::Regex;
use serde_json::{json, Value};

use super::gen5;
use super::maps::{Maps, Placed, World, CHUNK};
use super::nds::{Bytes, Narc};
use super::text::{decode_msgs, decode_msgs5};
use crate::gba::encounters::title_name;

const GRASS_RATES: [i64; 12] = [20, 20, 10, 10, 10, 10, 5, 5, 4, 4, 1, 1];
const SURF_RATES: [i64; 5] = [60, 30, 5, 4, 1];
const ROD_RATES: [i64; 5] = [40, 40, 15, 4, 1];
const ROCK_RATES: [i64; 2] = [90, 10];

/// Black/White: the tables in a file, in order, with their slots' odds.
const BW_TABLES: [(&str, &str, &[i64]); 7] = [
    ("land", "Grass", &GRASS_RATES), ("dark", "Dark grass", &GRASS_RATES), ("shaking", "", &GRASS_RATES),
    ("water", "Surfing", &SURF_RATES), ("ripple", "Surfing · rippling water", &SURF_RATES),
    ("super_rod", "Super Rod", &ROD_RATES), ("fish_ripple", "Super Rod · rippling water", &ROD_RATES),
];
fn bw_note(method: &str) -> Option<&'static str> {
    match method {
        "dark" => Some("Two wild Pokémon can appear at once here"),
        "ripple" => Some("Only on the rippling spot that sometimes appears on the water"),
        "fish_ripple" => Some("Only when you fish in the rippling spot that sometimes appears on the water"),
        _ => None,
    }
}
const BW_SEASON_SIZE: usize = 232;
const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];
const FORM_SHIFT: i64 = 11; // species words: number in the low 11 bits, form above
const SEASON_FORMS: [i64; 2] = [585, 586]; // Deerling and Sawsbuck: the form is just the season's coat
pub const BW_BLOCKED: u16 = 0x01;
pub const BW_WATER: u16 = 0x02;
pub const BW_WILD: u16 = 0x04;
const DARK_GRASS: [u16; 3] = [6, 9, 34];
const TALL_GRASS: [u16; 2] = [0x02, 0x03];
pub const WATER: [u16; 7] = [0x10, 0x11, 0x12, 0x15, 0x16, 0x17, 0x19];
const CAVE_FLOOR: u16 = 0x08;
pub const BLOCKED: u16 = 0x8000;
const ICON_FIRST: usize = 7; // icon archive: palette and animation files come first
const ICON_PAL_PATTERN: [u8; 10] = [0, 1, 1, 1, 0, 0, 0, 0, 2, 2];

#[derive(PartialEq, Clone, Copy)]
enum Layout {
    Hgss,
    Pt,
    Bw,
}

/// Where each kind of encounter happens on a placed map, a flag per tile (row by row).
pub struct Masks {
    pub w: usize,
    pub h: usize,
    pub groups: Vec<(&'static str, Vec<bool>)>,
}

impl Masks {
    pub fn get(&self, group: &str) -> Option<&Vec<bool>> {
        self.groups.iter().find(|g| g.0 == group).map(|g| &g.1)
    }
    fn cells(&self, group: &str) -> Vec<(i64, i64)> {
        let Some(m) = self.get(group) else { return vec![] };
        (0..m.len()).filter(|&i| m[i]).map(|i| ((i % self.w) as i64, (i / self.w) as i64)).collect()
    }
}

pub struct DsEncounters {
    layout: Layout,
    pub species_names: BTreeMap<i64, String>,
    icons: Narc,
    first_icon: usize,
    icon_colors: Vec<[u8; 3]>,
    icon_pal: Vec<u8>,
    pub by_map: Vec<(String, Value)>,
}

fn profile(code: &str) -> Option<((&'static str, usize), &'static str, &'static str, Layout)> {
    match code {
        "IPKE" => Some((("a/0/2/7", 237), "a/0/2/0", "a/0/3/7", Layout::Hgss)),
        "IPGE" => Some((("a/0/2/7", 237), "a/0/2/0", "a/1/3/6", Layout::Hgss)),
        "CPUE" => Some((("msgdata/pl_msg.narc", 412), "poketool/icongra/pl_poke_icon.narc", "fielddata/encountdata/pl_enc_data.narc", Layout::Pt)),
        _ => gen5::files(code).map(|f| ((f.texts, f.species), f.icons, f.wild, Layout::Bw)),
    }
}

fn add(methods: &mut Vec<Value>, method: &str, label: &str, rate: i64, mons: Vec<Value>, note: Option<&str>) {
    if !mons.is_empty() {
        let mut m = json!({"method": method, "label": label, "rate": rate, "mons": mons});
        if let Some(n) = note {
            m["note"] = json!(n);
        }
        methods.push(m);
    }
}

/// The highest level of a land table (None without one: Python's max() of nothing).
fn level(methods: &[Value]) -> Option<i64> {
    methods.iter().filter(|x| x["method"] == "land").flat_map(|x| x["mons"].as_array().unwrap().iter().map(|m| m["max"].as_i64().unwrap())).max()
}

impl DsEncounters {
    /// None when the game has no encounter data here (the map works without it).
    pub fn new(maps: &mut Maps) -> Option<Self> {
        let (species, icons_path, wild_path, layout) = profile(&maps.rom.code)?;
        let gen5 = layout == Layout::Bw;
        let raw = maps.rom.sub(&maps.rom.narc(species.0)?, species.1)?.to_vec();
        let mut species_names = BTreeMap::new();
        if gen5 {
            for (i, n) in decode_msgs5(&raw)?.into_iter().enumerate().take(650).skip(1) {
                species_names.insert(i as i64, n);
            }
        } else {
            for (i, r) in decode_msgs(&raw)?.into_iter().enumerate() {
                if !r.is_empty() && !r.trim_matches('-').is_empty() {
                    let n = title_name(&r);
                    if !n.is_empty() {
                        species_names.insert(i as i64, n);
                    }
                }
            }
        }
        // icons
        let icons = maps.rom.narc(icons_path)?;
        let pal = maps.rom.sub(&icons, 0)?;
        let icon_colors: Vec<[u8; 3]> = (0..pal.len().saturating_sub(0x28) / 2)
            .map(|k| {
                let v = pal.u16_at(0x28 + k * 2).unwrap() as u32;
                [v & 0x1F, (v >> 5) & 0x1F, (v >> 10) & 0x1F].map(|c| ((c * 255 + 15) / 31) as u8)
            })
            .collect();
        let pattern: Vec<u8> = if gen5 { ICON_PAL_PATTERN.iter().map(|b| b * 0x11).collect() } else { ICON_PAL_PATTERN.to_vec() };
        // Black 2 and White 2 have a file more in front: theirs start at the first picture.
        let first_icon = if gen5 { (0..icons.len()).find(|&i| maps.rom.sub(&icons, i).is_some_and(|d| d.starts_with(b"RGCN")))? } else { ICON_FIRST };
        let n = (icons.len().saturating_sub(first_icon)) / if gen5 { 2 } else { 1 };
        let a9 = maps.rom.arm9();
        let icon_pal = match memchr::memmem::find(a9, &pattern) {
            Some(at) => a9.cut(at, at + n).iter().map(|b| b & 0xF).collect(),
            None => vec![0; n],
        };
        let mut enc = DsEncounters { layout, species_names, icons, first_icon, icon_colors, icon_pal, by_map: Vec::new() };
        let arc = maps.rom.narc(wild_path)?;
        enc.load_wild(maps, &arc)?;
        Some(enc)
    }

    // ---------- icons ----------
    /// A menu icon as RGBA: 32×32 for one frame, 32×64 (two stacked frames) for frames=2.
    pub fn icon_rgba(&self, maps: &Maps, species: i64, frames: usize) -> Option<(usize, usize, Vec<u8>)> {
        let gen5 = self.layout == Layout::Bw;
        let i = self.first_icon as i64 + species * if gen5 { 2 } else { 1 };
        if !(0 < species && species < self.icon_pal.len() as i64) || i >= self.icons.len() as i64 {
            return None;
        }
        let d = maps.rom.sub(&self.icons, i as usize)?;
        if d.get(..4)? != b"RGCN" {
            return None;
        }
        let tiled = d.u32_at(0x10 + 0x14)? == 0;
        let b = d.get(0x30..0x30 + 1024)?;
        let pix: Vec<u8> = b.iter().flat_map(|&v| [v & 0xF, v >> 4]).collect();
        let h = 32 * frames;
        let p = self.icon_pal[species as usize] as usize;
        let pal = self.icon_colors.get(p * 16..(p * 16 + 16).min(self.icon_colors.len()))?;
        let mut out = vec![0u8; h * 32 * 4];
        for y in 0..h {
            for x in 0..32 {
                let c = if tiled { pix[(((y / 8) * 4 + x / 8) * 8 + y % 8) * 8 + x % 8] } else { pix[y * 32 + x] } as usize;
                let o = (y * 32 + x) * 4;
                out[o..o + 3].copy_from_slice(pal.get(c)?);
                out[o + 3] = if c == 0 { 0 } else { 255 };
            }
        }
        Some((32, h, out))
    }

    // ---------- tables ----------
    pub fn name(&self, sp: i64) -> String {
        let (form, sp) = (sp >> FORM_SHIFT, sp & ((1 << FORM_SHIFT) - 1));
        if self.layout == Layout::Bw && sp == 550 && (form == 0 || form == 1) {
            return if form == 0 { "Basculin (red stripe)" } else { "Basculin (blue stripe)" }.into();
        }
        self.species_names.get(&sp).cloned().unwrap_or_else(|| format!("#{sp}"))
    }

    /// (min, max, species) per slot -> one entry per species with its summed chance.
    fn merge(&self, slots: &[(i64, i64, i64)], rates: &[i64]) -> Vec<Value> {
        let mut merged: Vec<(i64, Value)> = Vec::new();
        for (&(lo, hi, sp), &pct) in slots.iter().zip(rates) {
            if sp == 0 {
                continue;
            }
            let e = match merged.iter().position(|e| e.0 == sp) {
                Some(i) => &mut merged[i].1,
                None => {
                    merged.push((sp, json!({"species": sp & ((1 << FORM_SHIFT) - 1), "name": self.name(sp), "min": lo, "max": hi, "chance": 0, "slots": []})));
                    &mut merged.last_mut().unwrap().1
                }
            };
            e["min"] = json!(e["min"].as_i64().unwrap().min(lo));
            e["max"] = json!(e["max"].as_i64().unwrap().max(hi));
            e["chance"] = json!(e["chance"].as_i64().unwrap() + pct);
            e["slots"].as_array_mut().unwrap().push(json!([lo.min(hi), lo.max(hi), pct]));
        }
        let mut out: Vec<Value> = merged.into_iter().map(|e| e.1).collect();
        out.sort_by_key(|e| (-e["chance"].as_i64().unwrap(), e["species"].as_i64().unwrap()));
        out
    }

    /// Grass tables, one per time of day where they differ.
    fn grass(&self, methods: &mut Vec<Value>, rate: i64, levels: &[i64], morning: &[i64], day: &[i64], night: &[i64]) {
        let grass = |sps: &[i64]| self.merge(&levels.iter().zip(sps).map(|(&lv, &sp)| (lv, lv, sp)).collect::<Vec<_>>(), &GRASS_RATES);
        if morning == day && day == night {
            add(methods, "land", "Grass", rate, grass(day), None);
        } else if morning == day {
            add(methods, "land", "Grass · morning & day", rate, grass(day), None);
            add(methods, "land", "Grass · night", rate, grass(night), None);
        } else if day == night {
            add(methods, "land", "Grass · day & night", rate, grass(day), None);
            add(methods, "land", "Grass · morning", rate, grass(morning), None);
        } else {
            add(methods, "land", "Grass · day", rate, grass(day), None);
            add(methods, "land", "Grass · morning", rate, grass(morning), None);
            add(methods, "land", "Grass · night", rate, grass(night), None);
        }
    }

    /// Species that take over some grass slots (radio, swarm, Poké Radar, a GBA game in the DS
    /// slot), with those slots' odds and levels. Skipped when nothing changes.
    #[allow(clippy::too_many_arguments)]
    fn swap(&self, methods: &mut Vec<Value>, rate: i64, levels: &[i64], base: &[i64], label: &str, slots: &[usize], species: &[i64], note: &str) {
        if !species.iter().any(|&s| s != 0) || slots.iter().zip(species).all(|(&i, &sp)| sp == base[i]) {
            return;
        }
        let picked: Vec<(i64, i64, i64)> = slots.iter().zip(species).map(|(&i, &sp)| (levels[i], levels[i], sp)).collect();
        let rates: Vec<i64> = slots.iter().map(|&i| GRASS_RATES[i]).collect();
        add(methods, "land", label, rate, self.merge(&picked, &rates), Some(note));
    }

    fn hgss(&self, d: &[u8]) -> Option<Vec<Value>> {
        let rates: Vec<i64> = (0..6).map(|k| d.u8_at(k).map(|v| v as i64)).collect::<Option<_>>()?;
        let levels: Vec<i64> = (8..20).map(|k| d.u8_at(k).map(|v| v as i64)).collect::<Option<_>>()?;
        let words = |o: usize, n: usize| (0..n).map(|k| d.u16_at(o + k * 2).map(|v| v as i64)).collect::<Option<Vec<i64>>>();
        let (morning, day, night) = (words(20, 12)?, words(44, 12)?, words(68, 12)?);
        let radio = words(92, 4)?; // Hoenn Sound ×2, Sinnoh Sound ×2
        let mut methods = Vec::new();
        if rates[0] != 0 {
            self.grass(&mut methods, rates[0], &levels, &morning, &day, &night);
            let note = "Replaces two 10% grass slots while the radio plays it";
            self.swap(&mut methods, rates[0], &levels, &day, "Hoenn Sound (radio)", &[2, 3], &radio[..2], note);
            self.swap(&mut methods, rates[0], &levels, &day, "Sinnoh Sound (radio)", &[2, 3], &radio[2..], note);
        }
        let mut o = 100;
        for (method, label, slot_rates, ri) in [("water", "Surfing", &SURF_RATES[..], 1), ("rock_smash", "Rock Smash", &ROCK_RATES[..], 2), ("old_rod", "Old Rod", &ROD_RATES[..], 3), ("good_rod", "Good Rod", &ROD_RATES[..], 4), ("super_rod", "Super Rod", &ROD_RATES[..], 5)] {
            let mut slots = Vec::new();
            for k in 0..slot_rates.len() {
                slots.push((d.u8_at(o + 4 * k)? as i64, d.u8_at(o + 4 * k + 1)? as i64, d.u16_at(o + 4 * k + 2)? as i64));
            }
            o += 4 * slot_rates.len();
            if rates[ri] != 0 {
                add(&mut methods, method, label, rates[ri], self.merge(&slots, slot_rates), None);
            }
        }
        Some(methods)
    }

    /// Diamond/Pearl/Platinum layout: grass rate and 12 (level, species) u32 pairs, then u32
    /// species that take over slots, then surf, an unused table and the three rods.
    fn pt(&self, d: &[u8]) -> Option<Vec<Value>> {
        let u = |o: usize| d.u32_at(o).map(|v| v as i64);
        let rate = u(0)?;
        let mut levels = Vec::new();
        let mut base = Vec::new();
        for k in 0..12 {
            levels.push(u(4 + 8 * k)?);
            base.push(u(8 + 8 * k)?);
        }
        let pair = |o: usize| -> Option<[i64; 2]> { Some([u(o)?, u(o + 4)?]) };
        let (swarm, day2, night2) = (pair(100)?, pair(108)?, pair(116)?);
        let radar = [u(124)?, u(128)?, u(132)?, u(136)?];
        let gba: Vec<[i64; 2]> = (0..5).map(|k| pair(164 + 8 * k)).collect::<Option<_>>()?;
        let mut methods = Vec::new();
        if rate != 0 {
            let with_pair = |p: [i64; 2]| -> Vec<i64> { base[..2].iter().chain(p.iter()).chain(base[4..].iter()).cloned().collect() };
            self.grass(&mut methods, rate, &levels, &base, &with_pair(day2), &with_pair(night2));
            self.swap(&mut methods, rate, &levels, &base, "Swarm", &[0, 1], &swarm, "Replaces the two 20% grass slots on the day the news reports a swarm here");
            self.swap(&mut methods, rate, &levels, &base, "Poké Radar", &[4, 5, 10, 11], &radar, "Replaces four grass slots while you use the Poké Radar");
            for (game, p) in ["Ruby", "Sapphire", "Emerald", "FireRed", "LeafGreen"].iter().zip(&gba) {
                self.swap(&mut methods, rate, &levels, &base, &format!("With {game} inserted"), &[8, 9], p, &format!("Replaces two 4% grass slots while Pokémon {game} is in the DS's GBA slot"));
            }
        }
        let mut o = 204;
        for (method, label, slot_rates) in [(Some("water"), "Surfing", &SURF_RATES), (None, "", &SURF_RATES), (Some("old_rod"), "Old Rod", &SURF_RATES), (Some("good_rod"), "Good Rod", &ROD_RATES), (Some("super_rod"), "Super Rod", &ROD_RATES)] {
            let r = u(o)?;
            let mut slots = Vec::new();
            for k in 0..5 {
                let e = o + 4 + 8 * k;
                let (hi, lo, sp) = (d.u8_at(e)? as i64, d.u8_at(e + 1)? as i64, u(e + 4)?);
                d.u16_at(e + 2)?;
                slots.push((lo, hi, sp));
            }
            o += 44;
            if let (Some(m), true) = (method, r != 0) {
                add(&mut methods, m, label, r, self.merge(&slots, slot_rates), None);
            }
        }
        Some(methods)
    }

    /// Black/White layout: 8 rate bytes, then the slots of the seven BW_TABLES. Areas that change
    /// with the seasons have four of these in a row.
    fn bw(&self, d: &[u8], bridge: bool, cave: bool) -> Vec<Value> {
        let mut tables: Vec<(&str, Vec<(Vec<usize>, i64, Vec<Value>)>)> = Vec::new();
        let n = d.len() / BW_SEASON_SIZE;
        for s in 0..n {
            let mut o = s * BW_SEASON_SIZE;
            let rates = &d[o..o + 7];
            o += 8;
            for (&rate, &(method, _label, slot_rates)) in rates.iter().zip(BW_TABLES.iter()) {
                let mut slots = Vec::new();
                for k in 0..slot_rates.len() {
                    let sp = d.u16_at(o + 4 * k).unwrap() as i64;
                    let (lo, hi) = (d[o + 4 * k + 2] as i64, d[o + 4 * k + 3] as i64);
                    let base = sp & ((1 << FORM_SHIFT) - 1);
                    slots.push((lo, hi, if SEASON_FORMS.contains(&base) { base } else { sp }));
                }
                o += 4 * slot_rates.len();
                let mons = if rate != 0 { self.merge(&slots, slot_rates) } else { vec![] };
                let list = match tables.iter_mut().position(|t| t.0 == method) {
                    Some(i) => &mut tables[i].1,
                    None => {
                        tables.push((method, Vec::new()));
                        &mut tables.last_mut().unwrap().1
                    }
                };
                match list.iter_mut().find(|t| t.1 == rate as i64 && t.2 == mons) {
                    Some(t) => t.0.push(s),
                    None => list.push((vec![s], rate as i64, mons)),
                }
            }
        }
        let mut methods = Vec::new();
        for (method, label, _) in BW_TABLES {
            let mut note = bw_note(method).map(|s| s.to_string());
            let mut label = label.to_string();
            if method == "land" && cave {
                label = "Cave".into();
            }
            if method == "shaking" {
                let (l, n) = if bridge {
                    ("Flying shadows", "Only in the shadows that sometimes pass over the bridge; they can also drop a feather")
                } else if cave {
                    ("Dust clouds", "Only in the dust clouds that sometimes appear in caves; they can also hold an item")
                } else {
                    ("Rustling grass", "Only in the patch of grass that sometimes rustles")
                };
                label = l.into();
                note = Some(n.into());
            }
            let Some(list) = tables.iter().find(|t| t.0 == method) else { continue };
            for (seasons, rate, mons) in &list.1 {
                let when = if seasons.len() == n {
                    String::new()
                } else {
                    let names: Vec<&str> = seasons[..seasons.len() - 1].iter().map(|&s| SEASONS[s]).collect();
                    format!(" · {}{}{}", names.join(", "), if seasons.len() > 1 { " & " } else { "" }, SEASONS[*seasons.last().unwrap()])
                };
                add(&mut methods, method, &format!("{label}{when}"), *rate, mons.clone(), note.as_deref());
            }
        }
        methods
    }

    fn load_bw(&self, maps: &Maps, d: &[u8], world: &World, placed: &Placed) -> Vec<Value> {
        let mut wild = Vec::new();
        for (_x, _y, cid) in maps.map_cells(world, placed) {
            for layer in maps.collision(cid) {
                for t in 0..(CHUNK * CHUNK) as usize {
                    let f = layer[t * 4 + 3];
                    if f & (BW_WILD | BW_WATER | BW_BLOCKED) == BW_WILD {
                        wild.push(f);
                    }
                }
            }
        }
        // Cave floors have encounters everywhere but aren't grass.
        let cave = !wild.is_empty() && wild.iter().filter(|&&f| f & 0x80 > 0).count() as f64 / wild.len() as f64 > 0.5;
        let bridge = d.first() == Some(&0) && d.get(1) == Some(&0);
        self.bw(d, bridge, cave)
    }

    fn methods(&self, maps: &Maps, d: &[u8], world: &World, placed: &Placed) -> Option<Vec<Value>> {
        if self.layout == Layout::Bw {
            return Some(self.load_bw(maps, d, world, placed));
        }
        let mut methods = if self.layout == Layout::Pt { self.pt(d)? } else { self.hgss(d)? };
        let ground = ground(maps, world, placed);
        for m in methods.iter_mut() {
            if m["method"] == "land" && m["label"].as_str().unwrap().starts_with("Grass") {
                m["label"] = json!(m["label"].as_str().unwrap().replacen("Grass", ground, 1));
            }
        }
        Some(methods)
    }

    fn load_wild(&mut self, maps: &Maps, arc: &Narc) -> Option<()> {
        let mut placed: HashMap<i64, (usize, usize)> = HashMap::new();
        for (wi, w) in maps.worlds.iter().enumerate() {
            for (pi, p) in w.placed.iter().enumerate() {
                placed.insert(p.map.header, (wi, pi));
            }
        }
        for (hid, h) in maps.headers.iter().enumerate() {
            let Some(&(wi, pi)) = placed.get(&(hid as i64)) else { continue };
            let (w, p) = (&maps.worlds[wi], &maps.worlds[wi].placed[pi]);
            if h.wild == 0xFF || h.wild == 0xFFFF || h.wild >= arc.len() || self.by_map.iter().any(|e| e.0 == p.map.key) {
                continue;
            }
            let methods = self.methods(maps, maps.rom.sub(arc, h.wild)?, w, p)?;
            if !methods.is_empty() {
                self.by_map.push((p.map.key.clone(), json!({"methods": methods})));
            }
        }
        self.add_deeper(maps, arc)
    }

    /// Rooms that look the same share one map here. Most have the same Pokémon too, but in
    /// Turnback Cave they get stronger the deeper you go: list those as well.
    fn add_deeper(&mut self, maps: &Maps, arc: &Narc) -> Option<()> {
        let skip = Regex::new("^(Poké Radar|With )").unwrap();
        for w in &maps.worlds {
            if w.placed.len() != 1 || w.id == "w0" {
                continue;
            }
            let key = &w.placed[0].map.key;
            let Some(fi) = self.by_map.iter().position(|e| &e.0 == key) else { continue };
            let first: Vec<Value> = self.by_map[fi].1["methods"].as_array().unwrap().clone();
            let mut tables = vec![first.clone()];
            for h in maps.headers_of(w).into_iter().map(|h| &maps.headers[h as usize]) {
                if h.wild != 0xFF && h.wild != 0xFFFF && h.wild < arc.len() {
                    let methods = self.methods(maps, maps.rom.sub(arc, h.wild)?, w, &w.placed[0])?;
                    if methods.iter().any(|x| x["method"] == "land") {
                        let best = tables.iter().map(|t| level(t)).collect::<Option<Vec<i64>>>()?.into_iter().max()?;
                        if level(&methods)? > best + 2 {
                            tables.push(methods);
                        }
                    }
                }
            }
            let mut all = first;
            let count = tables.len();
            for (k, methods) in tables.iter().enumerate().skip(1) {
                let where_ = if k == count - 1 && k > 1 { "deepest rooms" } else { "deeper rooms" };
                for x in methods {
                    if x["method"] == "land" && !skip.is_match(x["label"].as_str().unwrap()) {
                        let mut y = x.clone();
                        y["label"] = json!(format!("{} · {}", x["label"].as_str().unwrap(), where_));
                        all.push(y);
                    }
                }
            }
            self.by_map[fi].1["methods"] = json!(all);
        }
        Some(())
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.by_map.iter().find(|e| e.0 == key).map(|e| &e.1)
    }

    pub fn to_json(&self) -> Value {
        let mut used: Vec<i64> = self.by_map.iter().flat_map(|e| e.1["methods"].as_array().unwrap().iter().flat_map(|m| m["mons"].as_array().unwrap().iter().map(|x| x["species"].as_i64().unwrap()))).collect();
        used.sort();
        used.dedup();
        let maps: serde_json::Map<String, Value> = self.by_map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let species: serde_json::Map<String, Value> = used.iter().map(|&sp| (sp.to_string(), json!(self.name(sp)))).collect();
        json!({"maps": maps, "species": species})
    }

    // ---------- Pokémon drawn on the map ----------
    /// Where each kind of encounter happens on a placed map: land (tall grass, or open floor in
    /// caves), dark (Black/White's dark grass), shaking (both), water, and fishing (water by the
    /// shore). `cell` gives a rendered grid cell, for caves whose floor is any drawn open ground.
    pub fn masks(&self, maps: &Maps, world: &World, placed: &Placed, cell: &mut dyn FnMut(i64, i64) -> Option<std::rc::Rc<Vec<u8>>>) -> Masks {
        let (h, w) = (placed.map.height as usize, placed.map.width as usize);
        if self.layout == Layout::Bw {
            let (mut land, mut dark, mut water, mut groundm) = (vec![false; w * h], vec![false; w * h], vec![false; w * h], vec![false; w * h]);
            for (cx, cy, cid) in maps.map_cells(world, placed) {
                let (y0, x0) = (cy * CHUNK - placed.y, cx * CHUNK - placed.x);
                for layer in maps.collision(cid) {
                    for t in 0..(CHUNK * CHUNK) as usize {
                        let (ty, tx) = (y0 + (t as i64 / CHUNK), x0 + (t as i64 % CHUNK));
                        if !(0 <= ty && (ty as usize) < h && 0 <= tx && (tx as usize) < w) {
                            continue;
                        }
                        let i = ty as usize * w + tx as usize;
                        let (beh, flags) = (layer[t * 4 + 2], layer[t * 4 + 3]);
                        let (free, wet) = (flags & BW_BLOCKED == 0, flags & BW_WATER > 0);
                        let wild = free && flags & BW_WILD > 0;
                        let is_dark = DARK_GRASS.contains(&beh);
                        land[i] |= wild && !wet && !is_dark;
                        dark[i] |= wild && !wet && is_dark;
                        water[i] |= wild && wet;
                        groundm[i] |= free && !wet;
                    }
                }
            }
            let shaking: Vec<bool> = land.iter().zip(&dark).map(|(a, b)| *a || *b).collect();
            let fishing = shore(&water, &groundm, w, h);
            return Masks { w, h, groups: vec![("land", land), ("dark", dark), ("shaking", shaking), ("water", water), ("fishing", fishing)] };
        }
        let mut perm = vec![BLOCKED; w * h];
        for (cx, cy, cid) in maps.map_cells(world, placed) {
            let (x0, y0) = (cx * CHUNK - placed.x, cy * CHUNK - placed.y);
            let p = maps.perm(cid);
            for t in 0..(CHUNK * CHUNK) as usize {
                let (ty, tx) = (y0 + t as i64 / CHUNK, x0 + t as i64 % CHUNK);
                if 0 <= ty && (ty as usize) < h && 0 <= tx && (tx as usize) < w {
                    perm[ty as usize * w + tx as usize] = p[t];
                }
            }
        }
        let walkable: Vec<bool> = perm.iter().map(|p| p & BLOCKED == 0).collect();
        let beh: Vec<u16> = perm.iter().map(|p| p & 0xFF).collect();
        let water: Vec<bool> = (0..w * h).map(|i| WATER.contains(&beh[i]) && walkable[i]).collect();
        let mut land: Vec<bool> = (0..w * h).map(|i| TALL_GRASS.contains(&beh[i]) && walkable[i]).collect();
        if !land.iter().any(|&b| b) {
            land = (0..w * h).map(|i| walkable[i] && beh[i] == CAVE_FLOOR).collect();
        }
        if !land.iter().any(|&b| b) {
            let drawn = drawn(maps, world, placed, cell);
            land = (0..w * h).map(|i| walkable[i] && !water[i] && beh[i] == 0 && drawn[i]).collect();
        }
        let groundm: Vec<bool> = (0..w * h).map(|i| walkable[i] && !water[i]).collect();
        let fishing = shore(&water, &groundm, w, h);
        Masks { w, h, groups: vec![("land", land), ("water", water), ("fishing", fishing)] }
    }

    /// Spawns for one placed map, in the map's own tile coordinates.
    pub fn spawns(&self, placed: &Placed, masks: &Masks) -> Vec<Value> {
        let Some(e) = self.get(&placed.map.key) else { return vec![] };
        crate::spawns::place_spawns_dark(&placed.map.key, e, &masks.cells("land"), &masks.cells("water"), &masks.cells("fishing"), &masks.cells("dark"))
    }
}

/// Water tiles next to walkable ground, or all water when there are none.
fn shore(water: &[bool], ground: &[bool], w: usize, h: usize) -> Vec<bool> {
    let g = |x: i64, y: i64| 0 <= x && x < w as i64 && 0 <= y && y < h as i64 && ground[y as usize * w + x as usize];
    let out: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            water[i] && (g(x, y - 1) || g(x, y + 1) || g(x - 1, y) || g(x + 1, y))
        })
        .collect();
    if out.iter().any(|&b| b) {
        out
    } else {
        water.to_vec()
    }
}

/// Tiles with map graphics under their middle. Cave chunks mark the empty space around the cave
/// as open floor too.
fn drawn(maps: &Maps, world: &World, placed: &Placed, cell: &mut dyn FnMut(i64, i64) -> Option<std::rc::Rc<Vec<u8>>>) -> Vec<bool> {
    let (h, w) = (placed.map.height as usize, placed.map.width as usize);
    let mut out = vec![false; w * h];
    for (cx, cy, _cid) in maps.map_cells(world, placed) {
        let Some(img) = cell(cx, cy) else { continue };
        let (x0, y0) = (cx * CHUNK - placed.x, cy * CHUNK - placed.y);
        let size = (CHUNK * 16) as usize;
        for r in 0..CHUNK as usize {
            for c in 0..CHUNK as usize {
                let (ty, tx) = (y0 + r as i64, x0 + c as i64);
                if !(0 <= ty && (ty as usize) < h && 0 <= tx && (tx as usize) < w) {
                    continue;
                }
                let o = ((8 + 16 * r) * size + 8 + 16 * c) * 4;
                let px = &img[o..o + 4];
                out[ty as usize * w + tx as usize] = px[3] > 0 && px[0].max(px[1]).max(px[2]) > 40;
            }
        }
    }
    out
}

/// What you walk through to meet Pokémon: "Grass", or the floor of a "Cave" or "Inside".
fn ground(maps: &Maps, world: &World, placed: &Placed) -> &'static str {
    let mut seen = std::collections::HashSet::new();
    for (_cx, _cy, cid) in maps.map_cells(world, placed) {
        for p in maps.perm(cid) {
            if p & BLOCKED == 0 {
                seen.insert(p & 0xFF);
            }
        }
    }
    // Forests and towers can use the cave floor's behaviour: their names tell them apart.
    let name = &placed.map.name;
    if TALL_GRASS.iter().any(|g| seen.contains(g)) || world.id == maps.worlds[0].id || ["Forest", "Woods", "Safari"].iter().any(|s| name.contains(s)) {
        return "Grass";
    }
    if seen.contains(&CAVE_FLOOR) && !["Tower", "Mansion", "Chateau"].iter().any(|s| name.contains(s)) {
        "Cave"
    } else {
        "Inside"
    }
}
