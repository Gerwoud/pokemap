//! A loaded FireRed, LeafGreen or Emerald: its worlds, tiles and everything found on its maps,
//! answering every route the way backend/web/gba_game.py and web/routes.py do.

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Value};

use super::encounters::{self, Encounters};
use super::events::MapEvents;
use super::buildings::{read_warps, Warp};
use super::dex::Dex;
use super::items::Items;
use super::sprites::ObjectSprites;
use super::places::{dive_spots, find_fly_spots, find_roamer_routes, roamer_notes, weather_areas, Doors};
use crate::escape::{self, WorldView};
use crate::reach::{self, Area, Atlas, Gate};
use super::npcs::Npcs;
use super::trainers::Trainers;
use super::render::{cycle, Renderer};
use super::rom::{MapInfo, Rom};
use crate::api::Reply;
use crate::tiles::{self, Pyramid, MAX_ZOOM, MIN_ZOOM, TILE};

const DIR_SOUTH: u8 = 1;
const DIR_NORTH: u8 = 2;
const DIR_WEST: u8 = 3;
const DIR_EAST: u8 = 4;

pub struct Placed {
    pub map: String,
    pub x: i32,
    pub y: i32,
}

pub struct World {
    pub id: String,
    pub placed: Vec<Placed>,
    pub width: i32,
    pub height: i32,
    pub kind: &'static str,
    pub name: String,
    pub base: Option<String>,
}

/// Connected maps stitched into worlds, the region's home town's first (render.py: build_worlds).
fn build_worlds(rom: &Rom) -> Vec<World> {
    let maps: Vec<&MapInfo> = rom.maps_in_order().filter(|m| m.width > 1 && m.height > 1).collect();
    let by_key: HashMap<String, &MapInfo> = maps.iter().map(|m| (m.key(), *m)).collect();
    let get = |k: &str| by_key.get(k).copied();
    let home_name = if rom.frlg { "Pallet Town" } else { "Littleroot Town" };
    let home = maps.iter().find(|m| m.name == home_name && (m.map_type == 1 || m.map_type == 2)).map(|m| m.key());
    let mut order: Vec<&MapInfo> = maps.clone();
    order.sort_by_key(|m| (Some(m.key()) != home, m.group, m.num));
    let mut seen = std::collections::HashSet::new();
    let mut worlds = Vec::new();
    for root in order {
        let rk = root.key();
        if seen.contains(&rk) {
            continue;
        }
        let mut pos: Vec<(String, i32, i32)> = vec![(rk.clone(), 0, 0)];
        let mut queue = VecDeque::from([rk.clone()]);
        seen.insert(rk.clone());
        while let Some(ak) = queue.pop_front() {
            let a = get(&ak).unwrap();
            let (ax, ay) = pos.iter().find(|p| p.0 == ak).map(|p| (p.1, p.2)).unwrap();
            for c in &a.connections {
                let bk = format!("{}.{}", c.group, c.num);
                let Some(b) = get(&bk) else { continue };
                if ![DIR_SOUTH, DIR_NORTH, DIR_WEST, DIR_EAST].contains(&c.direction) || pos.iter().any(|p| p.0 == bk) {
                    continue;
                }
                let (bx, by) = match c.direction {
                    DIR_SOUTH => (ax + c.offset, ay + a.height),
                    DIR_NORTH => (ax + c.offset, ay - b.height),
                    DIR_WEST => (ax - b.width, ay + c.offset),
                    _ => (ax + a.width, ay + c.offset),
                };
                pos.push((bk.clone(), bx, by));
                seen.insert(bk.clone());
                queue.push_back(bk);
            }
        }
        let minx = pos.iter().map(|p| p.1).min().unwrap();
        let miny = pos.iter().map(|p| p.2).min().unwrap();
        let placed: Vec<Placed> = pos.iter().map(|(k, x, y)| Placed { map: k.clone(), x: x - minx, y: y - miny }).collect();
        let width = placed.iter().map(|p| p.x + get(&p.map).unwrap().width).max().unwrap();
        let height = placed.iter().map(|p| p.y + get(&p.map).unwrap().height).max().unwrap();
        let connected = placed.len() > 1 || matches!(root.map_type, 1..=3);
        let name = if Some(&rk) == home.as_ref() {
            (if rom.frlg { "Kanto" } else { "Hoenn" }).to_string()
        } else if connected {
            let town = placed.iter().map(|p| get(&p.map).unwrap()).find(|m| m.map_type == 1 || m.map_type == 2);
            format!("{} area", town.unwrap_or(root).name)
        } else {
            root.name.clone()
        };
        worlds.push(World { id: rk, placed, width, height, kind: if connected { "overworld" } else { "interior" }, name, base: None });
    }
    // Number interiors that share a name (e.g. multiple Mt. Moon floors).
    let mut counts: HashMap<String, usize> = HashMap::new();
    for w in &worlds {
        *counts.entry(w.name.clone()).or_default() += 1;
    }
    let mut idx: HashMap<String, usize> = HashMap::new();
    for w in worlds.iter_mut() {
        if counts[&w.name] > 1 {
            let i = idx.entry(w.name.clone()).or_default();
            *i += 1;
            w.name = format!("{} ({})", w.name, i);
        }
    }
    worlds
}

// The towns you start in (pret: MAP_PALLET_TOWN, MAP_LITTLEROOT_TOWN)
const PALLET_TOWN: &str = "3.0";
const LITTLEROOT_TOWN: &str = "0.9";
// The story's blocks and rides that decide which way round you go (reach.rs). Saffron's guards want tea, from
// Celadon; Snorlax sleeps until you have the Poké Flute, from Lavender.
const LAVENDER_TOWN: &str = "3.4";
const CELADON_CITY: &str = "3.6";
const SAFFRON_GATES: [&str; 4] = ["17.1", "18.0", "19.0", "20.0"]; // on Routes 5, 6, 7 and 8
const SNORLAX: i64 = 143;
// Bill takes you to One Island once you've beaten Blaine on Cinnabar; the ferry goes on to the others.
const SEVII_FERRY: [(&str, &str); 7] = [("3.8", "3.12"), ("3.12", "3.13"), ("3.12", "3.14"), ("3.12", "3.15"), ("3.12", "3.16"), ("3.12", "3.17"), ("3.12", "3.18")];
// Mr. Briney sails from Route 104 to Dewford, and from there to Slateport.
const BRINEYS_BOAT: [(&str, &str); 2] = [("0.19", "0.11"), ("0.11", "0.1")];

