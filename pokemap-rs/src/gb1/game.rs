//! A loaded Red, Blue or Yellow: its maps as worlds with their doors, the wild Pokémon drawn on
//! them, and its tiles. A port of web/gb1_game.py and web/gameboy_game.py (and the parts of
//! web/game.py they use: the way out and the tile pyramid).

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Map, Value};

use super::maps::{build_worlds, read_maps, MapInfo, Maps, World, LAST_MAP};
use super::render::{Renderer, ANIM_FRAMES, ANIM_WATER_FLOWER};
use super::rom::Gb1Rom;
use super::text::{chars, nice_name};
use super::things::Things;
use super::dex::{Ctx, Dex};
use super::pics::{self, Rgba, Sprites};
use super::wild::{self, Grid};
use crate::api::Reply;
use crate::reach::{self, Area, Atlas, Cell, Gate, Ground};
use crate::spawns::place_spawns;
use crate::tiles::{self, Pyramid, MAX_ZOOM, MIN_ZOOM, TILE};

const TOWN: i32 = 1;
const ROUTE: i32 = 3;
const UNDERGROUND: i32 = 4;
const INDOOR: i32 = 8;
const CAVE_TILESET: u8 = 17;
const PALLET_TOWN: u8 = 0;
const SURF_HM: usize = 3;
// What blocks the way until you've been somewhere (reach.rs). The thirsty guards around Saffron want a drink,
// which Celadon sells; Snorlax sleeps until you have the Poké Flute, from Lavender.
const LAVENDER_TOWN: u8 = 4;
const CELADON_CITY: u8 = 6;
const SAFFRON_GATES: [u8; 4] = [70, 73, 76, 79]; // ROUTE_5_GATE, ROUTE_6_GATE, ROUTE_7_GATE, ROUTE_8_GATE
const SNORLAX: i64 = 143;
const FRAME_MS: f64 = 1000.0 / 59.7275;

pub struct Gb1Game {
    pub rom: Gb1Rom,
    pub maps: Maps,
    pub worlds: Vec<World>,
    drawing: Renderer,
    world_of_map: HashMap<u8, (usize, i32, i32)>, // map id -> (world index, x, y)
    map_order: Vec<u8>,                             // world_of_map's insertion order
    grids: HashMap<u8, Grid>,
    wild: Map<String, Value>,
    species_names: HashMap<u8, String>,
    escapes: Option<HashMap<String, (String, i32, i32)>>,
    things: Things,
    dex: Dex,
    dex_of: [u8; 191],
    atlas: Option<Atlas>,
    sprites: Sprites,
    pyramid: Pyramid,
    anim_tiles: HashMap<(String, i32, i64, i64), Option<Vec<u8>>>,
}

