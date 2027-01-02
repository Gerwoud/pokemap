//! A loaded DS game (Platinum, HeartGold, SoulSilver and the four Unova games): the map drawn from its 3D
//! models, answering the routes the way backend/web/ds_game.py and web/routes.py do. A route it
//! doesn't answer yet comes back None (501), and Python answers it.

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Value};

use super::dex::Dex;
use super::gen5;
use super::encounters::{DsEncounters, Masks};
use super::maps::{Maps, World, CHUNK};
use super::nds::NdsRom;
use super::people::{has_people, DsItems, DsPeople, DsTrainers};
use super::people4::{people4, sheet, People4};
use super::people5::People5;
use super::script5::Scripts;
use super::things5::Things5;
use crate::api::Reply;
use crate::tiles::{Pyramid, MAX_ZOOM, MIN_ZOOM, TILE};

/// The tile animation's pace: the GBA games' (a step every 16 frames at 60 a second).
const ANIM_STEP_MS: i64 = 16 * 1000 / 60;
const CHUNK_PX: i64 = CHUNK * 16;

pub struct DsGame {
    pub maps: Maps,
    pyramid: Pyramid,
    /// Zoomed-out tiles from cells drawn small, by how many times smaller.
    quick: HashMap<usize, Pyramid>,
    /// Rendered grid cells by what they depend on, the last ones drawn (64 MB at most).
    cells: HashMap<Vec<(i64, i64, i64, usize, usize, u64)>, Option<std::rc::Rc<Vec<u8>>>>,
    cell_order: VecDeque<Vec<(i64, i64, i64, usize, usize, u64)>>,
    pub enc: Option<DsEncounters>,
    masks: HashMap<String, std::rc::Rc<Masks>>,
    escapes: Option<HashMap<i64, (i64, i64, i64)>>,
    pub(super) people: Option<Option<DsPeople>>,
    /// What everyone else there says, and the signs.
    talk: Option<People4>,
    /// The Pokédex, and Black and White's people and signs, each read when first asked for.
    dex: Option<Option<Dex>>,
    people5: Option<Option<(People5, DsTrainers, Things5)>>,
    atlas: Option<crate::reach::Atlas>, // for /reach
}

/// Python's `bytes.fromhex`, or yellow if it isn't hex (web/images.py: rgb_of).
fn rgb_of(colour: &str) -> Vec<u8> {
    let hex: String = colour.chars().filter(|c| *c != ' ').collect();
    (hex.len() % 2 == 0 && hex.is_ascii())
        .then(|| (0..hex.len() / 2).map(|k| u8::from_str_radix(&hex[k * 2..k * 2 + 2], 16).ok()).collect::<Option<Vec<u8>>>())
        .flatten()
        .unwrap_or(vec![0xf2, 0xc9, 0x4c])
}

fn png_of(img: Option<(usize, usize, Vec<u8>)>, missing: &str) -> Reply {
    match img {
        Some((w, h, px)) => Reply::Png(crate::png::encode_png(&px, w as u32, h as u32)),
        None => Reply::NotFound(missing.into()),
    }
}

