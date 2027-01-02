//! What each step of the Unova games is to someone walking, surfing or diving, for reach.rs.
//!
//! A piece of map has one or two layers of 32×32 steps (two where a bridge crosses something). Each step
//! says what it is, whether it's blocked, water or has wild Pokémon, and which plane its ground lies in:
//! a direction and a distance, each a number in a table the field's code has.

use serde_json::json;

use super::encounters::{BW_BLOCKED, BW_WATER, BW_WILD};
use super::game::DsGame;
use super::gen5;
use super::maps::{Maps, Placed, Warp, World, CHUNK, TILT};
use super::nds::{blz_decompress, Bytes, NdsRom};
use crate::api::Reply;
use crate::reach::{bit, id_of, Area, Atlas, Cell, Floors, Ground, DOWN, LEFT, NO_FLOOR, RIGHT, UP};

const WATERFALL: u16 = 0x40;
const DIVE_SPOT: u16 = 0x43;
const BOULDER_HOLE: u16 = 0x1D; // a boulder pushed in fills it
const SEA_FLOOR: u16 = 0x9C;
const LAND: u8 = 3;
const SEA: u8 = 1;
const BRIDGE: u8 = 15;

const NO_GROUND: u16 = 0xFFE; // as a step's plane: this layer has nothing there
const TWO_PLANES: u16 = 2; // the lowest two bits: a corner, with a plane for each half
const HALF: i64 = CHUNK * 8; // planes are measured from the middle of the piece of map, 16 to a step
const MIN_PLANES: usize = 200;

/// Where you start, and the boats you can't do without: once you've been to the first map, you can get to the second.
struct Story {
    start: &'static str,
    rides: &'static [(&'static str, &'static str)],
}

const BW: Story = Story { start: "h389", rides: &[] }; // Nuvema Town
const BW2: Story = Story { start: "h427", rides: &[("h448", "h28")] }; // Aspertia City; Virbank's ship to Castelia

/// Which way the ground can lie, and how far it is from the middle.
struct Planes {
    normals: Vec<[f64; 3]>,
    distances: Vec<f64>,
}

impl Planes {
    /// The two tables, one after the other in one of the field's overlays: some 300 directions, each of
    /// length 1 (4096), that start with straight up.
    fn find(rom: &NdsRom) -> Option<Self> {
        let (table, size) = (rom.data.u32_at(0x50)? as usize, rom.data.u32_at(0x54)? as usize);
        for i in 0..size / 32 {
            let (file, packed) = (rom.data.u32_at(table + i * 32 + 24)?, rom.data.u32_at(table + i * 32 + 28)?);
            let raw = rom.file_id(file as usize);
            let d = if packed >> 24 & 1 != 0 { blz_decompress(raw, (packed & 0xFFFFFF) as usize) } else { raw.to_vec() };
            let normal = |at: usize| {
                let n = [0, 2, 4].map(|o| d.u16_at(at + o).map_or(0.0, |v| v as i16 as f64));
                let length = n.iter().map(|v| v * v).sum::<f64>().sqrt();
                ((length - 4096.0).abs() < 8.0 && n[1] > 0.0).then_some(n)
            };
            let up = [0u8, 0, 0xFE, 0x0F, 0, 0];
            for at in memchr::memmem::find_iter(&d, &up).filter(|at| at % 2 == 0) {
                let normals: Vec<[f64; 3]> = (0..).map_while(|k| normal(at + k * 6)).collect();
                if normals.len() >= MIN_PLANES {
                    let from = (at + normals.len() * 6).next_multiple_of(4);
                    return Some(Planes { normals, distances: d[from..].chunks_exact(4).map(|b| b.i32_at(0).unwrap_or(0) as f64).collect() });
                }
            }
        }
        None
    }

    /// How high the middle of step `t` is, 16 to a step.
    fn height(&self, plane: usize, distance: usize, t: i64) -> Option<i16> {
        height(*self.normals.get(plane)?, *self.distances.get(distance)?, t)
    }
}

fn height(n: [f64; 3], far: f64, t: i64) -> Option<i16> {
        let (x, z) = ((t % CHUNK * 16 + 8 - HALF) as f64, (HALF - t / CHUNK * 16 - 8) as f64);
        (n[1] > 0.0).then(|| (-(n[0] * x + n[2] * z + far) / n[1]).round() as i16)
}

/// One layer's step.
struct Step {
    kind: u16,
    flags: u16,
    height: i16,
}