impl Gb1Game {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let rom = Gb1Rom::new(data)?;
        let maps = read_maps(&rom);
        let worlds = build_worlds(&maps);
        let drawing = Renderer::new(&maps);
        let mut world_of_map = HashMap::new();
        let mut map_order = Vec::new();
        for (i, w) in worlds.iter().enumerate() {
            for p in &w.placed {
                if world_of_map.insert(p.map, (i, p.x, p.y)).is_none() {
                    map_order.push(p.map);
                }
            }
        }
        // Gb1Things: species names by Pokédex number (the games number them in their own order)
        let d = &rom.data;
        let mut dex_of = [0u8; 191];
        for i in 0..190 {
            dex_of[i + 1] = d[rom.at("PokedexOrder") + i];
        }
        let mut species_names = HashMap::new();
        for i in 1..=190usize {
            let dex = dex_of[i];
            if dex != 0 && !species_names.contains_key(&dex) {
                species_names.insert(dex, nice_name(&chars(&rom, rom.at("MonsterNames") + 10 * (i - 1), 10)));
            }
        }
        let grids: HashMap<u8, Grid> = maps.values().map(|m| (m.id, wild::grid(&rom, m))).collect();
        let name_of = |sp: u8| species_names.get(&sp).cloned().unwrap_or_else(|| format!("#{sp}"));
        let wild = wild::read_wild(&rom, &maps, &grids, &wild::Names { dex_of: &dex_of, species: &name_of });
        let things = Things::new(&rom, &maps, &drawing, dex_of, species_names.clone());
        let item_name = |i: u8| things.item_name(i);
        let dex = Dex::new(&Ctx { rom: &rom, dex_of: &dex_of, species_names: &species_names, item_name: &item_name });
        let sprites = Sprites::new(&rom);
        Ok(Gb1Game {
            rom, maps, worlds, drawing, world_of_map, map_order, grids, wild, species_names, escapes: None, things, dex, dex_of, atlas: None, sprites,
            pyramid: Pyramid::default(), anim_tiles: HashMap::new(),
        })
    }

    fn map(&self, id: u8) -> &MapInfo {
        &self.maps[&id]
    }

    fn world(&self, id: &str) -> Option<usize> {
        self.worlds.iter().position(|w| w.id == id)
    }

    fn map_type(m: &MapInfo) -> i32 {
        if m.outdoor() {
            if m.id < 11 { TOWN } else { ROUTE }
        } else if m.tileset == CAVE_TILESET {
            UNDERGROUND
        } else {
            INDOOR
        }
    }

    pub fn summary(&self, id: &str, file: &str, counterpart: Option<&str>) -> Value {
        let worlds: Vec<Value> = self.worlds.iter().map(|w| json!({
            "id": w.id, "name": w.name, "kind": w.kind, "width": w.width, "height": w.height,
            "maps": w.placed.iter().map(|p| json!({"key": p.map.to_string(), "name": self.map(p.map).name})).collect::<Vec<_>>(),
        })).collect();
        json!({"id": id, "file": file, "title": self.rom.title, "code": self.rom.code, "version": self.rom.version,
               "mapCount": self.maps.len(), "game": self.rom.game, "counterpart": counterpart, "gb": true,
               "region": "Kanto", "secretBases": false, "mirage": false, "battle": false, "worldPicture": false,
               "player": [1], "worlds": worlds})
    }

    // ----- where warps lead -----
    fn returns(&self, m: &MapInfo, dest: u8, warp_id: usize) -> bool {
        let Some(dm) = self.maps.get(&dest) else { return true };
        if dm.name.ends_with("Elevator") || m.name.ends_with("Elevator") {
            return true;
        }
        if warp_id >= dm.warps.len() {
            return false;
        }
        let back = dm.warps[warp_id].dest;
        back == LAST_MAP || back == m.id
    }

    /// (map, warp number) a warp leads to, or None for one that never fires.
    fn warp_dest(&self, m: &MapInfo, wp: &super::maps::Warp) -> Option<(u8, usize)> {
        if m.name.ends_with("Elevator") {
            let floors: Vec<(u8, usize)> = self.maps.values().flat_map(|f| f.warps.iter().enumerate().filter(|(_, w)| w.dest == m.id).map(move |(i, _)| (f.id, i))).collect();
            if let Some(best) = floors.iter().min_by_key(|fi| fi.0) {
                return Some(*best);
            }
        }
        if wp.dest != LAST_MAP && !self.returns(m, wp.dest, wp.warp_id) {
            return None;
        }
        if wp.dest == LAST_MAP {
            let k = wp.warp_id;
            let into: Vec<&MapInfo> = self.maps.values().filter(|o| o.outdoor() && k < o.warps.len() && o.warps[k].dest == m.id).collect();
            let near: Vec<&MapInfo> = into.iter().copied().filter(|o| {
                let back = o.warps[k].warp_id;
                back < m.warps.len() && (m.warps[back].x - wp.x).abs() + (m.warps[back].y - wp.y).abs() <= 1
            }).collect();
            let out = near.first().or(into.first()).copied().or_else(|| self.drawing.outside.get(&m.id).and_then(|o| self.maps.get(o)))?;
            if k >= out.warps.len() {
                return None;
            }
            return Some((out.id, k));
        }
        self.maps.get(&wp.dest).map(|dm| (dm.id, wp.warp_id))
    }

    // ----- the way outside (web/game.py: escape, _find_escapes; gb1_game.py: _links) -----
    fn is_outside(&self, wi: usize) -> bool {
        wi == 0 || (self.worlds[wi].kind == "overworld" && self.worlds[wi].placed.len() > 1)
    }

    fn links(&self) -> Vec<(String, i32, i32, String, i32, i32)> {
        let mut out = Vec::new();
        for &key in &self.map_order {
            let (wi, px, py) = self.world_of_map[&key];
            let m = self.map(key);
            for wp in &m.warps {
                let Some((dk, warp_id)) = self.warp_dest(m, wp) else { continue };
                let Some(&(dwi, dx, dy)) = self.world_of_map.get(&dk) else { continue };
                if dwi == wi {
                    continue;
                }
                let dm = self.map(dk);
                let (tx, ty) = if warp_id < dm.warps.len() { (dm.warps[warp_id].x, dm.warps[warp_id].y) } else { (0, 0) };
                out.push((self.worlds[wi].id.clone(), px + wp.x, py + wp.y, self.worlds[dwi].id.clone(), dx + tx, dy + ty));
            }
        }
        out
    }

    fn find_escapes(&self) -> HashMap<String, (String, i32, i32)> {
        let links = self.links();
        let mut outside: Vec<String> = (0..self.worlds.len()).filter(|&i| self.is_outside(i)).map(|i| self.worlds[i].id.clone()).collect();
        outside.sort();
        let mut out_of: Vec<(String, Vec<(String, (String, i32, i32))>)> = Vec::new(); // insertion-ordered dicts
        let mut into: Vec<(String, Vec<(String, (String, i32, i32))>)> = Vec::new();
        fn push(d: &mut Vec<(String, Vec<(String, (String, i32, i32))>)>, k: &str, v: (String, (String, i32, i32))) {
            match d.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1.push(v),
                None => d.push((k.to_string(), vec![v])),
            }
        }
        for (a, ax, ay, b, bx, by) in &links {
            push(&mut out_of, b, (a.clone(), (b.clone(), *bx, *by))); // a's exit arrives in b
            push(&mut into, a, (b.clone(), (a.clone(), *ax, *ay)));   // b is entered from a
        }
        let mut found: HashMap<String, (String, i32, i32)> = HashMap::new();
        for step in [&out_of, &into] {
            let mut queue: VecDeque<(String, Option<(String, i32, i32)>)> = outside.iter().map(|n| (n.clone(), None)).collect();
            let mut seen: std::collections::HashSet<String> = outside.iter().cloned().collect();
            while let Some((node, spot)) = queue.pop_front() {
                let Some(next) = step.iter().find(|e| e.0 == node) else { continue };
                for (nxt, here) in &next.1 {
                    if seen.insert(nxt.clone()) {
                        let s = spot.clone().unwrap_or_else(|| here.clone());
                        found.entry(nxt.clone()).or_insert_with(|| s.clone());
                        queue.push_back((nxt.clone(), Some(s)));
                    }
                }
            }
        }
        found
    }

    fn escape(&mut self, wi: usize) -> Value {
        if self.is_outside(wi) {
            return Value::Null;
        }
        if self.escapes.is_none() {
            self.escapes = Some(self.find_escapes());
        }
        let w = &self.worlds[wi];
        let at = self.escapes.as_ref().unwrap().get(&w.id).cloned();
        let Some((node, x, y)) = at else {
            let first = &self.map(w.placed[0].map).name;
            for (oi, o) in self.worlds.iter().enumerate() {
                if !self.is_outside(oi) {
                    continue;
                }
                if let Some(p) = o.placed.iter().find(|p| &self.map(p.map).name == first) {
                    let m = self.map(p.map);
                    return json!({"world": o.id, "name": m.name, "x": p.x + m.width() / 2, "y": p.y + m.height() / 2});
                }
            }
            return json!({"world": self.worlds[0].id, "name": self.worlds[0].name});
        };
        let there = &self.worlds[self.world(&node).unwrap()];
        let place = there.placed.iter().find(|p| {
            let m = self.map(p.map);
            p.x <= x && x < p.x + m.width() && p.y <= y && y < p.y + m.height()
        }).map(|p| self.map(p.map).name.clone()).unwrap_or_else(|| there.name.clone());
        json!({"world": there.id, "name": place, "x": x, "y": y})
    }

    // ----- what a field move opens (reach.rs) -----
    fn atlas(&self) -> Atlas {
        let mut out = Atlas::new(PALLET_TOWN.to_string());
        for &id in &self.map_order {
            let (m, g) = (self.map(id), &self.grids[&id]);
            let (wi, x, y) = self.world_of_map[&id];
            let land = wild::land_mask(m, g);
            let (water, tiles) = (wild::surfable(&self.rom, m), wild::standing(&self.rom, m));
            let mut cells: Vec<Cell> = (0..g.w * g.h).map(|i| {
                let ground = if g.walk[i] { Ground::Floor } else if water[i] { Ground::Water } else { Ground::Wall };
                Cell { tile: tiles[i], wild: if g.water[i] { 2 } else { land[i] as u8 }, ..Cell::new(ground) }
            }).collect();
            for (ly, lx, way) in self.ledges_of(m) {
                cells[ly * g.w + lx].ground = Ground::Over(match way { "down" => reach::DOWN, "up" => reach::UP, "left" => reach::LEFT, _ => reach::RIGHT });
            }
            out.areas.push(Area { key: m.key(), world: self.worlds[wi].id.clone(), x, y, w: m.width(), h: m.height(), town: Self::map_type(m) == TOWN,
                                  cells, floors: None, apart: wild::floors_apart(&self.rom, m.tileset) });
            for wp in &m.warps {
                let Some((dk, n)) = self.warp_dest(m, wp) else { continue };
                let (Some(&(dwi, dx, dy)), Some(t)) = (self.world_of_map.get(&dk), self.map(dk).warps.get(n)) else { continue };
                out.doors.push(((self.worlds[wi].id.clone(), x + wp.x, y + wp.y), (self.worlds[dwi].id.clone(), dx + t.x, dy + t.y), 0));
            }
        }
        let people = Value::Object(self.things.npcs_by_map.clone());
        out.note_obstacles(&people);
        out.add_move("surf", &self.things.hm(SURF_HM));
        out.note_things(&people, &["npcs"]);
        for maps in [&self.things.items_by_map, &self.things.events_by_map, &self.things.trainers_by_map] {
            out.note_things(&Value::Object(maps.clone()), &[]);
        }
        out.gates = SAFFRON_GATES.iter().map(|g| Gate { map: g.to_string(), step: None, key: CELADON_CITY.to_string() }).collect();
        out.sleeper(&Value::Object(self.things.events_by_map.clone()), SNORLAX, &LAVENDER_TOWN.to_string());
        out
    }

    // ----- a world's maps -----
    fn spawns(&self, m: &MapInfo, px: i32, py: i32) -> Vec<Value> {
        let Some(e) = self.wild.get(&m.key()) else { return vec![] };
        let g = &self.grids[&m.id];
        let cells = |mask: &[bool]| -> Vec<(i64, i64)> {
            (0..g.w * g.h).filter(|&i| mask[i]).map(|i| ((i % g.w) as i64, (i / g.w) as i64)).collect()
        };
        let land = wild::land_mask(m, g);
        let shore = wild::shore(g);
        place_spawns(&m.key(), e, &cells(&land), &cells(&g.water), &cells(&shore))
            .into_iter()
            .map(|mut s| {
                s["x"] = json!(px as i64 + s["x"].as_i64().unwrap());
                s["y"] = json!(py as i64 + s["y"].as_i64().unwrap());
                s["map"] = json!(m.key());
                s
            })
            .collect()
    }

    fn anim_step_ms(&self, w: &World) -> i64 {
        let kinds: Vec<u8> = w.placed.iter().map(|p| Renderer::anim(&self.rom, self.map(p.map).tileset)).filter(|&k| k != 0).collect();
        if kinds.is_empty() {
            return 0;
        }
        let frames = if kinds.contains(&ANIM_WATER_FLOWER) { 21.0 } else { 20.0 };
        py_round(frames * FRAME_MS)
    }

    pub fn world_detail(&mut self, wi: usize) -> Value {
        let mut maps = Vec::new();
        for p in &self.worlds[wi].placed {
            let m = self.map(p.map);
            let mut warps = Vec::new();
            for wp in &m.warps {
                let Some((dk, warp_id)) = self.warp_dest(m, wp) else { continue };
                let dm = self.map(dk);
                let mut entry = json!({"x": p.x + wp.x, "y": p.y + wp.y, "destMap": dm.key()});
                if let Some(&(dwi, dx, dy)) = self.world_of_map.get(&dk) {
                    let dw = &self.worlds[dwi];
                    let (tx, ty) = if warp_id < dm.warps.len() { (dm.warps[warp_id].x, dm.warps[warp_id].y) } else { (dm.width() / 2, dm.height() / 2) };
                    let mut name = if dw.placed.len() > 1 { dm.name.clone() } else { dw.name.clone() };
                    if m.name.ends_with("Elevator") {
                        name = format!("{name} (or the floor you pick)");
                    }
                    entry["destWorld"] = json!(dw.id);
                    entry["destName"] = json!(name);
                    entry["destX"] = json!(dx + tx);
                    entry["destY"] = json!(dy + ty);
                }
                warps.push(entry);
            }
            maps.push(json!({"key": m.key(), "name": m.name, "x": p.x, "y": p.y, "w": m.width(), "h": m.height(),
                             "weatherAreas": {}, "spawns": self.spawns(m, p.x, p.y), "mapType": Self::map_type(m),
                             "weather": 0, "warps": warps}));
        }
        let w = &self.worlds[wi];
        let (id, name, kind, width, height, step) = (w.id.clone(), w.name.clone(), w.kind, w.width, w.height, self.anim_step_ms(w));
        json!({"id": id, "name": name, "kind": kind, "width": width, "height": height, "tile": TILE,
               "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": step, "maps": maps, "escape": self.escape(wi)})
    }

    // ----- tiles -----
    fn tile(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        let (rom, maps, drawing, w) = (&self.rom, &self.maps, &mut self.drawing, &self.worlds[wi]);
        let mut native = |tx: i64, ty: i64| drawing.world_tile(rom, maps, w, tx as i32, ty as i32, TILE as i32, 0);
        self.pyramid.tile(&w.id, w.width, w.height, z, x, y, &mut native)
    }

    fn tile_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        self.tile(wi, z, x, y).map(|px| crate::png::encode_png(&px, TILE as u32, TILE as u32))
    }

    /// A tile as a vertical strip of the animation's frames (one where nothing moves).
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
        let moving = {
            let (rom, maps, w) = (&self.rom, &self.maps, &self.worlds[wi]);
            self.drawing.animates(rom, maps, w, bx as i32, by as i32, TILE as i32)
        };
        let png = if !moving {
            self.tile_png(wi, z, x, y)
        } else {
            let mut strip = Vec::new();
            let mut frames = 0;
            for step in 0..ANIM_FRAMES {
                let (rom, maps, w) = (&self.rom, &self.maps, &self.worlds[wi]);
                let Some(base) = self.drawing.world_tile(rom, maps, w, bx as i32, by as i32, TILE as i32, step) else { break };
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

    fn ctx<'a>(&'a self, item_name: &'a dyn Fn(u8) -> String) -> Ctx<'a> {
        Ctx { rom: &self.rom, dex_of: &self.dex_of, species_names: &self.species_names, item_name }
    }

    fn internal_of(&self, sp: i64) -> Option<u8> {
        u8::try_from(sp).ok().and_then(|s| self.dex.internal_of.get(&s).copied())
    }

    fn mon_pic(&self, sp: i64) -> Option<Rgba> {
        let s = u8::try_from(sp).ok()?;
        pics::mon_pic(&self.rom, self.internal_of(sp), s)
    }

    /// The answer to /api/{rom}/{parts...}, or None where the Rust engine doesn't answer it yet.
    pub fn answer(&mut self, parts: &[&str], query: &str) -> Option<Reply> {
        let num = |s: &str| s.trim_end_matches(".png").parse::<i64>().ok();
        match parts {
            ["dex"] => {
                let item_name = |i: u8| self.things.item_name(i);
                let c = self.ctx(&item_name);
                let moves: Vec<String> = (0..=super::dex::NUM_MOVES).map(|m| self.dex.move_name(m)).collect();
                let items: Map<String, Value> = self.things.item_names.iter().map(|(k, n)| (k.to_string(), json!(n))).collect();
                return Some(Reply::Json(json!({"species": self.dex.index(&c), "moves": moves, "items": items})));
            }
            ["dex", sp] => {
                let Some(sp) = sp.parse::<i64>().ok().filter(|&s| Dex::valid(&self.rom, s)) else { return Some(Reply::NotFound("unknown species".into())) };
                let item_name = |i: u8| self.things.item_name(i);
                let c = self.ctx(&item_name);
                return Some(Reply::Json(self.dex.detail(&c, sp as u8)));
            }
            ["move", mv] => return Some(match mv.parse::<i64>().ok().and_then(|m| self.dex.move_detail(&self.rom, m)) {
                Some(v) => Reply::Json(v),
                None => Reply::NotFound("unknown move".into()),
            }),
            ["pokepic", name] => {
                let sp = name.trim_end_matches(".png").trim_end_matches("-shiny").parse::<i64>().ok();
                return Some(Self::png(sp.and_then(|s| self.mon_pic(s)), "no image")); // no shinies before Gold and Silver
            }
            [kind @ ("icon" | "iconsheet"), name] => {
                let frames = if *kind == "icon" { 1 } else { 2 };
                return Some(Self::png(num(name).and_then(|s| self.mon_pic(s)).map(|p| pics::icon(&p, frames)), "no icon"));
            }
            ["trainerpic", name] => {
                return Some(Self::png(num(name).and_then(|c| pics::trainer_pic(&self.rom, c, self.things.class_names.len())), "no image"));
            }
            ["npc", gfx, facing] => {
                let img = gfx.parse::<i64>().ok().and_then(|g| self.sprites.sprite(&self.rom, g, facing.trim_end_matches(".png")));
                return Some(Self::png(img, "no image"));
            }
            ["npcsheet", name] => return Some(Self::png(num(name).and_then(|g| self.sprites.sheet(&self.rom, g)), "no image")),
            ["itemball.png"] | ["itemicon", _] => {
                // no item icons on the Game Boy: the ball stands in
                let img = self.things.ball_sprite.and_then(|b| self.sprites.sprite(&self.rom, b as i64, "down"));
                return Some(Self::png(img, "no image"));
            }
            ["music"] => return Some(Reply::Json(serde_json::json!({"maps": super::songs::map_songs(&self.rom, &self.maps)}))),
            ["music", name] => return Some(super::songs::song(&self.rom, &self.maps, name)),
            ["reach", rest @ ..] => {
                let mut atlas = self.atlas.take().unwrap_or_else(|| self.atlas());
                let reply = reach::reply(&mut atlas, rest);
                self.atlas = Some(atlas);
                return Some(reply);
            }
            ["savelayout"] => return Some(Reply::Json(self.save_layout())),
            // what only the GBA games have, answered as the Python server does
            ["door", ..] | ["arrow.png"] | ["battle"] | ["battleart", _] | ["summaryart", _] | ["secretbases"] | ["secretbase", _] => {
                return Some(Reply::NotFound("not available for this game".into()));
            }
            ["mirage"] | ["mirage.png"] => return Some(Reply::NotFound("no Mirage Island".into())),
            ["terrain", name] => {
                let Some(m) = name.trim_end_matches(".png").parse::<u8>().ok().and_then(|k| self.maps.get(&k)) else { return Some(Reply::NotFound("unknown map".into())) };
                return Some(Self::png(Some(self.terrain(m)), "no image"));
            }
            ["tileinfo", key] => {
                let Some(m) = key.parse::<u8>().ok().and_then(|k| self.maps.get(&k)) else { return Some(Reply::NotFound("unknown map".into())) };
                return Some(Reply::Json(self.tile_info(m)));
            }
            ["encmask", key, name] => {
                let Some(m) = key.parse::<u8>().ok().and_then(|k| self.maps.get(&k)) else { return Some(Reply::NotFound("unknown map".into())) };
                let colour = query.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("c=")).unwrap_or("f2c94c");
                return Some(Self::png(Some(self.encounter_mask(m, name.trim_end_matches(".png"), colour)), "no image"));
            }
            _ => {}
        }
        match parts {
            ["world", wid] if !wid.ends_with(".png") => Some(match self.world(wid) {
                Some(wi) => Reply::Json(self.world_detail(wi)),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["world", _] => Some(Reply::NotFound("no picture of the whole world for this game".into())),
            ["encounters"] => Some(Reply::Json(self.encounters())),
            ["trainers"] => Some(Reply::Json(json!({"maps": self.things.trainers_by_map}))),
            ["npcs"] => Some(Reply::Json(json!({"maps": self.things.npcs_by_map, "badges": [], "fly": [],
                                                 "roamers": {"routes": [], "who": {}, "level": 0}}))),
            ["events"] => Some(Reply::Json(json!({"maps": self.things.events_by_map}))),
            ["items"] => {
                let rope = self.things.item_names.iter().find(|(_, n)| n == "Escape Rope").map(|(k, _)| *k);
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

    /// Wild Pokémon by map, their names, and what they hold (nothing, in Gen 1).
    fn encounters(&self) -> Value {
        let mut species = Map::new();
        for e in self.wild.values() {
            for meth in e["methods"].as_array().unwrap() {
                for mon in meth["mons"].as_array().unwrap() {
                    let sp = mon["species"].as_u64().unwrap() as u8;
                    species.insert(sp.to_string(), json!(self.species_names.get(&sp).cloned().unwrap_or_default()));
                }
            }
        }
        json!({"maps": self.wild, "species": species, "held": {}})
    }

    // ----- the save file, walls and ledges, where encounters happen -----
    fn save_layout(&self) -> Value {
        let s = |n: &str| self.rom.layout.save.iter().find(|(k, _)| *k == n).map(|(_, v)| *v).unwrap();
        let offsets: Map<String, Value> = self.rom.layout.save.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        let species: Vec<u8> = (0..256).map(|i| if (1..=190).contains(&i) { self.dex_of[i] } else { 0 }).collect();
        json!({"format": "gb1", "offsets": offsets,
               "flagBlocks": [[s("EventFlags"), s("EventFlagsSize")], [s("ToggleableObjectFlags"), s("ToggleableObjectFlagsSize")],
                              [s("ObtainedHiddenItemsFlags"), s("HiddenItemsSize")], [s("ObtainedHiddenCoinsFlags"), s("HiddenCoinsSize")]],
               "species": species, "tmItems": []})
    }

    /// LedgeTiles: tile -> the way you jump (outdoors only), in the table's order.
    fn ledge_tiles(&self) -> Vec<(u8, &'static str)> {
        let d = &self.rom.data;
        let mut o = self.rom.at("LedgeTiles");
        let mut out: Vec<(u8, &str)> = Vec::new();
        while d[o] != 0xFF {
            let way = match d[o] { 0x4 => "up", 0x8 => "left", 0xC => "right", _ => "down" };
            match out.iter_mut().find(|e| e.0 == d[o + 2]) {
                Some(e) => e.1 = way,
                None => out.push((d[o + 2], way)),
            }
            o += 4;
        }
        out
    }

    fn ledges_of(&self, m: &MapInfo) -> Vec<(usize, usize, &'static str)> {
        if m.tileset != 0 {
            return vec![];
        }
        let t = wild::tiles_of(&self.rom, m);
        let tw = m.blocks_w * 4;
        let mut out = Vec::new();
        for (tile, way) in self.ledge_tiles() {
            for y in 0..m.height() as usize {
                for x in 0..m.width() as usize {
                    if t[(2 * y + 1) * tw + 2 * x] == tile {
                        out.push((y, x, way));
                    }
                }
            }
        }
        out
    }

    fn terrain(&self, m: &MapInfo) -> Rgba {
        let g = &self.grids[&m.id];
        let ledges = self.ledges_of(m);
        let mut blocked: Vec<bool> = (0..g.w * g.h).map(|i| !g.walk[i] && !g.water[i]).collect();
        for &(y, x, _) in &ledges {
            blocked[y * g.w + x] = false;
        }
        crate::terrain::paint(g.w, g.h, &blocked, &g.water, &g.grass, &ledges)
    }

    fn tile_info(&self, m: &MapInfo) -> Value {
        let g = &self.grids[&m.id];
        let t = wild::tiles_of(&self.rom, m);
        let tw = m.blocks_w * 4;
        let (w, h) = (g.w, g.h);
        let mut behavior: Vec<i64> = (0..w * h).map(|i| t[(2 * (i / w) + 1) * tw + 2 * (i % w)] as i64).collect();
        let mut tiles: Vec<i64> = behavior.clone();
        tiles.sort();
        tiles.dedup();
        let mut names: Map<String, Value> = tiles.iter().map(|t| (t.to_string(), json!(format!("tile ${t:02X}")))).collect();
        const WAYS: [&str; 4] = ["down", "up", "left", "right"];
        let mut ledge: Vec<((usize, usize), &str)> = Vec::new();
        for (y, x, way) in self.ledges_of(m) {
            match ledge.iter_mut().find(|e| e.0 == (y, x)) {
                Some(e) => e.1 = way,
                None => ledge.push(((y, x), way)),
            }
        }
        for ((y, x), way) in ledge {
            let b = 0x100 + WAYS.iter().position(|w| *w == way).unwrap() as i64;
            behavior[y * w + x] = b;
            names.insert(b.to_string(), json!(format!("ledge (jump {way})")));
        }
        let metatile: Vec<u8> = (0..w * h).map(|i| m.blocks[(i / w / 2) * m.blocks_w + (i % w) / 2]).collect();
        json!({"w": w, "h": h, "metatile": metatile,
               "collision": (0..w * h).map(|i| (!g.walk[i] && !g.water[i]) as i64).collect::<Vec<_>>(),
               "elevation": vec![0; w * h], "behavior": behavior,
               "encounter": (0..w * h).map(|i| if g.water[i] { 2 } else if g.grass[i] { 1 } else { 0 }).collect::<Vec<_>>(),
               "behaviorNames": names})
    }

    fn encounter_mask(&self, m: &MapInfo, group: &str, colour: &str) -> Rgba {
        let g = &self.grids[&m.id];
        let mask: Option<Vec<bool>> = match group {
            "land" => Some(wild::land_mask(m, g)),
            "water" | "fishing" => Some(g.water.clone()),
            _ => None,
        };
        // web/images.py rgb_of: an rrggbb colour, or yellow if it isn't one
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

    pub fn species_name(&self, sp: u8) -> Option<&String> {
        self.species_names.get(&sp)
    }
}

/// Python's round() to an integer: ties to even.
fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 { (r - x.signum()) as i64 } else { r as i64 }
}
