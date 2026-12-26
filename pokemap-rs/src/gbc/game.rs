//! A loaded Gold, Silver or Crystal: its maps as worlds with their doors, the wild Pokémon drawn
//! on them, and its tiles. A port of web/gbc_game.py and web/gameboy_game.py.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Value};

use super::maps::{build_worlds, name_maps, new_game, read_events, read_maps, Events, MapInfo, Maps, World};
use super::render::{Renderer, ANIM_FRAMES};
use super::rom::GbcRom;
use super::things::Things;
use super::wild::{self, Grid, Wild};
use crate::api::Reply;
use crate::escape::{self, WorldView};
use crate::gb1::text::nice_name;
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
    var_sprites: BTreeMap<u8, u8>,
    escapes: Option<HashMap<String, (String, i32, i32)>>,
    pyramid: Pyramid,
    anim_tiles: HashMap<(String, i32, i64, i64), Option<Vec<u8>>>,
}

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
        Ok(GbcGame {
            rom, maps, worlds, drawing: Renderer::new(), world_of_map, map_order, events, grids, things, var_sprites,
            escapes: None, pyramid: Pyramid::default(), anim_tiles: HashMap::new(),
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
        self.anim_tiles.insert(key, png.clone());
        png
    }

    /// The answer to /api/{rom}/{parts...}, or None where the Rust engine doesn't answer it yet.
    pub fn answer(&mut self, parts: &[&str], _query: &str) -> Option<Reply> {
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
