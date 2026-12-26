//! Maps of Red, Blue and Yellow: headers, connections, warps, signs, people, and how they join into
//! worlds. A port of backend/gb1/maps.py (the drawing is in render.rs).

use std::collections::{HashMap, HashSet, VecDeque};

use super::rom::Gb1Rom;
use super::tables::{self, *};

pub const NORTH: u8 = 8;
pub const SOUTH: u8 = 4;
pub const WEST: u8 = 2;
pub const EAST: u8 = 1;
pub const LAST_MAP: u8 = 0xFF; // a warp back to the map you came from
const TRAINER: u8 = 0x40;
const ITEM: u8 = 0x80;
pub const CEMETERY: u8 = 15;
pub const CAVERN: u8 = 17;
const PAL_ROUTE: u8 = 0x00;
const PAL_GRAYMON: u8 = 0x19;
const PAL_CAVE: u8 = 0x23;

#[derive(Clone)]
pub struct Connection {
    pub direction: u8,
    pub map: u8,
    pub offset: i32, // in steps
}

#[derive(Clone)]
pub struct Warp {
    pub x: i32,
    pub y: i32,
    pub warp_id: usize,
    pub dest: u8,
}

#[derive(Clone)]
pub struct Sign {
    pub x: i32,
    pub y: i32,
    pub text: u8,
}

#[derive(Clone)]
pub struct Person {
    pub sprite: u8,
    pub x: i32,
    pub y: i32,
    pub movement: u8,
    pub facing: u8,
    pub text: u8,
    pub kind: &'static str, // "trainer", "item", "person"
    pub trainer_class: u8,
    pub trainer_id: u8,
    pub item: u8,
}

pub struct MapInfo {
    pub id: u8,
    pub name: String,
    pub tileset: u8,
    pub blocks_w: usize,
    pub blocks_h: usize,
    pub blocks: Vec<u8>,
    pub border: u8,
    pub connections: Vec<Connection>,
    pub warps: Vec<Warp>,
    pub signs: Vec<Sign>,
    pub people: Vec<Person>,
    pub texts: usize,
    pub bank: u8,
    pub script: usize,
    pub header: usize,
    pub objects: usize,
}

impl MapInfo {
    pub fn key(&self) -> String {
        self.id.to_string()
    }
    pub fn width(&self) -> i32 {
        self.blocks_w as i32 * 2
    }
    pub fn height(&self) -> i32 {
        self.blocks_h as i32 * 2
    }
    pub fn outdoor(&self) -> bool {
        self.id < FIRST_INDOOR_MAP
    }
}

pub struct Placed {
    pub map: u8, // map id
    pub x: i32,
    pub y: i32,
}

pub struct World {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub placed: Vec<Placed>,
    pub width: i32,
    pub height: i32,
}

/// Maps by id, in id order (Python's dict of read_maps is in id order too).
pub type Maps = std::collections::BTreeMap<u8, MapInfo>;

pub fn map_names(rom: &Gb1Rom) -> HashMap<u8, String> {
    let mut names: HashMap<u8, String> = tables::MAP_NAMES.iter().map(|(k, v)| (*k, v.to_string())).collect();
    if rom.game == "Yellow" {
        for (k, v) in tables::YELLOW_EXTRA {
            names.insert(*k, v.to_string());
        }
    }
    names
}

pub fn read_maps(rom: &Gb1Rom) -> Maps {
    let d = &rom.data;
    let names = map_names(rom);
    let (ptrs, banks) = (rom.at("MapHeaderPointers"), rom.at("MapHeaderBanks"));
    let mut maps = Maps::new();
    for i in 0..rom.int("maps") as usize {
        let id = i as u8;
        let Some(name) = names.get(&id) else { continue };
        if name.ends_with(" Copy") {
            continue; // leftovers the games never use
        }
        let bank = d[banks + i];
        let h = Gb1Rom::offset(bank, rom.u16(ptrs + 2 * i));
        let (tileset, bh, bw) = (d[h], d[h + 1] as usize, d[h + 2] as usize);
        let blocks = Gb1Rom::offset(bank, rom.u16(h + 3));
        let texts = Gb1Rom::offset(bank, rom.u16(h + 5));
        let flags = d[h + 9];
        let mut conns = Vec::new();
        let mut o = h + 10;
        for bit in [NORTH, SOUTH, WEST, EAST] {
            if flags & bit != 0 {
                let (y, x) = (rom.s8(o + 7), rom.s8(o + 8));
                conns.push(Connection { direction: bit, map: d[o], offset: if bit == NORTH || bit == SOUTH { -x } else { -y } });
                o += 11;
            }
        }
        let mut m = MapInfo {
            id, name: name.clone(), tileset, blocks_w: bw, blocks_h: bh, blocks: d[blocks..blocks + bw * bh].to_vec(),
            border: 0, connections: conns, warps: vec![], signs: vec![], people: vec![], texts, bank,
            script: Gb1Rom::offset(bank, rom.u16(h + 7)), header: h, objects: Gb1Rom::offset(bank, rom.u16(o)),
        };
        read_objects(rom, &mut m);
        maps.insert(id, m);
    }
    maps
}

