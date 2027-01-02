//! Wild Pokémon on Gold, Silver and Crystal's maps: grass and caves by time of day, surfing, the
//! three rods, headbutt trees and Rock Smash; what each step of a map is, and where they're drawn.
//! A port of backend/gbc/wild.py (swarms come with the phone calls, in a later layer).

use serde_json::{json, Map, Value};

use super::maps::{MapInfo, Maps, CAVE, DUNGEON, INDOOR};
use super::rom::GbcRom;
use crate::reach::{Cell, Ground};
use crate::pyrandom::{round1, PyRandom};

pub const COLL_WALL: u8 = 0x07;
pub const COLL_CUT_TREE: u8 = 0x12;
pub const COLL_LONG_GRASS: u8 = 0x14;
pub const COLL_HEADBUTT_TREE: u8 = 0x15;
pub const COLL_TALL_GRASS: u8 = 0x18;
pub const COLL_WATER: u8 = 0x29;
pub const COLL_WHIRLPOOL: u8 = 0x24;
pub const COLL_BUOY: u8 = 0x27;
pub const COLL_WATERFALL: u8 = 0x33;
const BLOCKING: [u8; 6] = [COLL_WALL, COLL_CUT_TREE, COLL_HEADBUTT_TREE, COLL_BUOY, COLL_WATERFALL, COLL_WHIRLPOOL];
const GRASS_ODDS: [i64; 7] = [30, 30, 20, 10, 5, 4, 1];
const WATER_ODDS: [i64; 3] = [60, 30, 10];
const TIMES: [&str; 3] = ["morning", "day", "night"];

/// Each step's collision type, and whether you can stand on it (width × height).
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub coll: Vec<u8>,
    pub walk: Vec<bool>,
}

pub fn grid(rom: &GbcRom, m: &MapInfo) -> Grid {
    let coll_at = rom.far(rom.at("Tilesets") + 15 * m.tileset as usize + 6);
    let (w, h) = (m.width() as usize, m.height() as usize);
    let mut coll = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let b = m.blocks[(y / 2) * m.blocks_w + x / 2] as usize;
            coll[y * w + x] = rom.data[coll_at + b * 4 + (y % 2) * 2 + x % 2];
        }
    }
    let walk = coll.iter().map(|&c| !BLOCKING.contains(&c) && c < 0x90 && c != COLL_WATER).collect();
    Grid { w, h, coll, walk }
}

/// What a collision type is to someone walking: the sides of 0xB0..0xB7 are railings and cliff edges.
pub fn cell(coll: u8, walk: bool) -> Cell {
    use crate::reach::{DOWN, LEFT, RIGHT, UP};
    let pair = [1 << RIGHT, 1 << LEFT, 1 << UP, 1 << DOWN, 1 << DOWN | 1 << RIGHT, 1 << DOWN | 1 << LEFT, 1 << UP | 1 << RIGHT, 1 << UP | 1 << LEFT][(coll & 7) as usize];
    match coll {
        COLL_WATER => Cell::new(Ground::Water),
        COLL_WHIRLPOOL => Cell::new(Ground::Whirlpool),
        COLL_WATERFALL => Cell::new(Ground::Waterfall),
        0xA0..=0xA7 => Cell::new(Ground::Edge(pair)),
        0xB0..=0xB7 => Cell { shut: pair, ..Cell::new(Ground::Floor) },
        _ => Cell::new(if walk { Ground::Floor } else { Ground::Wall }),
    }
}

pub fn is_cave(m: &MapInfo) -> bool {
    matches!(m.environment, CAVE | DUNGEON | INDOOR)
}

pub fn land_mask(m: &MapInfo, g: &Grid) -> Vec<bool> {
    let cave = is_cave(m);
    (0..g.w * g.h).map(|i| g.walk[i] && (cave || g.coll[i] == COLL_TALL_GRASS || g.coll[i] == COLL_LONG_GRASS)).collect()
}

pub struct Wild<'a> {
    pub rom: &'a GbcRom,
    pub maps: &'a Maps,
    pub species: &'a dyn Fn(u8) -> String,
}

/// An insertion-ordered dict of key -> list.
fn push_all(by: &mut Vec<(String, Vec<Value>)>, key: String, items: Vec<Value>) {
    match by.iter_mut().find(|e| e.0 == key) {
        Some(e) => e.1.extend(items),
        None => by.push((key, items)),
    }
}

