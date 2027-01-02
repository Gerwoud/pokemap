//! The people and signs of the Unova games, with the sprites to draw them.
//!
//! A map's event file lists its signs (20 bytes each) and its people (36). The script number of
//! each says what it is: 3000 and up is a trainer, 7000 and up an item ball, 8000 and up a hidden
//! item; the rest talk, through a script of the map or one that every map shares.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{json, Value};

use super::encounters::{BW_BLOCKED, BW_WATER};
use super::gen5;
use super::maps::{Maps, Placed, World, CHUNK};
use super::nds::{Bytes, Narc};
use super::nsbmd::load_texset;
use super::people::DsItems;
use super::script5::{Found, Player, Scripts, Start};

pub const SIGN_SIZE: usize = 20;
pub const PERSON_SIZE: usize = 36;
const NOT_TALK: std::ops::Range<u16> = 3000..9000; // trainers, item balls, hidden items
const SPRITE_ROW: usize = 28;
pub const MAX_TEXTS: usize = 12;
pub const FACING: [&str; 4] = ["up", "down", "left", "right"];
/// The page's sheet has a row per direction in this order, and standing and two steps in each.
const SHEET: [&str; 4] = ["down", "up", "left", "right"];

// Scripts every map shares, for what a move clears or crosses. None asks for a badge.
const TREE: u16 = 10004;
const BOULDER: u16 = 10000;
/// All of them, in the order you get the moves.
const FIELD_SCRIPTS: [u16; 5] = [TREE, BOULDER, 10002, 10006, 10011]; // Surf, Waterfall, Dive

pub type Picture = (usize, usize, Vec<u8>);

/// How a person moves about, by the movement number in the event file.
enum Moves {
    Still,
    Look,
    Wander(bool, bool), // left and right, up and down
}

fn moves(kind: u16) -> Moves {
    match kind {
        2 => Moves::Look,
        3 => Moves::Wander(true, true),
        4 => Moves::Wander(false, true),
        5 => Moves::Wander(true, false),
        _ => Moves::Still,
    }
}

pub struct People5 {
    table: Vec<u8>,
    rows: HashMap<u16, usize>,
    sprites: Narc,
    pub items: DsItems,
    pub by_map: BTreeMap<String, Value>,
    /// Each move that gets you further, and its name and HM, in the order you get them.
    pub field_moves: Vec<(u16, Value)>,
}

impl People5 {
    pub fn new(maps: &Maps, scripts: &Scripts, items: DsItems) -> Option<Self> {
        let rom = &maps.rom;
        let files = gen5::files(&rom.code)?;
        let table = rom.sub(&rom.narc(files.sprite_table)?, 0)?.to_vec();
        let rows = (0..table.u16_at(0)? as usize).map_while(|k| Some((table.u16_at(4 + k * SPRITE_ROW)?, 4 + k * SPRITE_ROW))).collect();
        let mut p = People5 { table, rows, sprites: rom.narc(files.sprites)?, items, by_map: BTreeMap::new(), field_moves: vec![] };
        let needs: Vec<(u16, u16, Value)> = FIELD_SCRIPTS.iter().filter_map(|&s| p.needs(maps, scripts, s).map(|(mv, v)| (s, mv, v))).collect();
        let clears: HashMap<u16, Value> = needs.iter().filter(|n| n.0 == TREE || n.0 == BOULDER).map(|n| (n.0, n.2.clone())).collect();
        let mut by_map = BTreeMap::new();
        for w in &maps.worlds {
            for placed in &w.placed {
                let (npcs, signs, obstacles) = p.map(maps, scripts, &clears, w, placed);
                if !npcs.is_empty() || !signs.is_empty() || !obstacles.is_empty() {
                    by_map.insert(placed.map.key.clone(), json!({"npcs": npcs, "signs": signs, "obstacles": obstacles}));
                }
            }
        }
        p.by_map = by_map;
        p.field_moves = needs.into_iter().map(|n| (n.1, n.2)).collect();
        Some(p)
    }

    /// The move one of FIELD_SCRIPTS asks for, its name and its HM.
    fn needs(&self, maps: &Maps, scripts: &Scripts, script: u16) -> Option<(u16, Value)> {
        let mv = scripts.asks_move(&maps.rom, script)?;
        let name = scripts.move_name(mv)?;
        let (item, hm) = self.items.items.iter().find(|(_, v)| v.0.starts_with("HM") && v.0.get(5..) == Some(name))?;
        Some((mv, json!({"move": mv, "moveName": name, "hm": hm.0.get(2..4)?.parse::<i64>().ok()?, "hmItem": item})))
    }