pub struct GbaGame {
    pub rom: Rom,
    pub worlds: Vec<World>,
    pub world_of_map: WorldOfMap,
    pub copies: Vec<(String, String, i32, i32)>, // copy, the joined map, where it sits in the copy
    drawing: Renderer,
    pyramid: Pyramid,
    anim_tiles: HashMap<(String, i32, i64, i64), Option<Vec<u8>>>,
    pub enc: Encounters,
    pub items: Items,
    pub trainers: Option<Trainers>,
    pub npcs: Npcs,
    pub events: MapEvents,
    doors: Doors,
    escapes: Option<HashMap<String, (String, i32, i32)>>,
    atlas: Option<Atlas>,
    fly_roamers: Option<(Vec<Value>, Value)>,
    sprites: ObjectSprites,
    pub dex: Option<Dex>,
    battle: Option<Option<Value>>,
    battle_art: Option<Option<super::art::BattleArt>>,
    summary_art: Option<Option<super::art::SummaryArt>>,
    bases: Option<super::bases::SecretBases>,
    songs: Option<Option<usize>>, // gSongTable, found when the music is first asked for
}

impl GbaGame {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let rom = Rom::new(data)?;
        let mut worlds = build_worlds(&rom);
        let mut world_of_map = WorldOfMap::default();
        for w in &worlds {
            for p in &w.placed {
                world_of_map.set(p.map.clone(), (w.id.clone(), p.x, p.y));
            }
        }
        let copies = join_copies(&rom, &mut worlds, &mut world_of_map);
        let mut enc = Encounters::new(&rom);
        if let Some((key, _)) = super::mirage::find_mirage(&rom) {
            // Route 130's grass is only there on Mirage Island
            if let Some(methods) = enc.by_map.get_mut(&key).and_then(|e| e["methods"].as_array_mut()) {
                for meth in methods.iter_mut().filter(|m| m["method"] == "land") {
                    meth["label"] = serde_json::json!("Mirage Island grass");
                }
            }
        }
        let items = Items::new(&rom);
        let item_names: std::collections::BTreeMap<i64, String> = items.items.iter().map(|(&k, v)| (k, v.name.clone())).collect();
        let mut walker = super::scripts::ScriptWalker::new(411, 400);
        let trainers = Trainers::new(&rom, &mut walker, enc.species_names.clone(), item_names.clone(), items.move_names_base);
        let species = |s: i64| enc.name(s);
        let events = MapEvents::new(&rom, &mut walker, &species, &items.items);
        let npcs = Npcs::new(&rom, walker, items.ball_gfx_id, items.move_names_base, trainers.as_ref(), &item_names, &species);
        let dex = Some(Dex::new(&rom, enc.species_names.clone(), item_names.clone(), items.move_names_base)).filter(|d| d.stats.is_some());
        let bases = super::bases::SecretBases::new(&rom);
        let doors = Doors::new(&rom);
        let sprites = ObjectSprites::new(&rom);
        super::buildings::name_worlds(&rom, &mut worlds, &world_of_map, &npcs, &events, trainers.as_ref());
        Ok(GbaGame { rom, worlds, world_of_map, copies, drawing: Renderer::new(true), pyramid: Pyramid::default(), anim_tiles: HashMap::new(), enc, items, trainers, npcs, events,
                     doors, escapes: None, atlas: None, fly_roamers: None, sprites, dex, battle: None, battle_art: None, summary_art: None, bases, songs: None })
    }

    pub fn summary(&self, id: &str, file: &str, counterpart: Option<&str>) -> Value {
        let head = self.rom.code.get(..3).unwrap_or("");
        let game = match head { "BPR" => "FireRed", "BPG" => "LeafGreen", "BPE" => "Emerald", "AXV" => "Ruby", "AXP" => "Sapphire", _ => self.rom.title.as_str() };
        let worlds: Vec<Value> = self.worlds.iter().map(|w| json!({
            "id": w.id, "name": w.name, "base": w.base, "kind": w.kind, "width": w.width, "height": w.height,
            "maps": w.placed.iter().map(|p| json!({"key": p.map, "name": self.rom.map(&p.map).unwrap().name})).collect::<Vec<_>>(),
        })).collect();
        let mut out = json!({"id": id, "file": file, "title": self.rom.title, "code": self.rom.code, "version": self.rom.version,
                             "mapCount": self.rom.maps.len(), "game": game, "counterpart": counterpart,
                             "region": if self.rom.frlg { "Kanto" } else { "Hoenn" }, "secretBases": self.bases.is_some(),
                             "mirage": super::mirage::find_mirage(&self.rom).is_some(), "battle": true,
                             "worldPicture": true});
        out["player"] = json!(if self.rom.frlg { [0, 7] } else { [0, 89] });
        out["worlds"] = json!(worlds);
        out
    }

    fn is_outside(&self, wi: usize) -> bool {
        let w = &self.worlds[wi];
        wi == 0 || (w.kind == "overworld" && w.placed.iter().any(|p| matches!(self.rom.map(&p.map).unwrap().map_type, 1 | 2)))
    }

    fn views(&self) -> Vec<WorldView> {
        (0..self.worlds.len()).map(|i| {
            let w = &self.worlds[i];
            WorldView { id: w.id.clone(), name: w.name.clone(), outside: self.is_outside(i),
                        placed: w.placed.iter().map(|p| { let m = self.rom.map(&p.map).unwrap(); (m.name.clone(), p.x, p.y, m.width, m.height) }).collect() }
        }).collect()
    }

    /// Where a warp into map `key` lands.
    fn arrival(&self, key: &str, warp_id: u8) -> (i32, i32) {
        let dm = self.rom.map(key).unwrap();
        let there = read_warps(&self.rom, dm);
        match there.get(warp_id as usize) {
            Some(t) => (t.x as i32, t.y as i32),
            None => (dm.width / 2, dm.height / 2),
        }
    }

    fn links(&self) -> Vec<(String, i32, i32, String, i32, i32)> {
        let mut out = Vec::new();
        for key in &self.world_of_map.order {
            let (w, px, py) = self.world_of_map.get(key).unwrap().clone();
            for wp in read_warps(&self.rom, self.rom.map(key).unwrap()) {
                let Some((dw, dx, dy)) = self.world_of_map.get(&wp.dest).cloned() else { continue };
                if dw == w {
                    continue;
                }
                let (tx, ty) = self.arrival(&wp.dest, wp.warp_id);
                out.push((w.clone(), px + wp.x as i32, py + wp.y as i32, dw, dx + tx, dy + ty));
            }
        }
        out
    }

    fn world_name(&self, id: &str) -> (&str, usize) {
        let w = self.worlds.iter().find(|w| w.id == id).unwrap();
        (&w.name, w.placed.len())
    }

    /// A map's doors and exits, placed at (px, py) in its world.
    fn warps(&self, m: &MapInfo, px: i32, py: i32) -> Vec<Value> {
        let all: Vec<Warp> = read_warps(&self.rom, m);
        let dead = self.doors.dead_warps(&self.rom, m, &all);
        let mut out = Vec::new();
        for (i, wp) in all.iter().enumerate() {
            if dead.contains(&i) {
                continue;
            }
            let mut e = json!({"x": px as i64 + wp.x, "y": py as i64 + wp.y, "destMap": wp.dest});
            if let Some(door) = self.doors.door_at(&self.rom, m, wp.x, wp.y) {
                e["door"] = json!(door);
                e["doorUrl"] = json!(format!("door/{}/{}/{}.png", m.key(), wp.x, wp.y));
            }
            if let Some(a) = self.doors.arrow_at(&self.rom, m, wp.x, wp.y) {
                e["arrow"] = json!(a);
            }
            if let Some((dw, dx, dy)) = self.world_of_map.get(&wp.dest) {
                let (tx, ty) = self.arrival(&wp.dest, wp.warp_id);
                let (wname, n) = self.world_name(dw);
                let name = if n > 1 { self.rom.map(&wp.dest).unwrap().name.clone() } else { wname.to_string() };
                e["destWorld"] = json!(dw);
                e["destName"] = json!(name);
                e["destX"] = json!(dx + tx);
                e["destY"] = json!(dy + ty);
            }
            out.push(e);
        }
        out
    }

    fn world_detail(&mut self, wi: usize) -> Value {
        let placed: Vec<(String, i32, i32)> = self.worlds[wi].placed.iter().map(|p| (p.map.clone(), p.x, p.y)).collect();
        let mut maps = Vec::new();
        for (key, px, py) in placed {
            let m = self.rom.map(&key).unwrap().clone();
            let mut warps = self.warps(&m, px, py);
            for (src, dst, ax, ay) in &self.copies {
                if *dst == key {
                    let sm = self.rom.map(src).unwrap();
                    warps.extend(self.warps(sm, px - ax, py - ay));
                }
            }
            let mut dives = Vec::new();
            for sp in dive_spots(&self.rom, &m) {
                let dest = sp["dest"].as_str().unwrap().to_string();
                let Some((dw, dx, dy)) = self.world_of_map.get(&dest).cloned() else { continue };
                let (wname, n) = self.world_name(&dw);
                let name = if n > 1 { self.rom.map(&dest).unwrap().name.clone() } else { wname.to_string() };
                let (sx, sy) = (sp["x"].as_i64().unwrap(), sp["y"].as_i64().unwrap());
                dives.push(json!({"x": px as i64 + sx, "y": py as i64 + sy, "kind": sp["kind"], "destWorld": dw, "destName": name,
                                  "destX": dx as i64 + sp.get("destX").and_then(|v| v.as_i64()).unwrap_or(sx),
                                  "destY": dy as i64 + sp.get("destY").and_then(|v| v.as_i64()).unwrap_or(sy)}));
            }
            let mut spawns = Vec::new();
            if let Some(e) = self.enc.by_map.get(&key).cloned() {
                for mut sp in encounters::spawns(&mut self.rom, &key, &e) {
                    sp["x"] = json!(px as i64 + sp["x"].as_i64().unwrap());
                    sp["y"] = json!(py as i64 + sp["y"].as_i64().unwrap());
                    sp["map"] = json!(key);
                    spawns.push(sp);
                }
            }
            let areas = weather_areas(&self.rom, &mut self.npcs.walker, &m);
            maps.push(json!({"key": key, "name": m.name, "x": px, "y": py, "w": m.width, "weatherAreas": areas,
                             "spawns": spawns, "dives": dives, "h": m.height, "mapType": m.map_type,
                             "weather": self.rom.data[m.header_offset + 22], "warps": warps,
                             "primaryTileset": format!("{:#010x}", m.primary + 0x0800_0000),
                             "secondaryTileset": format!("{:#010x}", m.secondary + 0x0800_0000)}));
        }
        if self.escapes.is_none() {
            self.escapes = Some(escape::find(&self.links(), &self.views()));
        }
        let esc = escape::escape(self.escapes.as_ref().unwrap(), &self.views(), wi);
        let w = &self.worlds[wi];
        json!({"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
               "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": 16 * 1000 / 60, "maps": maps, "escape": esc})
    }

    /// People, signs and obstacles; a copied town's onto the map the routes join (gba_game.py: npcs_json).
    fn npcs_json(&mut self) -> Value {
        if self.fly_roamers.is_none() {
            let routes = find_roamer_routes(&self.rom);
            let (notes, level) = roamer_notes(&self.rom, &|s| self.enc.name(s));
            let who: serde_json::Map<String, Value> = if routes.is_empty() { Default::default() } else { notes.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect() };
            self.fly_roamers = Some((find_fly_spots(&self.rom), json!({"routes": routes, "who": who, "level": level})));
        }
        let mut maps = self.npcs.by_map.clone();
        for (src, dst, ax, ay) in &self.copies {
            let Some(things) = maps.shift_remove(src) else { continue };
            let t = self.rom.map(dst).unwrap();
            let (ax, ay) = (*ax as i64, *ay as i64);
            let mut mine = maps.get(dst).cloned().unwrap_or_else(|| json!({}));
            for (kind, list) in things.as_object().unwrap() {
                let Some(list) = list.as_array() else {
                    continue;
                };
                let mut all: Vec<Value> = mine.get(kind).and_then(|v| v.as_array()).cloned().unwrap_or_default();
                for e in list {
                    let (Some(x), Some(y)) = (e.get("x").and_then(|v| v.as_i64()), e["y"].as_i64()) else { continue };
                    if 0 <= x - ax && x - ax < t.width as i64 && 0 <= y - ay && y - ay < t.height as i64 {
                        let mut e = e.clone();
                        e["x"] = json!(x - ax);
                        e["y"] = json!(y - ay);
                        all.push(e);
                    }
                }
                mine[kind.as_str()] = json!(all);
            }
            maps.insert(dst.clone(), mine);
        }
        let (fly, roamers) = self.fly_roamers.clone().unwrap();
        json!({"maps": maps, "badges": self.npcs.badges_json(&self.rom, self.trainers.as_ref()), "fly": fly, "roamers": roamers})
    }

    // ----- what a field move opens (reach.rs) -----
    fn atlas(&mut self) -> Atlas {
        let mut out = Atlas::new(if self.rom.frlg { PALLET_TOWN } else { LITTLEROOT_TOWN }.to_string());
        for key in self.world_of_map.order.clone() {
            let (world, x, y) = self.world_of_map.get(&key).unwrap().clone();
            let (_, _, enc, _) = encounters::map_grids(&mut self.rom, &key);
            let m = self.rom.map(&key).unwrap();
            for wp in self.warps(m, x, y) {
                let (Some(to), Some(tx), Some(ty)) = (wp["destWorld"].as_str(), wp["destX"].as_i64(), wp["destY"].as_i64()) else { continue };
                out.doors.push(((world.clone(), wp["x"].as_i64().unwrap() as i32, wp["y"].as_i64().unwrap() as i32), (to.to_string(), tx as i32, ty as i32), 0));
            }
            if self.copies.iter().any(|c| c.0 == key) {
                continue; // its ground is the other copy's
            }
            for (a, b, dive) in super::ground::dives(&self.rom, m) {
                let Some((to, tx, ty)) = self.world_of_map.get(&b.0) else { continue };
                out.doors.push(((world.clone(), x + a.0, y + a.1), (to.clone(), tx + b.1, ty + b.2), reach::bit("dive") | if dive { reach::bit("surf") } else { 0 }));
            }
            out.areas.push(Area { key: key.clone(), world, x, y, w: m.width, h: m.height, town: matches!(m.map_type, 1 | 2), cells: super::ground::cells(&self.rom, m, &enc), floors: None, apart: vec![] });
        }
        let people = self.npcs_json()["maps"].clone();
        out.note_obstacles(&people);
        for (id, v) in [("surf", &self.npcs.surf), ("dive", &self.npcs.dive)] {
            if let Some(v) = v.as_ref() {
                out.add_move(id, v);
            }
        }
        out.note_things(&people, &["npcs"]);
        for route in ["items", "events", "trainers"] {
            if let Some(Reply::Json(v)) = self.answer(&[route], "") {
                out.note_things(&v["maps"], &[]);
                if route == "events" && self.rom.frlg {
                    out.sleeper(&v["maps"], SNORLAX, LAVENDER_TOWN);
                }
            }
        }
        if self.rom.frlg {
            out.gates.extend(SAFFRON_GATES.iter().map(|g| Gate { map: g.to_string(), step: None, key: CELADON_CITY.into() }));
        }
        let rides: &[(&str, &str)] = if self.rom.frlg { &SEVII_FERRY } else { &BRINEYS_BOAT };
        out.rides = rides.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        out
    }

    fn terrain(&mut self, key: &str) -> (usize, usize, Vec<u8>) {
        let (w, h, enc, _) = encounters::map_grids(&mut self.rom, key);
        let m = self.rom.map(key).unwrap();
        let beh = super::npcs::tile_behaviors(&self.rom, m);
        let blocked: Vec<bool> = (0..w * h).map(|k| (self.rom.u16(m.blocks_ptr + k * 2) >> 10) & 3 != 0).collect();
        let water: Vec<bool> = enc.iter().map(|&e| e == 2).collect();
        let grass: Vec<bool> = (0..w * h).map(|i| enc[i] == 1 && beh[i] == 0x02).collect();
        let mut ledges = Vec::new();
        for (b, d) in [(0x38, "right"), (0x39, "left"), (0x3A, "up"), (0x3B, "down")] {
            ledges.extend((0..w * h).filter(|&i| beh[i] == b).map(|i| (i / w, i % w, d)));
        }
        crate::terrain::paint(w, h, &blocked, &water, &grass, &ledges)
    }

    fn tile_info(&mut self, key: &str) -> Value {
        let (w, h, enc, _) = encounters::map_grids(&mut self.rom, key);
        let m = self.rom.map(key).unwrap();
        let beh = super::npcs::tile_behaviors(&self.rom, m);
        let blocks: Vec<u16> = (0..w * h).map(|k| self.rom.u16(m.blocks_ptr + k * 2)).collect();
        let mut kinds = beh.clone();
        kinds.sort();
        kinds.dedup();
        let names: serde_json::Map<String, Value> = kinds.iter().map(|&b| (b.to_string(), json!(match b {
            0x00 => "normal".to_string(), 0x02 => "tall grass".into(), 0x13 => "waterfall".into(),
            0x38 => "ledge (jump right)".into(), 0x39 => "ledge (jump left)".into(), 0x3A => "ledge (jump up)".into(), 0x3B => "ledge (jump down)".into(),
            b => format!("behavior {b:#04x}"),
        }))).collect();
        json!({"w": w, "h": h, "metatile": blocks.iter().map(|b| b & 0x3FF).collect::<Vec<_>>(),
               "collision": blocks.iter().map(|b| (b >> 10) & 3).collect::<Vec<_>>(), "elevation": blocks.iter().map(|b| b >> 12).collect::<Vec<_>>(),
               "behavior": beh, "encounter": enc, "behaviorNames": names})
    }

    fn encounter_mask(&mut self, key: &str, group: &str, colour: &str) -> Option<(usize, usize, Vec<u8>)> {
        let m = self.rom.map(key).unwrap();
        let (w, h) = (m.width as usize, m.height as usize);
        let mask = if group == "rock_smash" {
            let mut mask = vec![false; w * h];
            for ob in self.npcs.by_map.get(key).and_then(|e| e["obstacles"].as_array()).into_iter().flatten() {
                let (x, y) = (ob["x"].as_i64().unwrap_or(-1), ob["y"].as_i64().unwrap_or(-1));
                if ob.get("move") == Some(&json!(249)) && 0 <= y && y < h as i64 && 0 <= x && x < w as i64 {
                    mask[y as usize * w + x as usize] = true;
                }
            }
            mask
        } else {
            encounters::tile_mask(&mut self.rom, key, group)?
        };
        // bytes.fromhex: pairs of hex digits (spaces allowed between them), else yellow
        let hex: String = colour.chars().filter(|c| *c != ' ').collect();
        let rgb: Vec<u8> = (hex.len() % 2 == 0 && hex.is_ascii()).then(|| (0..hex.len() / 2).map(|k| u8::from_str_radix(&hex[k * 2..k * 2 + 2], 16).ok()).collect::<Option<Vec<u8>>>()).flatten()
            .unwrap_or(vec![0xf2, 0xc9, 0x4c]);
        let mut out = vec![0u8; w * h * 4];
        for i in (0..w * h).filter(|&i| mask[i]) {
            for (c, v) in rgb.iter().take(3).enumerate() {
                out[i * 4 + c] = *v;
            }
            out[i * 4 + 3] = 255;
        }
        Some((w, h, out))
    }

    /// Mirage Island as an overlay: the box of blocks that differ, its picture, its grass cells.
    fn mirage_parts(&mut self) -> Option<((usize, usize, usize, usize), Vec<u8>, Vec<(i64, i64)>)> {
        let (key, ptr) = super::mirage::find_mirage(&self.rom)?;
        let m = self.rom.map(&key).unwrap().clone();
        let (w, h) = (m.width as usize, m.height as usize);
        let cur: Vec<u16> = (0..w * h).map(|k| self.rom.u16(m.blocks_ptr + k * 2) & 0x3FF).collect();
        let alt: Vec<u16> = (0..w * h).map(|k| self.rom.u16(ptr + k * 2) & 0x3FF).collect();
        let diff: Vec<bool> = (0..w * h).map(|i| cur[i] != alt[i]).collect();
        let xs = (0..w * h).filter(|&i| diff[i]).map(|i| i % w);
        let ys = (0..w * h).filter(|&i| diff[i]).map(|i| i / w);
        let (x0, x1, y0, y1) = (xs.clone().min()?, xs.max()? + 1, ys.clone().min()?, ys.max()? + 1);
        let (pw, ph) = (x1 - x0, y1 - y0);
        let part: Vec<u16> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (y, x))).map(|(y, x)| alt[y * w + x]).collect();
        let mt = self.drawing.metatiles(&self.rom, m.primary, m.secondary, None);
        let rgb = Renderer::compose(&mt, &part, pw, ph);
        let mut img = vec![0u8; pw * 16 * ph * 16 * 4];
        for y in 0..ph * 16 {
            for x in 0..pw * 16 {
                let (i, o) = (y * pw * 16 + x, (y * pw * 16 + x) * 4);
                img[o..o + 3].copy_from_slice(&rgb[i * 3..i * 3 + 3]);
                img[o + 3] = if diff[(y0 + y / 16) * w + x0 + x / 16] { 255 } else { 0 };
            }
        }
        let beh = self.rom.metatile_behaviors(&m);
        let grass = (0..w * h).filter(|&i| diff[i] && beh.get(alt[i] as usize) == Some(&0x02)).map(|i| ((i % w) as i64, (i / w) as i64)).collect();
        Some(((x0, y0, x1, y1), img, grass))
    }

    fn mirage(&mut self) -> Option<Value> {
        let (key, _) = super::mirage::find_mirage(&self.rom)?;
        let ((x0, y0, x1, y1), _, grass) = self.mirage_parts()?;
        let mut out = json!({"map": key, "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0, "spawns": []});
        if let Some(e) = self.enc.by_map.get(&key) {
            if !grass.is_empty() {
                let land: Vec<Value> = e["methods"].as_array().into_iter().flatten().filter(|x| x["method"] == "land").cloned().collect();
                out["spawns"] = json!(crate::spawns::place_spawns(&key, &json!({"methods": land}), &grass, &[], &[]));
            }
        }
        Some(out)
    }

    /// The whole world as one picture; smaller maps drawn last win any overlap.
    fn world_png(&mut self, wi: usize) -> (usize, usize, Vec<u8>) {
        let w = &self.worlds[wi];
        let (iw, ih) = (w.width as usize * 16, w.height as usize * 16);
        let mut img = vec![0u8; iw * ih * 4];
        let mut placed: Vec<(String, i32, i32)> = w.placed.iter().map(|p| (p.map.clone(), p.x, p.y)).collect();
        placed.sort_by_key(|p| { let m = self.rom.map(&p.0).unwrap(); -(m.width * m.height) });
        for (key, px, py) in placed {
            let m = self.rom.map(&key).unwrap();
            let pic = self.drawing.render_map(&self.rom, m);
            let (mw, mh) = (m.width as usize * 16, m.height as usize * 16);
            for y in 0..mh {
                let row = (py as usize * 16 + y) * iw + px as usize * 16;
                for x in 0..mw {
                    let (o, i) = ((row + x) * 4, (y * mw + x) * 3);
                    img[o..o + 3].copy_from_slice(&pic[i..i + 3]);
                    img[o + 3] = 255;
                }
            }
        }
        (iw, ih, img)
    }

    fn world(&self, id: &str) -> Option<usize> {
        self.worlds.iter().position(|w| w.id == id)
    }

    fn native_tile(rom: &Rom, drawing: &mut Renderer, w: &World, tx: i64, ty: i64) -> Option<Vec<u8>> {
        let s = TILE as i64;
        let (x0, y0) = (tx * s, ty * s);
        let mut out: Option<Vec<u8>> = None;
        for p in &w.placed {
            let m = rom.map(&p.map).unwrap();
            let (px, py) = (p.x as i64 * 16, p.y as i64 * 16);
            let (pw, ph) = (m.width as i64 * 16, m.height as i64 * 16);
            let (ix0, iy0, ix1, iy1) = (x0.max(px), y0.max(py), (x0 + s).min(px + pw), (y0 + s).min(py + ph));
            if ix0 >= ix1 || iy0 >= iy1 {
                continue;
            }
            let buf = out.get_or_insert_with(|| vec![0u8; TILE * TILE * 4]);
            let img = drawing.render_map(rom, m);
            for y in iy0..iy1 {
                let src = (((y - py) * pw + (ix0 - px)) * 3) as usize;
                let dst = (((y - y0) * s + (ix0 - x0)) * 4) as usize;
                for i in 0..(ix1 - ix0) as usize {
                    buf[dst + i * 4..dst + i * 4 + 3].copy_from_slice(&img[src + i * 3..src + i * 3 + 3]);
                    buf[dst + i * 4 + 3] = 255;
                }
            }
        }
        out
    }

    /// For each map overlapping native tile (tx, ty): the map, the block rectangle it shows, where
    /// that goes in the tile and the crop inside it (gba_game.py: _blocks_in_tile).
    fn blocks_in_tile(&self, w: &World, tx: i64, ty: i64) -> Vec<(String, Vec<u16>, (usize, usize), (usize, usize), (usize, usize, usize, usize))> {
        let s = TILE as i64;
        let (x0, y0) = (tx * s, ty * s);
        let mut out = Vec::new();
        for p in &w.placed {
            let m = self.rom.map(&p.map).unwrap();
            let (px, py) = (p.x as i64 * 16, p.y as i64 * 16);
            let (ix0, iy0) = (x0.max(px), y0.max(py));
            let (ix1, iy1) = ((x0 + s).min(px + m.width as i64 * 16), (y0 + s).min(py + m.height as i64 * 16));
            if ix0 >= ix1 || iy0 >= iy1 {
                continue;
            }
            let (bx0, by0) = ((ix0 - px) / 16, (iy0 - py) / 16);
            let (bx1, by1) = ((ix1 - px + 15) / 16, (iy1 - py + 15) / 16);
            let all = Renderer::blocks(&self.rom, m);
            let mut blocks = Vec::new();
            for by in by0..by1 {
                for bx in bx0..bx1 {
                    blocks.push(all[(by * m.width as i64 + bx) as usize]);
                }
            }
            out.push((p.map.clone(), blocks, ((bx1 - bx0) as usize, (by1 - by0) as usize), ((ix0 - x0) as usize, (iy0 - y0) as usize),
                      ((ix0 - px - bx0 * 16) as usize, (iy0 - py - by0 * 16) as usize, (ix1 - ix0) as usize, (iy1 - iy0) as usize)));
        }
        out
    }

    /// The animations shown in a native tile, in the order the Python reader finds them.
    fn tile_anims(&mut self, wi: usize, tx: i64, ty: i64) -> Vec<(usize, usize, usize)> {
        let mut found: Vec<(usize, usize, usize)> = Vec::new(); // (tileset, dest, frames) identifies one
        let parts = self.blocks_in_tile(&self.worlds[wi], tx, ty);
        for (key, blocks, _, _, _) in parts {
            let m = self.rom.map(&key).unwrap();
            let (pr, se) = (m.primary, m.secondary);
            let masks = self.drawing.anim_masks(&self.rom, pr, se);
            let pair: Vec<(usize, usize, usize)> = self.drawing.for_pair(&self.rom, pr, se).iter().map(|a| (a.tileset, a.dest, a.frames.len())).collect();
            for (k, mask) in masks {
                if blocks.iter().any(|&b| mask[b as usize]) && !found.contains(&pair[k]) {
                    found.push(pair[k]);
                }
            }
        }
        found
    }

    fn tile_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        let (rom, drawing, w) = (&self.rom, &mut self.drawing, &self.worlds[wi]);
        let mut native = |tx: i64, ty: i64| Self::native_tile(rom, drawing, w, tx, ty);
        self.pyramid.tile(&w.id, w.width, w.height, z, x, y, &mut native).map(|px| crate::png::encode_png(&px, TILE as u32, TILE as u32))
    }

    fn native_tile_step(&mut self, wi: usize, tx: i64, ty: i64, step: usize) -> Option<Vec<u8>> {
        let parts = self.blocks_in_tile(&self.worlds[wi], tx, ty);
        let mut out: Option<Vec<u8>> = None;
        for (key, blocks, (bw, bh), (ox, oy), (cx, cy, cw, ch)) in parts {
            let m = self.rom.map(&key).unwrap();
            let (pr, se) = (m.primary, m.secondary);
            let buf = out.get_or_insert_with(|| vec![0u8; TILE * TILE * 4]);
            let mt = self.drawing.metatiles(&self.rom, pr, se, Some(step));
            let img = Renderer::compose(&mt, &blocks, bw, bh);
            let iw = bw * 16;
            for y in 0..ch {
                for x in 0..cw {
                    let s = ((cy + y) * iw + cx + x) * 3;
                    let d = ((oy + y) * TILE + ox + x) * 4;
                    buf[d..d + 3].copy_from_slice(&img[s..s + 3]);
                    buf[d + 3] = 255;
                }
            }
        }
        out
    }

    fn anim_tile_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        if z < 0 {
            return self.tile_png(wi, z, x, y);
        }
        let key = (self.worlds[wi].id.clone(), z, x, y);
        if let Some(p) = self.anim_tiles.get(&key) {
            return p.clone();
        }
        let f = 1i64 << z;
        let (bx, by) = (x.div_euclid(f), y.div_euclid(f));
        let anims = self.tile_anims(wi, bx, by);
        let png = if anims.is_empty() {
            self.tile_png(wi, z, x, y)
        } else {
            let lens: Vec<crate::gba::render::TileAnim> = anims.iter().map(|&(t, d, n)| crate::gba::render::TileAnim { tileset: t, dest: d, count: 0, frames: vec![0; n] }).collect();
            let n = cycle(&lens.iter().collect::<Vec<_>>());
            let mut strip = Vec::new();
            let mut frames = 0;
            for step in 0..n {
                let Some(base) = self.native_tile_step(wi, bx, by, step) else { break };
                let base = if z > 0 { tiles::enlarge(&base, f as usize, x as usize, y as usize) } else { base };
                strip.extend_from_slice(&base);
                frames += 1;
            }
            (frames > 0).then(|| crate::png::encode_png(&strip, TILE as u32, (TILE * frames) as u32))
        };
        if self.anim_tiles.len() >= tiles::ANIM_TILES {
            self.anim_tiles.clear();
        }
        self.anim_tiles.insert(key, png.clone());
        png
    }

    pub fn answer(&mut self, parts: &[&str], query: &str) -> Option<Reply> {
        match parts {
            [kind @ ("icon" | "iconsheet"), name] => {
                let sp = name.trim_end_matches(".png").parse::<i64>().ok();
                let img = sp.and_then(|s| self.enc.icon(&self.rom, s, if *kind == "icon" { 1 } else { 2 }));
                Some(match img {
                    Some((w, h, px)) => Reply::Png(crate::png::encode_png(&px, w as u32, h as u32)),
                    None => Reply::NotFound("no icon".into()),
                })
            }
            ["trainers"] => Some(Reply::Json(json!({"maps": self.trainers.as_ref().map(|t| t.by_map.clone()).unwrap_or_default()}))),
            ["trainerpic", name] => {
                let pic = name.trim_end_matches(".png").parse::<i64>().ok();
                Some(png64(pic.and_then(|p| self.trainers.as_ref()?.pic_rgba(&self.rom, p)).map(|px| (64, 64, px))))
            }
            ["world", wid] if !wid.ends_with(".png") => Some(match self.world(wid) {
                Some(wi) => Reply::Json(self.world_detail(wi)),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["door", key, x, y] => {
                let (Some(m), Ok(x), Ok(y)) = (self.rom.map(key).cloned(), x.parse::<i64>(), y.trim_end_matches(".png").parse::<i64>()) else {
                    return Some(Reply::NotFound("not a door".into()));
                };
                Some(png64(self.doors.sheet(&self.rom, &mut self.drawing, &m, x, y)))
            }
            ["npc", gfx, facing] => Some(png64(gfx.parse::<i64>().ok().and_then(|g| self.sprites.render(&self.rom, g, facing.trim_end_matches(".png"))))),
            ["npcsheet", name] => Some(png64(name.trim_end_matches(".png").parse::<i64>().ok().and_then(|g| self.sprites.sheet(&self.rom, g)))),
            ["arrow.png"] => Some(png64(self.sprites.arrow_sheet(&self.rom))),
            ["itemball.png"] => Some(png64(self.items.ball_gfx_id.and_then(|g| self.sprites.render(&self.rom, g, "down")))),
            ["world", wid] => Some(match self.world(wid.trim_end_matches(".png")) {
                Some(wi) => png64(Some(self.world_png(wi))),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["reach", rest @ ..] => {
                let mut atlas = match self.atlas.take() { Some(a) => a, None => self.atlas() };
                let reply = reach::reply(&mut atlas, rest);
                self.atlas = Some(atlas);
                Some(reply)
            }
            ["terrain", name] => Some(match self.rom.map(name.trim_end_matches(".png")).map(|m| m.key()) {
                Some(k) => png64(Some(self.terrain(&k))),
                None => Reply::NotFound("unknown map".into()),
            }),
            ["tileinfo", key] => Some(match self.rom.map(key).map(|m| m.key()) {
                Some(k) => Reply::Json(self.tile_info(&k)),
                None => Reply::NotFound("unknown map".into()),
            }),
            ["encmask", key, name] => {
                let Some(k) = self.rom.map(key).map(|m| m.key()) else { return Some(Reply::NotFound("unknown map".into())) };
                let colour = query.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("c=")).unwrap_or("f2c94c");
                let colour: String = colour.chars().take(6).collect();
                Some(png64(self.encounter_mask(&k, name.trim_end_matches(".png"), &colour)))
            }
            ["mirage"] => Some(match self.mirage() {
                Some(v) => Reply::Json(v),
                None => Reply::NotFound("no Mirage Island".into()),
            }),
            ["mirage.png"] => Some(png64(self.mirage_parts().map(|((x0, y0, x1, y1), img, _)| ((x1 - x0) * 16, (y1 - y0) * 16, img)))),
            ["battle"] => {
                if self.battle.is_none() {
                    self.battle = Some(match (self.dex.as_mut(), self.trainers.as_ref()) {
                        (Some(dex), Some(t)) => super::battle::battle_json(&self.rom, dex, t, &self.items.items),
                        _ => None,
                    });
                }
                Some(match self.battle.clone().flatten() {
                    Some(v) => Reply::Json(v),
                    None => Reply::NotFound("no battle data".into()),
                })
            }
            ["battleart", name] => {
                if self.battle_art.is_none() {
                    self.battle_art = Some(self.dex.as_ref().and_then(|dex| super::art::BattleArt::new(&self.rom, dex)));
                }
                let (Some(Some(art)), Some(dex), Some(tr)) = (self.battle_art.as_ref(), self.dex.as_ref(), self.trainers.as_ref()) else {
                    return Some(Reply::NotFound("not available for this game".into()));
                };
                let name = name.trim_end_matches(".png");
                if name == "info" {
                    return Some(match art.to_json(&self.rom, dex, tr) { Some(v) => Reply::Json(v), None => Reply::NotFound("no image".into()) });
                }
                let kind = name.trim_end_matches(|c: char| c.is_ascii_digit());
                let Ok(n) = (if kind.len() == name.len() { Ok(0) } else { name[kind.len()..].parse::<i64>() }) else {
                    return Some(Reply::NotFound("unknown image".into()));
                };
                let r = &self.rom;
                Some(match kind {
                    "bg" => png64(art.background(r, n as usize)),
                    "back" => png64(art.back(r, dex, n)),
                    "boxme" => png64(art.health_box(r, true, false)),
                    "boxfoe" => png64(art.health_box(r, false, false)),
                    "pairme" => png64(art.health_box(r, true, true)),
                    "pairfoe" => png64(art.health_box(r, false, true)),
                    "textbox" => png64(art.text_box(r)),
                    "bars" => png64(Some(art.bars(r))),
                    "font" | "smallfont" | "darkfont" => png64(art.font(r, kind)),
                    _ => Reply::NotFound("unknown image".into()),
                })
            }
            ["summaryart", name] => {
                if self.summary_art.is_none() {
                    self.summary_art = Some(super::art::SummaryArt::new(&self.rom));
                }
                let Some(Some(art)) = self.summary_art.as_ref() else { return Some(Reply::NotFound("not available for this game".into())) };
                Some(match name.trim_end_matches(".png") {
                    n @ ("info" | "skills" | "moves") => png64(art.page(&self.rom, n)),
                    "types" => png64(art.types(&self.rom)),
                    _ => Reply::NotFound("unknown image".into()),
                })
            }
            ["secretbases"] => Some(match &self.bases {
                Some(b) => Reply::Json(json!({"maps": b.by_map, "decorations": b.decorations, "max": 16})),
                None => Reply::NotFound("not available for this game".into()),
            }),
            ["secretbase", base] => {
                let Some(b) = &self.bases else { return Some(Reply::NotFound("not available for this game".into())) };
                let name = base.trim_end_matches(".png");
                if let Some(n) = name.strip_suffix("-tiles") {
                    let Ok(n) = n.parse::<usize>() else { return Some(Reply::NotFound("no image".into())) };
                    return Some(png64(b.atlas(&self.rom, &mut self.drawing, n)));
                }
                let Ok(n) = name.parse::<usize>() else { return Some(Reply::NotFound("no such base".into())) };
                if base.ends_with(".png") {
                    let Some(key) = b.room_map(&self.rom, n) else { return Some(Reply::NotFound("no such base".into())) };
                    let m = self.rom.map(&key).unwrap();
                    let (w, h) = (m.width as usize * 16, m.height as usize * 16);
                    let px = self.drawing.render_map(&self.rom, m);
                    return Some(png64(Some((w, h, px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()))));
                }
                Some(match b.room(&self.rom, n) {
                    Some(v) => Reply::Json(v),
                    None => Reply::NotFound("no such base".into()),
                })
            }
            // the GBA games' save layouts are in the page itself
            ["savelayout"] => Some(Reply::NotFound("not available for this game".into())),
            ["music"] => {
                let t = *self.songs.get_or_insert_with(|| super::songs::find_song_table(&self.rom));
                Some(Reply::Json(json!({"maps": super::songs::map_songs(&self.rom, t)})))
            }
            ["music", name] => {
                let t = *self.songs.get_or_insert_with(|| super::songs::find_song_table(&self.rom));
                Some(super::songs::song(&self.rom, t, name))
            }
            ["encounters"] => {
                let mut enc = self.enc.to_json();
                if let Some(dex) = &self.dex {
                    let held: serde_json::Map<String, Value> = enc["species"].as_object().unwrap().keys()
                        .map(|sp| (sp.clone(), dex.held_items(&self.rom, sp.parse().unwrap())))
                        .filter(|(_, h)| !h.is_empty()).map(|(k, h)| (k, json!(h))).collect();
                    enc["held"] = json!(held);
                }
                Some(Reply::Json(enc))
            }
            ["dex"] => Some(match &self.dex {
                Some(dex) => {
                    let moves: Vec<String> = if dex.move_names_base.is_some() { (0..355).map(|m| dex.move_name(&self.rom, m)).collect() } else { vec![] };
                    let names: serde_json::Map<String, Value> = self.items.items.iter().map(|(k, v)| (k.to_string(), json!(v.name))).collect();
                    Reply::Json(json!({"species": dex.index(&self.rom), "moves": moves, "items": names}))
                }
                None => Reply::NotFound("no Pokédex data".into()),
            }),
            ["move", mv] => Some(match (self.dex.as_mut(), mv.parse::<i64>()) {
                (Some(dex), Ok(mv)) => match dex.move_detail(&self.rom, mv) {
                    Some(v) => Reply::Json(v),
                    None => Reply::NotFound("unknown move".into()),
                },
                _ => Reply::NotFound("unknown move".into()),
            }),
            ["dex", sp] => Some(match (self.dex.as_mut(), sp.parse::<i64>()) {
                (Some(dex), Ok(sp)) => match dex.detail(&self.rom, sp) {
                    Some(v) => Reply::Json(v),
                    None => Reply::NotFound("unknown species".into()),
                },
                _ => Reply::NotFound("unknown species".into()),
            }),
            ["pokepic", name] => {
                let name = name.trim_end_matches(".png");
                let (shiny, sp) = match name.strip_suffix("-shiny") { Some(n) => (true, n), None => (false, name) };
                let img = match (&self.dex, sp.parse::<i64>()) {
                    (Some(dex), Ok(sp)) => dex.pic_rgba(&self.rom, sp, shiny),
                    _ => None,
                };
                Some(png64(img.map(|px| (64, 64, px))))
            }
            ["npcs"] => Some(Reply::Json(self.npcs_json())),
            ["events"] => Some(Reply::Json(json!({"maps": self.events.by_map}))),
            ["debug", "npcs"] => Some(Reply::Json(json!({"maps": self.npcs.by_map, "badges": self.npcs.badges_json(&self.rom, self.trainers.as_ref())}))),
            ["items"] => {
                let rope = self.items.items.iter().find(|(_, v)| v.name == "Escape Rope").map(|(&k, _)| k);
                Some(Reply::Json(json!({"maps": self.items.by_map, "rope": rope})))
            }
            ["itemicon", name] => {
                let item = name.trim_end_matches(".png").parse::<i64>().ok();
                Some(png64(item.and_then(|i| self.items.icon(&self.rom, i))))
            }
            // for the comparison tests only: the tables without what wild Pokémon hold
            ["debug", "wild"] => Some(Reply::Json(self.enc.to_json())),
            ["debug", "spawns", key] => {
                let e = self.enc.by_map.get(*key).cloned();
                Some(Reply::Json(serde_json::json!(e.map(|e| encounters::spawns(&mut self.rom, key, &e)).unwrap_or_default())))
            }
            [kind @ ("tiles" | "atiles"), wid, z, x, y] => {
                let Some(wi) = self.world(wid) else { return Some(Reply::NotFound("unknown world".into())) };
                let (Ok(z), Ok(x), Ok(y)) = (z.parse::<i32>(), x.parse::<i64>(), y.trim_end_matches(".png").parse::<i64>()) else {
                    return Some(Reply::NotFound("not found".into()));
                };
                if !(MIN_ZOOM..=MAX_ZOOM).contains(&z) {
                    return Some(Reply::NotFound("zoom out of range".into()));
                }
                let png = if *kind == "tiles" { self.tile_png(wi, z, x, y) } else { self.anim_tile_png(wi, z, x, y) };
                Some(Reply::Png(png.unwrap_or_else(crate::png::empty_png)))
            }
            _ => None,
        }
    }
}

/// A town the game keeps twice (FireRed's Saffron City) is one place: the lone copy whose blocks
/// contain a joined map of the same name isn't a world of its own (gba_game.py: _join_copies).
fn join_copies(rom: &Rom, worlds: &mut Vec<World>, world_of_map: &mut WorldOfMap) -> Vec<(String, String, i32, i32)> {
    let mut copies = Vec::new();
    let joined: Vec<String> = worlds.iter().filter(|w| w.placed.len() > 1).flat_map(|w| w.placed.iter().map(|p| p.map.clone())).collect();
    let mut gone = Vec::new();
    for (wi, w) in worlds.iter().enumerate() {
        if w.placed.len() != 1 || w.kind != "overworld" {
            continue;
        }
        let m = rom.map(&w.placed[0].map).unwrap();
        let big = Renderer::blocks(rom, m);
        for tk in &joined {
            let t = rom.map(tk).unwrap();
            if t.name != m.name || t.width > m.width || t.height > m.height {
                continue;
            }
            let small = Renderer::blocks(rom, t);
            let (mw, tw, th) = (m.width as usize, t.width as usize, t.height as usize);
            let at = (0..=(m.height - t.height) as usize).flat_map(|y| (0..=(m.width - t.width) as usize).map(move |x| (x, y))).find(|&(x, y)| {
                (0..th).all(|r| (0..tw).all(|c| big[(y + r) * mw + x + c] == small[r * tw + c]))
            });
            if let Some((ax, ay)) = at {
                let (tw_id, tx, ty) = world_of_map.get(tk).unwrap().clone();
                world_of_map.set(m.key(), (tw_id, tx - ax as i32, ty - ay as i32));
                copies.push((m.key(), tk.clone(), ax as i32, ay as i32));
                gone.push(wi);
                break;
            }
        }
    }
    for wi in gone.into_iter().rev() {
        worlds.remove(wi);
    }
    copies
}

/// Map -> (its world, where it sits in it), in the order Python's dict keeps (worlds, then
/// their maps; a joined copy keeps its place).
#[derive(Default)]
pub struct WorldOfMap {
    pub order: Vec<String>,
    pub at: HashMap<String, (String, i32, i32)>,
}

impl WorldOfMap {
    fn set(&mut self, k: String, v: (String, i32, i32)) {
        if !self.at.contains_key(&k) {
            self.order.push(k.clone());
        }
        self.at.insert(k, v);
    }
    pub fn get(&self, k: &str) -> Option<&(String, i32, i32)> {
        self.at.get(k)
    }
}

fn png64(img: Option<(usize, usize, Vec<u8>)>) -> Reply {
    match img {
        Some((w, h, px)) => Reply::Png(crate::png::encode_png(&px, w as u32, h as u32)),
        None => Reply::NotFound("no image".into()),
    }
}