impl Wild<'_> {
    fn mons(&self, slots: &[(u8, u8)], odds: &[i64]) -> Vec<Value> {
        let mut order: Vec<u8> = Vec::new();
        let mut by: std::collections::HashMap<u8, (u8, u8, i64, Vec<Value>)> = Default::default();
        for (&(level, sp), &pct) in slots.iter().zip(odds) {
            let e = by.entry(sp).or_insert_with(|| {
                order.push(sp);
                (level, level, 0, vec![])
            });
            e.0 = e.0.min(level);
            e.1 = e.1.max(level);
            e.2 += pct;
            e.3.push(json!([level, level, pct]));
        }
        let mut out: Vec<(i64, Value)> = order.iter().map(|sp| {
            let (lo, hi, chance, slots) = by.remove(sp).unwrap();
            (chance, json!({"species": sp, "name": (self.species)(*sp), "min": lo, "max": hi, "chance": chance, "slots": slots}))
        }).collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out.into_iter().map(|x| x.1).collect()
    }

    fn land_methods(&self, tables: &[(u8, Vec<(u8, u8)>)], label: &str) -> Vec<Value> {
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for t in [1, 0, 2] {
            match groups.iter_mut().find(|g| tables[g.0] == tables[t]) {
                Some(g) => g.1.push(t),
                None => groups.push((t, vec![t])),
            }
        }
        groups.iter().map(|(t, times)| {
            let mut ts = times.clone();
            ts.sort();
            let when = if times.len() == 3 { String::new() } else { format!(" ({})", ts.iter().map(|&k| TIMES[k]).collect::<Vec<_>>().join(", ")) };
            let (rate, slots) = &tables[*t];
            json!({"method": "land", "label": format!("{label}{when}"), "rate": rate, "mons": self.mons(slots, &GRASS_ODDS)})
        }).collect()
    }

    fn grass(&self, at: usize, label_of: &dyn Fn(&str) -> &'static str, by: &mut Vec<(String, Vec<Value>)>) {
        let d = &self.rom.data;
        let mut o = at;
        while d[o] != 0xFF {
            let key = format!("{}.{}", d[o], d[o + 1]);
            let rates = [d[o + 2], d[o + 3], d[o + 4]];
            let slots: Vec<(u8, u8)> = (0..21).map(|i| (d[o + 5 + 2 * i], d[o + 6 + 2 * i])).collect();
            let tables: Vec<(u8, Vec<(u8, u8)>)> = (0..3).map(|t| (rates[t], slots[t * 7..(t + 1) * 7].to_vec())).collect();
            let label = label_of(&key);
            push_all(by, key, self.land_methods(&tables, label));
            o += 5 + 42;
        }
    }

    fn water(&self, at: usize, by: &mut Vec<(String, Vec<Value>)>) {
        let d = &self.rom.data;
        let mut o = at;
        while d[o] != 0xFF {
            let key = format!("{}.{}", d[o], d[o + 1]);
            let slots: Vec<(u8, u8)> = (0..3).map(|i| (d[o + 3 + 2 * i], d[o + 4 + 2 * i])).collect();
            push_all(by, key, vec![json!({"method": "water", "label": "Surfing", "rate": d[o + 2], "mons": self.mons(&slots, &WATER_ODDS)})]);
            o += 9;
        }
    }

    pub fn fishing(&self, group: u8) -> Vec<Value> {
        let (rom, d) = (self.rom, &self.rom.data);
        let bank = rom.bank("FishGroups");
        let g = rom.at("FishGroups") + 7 * (group as usize - 1);
        let time_groups = rom.at("TimeFishGroups");
        let mut out = Vec::new();
        for (r, label) in ["Old Rod", "Good Rod", "Super Rod"].iter().enumerate() {
            let mut o = rom.ptr(bank, g + 1 + 2 * r);
            let mut prev = 0i64;
            let mut slots = Vec::new();
            loop {
                let (cum, sp, level) = (d[o] as i64, d[o + 1], d[o + 2]);
                slots.push(((cum - prev) as f64 * 100.0 / 255.0, sp, level));
                prev = cum;
                o += 3;
                if cum >= 0xFF {
                    break;
                }
            }
            let mut tables = Vec::new();
            for (half, suffix) in [(0usize, " (morning, day)"), (2, " (night)")] {
                let mut order: Vec<u8> = Vec::new();
                let mut by: std::collections::HashMap<u8, (u8, u8, f64)> = Default::default();
                for &(pct, sp0, lv0) in &slots {
                    let (sp, lv) = if sp0 == 0 { let tg = time_groups + 4 * lv0 as usize; (d[tg + half], d[tg + half + 1]) } else { (sp0, lv0) };
                    let e = by.entry(sp).or_insert_with(|| {
                        order.push(sp);
                        (lv, lv, 0.0)
                    });
                    e.0 = e.0.min(lv);
                    e.1 = e.1.max(lv);
                    e.2 = round1(e.2 + pct);
                }
                let mut mons: Vec<(f64, Value)> = order.iter().map(|sp| {
                    let (lo, hi, c) = by[sp];
                    (c, json!({"species": sp, "name": (self.species)(*sp), "min": lo, "max": hi, "chance": c}))
                }).collect();
                mons.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
                let method = ["old_rod", "good_rod", "super_rod"][r];
                tables.push(json!({"method": method, "label": format!("{label}{suffix}"), "rate": 0,
                                   "mons": mons.into_iter().map(|x| x.1).collect::<Vec<_>>()}));
            }
            if tables[0]["mons"] == tables[1]["mons"] {
                let mut t = tables[0].clone();
                t["label"] = json!(label);
                tables = vec![t];
            }
            out.extend(tables);
        }
        out
    }

    fn tree_table(&self, mut o: usize) -> (Vec<Value>, usize) {
        let d = &self.rom.data;
        let mut order: Vec<u8> = Vec::new();
        let mut by: std::collections::HashMap<u8, (i64, u8, u8)> = Default::default();
        while d[o] != 0xFF {
            let (pct, sp, lv) = (d[o] as i64, d[o + 1], d[o + 2]);
            let e = by.entry(sp).or_insert_with(|| {
                order.push(sp);
                (0, lv, lv)
            });
            e.0 += pct;
            e.1 = e.1.min(lv);
            e.2 = e.2.max(lv);
            o += 3;
        }
        let mut mons: Vec<(i64, Value)> = order.iter().map(|sp| {
            let (c, lo, hi) = by[sp];
            (c, json!({"species": sp, "name": (self.species)(*sp), "chance": c, "min": lo, "max": hi}))
        }).collect();
        mons.sort_by(|a, b| b.0.cmp(&a.0));
        (mons.into_iter().map(|x| x.1).collect(), o + 1)
    }

    fn trees(&self, by: &mut Vec<(String, Vec<Value>)>) {
        let (rom, d) = (self.rom, &self.rom.data);
        let (bank, sets) = (rom.bank("TreeMons"), rom.at("TreeMons"));
        let mut out: Vec<(String, Vec<Value>)> = Vec::new();
        for (table, rock) in [("TreeMonMaps", false), ("RockMonMaps", true)] {
            let mut o = rom.at(table);
            while d[o] != 0xFF {
                let (key, s) = (format!("{}.{}", d[o], d[o + 1]), d[o + 2]);
                o += 3;
                if !(1..=3).contains(&s) || self.maps.get(&key).is_none() {
                    continue;
                }
                let (common, nxt) = self.tree_table(rom.ptr(bank, sets + 2 * s as usize));
                if rock {
                    push_all(&mut out, key, vec![json!({"method": "rock_smash", "label": "Rock Smash", "rate": 40, "mons": common})]);
                    continue;
                }
                let (rare, _) = self.tree_table(nxt);
                push_all(&mut out, key, vec![
                    json!({"method": "headbutt", "label": "Headbutt", "rate": 0, "mons": common, "note": "Most trees; some give nothing most of the time"}),
                    json!({"method": "headbutt", "label": "Headbutt (rare trees)", "rate": 0, "mons": rare, "note": "One tree in ten, which ones depends on your trainer ID"}),
                ]);
            }
        }
        for (k, v) in out {
            push_all(by, k, v);
        }
    }

    /// The swarm grass tables (labelled "Swarm") and surfing tables, by map, in table order.
    pub fn swarm_grass(&self) -> Vec<(String, Vec<Value>)> {
        let mut by = Vec::new();
        self.grass(self.rom.at("SwarmGrassWildMons"), &|_| "Swarm", &mut by);
        by
    }

    pub fn swarm_water(&self) -> Vec<(String, Vec<Value>)> {
        let mut by = Vec::new();
        self.water(self.rom.at("SwarmWaterWildMons"), &mut by);
        by
    }

    /// Every map's tables, in the Python dict's order: {key: {"methods": [...]}}.
    pub fn read(&self, grids: &std::collections::HashMap<String, Grid>) -> Map<String, Value> {
        let rom = self.rom;
        let forest = rom.int("ForestTileset").unwrap_or(-1);
        let maps = self.maps;
        let label = move |key: &str| -> &'static str {
            match maps.get(key) {
                Some(m) if is_cave(m) && m.tileset as i64 != forest => "Cave",
                _ => "Grass",
            }
        };
        let mut by: Vec<(String, Vec<Value>)> = Vec::new();
        for name in ["JohtoGrassWildMons", "KantoGrassWildMons"] {
            self.grass(rom.at(name), &label, &mut by);
        }
        for name in ["JohtoWaterWildMons", "KantoWaterWildMons"] {
            self.water(rom.at(name), &mut by);
        }
        self.trees(&mut by);
        for m in maps.values() {
            let has_water_table = by.iter().find(|e| e.0 == m.key).is_some_and(|e| e.1.iter().any(|x| x["method"] == "water"));
            if m.fish_group != 0 && (has_water_table || grids[&m.key].coll.contains(&COLL_WATER)) {
                let f = self.fishing(m.fish_group);
                push_all(&mut by, m.key.clone(), f);
            }
        }
        by.into_iter().map(|(k, v)| (k, json!({"methods": v}))).collect()
    }
}

