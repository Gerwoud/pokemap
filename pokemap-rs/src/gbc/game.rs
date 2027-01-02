//! A loaded Gold, Silver or Crystal: its maps as worlds with their doors, the wild Pokémon drawn
//! on them, and its tiles. A port of web/gbc_game.py and web/gameboy_game.py.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Value};

use super::maps::{build_worlds, name_maps, new_game, read_events, read_maps, Events, MapInfo, Maps, World};
use super::render::{Renderer, ANIM_FRAMES};
use super::rom::GbcRom;
use super::things::Things;
use super::dex::Dex;
use super::sprites;
use crate::gb1::pics::Rgba;
use super::wild::{self, Grid, Wild};
use crate::api::Reply;
use crate::escape::{self, WorldView};
use crate::gb1::text::nice_name;
use crate::reach::{self, Area, Atlas, Cell, Gate};
use crate::tiles::{self, Pyramid, MAX_ZOOM, MIN_ZOOM, TILE};

pub struct GbcGame {
    pub rom: GbcRom,
    pub maps: Maps,
    pub worlds: Vec<World>,
    drawing: Renderer,
    world_of_map: HashMap<String, (usize, i32, i32)>,
    map_order: Vec<String>,
    events: HashMap<String, Events>,
    grids: HashMap<String, Grid>,
    things: Things,
    dex: Dex,
    atlas: Option<Atlas>,
    var_sprites: BTreeMap<u8, u8>,
    escapes: Option<HashMap<String, (String, i32, i32)>>,
    pyramid: Pyramid,
    anim_tiles: HashMap<(String, i32, i64, i64), Option<Vec<u8>>>,
}

const NEW_BARK_TOWN: &str = "24.4";
const SURF_HM: usize = 3;
// What blocks the way until you've been somewhere (reach.rs): the train and the ship to Kanto run for champions,
// Snorlax wakes up to a radio channel you get in Lavender, and the odd tree on Route 36 to the Squirtbottle
// from Goldenrod.
const WAYS_TO_KANTO: [&str; 2] = ["11.7", "15.1"]; // GOLDENROD_MAGNET_TRAIN_STATION, OLIVINE_PORT
const INDIGO_PLATEAU: &str = "16.2";
const LAVENDER_TOWN: &str = "18.4";
const GOLDENROD_CITY: &str = "11.2";
const SNORLAX: i64 = 143;
const SUDOWOODO: i64 = 185;

/// The GBA games' map types, which the page goes by, from the environment.
fn map_type(rom: &GbcRom, m: &MapInfo) -> i64 {
    if m.environment == 4 || m.environment == 7 {
        return if rom.set("CaveTilesets").contains(&m.tileset) { 4 } else if rom.set("OutdoorTilesets").contains(&m.tileset) { 3 } else { 8 };
    }
    match m.environment { 1 => 1, 2 => 3, 3 => 8, 4 => 4, 5 => 8, 6 => 8, 7 => 4, _ => 0 }
}

/// Python's round() to an integer: ties to even.
fn py_round(x: f64) -> i64 {
    crate::gb1::dex::py_round(x)
}

