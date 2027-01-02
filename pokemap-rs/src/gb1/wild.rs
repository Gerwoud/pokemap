//! Wild Pokémon on Red, Blue and Yellow's maps, and what each step of a map is (grass, water,
//! walkable), which says where they appear. A port of backend/gb1/wild.py.

use serde_json::{json, Map, Value};

use super::maps::{MapInfo, CAVERN};
use super::render::Renderer;
use super::rom::Gb1Rom;
use crate::pyrandom::round1;

const FOREST: u8 = 3;
const WATER_TILE: u8 = 0x14;
const BANKS: [u8; 2] = [0x32, 0x48];
const SHIP_PORT: u8 = 14;
const NO_GRASS: u8 = 0xFF;
const GRASS_ODDS: [u32; 10] = [51, 51, 39, 25, 25, 25, 13, 13, 11, 3];
const YELLOW_SUPER_ROD_ODDS: [u32; 4] = [102, 76, 51, 27];

/// For each step (width × height): walkable, grass, water.
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub walk: Vec<bool>,
    pub grass: Vec<bool>,
    pub water: Vec<bool>,
}

/// Every 8×8 tile of the map: (height*2) rows of (width*2).
pub fn tiles_of(rom: &Gb1Rom, m: &MapInfo) -> Vec<u8> {
    let blk = Renderer::tileset(rom, m.tileset).0;
    let (tw, th) = (m.blocks_w * 4, m.blocks_h * 4);
    let mut out = vec![0u8; tw * th];
    for by in 0..m.blocks_h {
        for bx in 0..m.blocks_w {
            let b = m.blocks[by * m.blocks_w + bx] as usize;
            for r in 0..4 {
                for c in 0..4 {
                    out[(by * 4 + r) * tw + bx * 4 + c] = rom.data[blk + b * 16 + r * 4 + c];
                }
            }
        }
    }
    out
}

pub fn grid(rom: &Gb1Rom, m: &MapInfo) -> Grid {
    let (_blk, _gfx, coll, grass) = Renderer::tileset(rom, m.tileset);
    let mut passable = Vec::new();
    let mut o = coll;
    while rom.data[o] != 0xFF {
        passable.push(rom.data[o]);
        o += 1;
    }
    let t = tiles_of(rom, m);
    let tw = m.blocks_w * 4;
    let (w, h) = (m.width() as usize, m.height() as usize);
    let mut g = Grid { w, h, walk: vec![false; w * h], grass: vec![false; w * h], water: vec![false; w * h] };
    for y in 0..h {
        for x in 0..w {
            let (bl, br) = (t[(2 * y + 1) * tw + 2 * x], t[(2 * y + 1) * tw + 2 * x + 1]);
            g.walk[y * w + x] = passable.contains(&bl);
            g.grass[y * w + x] = grass != NO_GRASS && br == grass;
            g.water[y * w + x] = br == WATER_TILE;
        }
    }
    g
}

/// The tile under your feet on each step, which decides what you can walk on.
pub fn standing(rom: &Gb1Rom, m: &MapInfo) -> Vec<u8> {
    let (t, w) = (tiles_of(rom, m), m.width() as usize);
    (0..w * m.height() as usize).map(|i| t[(2 * (i / w) + 1) * w * 2 + 2 * (i % w)]).collect()
}

/// Where you can surf: water and the banks drawn into it (IsNextTileShoreOrWater).
pub fn surfable(rom: &Gb1Rom, m: &MapInfo) -> Vec<bool> {
    let sets = rom.at("WaterTilesets");
    let wet = rom.data[sets..].iter().take_while(|s| **s != 0xFF).any(|s| *s == m.tileset);
    standing(rom, m).iter().map(|&t| wet && (t == WATER_TILE || (m.tileset != SHIP_PORT && BANKS.contains(&t)))).collect()
}

/// Tiles you can't step between, a cave's upper and lower floor (TilePairCollisionsLand and ...Water, which
/// follow each other: tileset and two tiles each, found by how the first starts).
pub fn floors_apart(rom: &Gb1Rom, tileset: u8) -> Vec<(u8, u8)> {
    let home = &rom.data[..0x8000]; // bank 0, or 1 in Yellow
    let Some(at) = home.windows(6).position(|w| w == [CAVERN, 0x20, 0x05, CAVERN, 0x41, 0x05]) else { return vec![] };
    let mut out = Vec::new();
    let (mut o, mut ends) = (at, 0);
    while ends < 2 && o + 2 < home.len() {
        if home[o] == 0xFF {
            ends += 1;
            o += 1;
            continue;
        }
        if home[o] == tileset {
            out.push((home[o + 1], home[o + 2]));
        }
        o += 3;
    }
    out
}

/// Inside, every step can find one, except in Viridian Forest and the Safari Zone.
fn anywhere(m: &MapInfo) -> bool {
    m.id >= 37 && m.tileset != FOREST
}

pub fn land_mask(m: &MapInfo, g: &Grid) -> Vec<bool> {
    if anywhere(m) {
        (0..g.w * g.h).map(|i| (g.walk[i] || g.grass[i]) && !g.water[i]).collect()
    } else {
        g.grass.clone()
    }
}

/// Water steps beside a step you can stand on: where you can fish from.
pub fn shore(g: &Grid) -> Vec<bool> {
    let ground = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < g.w && (y as usize) < g.h && {
        let i = y as usize * g.w + x as usize;
        g.walk[i] && !g.water[i]
    };
    (0..g.w * g.h)
        .map(|i| {
            let (x, y) = ((i % g.w) as i64, (i / g.w) as i64);
            g.water[i] && (ground(x, y - 1) || ground(x, y + 1) || ground(x - 1, y) || ground(x + 1, y))
        })
        .collect()
}