    /// The people, the signs, and the trees and boulders in the way.
    fn map(&self, maps: &Maps, scripts: &Scripts, clears: &HashMap<u16, Value>, w: &World, p: &Placed) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
        let hid = p.map.header;
        let d = maps.event_data(hid).unwrap_or(&[]);
        let (Some(n_signs), Some(n_people)) = (d.u8_at(4), d.u8_at(5)) else { return (vec![], vec![], vec![]) };
        let people_at = 8 + n_signs as usize * SIGN_SIZE;
        let place = |x: i64, y: i64| spot(w, p, x, y);
        let lift = |x: i64, y: i64| ground(maps, w, x, y);
        let (mut npcs, mut signs, mut obstacles) = (Vec::new(), Vec::new(), Vec::new());
        let mut taken: HashSet<(i64, i64)> = HashSet::new();
        let mut walkers: Vec<Walker> = Vec::new();
        let mut sign = |x: i64, y: i64, said: &[String], given: &[Value]| {
            if let Some((mx, my)) = place(x, y) {
                put_sign(&mut signs, mx, my, lift(x, y), said, given);
            }
        };
        for k in 0..n_signs as usize {
            let e = 8 + k * SIGN_SIZE;
            let (Some(script), Some(x), Some(y)) = (d.u16_at(e), d.i32_at(e + 8), d.i32_at(e + 12)) else { break };
            if !NOT_TALK.contains(&script) {
                let (said, given) = self.talk(maps, scripts, hid, script);
                sign(x as i64, y as i64, &said, &given);
            }
        }
        for k in 0..n_people as usize {
            let Some(r) = (0..PERSON_SIZE / 2).map(|j| d.u16_at(people_at + k * PERSON_SIZE + j * 2)).collect::<Option<Vec<u16>>>() else { break };
            let (gfx, movement, flag, script, facing) = (r[1], r[2], r[4], r[5], r[6]);
            let (x, y) = (r[14] as i64, r[15] as i64);
            let Some((mx, my)) = place(x, y) else { continue };
            taken.insert((mx, my));
            if NOT_TALK.contains(&script) {
                continue;
            }
            if let Some(needs) = clears.get(&script) {
                let mut ob = needs.clone();
                ob["name"] = json!(if script == TREE { "Small tree" } else { "Boulder" });
                (ob["x"], ob["y"], ob["hidden"]) = (json!(mx), json!(my), json!(false));
                ob["gfx"] = if self.sprite_file(maps, gfx).is_some() { json!(gfx) } else { Value::Null };
                let l = lift(x, y);
                if l != 0.0 {
                    ob["lift"] = json!(l);
                }
                obstacles.push(ob);
                continue;
            }
            // Who battles you is a trainer, and a Pokémon to battle a special one: things5 has those.
            if scripts.scenes(&maps.rom, hid as usize, script, Player::default()).iter().any(|s| !matches!(s.start, Start::Gift(..) | Start::Egg(_))) {
                continue;
            }
            let (said, given) = self.talk(maps, scripts, hid, script);
            if self.sprite_file(maps, gfx).is_none() {
                sign(x, y, &said, &given); // nothing to see, or a 3D model that's part of the scenery
                continue;
            }
            let facing = FACING[(facing & 3) as usize];
            let mut npc = json!({"x": mx, "y": my, "gfx": gfx, "facing": facing, "texts": said, "hidden": flag != 0});
            let l = lift(x, y);
            if l != 0.0 {
                npc["lift"] = json!(l);
            }
            if !given.is_empty() {
                npc["gives"] = json!(given);
            }
            match moves(movement) {
                Moves::Still => {}
                Moves::Look => {
                    npc["move"] = json!("look");
                    npc["looks"] = json!(FACING);
                }
                Moves::Wander(across, along) => walkers.push((npcs.len(), (mx, my), (if across { r[10] as i64 } else { 0 }, if along { r[11] as i64 } else { 0 }))),
            }
            npcs.push(npc);
        }
        if !walkers.is_empty() {
            walk_about(maps, w, p, &mut npcs, walkers, &self.walkable(maps, w, p), &taken);
        }
        (npcs, signs, obstacles)
    }

    pub fn talk(&self, maps: &Maps, scripts: &Scripts, hid: i64, script: u16) -> (Vec<String>, Vec<Value>) {
        let (mut said, mut given) = (Vec::new(), Vec::new());
        for f in scripts.read(&maps.rom, hid as usize, script) {
            match f {
                Found::Text(t) if said.len() < MAX_TEXTS => said.push(t),
                Found::Text(_) | Found::Shop(_) => {}
                Found::Give(item, n) => given.push(json!({"item": item, "name": self.items.name(item), "qty": n})),
            }
        }
        (said, given)
    }

    /// The tiles of a placed map you can walk on.
    fn walkable(&self, maps: &Maps, w: &World, p: &Placed) -> HashSet<(i64, i64)> {
        let mut out = HashSet::new();
        for (cx, cy, cid) in maps.map_cells(w, p) {
            let Some(layer) = maps.collision(cid).into_iter().next() else { continue };
            for t in 0..CHUNK * CHUNK {
                if layer[t as usize * 4 + 3] & (BW_BLOCKED | BW_WATER) == 0 {
                    out.insert((cx * CHUNK - p.x + t % CHUNK, cy * CHUNK - p.y + t / CHUNK));
                }
            }
        }
        out
    }

    // ---------- sprites ----------
    /// The file of a sprite; None for an unseen one (no drawing in its row) or a 3D model.
    pub fn sprite_file<'a>(&self, maps: &'a Maps, gfx: u16) -> Option<&'a [u8]> {
        let row = *self.rows.get(&gfx)?;
        let file = self.table.u16_at(row + 16)?;
        maps.rom.sub(&self.sprites, file as usize).filter(|d| d.get(..4) == Some(b"BTX0") && self.table.get(row + 3) != Some(&0))
    }

    /// The pictures for each direction of SHEET: standing, one step, the other step.
    fn frames(&self, maps: &Maps, gfx: u16) -> Option<Vec<[Picture; 3]>> {
        let ts = load_texset(self.sprite_file(maps, gfx)?)?;
        let pal = ts.palettes.first()?.0.clone();
        let number = |s: &str| s.rsplit('.').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let mut names: Vec<&String> = ts.textures.iter().map(|t| &t.0).collect();
        names.sort_by_key(|n| number(n));
        let draw = |k: usize, flip: bool| -> Option<Picture> {
            let img = ts.rgba(names.get(k)?, Some(&pal))?;
            let mut px = img.px.clone();
            // Some are filled behind with the palette's first colour, which the game doesn't draw.
            if px[3] != 0 {
                let back = [px[0], px[1], px[2]];
                px.chunks_exact_mut(4).filter(|c| c[..3] == back).for_each(|c| c[3] = 0);
            }
            if flip {
                px = px.chunks_exact(img.w * 4).flat_map(|row| row.chunks_exact(4).rev().flatten().copied().collect::<Vec<u8>>()).collect();
            }
            Some((img.w, img.h, px))
        };
        // Which pictures are which: by how many there are. Up, down, left, right; a right side that
        // is missing is the left one mirrored.
        let set = |k: [usize; 3], flip: bool| Some([draw(k[0], flip)?, draw(k[1], flip)?, draw(k[2], flip)?]);
        let of = |up: [usize; 3], down: [usize; 3], left: [usize; 3], right: Option<[usize; 3]>| {
            Some(vec![set(down, false)?, set(up, false)?, set(left, false)?, set(right.unwrap_or(left), right.is_none())?])
        };
        match names.len() {
            6 => of([0, 1, 0], [2, 3, 2], [4, 5, 4], None),
            7 => of([0, 1, 0], [2, 3, 2], [4, 5, 6], None),
            8 => of([0, 1, 0], [2, 3, 2], [4, 5, 4], Some([6, 7, 6])),
            n if n >= 12 && !names[0].contains("poke") => of([0, 1, 2], [3, 4, 5], [6, 7, 8], Some([9, 10, 11])),
            n => {
                // One pose: the first that isn't a placeholder (a line across an empty square).
                let real = |p: Picture| p.2.chunks_exact(4).map(|c| c[..3].to_vec()).collect::<HashSet<_>>().len() > 2;
                let k = (0..n).find(|&k| draw(k, false).is_some_and(real))?;
                of([k; 3], [k; 3], [k; 3], Some([k; 3]))
            }
        }
    }

    /// Every pose of a person in one picture, cut off where the lowest one stands.
    pub fn sheet(&self, maps: &Maps, gfx: u16) -> Option<Picture> {
        sheet_of(&self.frames(maps, gfx)?)
    }

    /// A person standing, facing one way.
    pub fn standing(&self, maps: &Maps, gfx: u16, facing: &str) -> Option<Picture> {
        let row = SHEET.iter().position(|d| *d == facing)?;
        let (w, h, px) = self.sheet(maps, gfx)?;
        let (fw, fh) = (w / 3, h / 4);
        Some((fw, fh, (0..fh).flat_map(|y| px[(row * fh + y) * w * 4..][..fw * 4].to_vec()).collect()))
    }
}