impl DsGame {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let mut maps = Maps::new(NdsRom::new(data)?)?;
        let enc = DsEncounters::new(&mut maps);
        Ok(DsGame { maps, pyramid: Pyramid::default(), quick: HashMap::new(), cells: HashMap::new(), cell_order: VecDeque::new(), enc, masks: HashMap::new(), escapes: None, people: None, talk: None, dex: None, people5: None, atlas: None })
    }

    pub fn code(&self) -> &str {
        &self.maps.rom.code
    }

    pub fn summary(&self, id: &str, file: &str, counterpart: Option<&str>) -> Value {
        let code = self.code();
        let (game, region) = match code.get(..3).unwrap_or("") {
            "CPU" => ("Platinum", "Sinnoh"),
            "IPK" => ("HeartGold", "Johto"),
            "IPG" => ("SoulSilver", "Johto"),
            "IRB" => ("Black", "Unova"),
            "IRA" => ("White", "Unova"),
            "IRE" => ("Black 2", "Unova"),
            "IRD" => ("White 2", "Unova"),
            _ => (self.maps.rom.title.as_str(), ""),
        };
        let worlds: Vec<Value> = self.maps.worlds.iter().map(|w| json!({
            "id": w.id, "name": w.name, "base": w.base, "kind": w.kind, "width": w.width(), "height": w.height(),
            "maps": w.placed.iter().map(|p| json!({"key": p.map.key, "name": p.map.name})).collect::<Vec<_>>(),
        })).collect();
        json!({"id": id, "file": file, "title": self.maps.rom.title, "code": code, "version": self.maps.rom.version,
               "mapCount": self.maps.headers.len(), "game": game, "counterpart": counterpart, "ds": true,
               "people": has_people(code),
               "region": region, "secretBases": false, "mirage": false, "battle": false, "worldPicture": false,
               "worlds": worlds})
    }

    fn world(&self, id: &str) -> Option<usize> {
        self.maps.worlds.iter().position(|w| w.id == id)
    }

    /// One grid cell's picture, kept while it's among the last drawn.
    fn cell(&mut self, wi: usize, cx: i64, cy: i64) -> Option<std::rc::Rc<Vec<u8>>> {
        let w = &self.maps.worlds[wi];
        let sig = self.maps.signature(w, cx, cy)?;
        if let Some(img) = self.cells.get(&sig) {
            return img.clone();
        }
        let img = self.maps.render_chunk(w, cx, cy, 1).map(std::rc::Rc::new);
        if self.cell_order.len() >= 64 {
            if let Some(old) = self.cell_order.pop_front() {
                self.cells.remove(&old);
            }
        }
        self.cell_order.push_back(sig.clone());
        self.cells.insert(sig, img.clone());
        img
    }

    pub fn chunk_img(&mut self, wi: usize, cx: i64, cy: i64) -> Option<std::rc::Rc<Vec<u8>>> {
        self.cell(wi, cx, cy)
    }

    fn native_tile(&mut self, wi: usize, tx: i64, ty: i64) -> Option<Vec<u8>> {
        let s = TILE as i64;
        let (x0, y0) = (tx * s, ty * s);
        let mut out: Option<Vec<u8>> = None;
        for cy in y0.div_euclid(CHUNK_PX)..=(y0 + s - 1).div_euclid(CHUNK_PX) {
            for cx in x0.div_euclid(CHUNK_PX)..=(x0 + s - 1).div_euclid(CHUNK_PX) {
                let Some(img) = self.cell(wi, cx, cy) else { continue };
                let buf = out.get_or_insert_with(|| vec![0u8; TILE * TILE * 4]);
                let (ix0, iy0) = (x0.max(cx * CHUNK_PX), y0.max(cy * CHUNK_PX));
                let (ix1, iy1) = ((x0 + s).min((cx + 1) * CHUNK_PX), (y0 + s).min((cy + 1) * CHUNK_PX));
                for y in iy0..iy1 {
                    let src = (((y - cy * CHUNK_PX) * CHUNK_PX + ix0 - cx * CHUNK_PX) * 4) as usize;
                    let dst = (((y - y0) * s + ix0 - x0) * 4) as usize;
                    let n = ((ix1 - ix0) * 4) as usize;
                    buf[dst..dst + n].copy_from_slice(&img[src..src + n]);
                }
            }
        }
        out.filter(|b| b.chunks_exact(4).any(|p| p[3] != 0))
    }

    fn tile_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        let w = &self.maps.worlds[wi];
        let (id, width, height) = (w.id.clone(), w.width() as i32, w.height() as i32);
        let mut pyramid = std::mem::take(&mut self.pyramid);
        pyramid.top = self.maps.top(&self.maps.worlds[wi]); // its tiles are kept by world
        let px = pyramid.tile(&id, width, height, z, x, y, &mut |tx, ty| self.native_tile(wi, tx, ty));
        self.pyramid = pyramid;
        px.map(|p| crate::png::encode_png(&p, TILE as u32, TILE as u32))
    }

    /// A zoomed-out tile in a fraction of the time, to show until the real one is drawn: its cells
    /// are drawn 4 or 8 times smaller. A little coarser than `tile_png`. None for a closer zoom.
    fn quick_png(&mut self, wi: usize, z: i32, x: i64, y: i64) -> Option<Vec<u8>> {
        let level = match z {
            ..=-4 => 3,
            -3 => 2,
            _ => return None,
        };
        let shrink = 1usize << level;
        let w = &self.maps.worlds[wi];
        let small = |n: i32| (n + shrink as i32 - 1) / shrink as i32;
        let side = CHUNK_PX as usize / shrink;
        let per = (TILE / side) as i64; // cells along a tile
        let pyramid = self.quick.entry(shrink).or_default();
        pyramid.top = small(self.maps.top(w));
        let maps = &self.maps;
        let px = pyramid.tile(&w.id, small(w.width() as i32), small(w.height() as i32), z + level, x, y, &mut |tx, ty| {
            let mut out: Option<Vec<u8>> = None;
            for i in 0..per * per {
                let (dx, dy) = (i % per, i / per);
                let Some(img) = maps.render_chunk(w, tx * per + dx, ty * per + dy, shrink) else { continue };
                let buf = out.get_or_insert_with(|| vec![0u8; TILE * TILE * 4]);
                for (row, line) in img.chunks_exact(side * 4).enumerate() {
                    let at = ((dy as usize * side + row) * TILE + dx as usize * side) * 4;
                    buf[at..at + side * 4].copy_from_slice(line);
                }
            }
            out
        });
        Some(px.map_or_else(crate::png::empty_png, |p| crate::png::encode_png(&p, TILE as u32, TILE as u32)))
    }

    pub fn world_ref(&self, wi: usize) -> &World {
        &self.maps.worlds[wi]
    }

    /// Trainers, items and sprites, read when first needed.
    fn people(&mut self) -> Option<&mut DsPeople> {
        if self.people.is_none() {
            let species = self.enc.as_ref().map(|e| e.species_names.clone()).unwrap_or_default();
            self.people = Some(if has_people(self.code()) { DsPeople::new(&mut self.maps, species) } else { None });
        }
        self.people.as_mut().unwrap().as_mut()
    }

    pub(super) fn talk(&mut self) -> &People4 {
        if self.talk.is_none() {
            self.people();
            let found = self.people.as_mut().and_then(|p| p.as_mut()).and_then(|p| Some(people4(&self.maps, &p.talk_scripts(&self.maps)?, p)));
            self.talk = Some(found.unwrap_or_default());
        }
        self.talk.as_ref().unwrap()
    }

    fn dex(&mut self) -> Option<&Dex> {
        if self.dex.is_none() {
            self.maps.rom.arm9(); // unpacked once, for the tables in it
            self.dex = Some(Dex::new(&self.maps.rom));
        }
        self.dex.as_ref().unwrap().as_ref()
    }

    pub(super) fn people5(&mut self) -> Option<&(People5, DsTrainers, Things5)> {
        if self.people5.is_none() {
            self.dex();
            self.people5 = Some(self.read_people5());
        }
        self.people5.as_ref().unwrap().as_ref()
    }

    fn read_people5(&self) -> Option<(People5, DsTrainers, Things5)> {
        let (maps, dex) = (&self.maps, self.dex.as_ref()?.as_ref()?);
        let headers = maps.rom.sub(&maps.rom.narc(gen5::files(self.code())?.headers)?, 0)?;
        let items = DsItems::gen5(maps, &dex.item_names, &dex.item_texts, &dex.machine_names())?;
        let names = (0..dex.item_names.len() as i64).map(|i| items.name(i)).collect();
        let scripts = Scripts::new(&maps.rom, headers, names, dex.names.clone(), dex.move_names.clone())?;
        let people = People5::new(maps, &scripts, items)?;
        let teams = DsTrainers::gen5(maps, dex.move_names.clone(), &dex.names)?;
        let things = Things5::new(maps, &scripts, &people, &teams);
        Some((people, teams, things))
    }

    /// The Pokédex; None for other routes, and for a game without one.
    fn answer_dex(&mut self, parts: &[&str]) -> Option<Reply> {
        let number = |name: &str| name.trim_end_matches(".png").parse::<usize>().ok();
        Some(match parts {
            ["dex"] => {
                self.dex()?;
                Reply::Json(self.dex.as_ref()?.as_ref()?.index(&self.maps.rom))
            }
            ["dex", sp] | ["move", sp] => {
                self.dex()?;
                let dex = self.dex.as_ref()?.as_ref()?;
                let found = number(sp).and_then(|n| if parts[0] == "dex" { dex.detail(&self.maps.rom, n) } else { dex.move_detail(&self.maps.rom, n) });
                found.map_or_else(|| Reply::NotFound("not found".into()), Reply::Json)
            }
            ["pokepic", name] => {
                self.dex()?;
                let (sp, shiny) = name.trim_end_matches(".png").split_once('-').map_or((number(name), false), |(n, _)| (number(n), true));
                png_of(sp.and_then(|sp| self.dex.as_ref()?.as_ref()?.picture(&self.maps.rom, sp, shiny)), "no image")
            }
            _ => return None,
        })
    }

    /// The routes of Black and White's own readers; None for the other games and routes.
    fn answer5(&mut self, parts: &[&str]) -> Option<Reply> {
        if !self.maps.gen5 {
            return None;
        }
        let number = |name: &str| name.trim_end_matches(".png").parse::<usize>().ok();
        Some(match parts {
            ["npcs"] => Reply::Json(json!({"maps": self.people5()?.0.by_map, "badges": [], "fly": [], "roamers": {"routes": [], "who": {}, "level": 0}})),
            ["trainers"] => Reply::Json(json!({"maps": self.people5()?.2.trainers})),
            ["events"] => Reply::Json(json!({"maps": self.people5()?.2.events})),
            ["items"] => {
                let (p, _, things) = self.people5()?;
                Reply::Json(json!({"maps": things.items, "rope": p.items.items.iter().find(|(_, v)| v.0 == "Escape Rope").map(|i| i.0)}))
            }
            ["itemball.png"] => {
                self.people5()?;
                let (p, _, things) = self.people5.as_ref()?.as_ref()?;
                png_of(things.ball.and_then(|g| p.standing(&self.maps, g, "down")), "no image")
            }
            ["npcsheet", _] | ["npc", _, _] | ["itemicon", _] | ["trainerpic", _] => {
                self.people5()?;
                let (p, teams, _) = self.people5.as_ref()?.as_ref()?;
                let n = number(parts.get(1).unwrap_or(&""));
                png_of(n.and_then(|n| match parts {
                    ["npcsheet", _] => p.sheet(&self.maps, n as u16),
                    ["npc", _, facing] => p.standing(&self.maps, n as u16, facing.trim_end_matches(".png")),
                    ["trainerpic", _] => teams.pic_rgba(&self.maps, n as i64),
                    _ => p.items.icon_rgba(&self.maps, n as i64),
                }), "no image")
            }
            _ => return None,
        })
    }

    /// (world, placed) of a map key.
    fn placed_map(&self, key: &str) -> Option<(usize, usize)> {
        self.maps.worlds.iter().enumerate().find_map(|(wi, w)| w.placed.iter().position(|p| p.map.key == key).map(|pi| (wi, pi)))
    }

    fn masks(&mut self, wi: usize, pi: usize) -> Option<std::rc::Rc<Masks>> {
        let key = self.maps.worlds[wi].placed[pi].map.key.clone();
        if let Some(m) = self.masks.get(&key) {
            return Some(m.clone());
        }
        let enc = self.enc.take()?;
        // Only caves without a floor ask for the drawn cells: draw them then, and ask again.
        let mut wanted = false;
        let mut m = {
            let w = &self.maps.worlds[wi];
            enc.masks(&self.maps, w, &w.placed[pi], &mut |_, _| {
                wanted = true;
                None
            })
        };
        if wanted {
            let cells_needed = self.maps.map_cells(&self.maps.worlds[wi], &self.maps.worlds[wi].placed[pi]);
            let mut cells: HashMap<(i64, i64), Option<std::rc::Rc<Vec<u8>>>> = HashMap::new();
            for (cx, cy, _) in cells_needed {
                let img = self.cell(wi, cx, cy);
                cells.insert((cx, cy), img);
            }
            let w = &self.maps.worlds[wi];
            m = enc.masks(&self.maps, w, &w.placed[pi], &mut |cx, cy| cells.get(&(cx, cy)).cloned().flatten());
        }
        let m = std::rc::Rc::new(m);
        self.enc = Some(enc);
        self.masks.insert(key, m.clone());
        Some(m)
    }

    fn world_detail(&mut self, wi: usize) -> Value {
        let mut maps_out = Vec::new();
        for pi in 0..self.maps.worlds[wi].placed.len() {
            let mut spawns = Vec::new();
            let has = self.enc.as_ref().is_some_and(|e| e.get(&self.maps.worlds[wi].placed[pi].map.key).is_some());
            if has {
                let masks = self.masks(wi, pi).unwrap();
                let (w, enc) = (&self.maps.worlds[wi], self.enc.as_ref().unwrap());
                let p = &w.placed[pi];
                for mut sp in enc.spawns(p, &masks) {
                    let (x, y) = (p.x + sp["x"].as_i64().unwrap(), p.y + sp["y"].as_i64().unwrap());
                    let water = matches!(sp["method"].as_str(), Some("water" | "fishing"));
                    sp["x"] = json!(x);
                    sp["y"] = json!(y);
                    sp["map"] = json!(p.map.key);
                    sp["lift"] = json!(self.maps.lift(w, x, y, water));
                    spawns.push(sp);
                }
            }
            let w = &self.maps.worlds[wi];
            let p = &w.placed[pi];
            maps_out.push(json!({"key": p.map.key, "name": p.map.name, "x": p.x, "y": p.y, "w": p.map.width, "h": p.map.height,
                                 "weatherAreas": {}, "spawns": spawns, "mapType": 0, "weather": 0, "warps": self.warps_json(wi, pi)}));
        }
        let esc = self.escape(wi);
        let w = &self.maps.worlds[wi];
        json!({"id": w.id, "name": w.name, "kind": w.kind, "width": w.width(), "height": w.height(), "tile": TILE,
               "minZoom": MIN_ZOOM, "maxZoom": MAX_ZOOM, "animStepMs": ANIM_STEP_MS, "maps": maps_out, "escape": esc, "top": self.maps.top(w)})
    }

    /// Doors, stairs and exits of a placed map, with where each one leads.
    fn warps_json(&self, wi: usize, pi: usize) -> Vec<Value> {
        let g = &self.maps;
        let w = &g.worlds[wi];
        let p = &w.placed[pi];
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for wp in g.warps(p.map.header).iter() {
            let (x, y) = (wp.x, wp.y);
            if !(p.x <= x && x < p.x + p.map.width && p.y <= y && y < p.y + p.map.height) || !seen.insert((x, y)) {
                continue;
            }
            let mut entry = json!({"x": x, "y": y, "destMap": format!("h{}", wp.dest), "lift": g.lift(w, x, y, false)});
            if let Some(dwi) = g.world_of_header(wp.dest) {
                let dw = &g.worlds[dwi];
                let there = g.warps(wp.dest);
                let (tx, ty) = match there.get(wp.anchor) {
                    Some(t) => (t.x, t.y),
                    None => (dw.width() / 2, dw.height() / 2),
                };
                entry["destWorld"] = json!(dw.id);
                // one of the region's places, else the room itself
                entry["destName"] = json!(if dwi == 0 || dw.placed.len() > 1 { g.header_name(wp.dest) } else { dw.name.clone() });
                entry["destX"] = json!(tx);
                entry["destY"] = json!(ty);
            }
            out.push(entry);
        }
        out
    }

    // ----- the way outside: by map header, since houses in different towns can share a grid -----
    fn nodes(&self, wi: usize) -> Vec<i64> {
        let first = self.maps.worlds[wi].placed[0].map.header;
        let mid = self.maps.headers[first as usize].matrix;
        std::iter::once(first).chain((0..self.maps.headers.len()).filter(|&h| self.maps.headers[h].matrix == mid).map(|h| h as i64)).collect()
    }

    fn find_escapes(&self) -> HashMap<i64, (i64, i64, i64)> {
        let g = &self.maps;
        let mut links = Vec::new();
        for hid in 0..g.headers.len() as i64 {
            let Some(a) = g.world_of_header(hid) else { continue };
            for wp in g.warps(hid).iter() {
                let Some(b) = g.world_of_header(wp.dest) else { continue };
                if wp.dest == hid || (a == 0 && b == 0 && g.worlds[0].id == "w0") {
                    continue;
                }
                let there = g.warps(wp.dest);
                let dw = &g.worlds[b];
                let (tx, ty) = match there.get(wp.anchor) {
                    Some(t) => (t.x, t.y),
                    None => (dw.width() / 2, dw.height() / 2),
                };
                links.push((hid, wp.x, wp.y, wp.dest, tx, ty));
            }
        }
        let mut outside: Vec<i64> = (0..g.headers.len() as i64).filter(|&h| g.world_of_header(h) == Some(0)).collect();
        outside.sort();
        let mut out_of: HashMap<i64, Vec<(i64, (i64, i64, i64))>> = HashMap::new();
        let mut into: HashMap<i64, Vec<(i64, (i64, i64, i64))>> = HashMap::new();
        for &(a, ax, ay, b, bx, by) in &links {
            out_of.entry(b).or_default().push((a, (b, bx, by))); // a's exit arrives in b
            into.entry(a).or_default().push((b, (a, ax, ay))); // b is entered from a
        }
        let mut found: HashMap<i64, (i64, i64, i64)> = HashMap::new();
        for step in [&out_of, &into] {
            // breadth first from outside, so every place gets its shortest way
            let mut queue: VecDeque<(i64, Option<(i64, i64, i64)>)> = outside.iter().map(|&n| (n, None)).collect();
            let mut seen: std::collections::HashSet<i64> = outside.iter().cloned().collect();
            while let Some((node, spot)) = queue.pop_front() {
                for &(nxt, here) in step.get(&node).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if seen.insert(nxt) {
                        let s = spot.unwrap_or(here);
                        found.entry(nxt).or_insert(s);
                        queue.push_back((nxt, Some(s)));
                    }
                }
            }
        }
        found
    }

    /// Where an Escape Rope brings you from a world (web/game.py: escape).
    fn escape(&mut self, wi: usize) -> Value {
        if wi == 0 {
            return Value::Null;
        }
        if self.escapes.is_none() {
            self.escapes = Some(self.find_escapes());
        }
        let found = self.escapes.as_ref().unwrap();
        let at = self.nodes(wi).into_iter().find_map(|n| found.get(&n).cloned());
        let worlds = &self.maps.worlds;
        let Some((node, x, y)) = at else {
            let name = &worlds[wi].base;
            if let Some(p) = worlds[0].placed.iter().find(|p| &p.map.name == name) {
                return json!({"world": worlds[0].id, "name": p.map.name, "x": p.x + p.map.width / 2, "y": p.y + p.map.height / 2});
            }
            return json!({"world": worlds[0].id, "name": worlds[0].name});
        };
        let there = &worlds[self.maps.world_of_header(node).unwrap()];
        let place = there.placed.iter().find(|p| p.x <= x && x < p.x + p.map.width && p.y <= y && y < p.y + p.map.height).map(|p| p.map.name.clone()).unwrap_or_else(|| there.name.clone());
        json!({"world": there.id, "name": place, "x": x, "y": y})
    }

    /// 4 pixels per tile, so each tile can move up with the height of its ground.
    fn encounter_mask(&mut self, key: &str, group: &str, rgb: &[u8]) -> Option<Result<(usize, usize, Vec<u8>), String>> {
        let Some((wi, pi)) = self.placed_map(key) else { return Some(Err("unknown map or group".into())) };
        if !["land", "dark", "shaking", "water", "fishing", "rock_smash"].contains(&group) {
            return Some(Err("unknown map or group".into()));
        }
        let masks = self.masks(wi, pi)?;
        let (w, h) = (masks.w, masks.h);
        let none = vec![false; w * h];
        let mask = masks.get(group).unwrap_or(&none); // rocks aren't read yet
        let world = &self.maps.worlds[wi];
        let p = &world.placed[pi];
        let mut arr = vec![0u8; w * 4 * h * 4 * 4];
        let water = group == "water" || group == "fishing";
        for i in (0..w * h).filter(|&i| mask[i]) {
            let (x, y) = (i % w, i / w);
            let lift = self.maps.lift(world, p.x + x as i64, p.y + y as i64, water);
            let top = ((y as f64 - lift) * 4.0).round_ties_even() as i64;
            for row in top.max(0)..(top + 4).max(0) {
                if row as usize >= h * 4 {
                    break;
                }
                for col in x * 4..x * 4 + 4 {
                    let o = (row as usize * w * 4 + col) * 4;
                    for (c, v) in rgb.iter().take(3).enumerate() {
                        arr[o + c] = *v;
                    }
                    arr[o + 3] = 255;
                }
            }
        }
        Some(Ok((w * 4, h * 4, arr)))
    }

    pub fn answer(&mut self, parts: &[&str], query: &str) -> Option<Reply> {
        if let Some(r) = self.answer_dex(parts).or_else(|| self.answer5(parts)) {
            return Some(r);
        }
        match parts {
            ["world", wid] if !wid.ends_with(".png") => Some(match self.world(wid) {
                Some(wi) => Reply::Json(self.world_detail(wi)),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["world", wid] => Some(match self.world(wid.trim_end_matches(".png")) {
                Some(_) => Reply::NotFound("no picture of the whole world for this game".into()),
                None => Reply::NotFound("unknown world".into()),
            }),
            ["trainers"] => {
                let maps: serde_json::Map<String, Value> = self.people().map(|p| p.trainers.by_map.iter().map(|(k, v)| (k.clone(), json!(v))).collect()).unwrap_or_default();
                Some(Reply::Json(json!({"maps": maps})))
            }
            ["items"] => {
                let (maps, rope) = match self.people() {
                    Some(p) => (
                        p.items.by_map.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<String, Value>>(),
                        p.items.items.iter().find(|(_, v)| v.0 == "Escape Rope").map(|(&k, _)| k),
                    ),
                    None => (Default::default(), None),
                };
                Some(Reply::Json(json!({"maps": maps, "rope": rope})))
            }
            ["npcs"] => Some(Reply::Json(json!({"maps": self.talk().0, "badges": [], "fly": [], "roamers": {"routes": [], "who": {}, "level": 0}}))),
            ["events"] => {
                let mut maps: serde_json::Map<String, Value> = self.people().map(|p| p.events.iter().map(|(k, v)| (k.clone(), json!(v))).collect()).unwrap_or_default();
                for (key, gifts) in &self.talk().1 {
                    maps.entry(key.clone()).or_insert_with(|| json!([])).as_array_mut().unwrap().extend(gifts.iter().cloned());
                }
                Some(Reply::Json(json!({"maps": maps})))
            }
            ["trainerpic", name] => {
                let pic = name.trim_end_matches(".png").parse::<i64>().ok();
                self.people();
                let Some(Some(p)) = self.people.as_ref() else { return Some(Reply::NotFound("not available for this game".into())) };
                Some(png_of(pic.and_then(|c| p.trainers.pic_rgba(&self.maps, c)), "no image"))
            }
            ["itemicon", name] => {
                let item = name.trim_end_matches(".png").parse::<i64>().ok();
                self.people();
                let Some(Some(p)) = self.people.as_ref() else { return Some(Reply::NotFound("not available for this game".into())) };
                Some(png_of(item.and_then(|i| p.items.icon_rgba(&self.maps, i)), "no image"))
            }
            ["itemball.png"] => {
                self.people();
                let Some(Some(p)) = self.people.as_mut() else { return Some(Reply::NotFound("not available for this game".into())) };
                let img = p.items.ball_gfx_id.and_then(|g| p.sprites.render(&self.maps, g, "down"));
                Some(png_of(img, "no image"))
            }
            ["npc", gfx, facing] => {
                self.people();
                let Some(Some(p)) = self.people.as_mut() else { return Some(Reply::NotFound("not available for this game".into())) };
                let img = gfx.parse::<i64>().ok().and_then(|g| p.sprites.render(&self.maps, g, facing.trim_end_matches(".png")));
                Some(png_of(img, "no image"))
            }
            ["npcsheet", name] => {
                let gfx = name.trim_end_matches(".png").parse::<i64>().ok();
                self.people();
                let Some(Some(p)) = self.people.as_ref() else { return Some(Reply::NotFound("not available for this game".into())) };
                Some(png_of(gfx.and_then(|g| sheet(&p.sprites, &self.maps, g)), "no image"))
            }
            ["arrow.png"] | ["door", _, _, _] | ["dex" | "move" | "pokepic", ..] | ["battle"] | ["battleart", _]
            | ["summaryart", _] | ["savelayout"] | ["secretbases"] | ["secretbase", _] => Some(Reply::NotFound("not available for this game".into())),
            ["terrain", _] | ["tileinfo", _] => Some(Reply::NotFound("no terrain for this game".into())),
            ["reach", rest @ ..] => {
                let Some(mut atlas) = self.atlas.take().or_else(|| self.atlas4()).or_else(|| self.atlas5()) else { return Some(Reply::NotFound("not available for this game".into())) };
                let reply = crate::reach::reply(&mut atlas, rest);
                self.atlas = Some(atlas);
                Some(reply)
            }
            ["mirage"] | ["mirage.png"] => Some(Reply::NotFound("no Mirage Island".into())),
            ["encounters"] => Some(Reply::Json(self.enc.as_ref().map(|e| e.to_json()).unwrap_or_else(|| json!({"maps": {}, "species": {}})))),
            [kind @ ("icon" | "iconsheet"), name] => {
                let Some(enc) = self.enc.as_ref() else { return Some(Reply::NotFound("not available for this game".into())) };
                let sp = name.trim_end_matches(".png").parse::<i64>().ok();
                Some(png_of(sp.and_then(|s| enc.icon_rgba(&self.maps, s, if *kind == "icon" { 1 } else { 2 })), "no icon"))
            }
            ["encmask", key, name] => {
                let colour = query.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("c=")).unwrap_or("f2c94c");
                let colour: String = colour.chars().take(6).collect();
                match self.encounter_mask(key, name.trim_end_matches(".png"), &rgb_of(&colour))? {
                    Ok(img) => Some(png_of(Some(img), "no image")),
                    Err(e) => Some(Reply::NotFound(e)),
                }
            }
            ["tiles" | "atiles", wid, z, x, y] => {
                let Some(wi) = self.world(wid) else { return Some(Reply::NotFound("unknown world".into())) };
                let (Ok(z), Ok(x), Ok(y)) = (z.parse::<i32>(), x.parse::<i64>(), y.trim_end_matches(".png").parse::<i64>()) else {
                    return Some(Reply::NotFound("not found".into()));
                };
                if !(MIN_ZOOM..=MAX_ZOOM).contains(&z) {
                    return Some(Reply::NotFound("zoom out of range".into()));
                }
                if query.trim_start_matches('?').split('&').any(|q| q == "quick") {
                    return Some(self.quick_png(wi, z, x, y).map_or_else(|| Reply::NotFound("no quick tile".into()), Reply::Png));
                }
                Some(Reply::Png(self.tile_png(wi, z, x, y).unwrap_or_else(crate::png::empty_png)))
            }
            _ => Some(Reply::NotFound("not found".into())),
        }
    }
}
