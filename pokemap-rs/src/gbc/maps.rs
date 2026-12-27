//! Gold, Silver and Crystal's maps: headers, blocks, connections and events, named and laid out
//! into worlds. A port of backend/gbc/maps.py (the drawing is in render.rs).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use super::rom::GbcRom;
use super::tables;

pub const TOWN: u8 = 1;
pub const ROUTE: u8 = 2;
pub const INDOOR: u8 = 3;
pub const CAVE: u8 = 4;
pub const DUNGEON: u8 = 7;
const NORTH: u8 = 8;
const SOUTH: u8 = 4;
const WEST: u8 = 2;
const EAST: u8 = 1;
pub const SPRITE_VARS: u8 = 0xF0;
const VARIABLESPRITE: u8 = 0x6C;
const SETEVENT: u8 = 0x33;
pub const ENDS: [u8; 8] = [0x05, 0x0C, 0x51, 0x52, 0x8F, 0x90, 0x91, 0x92];

fn kind_of(tileset: u8) -> &'static str {
    match tileset {
        4 | 15 => "house",
        5 => "Player's house",
        6 => "Pokémon Center",
        7 => "gate",
        8 => "port",
        9 => "lab",
        11 => "Poké Mart",
        12 => "mansion",
        13 => "Game Corner",
        16 => "station",
        19 => "Player's room",
        _ => "",
    }
}

/// "NEW BARK TOWN" -> "New Bark Town", "MT.MORTAR" -> "Mt. Mortar".
fn nice(name: &str) -> String {
    let spaced = name.replace('.', ". ");
    let words: Vec<String> = spaced.split_whitespace().map(|w| {
        if w == "S.S." { w.to_string() } else {
            let mut cs = w.chars();
            cs.next().map(|f| f.to_uppercase().collect::<String>() + &cs.as_str().to_lowercase()).unwrap_or_default()
        }
    }).collect();
    let words: Vec<String> = words.iter().enumerate().map(|(i, w)| {
        let l = w.to_lowercase();
        if i > 0 && (l == "of" || l == "the") { l } else { w.clone() }
    }).collect();
    words.join(" ").replace("Pkmn", "Pokémon").replace("S. S. ", "S.S. ")
}

#[derive(Clone)]
pub struct Connection {
    pub direction: u8,
    pub group: u8,
    pub num: u8,
    pub offset: i32,
}

pub struct MapInfo {
    pub key: String,
    pub group: u8,
    pub num: u8,
    pub tileset: u8,
    pub environment: u8,
    pub location: u8,
    pub music: u8, // the header's song (GetMapMusic)
    pub palette: u8,
    pub fish_group: u8,
    pub border: u8,
    pub blocks_w: usize,
    pub blocks_h: usize,
    pub blocks: Vec<u8>,
    pub scripts_bank: u8,
    pub events: usize,
    pub connections: Vec<Connection>,
    pub name: String,
    pub scripts: usize,
}

impl MapInfo {
    pub fn width(&self) -> i32 {
        self.blocks_w as i32 * 2
    }
    pub fn height(&self) -> i32 {
        self.blocks_h as i32 * 2
    }
    pub fn outdoor(&self) -> bool {
        self.environment == TOWN || self.environment == ROUTE
    }
}

/// Maps in the order Python's dict has them (group, then number), by key.
pub struct Maps {
    pub order: Vec<String>,
    pub by_key: HashMap<String, MapInfo>,
}

impl Maps {
    pub fn get(&self, k: &str) -> Option<&MapInfo> {
        self.by_key.get(k)
    }
    pub fn values(&self) -> impl Iterator<Item = &MapInfo> {
        self.order.iter().map(|k| &self.by_key[k])
    }
}

impl std::ops::Index<&str> for Maps {
    type Output = MapInfo;
    fn index(&self, k: &str) -> &MapInfo {
        &self.by_key[k]
    }
}