/// Poses by direction, standing and two steps, in one picture, cut off where the lowest one stands.
pub fn sheet_of(frames: &[[Picture; 3]]) -> Option<Picture> {
    let (w, h) = (frames[0][0].0, frames[0][0].1);
    let drawn = |p: &Picture, y: usize| (0..w).any(|x| p.2[(y * w + x) * 4 + 3] != 0);
    let bottom = (0..h).rev().find(|&y| frames.iter().flatten().any(|p| drawn(p, y)))? + 1;
    let mut out = vec![0u8; w * 3 * bottom * 4 * 4];
    for (r, row) in frames.iter().enumerate() {
        for (c, p) in row.iter().enumerate() {
            for y in 0..bottom {
                let at = ((r * bottom + y) * w * 3 + c * w) * 4;
                out[at..at + w * 4].copy_from_slice(&p.2[y * w * 4..(y + 1) * w * 4]);
            }
        }
    }
    Some((w * 3, bottom * 4, out))
}

/// Add a sign. A wide one is several spots with the same text: one marker will do.
pub fn put_sign(signs: &mut Vec<Value>, x: i64, y: i64, lift: f64, said: &[String], given: &[Value]) {
    if said.is_empty() {
        return;
    }
    let mut s = json!({"x": x, "y": y, "texts": said});
    if lift != 0.0 {
        s["lift"] = json!(lift);
    }
    if !given.is_empty() {
        s["gives"] = json!(given);
    }
    if !signs.iter().any(|o| o["texts"] == s["texts"] && (o["x"].as_i64().unwrap() - x).abs() + (o["y"].as_i64().unwrap() - y).abs() <= 1) {
        signs.push(s);
    }
}