fn read_objects(rom: &Gb1Rom, m: &mut MapInfo) {
    let d = &rom.data;
    let mut o = m.objects;
    m.border = d[o];
    o += 1;
    for _ in 0..d[o] {
        let (y, x, warp, dest) = (d[o + 1], d[o + 2], d[o + 3], d[o + 4]);
        m.warps.push(Warp { x: x as i32, y: y as i32, warp_id: warp as usize, dest });
        o += 4;
    }
    o += 1;
    for _ in 0..d[o] {
        m.signs.push(Sign { x: d[o + 2] as i32, y: d[o + 1] as i32, text: d[o + 3] });
        o += 3;
    }
    let n = d[o + 1];
    o += 2;
    for _ in 0..n {
        let (sprite, y, x, movement, facing, text) = (d[o], d[o + 1], d[o + 2], d[o + 3], d[o + 4], d[o + 5]);
        let mut p = Person {
            sprite, x: x as i32 - 4, y: y as i32 - 4, movement, facing, text: text & 0x3F, kind: "person",
            trainer_class: 0, trainer_id: 0, item: 0,
        };
        o += 6;
        if text & TRAINER != 0 {
            p.kind = "trainer";
            p.trainer_class = d[o];
            p.trainer_id = d[o + 1];
            o += 2;
        } else if text & ITEM != 0 {
            p.kind = if d[o] != 0 { "item" } else { "person" };
            p.item = d[o];
            o += 1;
        }
        m.people.push(p);
    }
}

/// The outdoor map each map is in (wLastMap): by walking warps in from every outdoor map.
pub fn outside_of(maps: &Maps) -> HashMap<u8, u8> {
    let mut out: HashMap<u8, u8> = HashMap::new();
    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    for m in maps.values().filter(|m| m.outdoor()) {
        out.insert(m.id, m.id);
        queue.push_back(m.id);
        seen.insert(m.id);
    }
    while let Some(a) = queue.pop_front() {
        for w in &maps[&a].warps {
            if maps.contains_key(&w.dest) && seen.insert(w.dest) {
                let o = out[&a];
                out.insert(w.dest, o);
                queue.push_back(w.dest);
            }
        }
    }
    out
}

/// The Super Game Boy palette the game picks for a map (SetPal_Overworld).
pub fn palette_of(m: &MapInfo, outside: Option<&MapInfo>) -> u8 {
    if m.tileset == CEMETERY {
        return PAL_GRAYMON;
    }
    if m.tileset == CAVERN {
        return PAL_CAVE;
    }
    let mut i = m.id;
    if i >= FIRST_INDOOR_MAP {
        if (CERULEAN_CAVE_2F..=CERULEAN_CAVE_1F).contains(&i) || i == BRUNOS_ROOM {
            return PAL_CAVE;
        }
        if i == LORELEIS_ROOM {
            return 1;
        }
        if i == TRADE_CENTER || i == COLOSSEUM {
            return PAL_GRAYMON;
        }
        i = outside.map(|o| o.id).unwrap_or(FIRST_ROUTE_MAP);
    }
    if i < NUM_CITY_MAPS { i + 1 } else { PAL_ROUTE }
}

/// Outdoor maps joined by their connections into one world (Kanto); every other map is a world.
pub fn build_worlds(maps: &Maps) -> Vec<World> {
    let mut seen = HashSet::new();
    let mut worlds = Vec::new();
    let mut order: Vec<u8> = maps.keys().copied().collect();
    order.sort_by_key(|k| (!maps[k].outdoor(), *k));
    for root_id in order {
        if seen.contains(&root_id) {
            continue;
        }
        let root = &maps[&root_id];
        let mut pos: Vec<(u8, i32, i32)> = vec![(root_id, 0, 0)]; // insertion order, like Python's dict
        let mut queue = VecDeque::from([root_id]);
        seen.insert(root_id);
        while let Some(a_id) = queue.pop_front() {
            let a = &maps[&a_id];
            let (ax, ay) = pos.iter().find(|p| p.0 == a_id).map(|p| (p.1, p.2)).unwrap();
            for c in &a.connections {
                let Some(b) = maps.get(&c.map) else { continue };
                if pos.iter().any(|p| p.0 == b.id) {
                    continue;
                }
                let (bx, by) = match c.direction {
                    SOUTH => (ax + c.offset, ay + a.height()),
                    NORTH => (ax + c.offset, ay - b.height()),
                    WEST => (ax - b.width(), ay + c.offset),
                    _ => (ax + a.width(), ay + c.offset),
                };
                pos.push((b.id, bx, by));
                seen.insert(b.id);
                queue.push_back(b.id);
            }
        }
        let minx = pos.iter().map(|p| p.1).min().unwrap();
        let miny = pos.iter().map(|p| p.2).min().unwrap();
        let placed: Vec<Placed> = pos.iter().map(|&(k, x, y)| Placed { map: k, x: x - minx, y: y - miny }).collect();
        let width = placed.iter().map(|p| p.x + maps[&p.map].width()).max().unwrap();
        let height = placed.iter().map(|p| p.y + maps[&p.map].height()).max().unwrap();
        let name = if root.outdoor() && placed.len() > 1 {
            if placed.iter().any(|p| maps[&p.map].name == "Pallet Town") { "Kanto".to_string() } else { format!("{} area", root.name) }
        } else {
            root.name.clone()
        };
        worlds.push(World { id: root.key(), name, kind: if root.outdoor() { "overworld" } else { "interior" }, placed, width, height });
    }
    worlds
}