/// The steps of a piece of map, one above the other where it has two layers.
fn steps(maps: &Maps, planes: &Planes, cid: usize) -> Vec<Vec<Step>> {
    let mut out: Vec<Vec<Step>> = (0..CHUNK * CHUNK).map(|_| vec![]).collect();
    if let Some(d) = maps.long_steps(cid) {
        for (t, s) in d.chunks_exact(24).enumerate() {
            let n = [0, 2, 4].map(|o| s.u16_at(o).map_or(0.0, |v| v as i16 as f64));
            let height = height(n, s.i32_at(12).unwrap_or(0) as f64, t as i64).unwrap_or(NO_FLOOR);
            out[t].push(Step { kind: s.u16_at(20).unwrap_or(0), flags: s.u16_at(22).unwrap_or(0), height });
        }
        return out;
    }
    for (layer, corners) in maps.collision(cid).into_iter().zip(maps.corners(cid)) {
        for (t, s) in layer.chunks_exact(4).enumerate().filter(|(_, s)| s[0] != NO_GROUND) {
            let (mut plane, mut distance) = (s[0], s[1]);
            if s[0] & 3 == TWO_PLANES {
                // Both halves are as high in the middle: one will do.
                let row = s[1] as usize * 8;
                (plane, distance) = (corners.u16_at(row).unwrap_or(0), corners.u16_at(row + 4).unwrap_or(u16::MAX));
            }
            let height = planes.height(plane as usize >> 2, distance as usize, t as i64).unwrap_or(NO_FLOOR);
            out[t].push(Step { kind: s[2], flags: s[3], height });
        }
    }
    out
}

/// A step where every layer is blocked, or that you can't just walk on. The game's own code says which way the
/// ledges and currents go.
fn special(kind: u16) -> Option<(Ground, u8)> {
    Some(match kind {
        0x72 => (Ground::Over(RIGHT), LAND),
        0x73 => (Ground::Over(LEFT), LAND),
        0x74 => (Ground::Over(UP), LAND),
        0x75 => (Ground::Over(DOWN), LAND),
        0x94 => (Ground::Current(RIGHT), SEA),
        0x95 => (Ground::Current(LEFT), SEA),
        0x96 => (Ground::Current(UP), SEA),
        0x97 => (Ground::Current(DOWN), SEA),
        WATERFALL => (Ground::Waterfall, SEA),
        BOULDER_HOLE => (Ground::Floor, LAND),
        _ => return None,
    })
}

fn cell(layers: &[Step]) -> (Cell, [i16; 4]) {
    let mut floors = [NO_FLOOR; 4];
    let wet = |s: &Step| s.flags & BW_WATER != 0;
    // The shore is blocked and water: you hop over it, getting on the water and off.
    let mut open: Vec<&Step> = layers.iter().filter(|s| s.flags & BW_BLOCKED == 0 || wet(s) || special(s.kind).is_some()).collect();
    open.sort_by_key(|s| s.height);
    for (f, s) in floors.iter_mut().zip(&open) {
        *f = s.height;
    }
    let Some(low) = open.first() else { return (Cell::new(if layers.is_empty() { Ground::Void } else { Ground::Wall }), floors) };
    let (ground, height) = match special(low.kind) {
        Some(s) => s,
        None if open.iter().all(|s| wet(s)) => (Ground::Water, SEA),
        None if wet(low) => (Ground::Floor, BRIDGE),
        None => (Ground::Floor, LAND),
    };
    let wild = open.iter().find(|s| s.flags & BW_WILD != 0).map_or(0, |s| if wet(s) { 2 } else { 1 });
    (Cell { height, wild, ..Cell::new(ground) }, floors)
}

type Spot = (String, i32, i32);

/// Where the dives are: the spots on the sea, and a landing on each sea floor.
#[derive(Default)]
struct Dives {
    spots: Vec<Spot>,
    floors: Vec<Spot>,
}

/// A placed map's steps and floors. Curved walkways (Skyarrow Bridge, Castelia's streets) have none: you get
/// everywhere on those.
fn ground(maps: &Maps, planes: &Planes, w: &World, p: &Placed, out: &mut Atlas, dives: &mut Dives) -> (Vec<Cell>, Vec<[i16; 4]>) {
    let (width, height) = (p.map.width, p.map.height);
    let pieces = maps.map_cells(w, p);
    let walkway = pieces.iter().all(|c| maps.collision(c.2).is_empty());
    let mut cells = vec![Cell::new(Ground::Void); (width * height) as usize];
    let mut floors = vec![[NO_FLOOR; 4]; cells.len()];
    let mut deep = Vec::new();
    for (cx, cy, cid) in pieces {
        for (t, layers) in steps(maps, planes, cid).into_iter().enumerate() {
            let (gx, gy) = (cx * CHUNK + t as i64 % CHUNK, cy * CHUNK + t as i64 / CHUNK);
            let (x, y) = (gx - p.x, gy - p.y);
            if !(0..width).contains(&x) || !(0..height).contains(&y) {
                continue;
            }
            let at = (y * width + x) as usize;
            (cells[at], floors[at]) = if walkway { (Cell::new(Ground::Floor), floors[at]) } else { cell(&layers) };
            let is = |kind: u16| layers.iter().any(|s| s.kind == kind);
            let here = (w.id.clone(), gx as i32, gy as i32);
            if is(DIVE_SPOT) {
                dives.spots.push(here);
            } else if is(SEA_FLOOR) {
                deep.push(here);
            }
            if is(BOULDER_HOLE) {
                out.blocks.push((p.map.key.clone(), x as i32, y as i32, bit("strength")));
            }
        }
    }
    if !deep.is_empty() {
        dives.floors.push(deep.swap_remove(deep.len() / 2));
    }
    (cells, floors)
}