pub fn read_maps(rom: &GbcRom) -> Maps {
    let d = &rom.data;
    let t = rom.at("MapGroupPointers");
    let bank = rom.bank("MapGroupPointers");
    let starts: Vec<u16> = (0..26).map(|g| rom.u16(t + 2 * g)).collect();
    let mut counts: Vec<usize> = (0..25).map(|g| (starts[g + 1].wrapping_sub(starts[g])) as usize / 9).collect();
    counts.push(rom.int("last_group_maps").unwrap_or(11) as usize);
    let (lm, lm_bank) = (rom.at("Landmarks"), rom.bank("Landmarks"));
    let mut maps = Maps { order: vec![], by_key: HashMap::new() };
    for g in 0..26 {
        for n in 0..counts[g] {
            let h = GbcRom::offset(bank, starts[g].wrapping_add(9 * n as u16));
            let attr = GbcRom::offset(d[h], rom.u16(h + 3));
            let (bw, bh) = (d[attr + 2] as usize, d[attr + 1] as usize);
            let blocks = rom.far(attr + 3);
            let scripts_bank = d[attr + 6];
            let events = GbcRom::offset(scripts_bank, rom.u16(attr + 9));
            let flags = d[attr + 11];
            let mut conns = Vec::new();
            let mut o = attr + 12;
            for bit in [NORTH, SOUTH, WEST, EAST] {
                if flags & bit != 0 {
                    let (y, x) = (rom.s8(o + 8), rom.s8(o + 9));
                    conns.push(Connection { direction: bit, group: d[o], num: d[o + 1], offset: if bit == NORTH || bit == SOUTH { -x } else { -y } });
                    o += 12;
                }
            }
            let location = d[h + 5];
            let key = format!("{}.{}", g + 1, n + 1);
            let name = if location != 0 { nice(&rom.text(GbcRom::offset(lm_bank, rom.u16(lm + 4 * location as usize + 2)), 64)) } else { String::new() };
            let m = MapInfo {
                key: key.clone(), group: (g + 1) as u8, num: (n + 1) as u8, tileset: d[h + 1], environment: d[h + 2], location, music: d[h + 6],
                palette: d[h + 7] & 0x0F, fish_group: d[h + 8], border: d[attr], blocks_w: bw, blocks_h: bh,
                blocks: d[blocks..blocks + bw * bh].to_vec(), scripts_bank, events, connections: conns, name,
                scripts: GbcRom::offset(scripts_bank, rom.u16(attr + 7)),
            };
            maps.order.push(key.clone());
            maps.by_key.insert(key, m);
        }
    }
    maps
}

/// What a new game's InitializeEventsScript sets: {sprite: the sprite it starts as} and the
/// event flags it sets.
pub fn new_game(rom: &GbcRom) -> (BTreeMap<u8, u8>, HashSet<u16>) {
    let d = &rom.data;
    let (mut sprites, mut flags) = (BTreeMap::new(), HashSet::new());
    if rom.has("InitializeEventsScript") {
        let mut o = rom.at("InitializeEventsScript");
        for _ in 0..400 {
            let (op, size) = rom.op(o);
            if op == VARIABLESPRITE {
                sprites.insert(SPRITE_VARS.wrapping_add(d[o + 1]), d[o + 2]);
            } else if op == SETEVENT {
                flags.insert(rom.u16(o + 1));
            }
            if ENDS.contains(&op) || op == 0xFF {
                break;
            }
            o += 1 + size;
        }
    }
    (sprites, flags)
}

pub struct Warp {
    pub x: i32,
    pub y: i32,
    pub dest: String,
    pub warp_id: i32,
}

pub struct Coord {
    pub x: i32,
    pub y: i32,
    pub scene: u8,
    pub script: u16,
}

pub struct Sign {
    pub x: i32,
    pub y: i32,
    pub kind: u8,
    pub script: usize,
}