/// A few of the common headbutt Pokémon on the map's headbutt trees (the left end of each
/// tree's bottom row).
pub fn tree_spawns(m: &MapInfo, e: &Value, g: &Grid) -> Vec<Value> {
    let tables: Vec<&Value> = e["methods"].as_array().unwrap().iter().filter(|x| x["method"] == "headbutt").collect();
    if tables.is_empty() {
        return vec![];
    }
    let tree = |x: usize, y: usize| g.coll[y * g.w + x] == COLL_HEADBUTT_TREE;
    let bottom = |x: usize, y: usize| tree(x, y) && !(y + 1 < g.h && tree(x, y + 1));
    let mut cells = Vec::new();
    for y in 0..g.h {
        for x in 0..g.w {
            if bottom(x, y) && !(x > 0 && bottom(x - 1, y)) {
                cells.push((x as i64, y as i64));
            }
        }
    }
    if cells.is_empty() {
        return vec![];
    }
    let mut rng = PyRandom::from_str(&format!("{}/headbutt", m.key));
    let n = 2.max(12.min(cells.len() / 3));
    let quarter = 1.max(n / 4);
    let mut picks: Vec<(&Value, Value)> = crate::spawns::allocate(tables[0]["mons"].as_array().unwrap(), n - quarter).into_iter().map(|mon| (tables[0], mon)).collect();
    if tables.len() > 1 {
        let common: Vec<i64> = tables[0]["mons"].as_array().unwrap().iter().map(|x| x["species"].as_i64().unwrap()).collect();
        let rare_only: Vec<Value> = tables[1]["mons"].as_array().unwrap().iter().filter(|x| !common.contains(&x["species"].as_i64().unwrap())).cloned().collect();
        let source = if rare_only.is_empty() { tables[1]["mons"].as_array().unwrap().clone() } else { rare_only };
        picks.extend(crate::spawns::allocate(&source, quarter).into_iter().map(|mon| (tables[1], mon)));
    }
    rng.shuffle(&mut picks);
    let spots = crate::spawns::pick(&cells, picks.len(), &mut rng);
    spots.into_iter().zip(picks).map(|((x, y), (meth, mon))| {
        json!({"x": x, "y": y, "species": mon["species"], "name": mon["name"], "min": mon["min"], "max": mon["max"],
               "chance": round1(mon["chance"].as_f64().unwrap()), "method": "headbutt", "label": meth["label"]})
    }).collect()
}

/// All of a map's spawns: grass, water and shore, then headbutt trees.
pub fn spawns(m: &MapInfo, e: &Value, g: &Grid) -> Vec<Value> {
    let land = land_mask(m, g);
    let water: Vec<bool> = g.coll.iter().map(|&c| c == COLL_WATER).collect();
    let walk = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < g.w && (y as usize) < g.h && g.walk[y as usize * g.w + x as usize];
    let cells = |mask: &dyn Fn(usize) -> bool| -> Vec<(i64, i64)> { (0..g.w * g.h).filter(|&i| mask(i)).map(|i| ((i % g.w) as i64, (i / g.w) as i64)).collect() };
    let shore = cells(&|i| {
        let (x, y) = ((i % g.w) as i64, (i / g.w) as i64);
        water[i] && (walk(x, y - 1) || walk(x, y + 1) || walk(x - 1, y) || walk(x + 1, y))
    });
    let mut out = crate::spawns::place_spawns(&m.key, e, &cells(&|i| land[i]), &cells(&|i| water[i]), &shore);
    out.extend(tree_spawns(m, e, g));
    out
}