/// Someone who walks: which of the map's people, where they start and how far they go each way.
pub type Walker = (usize, (i64, i64), (i64, i64));

/// Give everyone who walks the tiles they can get to.
pub fn walk_about(maps: &Maps, w: &World, p: &Placed, npcs: &mut [Value], walkers: Vec<Walker>, free: &HashSet<(i64, i64)>, taken: &HashSet<(i64, i64)>) {
    for (i, at, range) in walkers {
        let lift = |x: i64, y: i64| ground(maps, w, x + p.x, y + p.y);
        let height = lift(at.0, at.1);
        // Only where the ground is as high: the picture moves them with the ground they start on.
        let tiles = wander(at, range, |x, y| free.contains(&(x, y)) && !taken.contains(&(x, y)) && lift(x, y) == height);
        npcs[i]["move"] = json!("wander");
        npcs[i]["tiles"] = json!(tiles);
    }
}

/// Where a spot of the world is on this map, or None for a neighbour's copy across the border.
pub fn spot(w: &World, p: &Placed, x: i64, y: i64) -> Option<(i64, i64)> {
    let here = p.x <= x && x < p.x + p.map.width && p.y <= y && y < p.y + p.map.height
        && !(w.placed.len() > 1 && w.matrix.header_at(x.div_euclid(CHUNK), y.div_euclid(CHUNK)).is_some_and(|h| h != p.map.header));
    here.then(|| (x - p.x, y - p.y))
}

/// How high the ground is drawn; 0 where it's so high or so deep that the picture doesn't reach it.
pub fn ground(maps: &Maps, w: &World, x: i64, y: i64) -> f64 {
    let l = maps.lift(w, x, y, false);
    let drawn = -(maps.top(w) as f64) / 16.0..=w.height() as f64;
    if drawn.contains(&(y as f64 - l)) { l } else { 0.0 }
}

/// The tiles someone can reach without leaving their range.
fn wander(from: (i64, i64), range: (i64, i64), free: impl Fn(i64, i64) -> bool) -> Vec<(i64, i64)> {
    let mut seen = HashSet::from([from]);
    let mut todo = VecDeque::from([from]);
    while let Some((cx, cy)) = todo.pop_front() {
        for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
            let (x, y) = (cx + dx, cy + dy);
            if (x - from.0).abs() <= range.0 && (y - from.1).abs() <= range.1 && !seen.contains(&(x, y)) && free(x, y) {
                seen.insert((x, y));
                todo.push_back((x, y));
            }
        }
    }
    let mut out: Vec<_> = seen.into_iter().collect();
    out.sort();
    out
}