#[derive(Clone)]
pub struct Person {
    pub var: Option<u8>,
    pub sprite: u8,
    pub y: i32,
    pub x: i32,
    pub movement: u8,
    pub radius: (u8, u8),
    pub hours: (i32, i32),
    pub palette: u8,
    pub kind: u8,
    pub sight: u8,
    pub script: usize,
    pub flag: u16,
}

pub struct Events {
    pub warps: Vec<Warp>,
    pub coords: Vec<Coord>,
    pub signs: Vec<Sign>,
    pub people: Vec<Person>,
}

/// Warps, scripted spots, signs and people of a map, positions in steps.
pub fn read_events(rom: &GbcRom, m: &MapInfo, var_sprites: &BTreeMap<u8, u8>) -> Events {
    let d = &rom.data;
    let mut o = m.events + 2;
    let mut ev = Events { warps: vec![], coords: vec![], signs: vec![], people: vec![] };
    for _ in 0..d[o] {
        let (y, x, dest, g, n) = (d[o + 1], d[o + 2], d[o + 3], d[o + 4], d[o + 5]);
        ev.warps.push(Warp { x: x as i32, y: y as i32, dest: format!("{g}.{n}"), warp_id: dest as i32 - 1 });
        o += 5;
    }
    o += 1;
    for _ in 0..d[o] {
        ev.coords.push(Coord { x: d[o + 3] as i32, y: d[o + 2] as i32, scene: d[o + 1], script: rom.u16(o + 5) });
        o += 8;
    }
    o += 1;
    for _ in 0..d[o] {
        ev.signs.push(Sign { x: d[o + 2] as i32, y: d[o + 1] as i32, kind: d[o + 3], script: GbcRom::offset(m.scripts_bank, rom.u16(o + 4)) });
        o += 5;
    }
    o += 1;
    for _ in 0..d[o] {
        let e = &d[o + 1..o + 14];
        ev.people.push(Person {
            var: var_sprites.contains_key(&e[0]).then_some(e[0]),
            sprite: *var_sprites.get(&e[0]).unwrap_or(&e[0]),
            y: e[1] as i32 - 4, x: e[2] as i32 - 4, movement: e[3], radius: (e[4] & 0x0F, e[4] >> 4),
            hours: (rom.s8(o + 6), rom.s8(o + 7)), palette: e[7] >> 4, kind: e[7] & 0x0F, sight: e[8],
            script: GbcRom::offset(m.scripts_bank, rom.u16(o + 10)), flag: rom.u16(o + 12),
        });
        o += 13;
    }
    ev
}

/// Indoor maps get the kind of building after the town's name; numbers tell apart several with
/// one name; where the map list is known, each map gets its own name.
pub fn name_maps(rom: &GbcRom, maps: &mut Maps) {
    let order = maps.order.clone();
    for k in &order {
        let m = maps.by_key.get_mut(k).unwrap();
        if m.outdoor() && m.tileset == 8 {
            m.name = format!("{} port", m.name);
        }
        if m.outdoor() || m.environment == CAVE || m.environment == DUNGEON {
            continue;
        }
        let kind = match kind_of(m.tileset) { "" => "building", k => k };
        if !m.name.to_lowercase().contains(&kind.to_lowercase()) {
            m.name = format!("{} {}", m.name, kind).trim().to_string();
        }
    }
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for k in &order {
        let m = &maps.by_key[k];
        let name = if m.name.is_empty() { format!("Map {}", m.key) } else { m.name.clone() };
        match seen.iter_mut().find(|e| e.0 == name) {
            Some(e) => e.1.push(k.clone()),
            None => seen.push((name, vec![k.clone()])),
        }
    }
    for (name, same) in seen {
        let mut outside: Vec<String> = same.iter().filter(|k| maps.by_key[*k].outdoor()).cloned().collect();
        if outside.len() > 1 {
            let towns: Vec<String> = outside.iter().filter(|k| maps.by_key[*k].environment == TOWN).cloned().collect();
            if !towns.is_empty() {
                outside = towns;
            }
        }
        let rest: Vec<String> = same.iter().filter(|k| !(outside.len() == 1 && **k == outside[0])).cloned().collect();
        if outside.len() == 1 {
            maps.by_key.get_mut(&outside[0]).unwrap().name = name.clone();
        }
        let owned = outside.len() == 1;
        for (i, k) in rest.iter().enumerate() {
            maps.by_key.get_mut(k).unwrap().name = if rest.len() == 1 && !owned { name.clone() } else { format!("{} ({})", name, i + 1 + owned as usize) };
        }
    }
    let list = match rom.str("MapNames") {
        "pokegold" => tables::MAP_NAMES,
        "pokecrystal" => tables::CRYSTAL_MAP_NAMES,
        _ => &[],
    };
    for (k, v) in list {
        if let Some(m) = maps.by_key.get_mut(*k) {
            m.name = v.to_string();
        }
    }
}