pub struct Names<'a> {
    pub dex_of: &'a [u8; 191],          // internal number -> Pokédex number (0: none)
    pub species: &'a dyn Fn(u8) -> String, // Pokédex number -> name
}

fn mons(slots: &[(u8, u8)], odds: &[u32], total: u32, n: &Names) -> Vec<Value> {
    let mut order: Vec<u8> = Vec::new();
    let mut by: std::collections::HashMap<u8, (u8, u8, f64, Vec<Value>)> = Default::default();
    for (&(level, internal), &w) in slots.iter().zip(odds) {
        let sp = *n.dex_of.get(internal as usize).unwrap_or(&0);
        if sp == 0 {
            continue;
        }
        let pct = w as f64 * 100.0 / total as f64;
        let e = by.entry(sp).or_insert_with(|| {
            order.push(sp);
            (level, level, 0.0, vec![])
        });
        e.0 = e.0.min(level);
        e.1 = e.1.max(level);
        e.2 = round1(e.2 + pct);
        e.3.push(json!([level, level, round1(pct)]));
    }
    let mut out: Vec<(f64, Value)> = order
        .iter()
        .map(|sp| {
            let (lo, hi, chance, slots) = by.remove(sp).unwrap();
            (chance, json!({"species": sp, "name": (n.species)(*sp), "min": lo, "max": hi, "chance": chance, "slots": slots}))
        })
        .collect();
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap()); // stable, like sorted(key=-chance)
    out.into_iter().map(|x| x.1).collect()
}

fn can_fish(rom: &Gb1Rom, m: &MapInfo) -> bool {
    let mut o = rom.at("WaterTilesets");
    let mut sets = Vec::new();
    while rom.data[o] != 0xFF {
        sets.push(rom.data[o]);
        o += 1;
    }
    sets.contains(&m.tileset) && tiles_of(rom, m).contains(&WATER_TILE)
}

fn fishing(rom: &Gb1Rom, m: &MapInfo, n: &Names) -> Vec<Value> {
    let d = &rom.data;
    let mut out = Vec::new();
    let o = rom.at("ItemUseOldRod");
    let k = (o..o + 16).find(|&i| d[i] == 0x01).unwrap();
    out.push(json!({"method": "old_rod", "label": "Old Rod", "rate": 0, "mons": mons(&[(d[k + 2], d[k + 1])], &[1], 1, n)}));
    let g = rom.at("GoodRodMons");
    out.push(json!({"method": "good_rod", "label": "Good Rod", "rate": 0, "note": "Bites half the time",
                    "mons": mons(&[(d[g], d[g + 1]), (d[g + 2], d[g + 3])], &[1, 1], 2, n)}));
    if rom.has("SuperRodData") {
        let mut o = rom.at("SuperRodData");
        while d[o] != 0xFF {
            if d[o] == m.id {
                let p = rom.ptr(rom.bank("SuperRodData"), o + 1);
                let cnt = d[p] as usize;
                let slots: Vec<(u8, u8)> = (0..cnt).map(|i| (d[p + 1 + 2 * i], d[p + 2 + 2 * i])).collect();
                out.push(json!({"method": "super_rod", "label": "Super Rod", "rate": 0, "note": "Bites half the time",
                                "mons": mons(&slots, &vec![1; cnt], cnt as u32, n)}));
                break;
            }
            o += 3;
        }
    } else {
        let mut o = rom.at("SuperRodFishingSlots");
        while d[o] != 0xFF {
            if d[o] == m.id {
                let slots: Vec<(u8, u8)> = (0..4).map(|i| (d[o + 2 + 2 * i], d[o + 1 + 2 * i])).collect();
                out.push(json!({"method": "super_rod", "label": "Super Rod", "rate": 0, "mons": mons(&slots, &YELLOW_SUPER_ROD_ODDS, 256, n)}));
                break;
            }
            o += 9;
        }
    }
    out
}

/// Every map's encounter tables: {key: {"methods": [...]}}, in map order.
pub fn read_wild(rom: &Gb1Rom, maps: &super::maps::Maps, grids: &std::collections::HashMap<u8, Grid>, n: &Names) -> Map<String, Value> {
    let d = &rom.data;
    let mut out = Map::new();
    let ptrs = rom.at("WildDataPointers");
    for m in maps.values() {
        let mut o = rom.ptr(rom.bank("WildDataPointers"), ptrs + 2 * m.id as usize);
        let mut methods = Vec::new();
        let rate = d[o];
        o += 1;
        if rate != 0 {
            let slots: Vec<(u8, u8)> = (0..10).map(|i| (d[o + 2 * i], d[o + 2 * i + 1])).collect();
            o += 20;
            let label = if !anywhere(m) { "Grass" } else if m.tileset == CAVERN { "Cave" } else { "Walking around" };
            methods.push(json!({"method": "land", "label": label, "rate": rate, "mons": mons(&slots, &GRASS_ODDS, 256, n)}));
        }
        let rate = d[o];
        if rate != 0 {
            let slots: Vec<(u8, u8)> = (0..10).map(|i| (d[o + 1 + 2 * i], d[o + 2 + 2 * i])).collect();
            methods.push(json!({"method": "water", "label": "Surfing", "rate": rate, "mons": mons(&slots, &GRASS_ODDS, 256, n)}));
        }
        if can_fish(rom, m) {
            let mut rods = fishing(rom, m, n);
            if !shore(&grids[&m.id]).contains(&true) {
                for r in rods.iter_mut() {
                    r["quirk"] = json!("The game lets you fish here, but no water here is beside a step you can stand on, so it never happens.");
                }
            }
            methods.extend(rods);
        }
        if !methods.is_empty() {
            out.insert(m.key(), json!({"methods": methods}));
        }
    }
    out
}
