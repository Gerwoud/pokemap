//! A loaded FireRed, LeafGreen or Emerald, so far: its worlds and tiles (with the animated ones).
//! A port of the tile parts of web/gba_game.py and gba/maps/render.py; the rest is answered by
//! Python meanwhile (501).

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Value};

use super::encounters::{self, Encounters};
use super::events::MapEvents;
use super::items::Items;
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
        super::buildings::name_worlds(&rom, &mut worlds, &world_of_map, &npcs, &events, trainers.as_ref());
        Ok(GbaGame { rom, worlds, world_of_map, copies, drawing: Renderer::new(true), pyramid: Pyramid::default(), anim_tiles: HashMap::new(), enc, items, trainers, npcs, events })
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
                             "region": if self.rom.frlg { "Kanto" } else { "Hoenn" }, "secretBases": self.rom.emerald,
                             "mirage": super::mirage::find_mirage(&self.rom).is_some(), "battle": self.rom.frlg || self.rom.emerald,
                             "worldPicture": true});
        if self.rom.frlg || self.rom.emerald {
            out["player"] = json!(if self.rom.frlg { [0, 7] } else { [0, 89] });
        }
        out["worlds"] = json!(worlds);
        out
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
        self.anim_tiles.insert(key, png.clone());
        png
    }

    pub fn answer(&mut self, parts: &[&str], _query: &str) -> Option<Reply> {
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