pub struct Placed {
    pub map: String,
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

/// Outdoor maps joined by their connections into one world each; New Bark Town's (Johto) first.
pub fn build_worlds(maps: &Maps) -> Vec<World> {
    let home = maps.values().find(|m| m.name == "New Bark Town" && m.outdoor()).map(|m| m.key.clone());
    let mut order: Vec<&MapInfo> = maps.values().collect();
    order.sort_by_key(|m| (Some(&m.key) != home.as_ref(), !m.outdoor(), m.group, m.num));
    let mut seen = HashSet::new();
    let mut worlds = Vec::new();
    for root in order {
        if seen.contains(&root.key) {
            continue;
        }
        let mut pos: Vec<(String, i32, i32)> = vec![(root.key.clone(), 0, 0)];
        let mut queue = VecDeque::from([root.key.clone()]);
        seen.insert(root.key.clone());
        while let Some(ak) = queue.pop_front() {
            let a = &maps[ak.as_str()];
            let (ax, ay) = pos.iter().find(|p| p.0 == ak).map(|p| (p.1, p.2)).unwrap();
            for c in &a.connections {
                let bk = format!("{}.{}", c.group, c.num);
                let Some(b) = maps.get(&bk) else { continue };
                if pos.iter().any(|p| p.0 == bk) {
                    continue;
                }
                let (bx, by) = match c.direction {
                    SOUTH => (ax + c.offset, ay + a.height()),
                    NORTH => (ax + c.offset, ay - b.height()),
                    WEST => (ax - b.width(), ay + c.offset),
                    _ => (ax + a.width(), ay + c.offset),
                };
                pos.push((bk.clone(), bx, by));
                seen.insert(bk.clone());
                queue.push_back(bk);
            }
        }
        let minx = pos.iter().map(|p| p.1).min().unwrap();
        let miny = pos.iter().map(|p| p.2).min().unwrap();
        let placed: Vec<Placed> = pos.iter().map(|(k, x, y)| Placed { map: k.clone(), x: x - minx, y: y - miny }).collect();
        let width = placed.iter().map(|p| p.x + maps[p.map.as_str()].width()).max().unwrap();
        let height = placed.iter().map(|p| p.y + maps[p.map.as_str()].height()).max().unwrap();
        let name = if Some(&root.key) == home.as_ref() {
            "Johto".to_string()
        } else if root.outdoor() && placed.len() > 1 {
            let towns: Vec<&MapInfo> = placed.iter().map(|p| &maps[p.map.as_str()]).filter(|m| m.environment == TOWN).collect();
            if towns.iter().any(|t| t.name == "Pallet Town") { "Kanto".into() } else { format!("{} area", towns.first().copied().unwrap_or(root).name) }
        } else {
            root.name.clone()
        };
        worlds.push(World { id: root.key.clone(), name, kind: if root.outdoor() { "overworld" } else { "interior" }, placed, width, height });
    }
    worlds
}