/// Every door. Those on a walkway say how far along it they are, not where: they all count as one spot.
fn doors(maps: &Maps, out: &mut Atlas) {
    // A map can have steps too, at both ends of its walkway (Village Bridge): where its wide doors are.
    fn ends(warps: &[Warp]) -> impl Iterator<Item = &Warp> {
        warps.iter().filter(|o| !o.walkway && o.size != (1, 1))
    }
    let spot = |h: i64, anchor: usize| -> Option<Spot> {
        let w = &maps.worlds[maps.world_of_header(h)?];
        let warps = maps.warps(h);
        let on = warps.get(anchor)?;
        if !on.walkway {
            return Some((w.id.clone(), on.x as i32, on.y as i32));
        }
        let p = w.placed.iter().find(|p| p.map.header == h)?;
        let (x, y) = ends(&warps).next().map_or((p.x + p.map.width / 2, p.y + p.map.height / 2), |o| (o.x, o.y));
        Some((w.id.clone(), x as i32, y as i32))
    };
    for h in 0..maps.headers.len() as i64 {
        let Some(w) = maps.world_of_header(h).map(|i| &maps.worlds[i]).filter(|w| maps.in_use(w, h)) else { continue };
        let warps = maps.warps(h);
        if warps.iter().any(|o| o.walkway) {
            let at = |o: &Warp| (w.id.clone(), o.x as i32, o.y as i32);
            for (a, b) in ends(&warps).zip(ends(&warps).skip(1)) {
                out.doors.extend([(at(a), at(b), 0), (at(b), at(a), 0)]);
            }
        }
        for (k, wp) in warps.iter().enumerate() {
            let (Some(from), Some(to)) = (spot(h, k), spot(wp.dest, wp.anchor)) else { continue };
            let (wide, deep) = if wp.walkway { (1, 1) } else { (wp.size.0.clamp(1, CHUNK) as i32, wp.size.1.clamp(1, CHUNK) as i32) };
            for (x, y) in (0..deep).flat_map(|y| (0..wide).map(move |x| (x, y))) {
                out.doors.push(((from.0.clone(), from.1 + x, from.2 + y), to.clone(), 0));
            }
        }
    }
}

impl DsGame {
    /// The maps of the Unova games as reach.rs walks them.
    pub(super) fn atlas5(&mut self) -> Option<Atlas> {
        let story = if gen5::files(self.code())?.second { &BW2 } else { &BW };
        let planes = Planes::find(&self.maps.rom)?;
        let mut out = Atlas::new(story.start.into());
        out.any_side = true;
        let mut dives = Dives::default();
        for w in &self.maps.worlds {
            for p in &w.placed {
                let (cells, heights) = ground(&self.maps, &planes, w, p, &mut out, &mut dives);
                // Gyms have lifts and moving floors: indoors, only where wild Pokémon are do you go by height.
                let moving = w.id != "w0" && !cells.iter().any(|c| c.wild != 0);
                out.areas.push(Area { key: p.map.key.clone(), world: w.id.clone(), x: p.x as i32, y: p.y as i32, w: p.map.width as i32, h: p.map.height as i32, town: false, cells, floors: Some(Floors { heights, moving, tilt: TILT as f32 }), apart: vec![] });
            }
        }
        doors(&self.maps, &mut out);
        for spot in &dives.spots {
            for floor in &dives.floors {
                out.doors.push((spot.clone(), floor.clone(), bit("dive")));
            }
        }
        let people = &self.people5()?.0;
        for (mv, needs) in &people.field_moves {
            if let Some(id) = id_of(*mv as i64) {
                out.add_move(id, needs);
            }
        }
        let people = json!(people.by_map);
        out.note_obstacles(&people);
        out.note_things(&people, &["npcs"]);
        for route in ["items", "events", "trainers"] {
            if let Some(Reply::Json(v)) = self.answer(&[route], "") {
                out.note_things(&v["maps"], &[]);
            }
        }
        out.rides = story.rides.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        Some(out)
    }
}