impl GbcGame {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let rom = GbcRom::new(data)?;
        let mut maps = read_maps(&rom);
        name_maps(&rom, &mut maps);
        let worlds = build_worlds(&maps);
        let mut world_of_map = HashMap::new();
        let mut map_order = Vec::new();
        for (i, w) in worlds.iter().enumerate() {
            for p in &w.placed {
                if world_of_map.insert(p.map.clone(), (i, p.x, p.y)).is_none() {
                    map_order.push(p.map.clone());
                }
            }
        }
        let (var_sprites, _) = new_game(&rom);
        let events: HashMap<String, Events> = maps.values().map(|m| (m.key.clone(), read_events(&rom, m, &var_sprites))).collect();
        let species_names: Vec<String> = (0..251).map(|i| nice_name(&rom.text(rom.at("PokemonNames") + 10 * i, 10))).collect();
        let grids: HashMap<String, Grid> = maps.values().map(|m| (m.key.clone(), wild::grid(&rom, m))).collect();
        let name_of = |sp: u8| if (1..=251).contains(&sp) { species_names[sp as usize - 1].clone() } else { format!("#{sp}") };
        let wild = Wild { rom: &rom, maps: &maps, species: &name_of }.read(&grids);
        let things = Things::new(&rom, &maps, &grids, wild, species_names, &var_sprites);
        let dex = Dex::new(&rom, &things);
        Ok(GbcGame {
            rom, maps, worlds, drawing: Renderer::new(), world_of_map, map_order, events, grids, things, dex, var_sprites,
            atlas: None, escapes: None, pyramid: Pyramid::default(), anim_tiles: HashMap::new(),
        })
    }

    fn world(&self, id: &str) -> Option<usize> {
        self.worlds.iter().position(|w| w.id == id)
    }

    pub fn summary(&self, id: &str, file: &str, counterpart: Option<&str>) -> Value {
        let worlds: Vec<Value> = self.worlds.iter().map(|w| json!({
            "id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
            "maps": w.placed.iter().map(|p| json!({"key": p.map, "name": self.maps[p.map.as_str()].name})).collect::<Vec<_>>(),
        })).collect();
        let player: Vec<u8> = if self.rom.crystal { vec![1, 0x60] } else { vec![1] };
        json!({"id": id, "file": file, "title": self.rom.title, "code": self.rom.code, "version": self.rom.version,
               "mapCount": self.maps.order.len(), "game": self.rom.game, "counterpart": counterpart, "gbc": true,
               "region": "Johto", "secretBases": false, "mirage": false, "battle": false, "worldPicture": false,
               "player": player, "worlds": worlds})
    }

    /// Where a warp into map `key` lands.
    fn arrival(&self, key: &str, warp_id: i32) -> (i32, i32) {
        let there = &self.events[key].warps;
        if warp_id >= 0 && (warp_id as usize) < there.len() {
            return (there[warp_id as usize].x, there[warp_id as usize].y);
        }
        let dm = &self.maps[key];
        (dm.width() / 2, dm.height() / 2)
    }

    fn views(&self) -> Vec<WorldView> {
        self.worlds.iter().enumerate().map(|(i, w)| WorldView {
            id: w.id.clone(), name: w.name.clone(), outside: i == 0 || (w.kind == "overworld" && w.placed.len() > 1),
            placed: w.placed.iter().map(|p| { let m = &self.maps[p.map.as_str()]; (m.name.clone(), p.x, p.y, m.width(), m.height()) }).collect(),
        }).collect()
    }

    fn links(&self) -> Vec<(String, i32, i32, String, i32, i32)> {
        let mut out = Vec::new();
        for key in &self.map_order {
            let (wi, px, py) = self.world_of_map[key];
            for wp in &self.events[key].warps {
                let Some(&(dwi, dx, dy)) = self.world_of_map.get(&wp.dest) else { continue };
                if dwi == wi {
                    continue;
                }
                let (tx, ty) = self.arrival(&wp.dest, wp.warp_id);
                out.push((self.worlds[wi].id.clone(), px + wp.x, py + wp.y, self.worlds[dwi].id.clone(), dx + tx, dy + ty));
            }
        }
        out
    }

    fn anim_step_ms(&mut self, wi: usize) -> i64 {
        // the tileset most of the world's moving maps use (Counter.most_common: the first seen on ties)
        let mut counts: Vec<(u8, usize)> = Vec::new();
        let tilesets: Vec<u8> = self.worlds[wi].placed.iter().map(|p| self.maps[p.map.as_str()].tileset).collect();
        for ts in tilesets {
            if self.drawing.moves(&self.rom, ts) {
                match counts.iter_mut().find(|c| c.0 == ts) {
                    Some(c) => c.1 += 1,
                    None => counts.push((ts, 1)),
                }
            }
        }
        let Some(&(best, _)) = counts.iter().reduce(|a, b| if b.1 > a.1 { b } else { a }) else { return 0 };
        py_round(self.drawing.step_ms(&self.rom, best))
    }

    pub fn world_detail(&mut self, wi: usize) -> Value {
        let mut maps = Vec::new();
        for p in &self.worlds[wi].placed {
            let m = &self.maps[p.map.as_str()];
            let mut warps = Vec::new();
            for wp in &self.events[&m.key].warps {
                let mut entry = json!({"x": p.x + wp.x, "y": p.y + wp.y, "destMap": wp.dest});
                if let Some(&(dwi, dx, dy)) = self.world_of_map.get(&wp.dest) {
                    let dw = &self.worlds[dwi];
                    let (tx, ty) = self.arrival(&wp.dest, wp.warp_id);
                    let dm = &self.maps[wp.dest.as_str()];
                    entry["destWorld"] = json!(dw.id);
                    entry["destName"] = json!(if dw.placed.len() > 1 { dm.name.clone() } else { dw.name.clone() });
                    entry["destX"] = json!(dx + tx);
                    entry["destY"] = json!(dy + ty);
                }
                warps.push(entry);
            }
            let spawns: Vec<Value> = match self.things.wild.get(&m.key) {
                Some(e) => wild::spawns(m, e, &self.grids[&m.key]).into_iter().map(|mut s| {
                    s["x"] = json!(p.x as i64 + s["x"].as_i64().unwrap());
                    s["y"] = json!(p.y as i64 + s["y"].as_i64().unwrap());
                    s["map"] = json!(m.key);
                    s
                }).collect(),
                None => vec![],
            };
            maps.push(json!({"key": m.key, "name": m.name, "x": p.x, "y": p.y, "w": m.width(), "h": m.height(), "weatherAreas": {},
                             "spawns": spawns, "mapType": map_type(&self.rom, m), "weather": 0, "warps": warps}));
        }
        let step = self.anim_step_ms(wi);
        if self.escapes.is_none() {
            self.escapes = Some(escape::find(&self.links(), &self.views()));
        }
        let esc = escape::escape(self.escapes.as_ref().unwrap(), &self.views(), wi);
        let w = &self.worlds[wi];
        json!({"id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height, "tile": TILE,
               "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": step, "maps": maps, "escape": esc})
    }

    fn tile_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        let (rom, maps, drawing, w) = (&self.rom, &self.maps, &mut self.drawing, &self.worlds[wi]);
        let mut native = |tx: i64, ty: i64| drawing.world_tile(rom, maps, w, tx as i32, ty as i32, TILE as i32, 0);
        self.pyramid.tile(&w.id, w.width, w.height, z, x, y, &mut native).map(|px| crate::png::encode_png(&px, TILE as u32, TILE as u32))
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
        let moving = self.drawing.animates(&self.rom, &self.maps, &self.worlds[wi], bx as i32, by as i32, TILE as i32);
        let png = if !moving {
            self.tile_png(wi, z, x, y)
        } else {
            let mut strip = Vec::new();
            let mut frames = 0;
            for step in 0..ANIM_FRAMES {
                let Some(base) = self.drawing.world_tile(&self.rom, &self.maps, &self.worlds[wi], bx as i32, by as i32, TILE as i32, step) else { break };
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

    fn png(img: Option<Rgba>, missing: &str) -> Reply {
        match img {
            Some((w, h, px)) => Reply::Png(crate::png::encode_png(&px, w as u32, h as u32)),
            None => Reply::NotFound(missing.into()),
        }
    }

    fn encounters(&self) -> Value {
        let mut species = serde_json::Map::new();
        for e in self.things.wild.values() {
            for meth in e["methods"].as_array().unwrap() {
                for mon in meth["mons"].as_array().unwrap() {
                    let sp = mon["species"].as_i64().unwrap();
                    let name = if (1..=251).contains(&sp) { self.things.species(sp) } else { String::new() };
                    species.insert(sp.to_string(), json!(name));
                }
            }
        }
        let mut held = serde_json::Map::new();
        for sp in species.keys() {
            let items = Dex::held_items(&self.rom, &self.things, sp.parse().unwrap());
            if !items.is_empty() {
                held.insert(sp.clone(), json!(items));
            }
        }
        json!({"maps": self.things.wild, "species": species, "held": held})
    }

    // ----- what a field move opens (reach.rs) -----
    fn atlas(&self) -> Atlas {
        let mut out = Atlas::new(NEW_BARK_TOWN.to_string());
        for key in &self.map_order {
            let (m, g) = (&self.maps[key.as_str()], &self.grids[key]);
            let (wi, x, y) = self.world_of_map[key];
            let land = wild::land_mask(m, g);
            let cells = (0..g.w * g.h).map(|i| Cell { wild: if g.coll[i] == wild::COLL_WATER { 2 } else { land[i] as u8 }, ..wild::cell(g.coll[i], g.walk[i]) }).collect();
            out.areas.push(Area { key: key.clone(), world: self.worlds[wi].id.clone(), x, y, w: m.width(), h: m.height(), town: map_type(&self.rom, m) == 1, cells, floors: None, apart: vec![] });
            for wp in &self.events[key].warps {
                let Some(&(dwi, dx, dy)) = self.world_of_map.get(&wp.dest) else { continue };
                let (tx, ty) = self.arrival(&wp.dest, wp.warp_id);
                out.doors.push(((self.worlds[wi].id.clone(), x + wp.x, y + wp.y), (self.worlds[dwi].id.clone(), dx + tx, dy + ty), 0));
            }
        }
        let people = Value::Object(self.things.npcs_by_map.clone());
        out.note_obstacles(&people);
        out.add_move("surf", &Value::Object(self.things.needs(&self.rom, SURF_HM, 0)));
        out.note_things(&people, &["npcs"]);
        for maps in [&self.things.items_by_map, &self.things.events_by_map, &self.things.trainers_by_map] {
            out.note_things(&Value::Object(maps.clone()), &[]);
        }
        out.gates = WAYS_TO_KANTO.iter().map(|g| Gate { map: g.to_string(), step: None, key: INDIGO_PLATEAU.into() }).collect();
        let events = Value::Object(self.things.events_by_map.clone());
        out.sleeper(&events, SNORLAX, LAVENDER_TOWN);
        out.sleeper(&events, SUDOWOODO, GOLDENROD_CITY);
        out
    }

    fn terrain_parts(&self, m: &MapInfo) -> (Vec<bool>, Vec<bool>, Vec<bool>, Vec<(usize, usize, &'static str)>) {
        let g = &self.grids[&m.key];
        let hop = |c: u8| match c { 0xA0 => Some("right"), 0xA1 => Some("left"), 0xA2 | 0xA6 | 0xA7 => Some("up"), 0xA3..=0xA5 => Some("down"), _ => None };
        let water: Vec<bool> = g.coll.iter().map(|&c| c == wild::COLL_WATER || c == wild::COLL_WHIRLPOOL || c == wild::COLL_WATERFALL).collect();
        let grass: Vec<bool> = g.coll.iter().map(|&c| c == wild::COLL_TALL_GRASS || c == wild::COLL_LONG_GRASS).collect();
        let blocked: Vec<bool> = (0..g.w * g.h).map(|i| !g.walk[i] && !water[i] && hop(g.coll[i]).is_none()).collect();
        let ledges = (0..g.w * g.h).filter_map(|i| hop(g.coll[i]).map(|w| (i / g.w, i % g.w, w))).collect();
        (blocked, water, grass, ledges)
    }

    fn tile_info(&self, m: &MapInfo) -> Value {
        let g = &self.grids[&m.key];
        let (blocked, water, grass, _) = self.terrain_parts(m);
        let mut colls: Vec<u8> = g.coll.clone();
        colls.sort();
        colls.dedup();
        let name = |c: u8| -> String {
            match c {
                0x00 => "floor".into(), 0x07 => "wall".into(), 0x12 => "cut tree".into(), 0x14 => "long grass".into(), 0x15 => "headbutt tree".into(),
                0x18 => "tall grass".into(), 0x29 => "water".into(), 0x24 => "whirlpool".into(), 0x33 => "waterfall".into(),
                0xA0 => "ledge (jump right)".into(), 0xA1 => "ledge (jump left)".into(), 0xA2 | 0xA6 | 0xA7 => "ledge (jump up)".into(),
                0xA3..=0xA5 => "ledge (jump down)".into(), c => format!("collision ${c:02X}"),
            }
        };
        let names: serde_json::Map<String, Value> = colls.iter().map(|&c| (c.to_string(), json!(name(c)))).collect();
        let metatile: Vec<u8> = (0..g.w * g.h).map(|i| m.blocks[(i / g.w / 2) * m.blocks_w + (i % g.w) / 2]).collect();
        json!({"w": g.w, "h": g.h, "metatile": metatile, "collision": blocked.iter().map(|&b| b as i64).collect::<Vec<_>>(),
               "elevation": vec![0; g.w * g.h], "behavior": g.coll, "encounter": (0..g.w * g.h).map(|i| if water[i] { 2 } else if grass[i] { 1 } else { 0 }).collect::<Vec<_>>(),
               "behaviorNames": names})
    }

    fn encounter_mask(&self, m: &MapInfo, group: &str, colour: &str) -> Rgba {
        let g = &self.grids[&m.key];
        let mask: Option<Vec<bool>> = match group {
            "land" => Some(wild::land_mask(m, g)),
            "water" | "fishing" => Some(g.coll.iter().map(|&c| c == wild::COLL_WATER).collect()),
            "headbutt" => Some(g.coll.iter().map(|&c| c == wild::COLL_HEADBUTT_TREE).collect()),
            "rock_smash" => {
                let mut mask = vec![false; g.w * g.h];
                for p in &self.things.events[&m.key].people {
                    if p.movement == 0x18 && 0 <= p.y && p.y < m.height() && 0 <= p.x && p.x < m.width() {
                        mask[p.y as usize * g.w + p.x as usize] = true;
                    }
                }
                Some(mask)
            }
            _ => None,
        };
        let c = colour.get(..6).unwrap_or(colour);
        let rgb = (0..3).map(|k| c.get(k * 2..k * 2 + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect::<Option<Vec<u8>>>()
            .filter(|_| c.len() == 6).unwrap_or(vec![0xf2, 0xc9, 0x4c]);
        let mut out = vec![0u8; g.w * g.h * 4];
        if let Some(mask) = mask {
            for i in 0..g.w * g.h {
                if mask[i] {
                    out[i * 4..i * 4 + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
            }
        }
        (g.w, g.h, out)
    }

    fn save_layout(&self) -> Value {
        let s = |n: &str| self.rom.layout.save.iter().find(|(k, _)| *k == n).map(|(_, v)| *v).unwrap();
        let offsets: serde_json::Map<String, Value> = self.rom.layout.save.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        let tm = |name: String| self.things.item_names.iter().position(|n| n.starts_with(&name)).map(|k| k + 1).unwrap_or(0);
        let tms: Vec<usize> = (1..=50).map(|i| tm(format!("TM{i:02}"))).chain((1..=7).map(|i| tm(format!("HM{i:02}")))).collect();
        json!({"format": "gbc", "offsets": offsets, "flagBlocks": [[s("EventFlags"), s("EventFlagsSize")]], "species": [], "tmItems": tms})
    }

    /// The answer to /api/{rom}/{parts...}, or None where the Rust engine doesn't answer it yet.
    pub fn answer(&mut self, parts: &[&str], query: &str) -> Option<Reply> {
        let num = |s: &str| s.trim_end_matches(".png").parse::<i64>().ok();
        let r = &self.rom;
        match parts {
            ["encounters"] => return Some(Reply::Json(self.encounters())),
            ["dex"] => {
                let moves: Vec<String> = (0..=self.things.move_names.len()).map(|m| Dex::move_name(&self.things, m)).collect();
                let items: serde_json::Map<String, Value> = self.things.item_names.iter().enumerate().map(|(k, n)| ((k + 1).to_string(), json!(n))).collect();
                return Some(Reply::Json(json!({"species": self.dex.index(r, &self.things), "moves": moves, "items": items})));
            }
            ["dex", sp] => return Some(match sp.parse::<i64>().ok().filter(|&s| Dex::valid(s)) {
                Some(s) => Reply::Json(self.dex.detail(r, &self.things, s)),
                None => Reply::NotFound("unknown species".into()),
            }),
            ["move", mv] => return Some(match mv.parse::<i64>().ok().and_then(|m| self.dex.move_detail(r, &self.things, m)) {
                Some(v) => Reply::Json(v),
                None => Reply::NotFound("unknown move".into()),
            }),
            ["pokepic", name] => {
                let n = name.trim_end_matches(".png");
                let shiny = n.ends_with("-shiny");
                let sp = n.trim_end_matches("-shiny").parse::<i64>().ok();
                return Some(Self::png(sp.and_then(|s| Dex::pic(r, s, shiny)), "no image"));
            }
            [kind @ ("icon" | "iconsheet"), name] => {
                return Some(Self::png(num(name).and_then(|s| sprites::icon(r, s, if *kind == "icon" { 1 } else { 2 })), "no icon"));
            }
            ["trainerpic", name] => return Some(Self::png(num(name).and_then(|c| sprites::trainer_pic(r, c, self.things.class_names.len())), "no image")),
            ["npc", gfx, facing] => return Some(Self::png(gfx.parse::<i64>().ok().and_then(|g| sprites::sprite(r, g, facing.trim_end_matches(".png"))), "no image")),
            ["npcsheet", name] => return Some(Self::png(num(name).and_then(|g| sprites::sheet(r, g)), "no image")),
            ["itemball.png"] | ["itemicon", _] => return Some(Self::png(sprites::sprite(r, 0x54, "down"), "no image")),
            ["music"] => return Some(Reply::Json(serde_json::json!({"maps": super::songs::map_songs(&self.rom, &self.maps)}))),
            ["music", name] => return Some(super::songs::song(&self.rom, &self.maps, name)),
            ["savelayout"] => return Some(Reply::Json(self.save_layout())),
            ["terrain", name] => {
                let Some(m) = self.maps.get(name.trim_end_matches(".png")) else { return Some(Reply::NotFound("unknown map".into())) };
                let (b, w, g, l) = self.terrain_parts(m);
                let grid = &self.grids[&m.key];
                return Some(Self::png(Some(crate::terrain::paint(grid.w, grid.h, &b, &w, &g, &l)), "no image"));
            }
            ["reach", rest @ ..] => {
                let mut atlas = self.atlas.take().unwrap_or_else(|| self.atlas());
                let reply = reach::reply(&mut atlas, rest);
                self.atlas = Some(atlas);
                return Some(reply);
            }
            ["tileinfo", key] => return Some(match self.maps.get(key) {
                Some(m) => Reply::Json(self.tile_info(m)),
                None => Reply::NotFound("unknown map".into()),
            }),
            ["encmask", key, name] => {
                let Some(m) = self.maps.get(key) else { return Some(Reply::NotFound("unknown map".into())) };
                let colour = query.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("c=")).unwrap_or("f2c94c");
                return Some(Self::png(Some(self.encounter_mask(m, name.trim_end_matches(".png"), colour)), "no image"));
            }
            ["door", ..] | ["arrow.png"] | ["battle"] | ["battleart", _] | ["summaryart", _] | ["secretbases"] | ["secretbase", _] => {
                return Some(Reply::NotFound("not available for this game".into()));
            }
            ["mirage"] | ["mirage.png"] => return Some(Reply::NotFound("no Mirage Island".into())),
            _ => {}
        }
        match parts {
            ["world", wid] if !wid.ends_with(".png") => Some(match self.world(wid) {
                Some(wi) => Reply::Json(self.world_detail(wi)),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["world", _] => Some(Reply::NotFound("no picture of the whole world for this game".into())),
            ["trainers"] => Some(Reply::Json(json!({"maps": self.things.trainers_by_map}))),
            ["npcs"] => Some(Reply::Json(json!({"maps": self.things.npcs_by_map, "badges": [], "fly": [], "roamers": self.things.roamers}))),
            ["events"] => Some(Reply::Json(json!({"maps": self.things.events_by_map}))),
            ["items"] => {
                let rope = self.things.item_names.iter().position(|n| n == "Escape Rope").map(|k| k + 1);
                Some(Reply::Json(json!({"maps": self.things.items_by_map, "rope": rope})))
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

    pub fn var_sprites(&self) -> &BTreeMap<u8, u8> {
        &self.var_sprites
    }
}
