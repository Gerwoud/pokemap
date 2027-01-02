//! What each step of Platinum, HeartGold and SoulSilver is to someone walking, surfing or climbing, for
//! reach.rs: from the maps' permissions, whose low byte is the tile's behaviour (pret's
//! tile_behaviors.h and metatile_behavior.h) and whose top bit says it's blocked.

use serde_json::json;

use super::encounters::BLOCKED;
use super::game::DsGame;
use super::maps::{Maps, Placed, World, CHUNK, TILT};
use super::nds::Bytes;
use super::people4::needs;
use crate::api::Reply;
use crate::reach::{id_of, Area, Atlas, Cell, Floors, Gate, Ground, DOWN, LEFT, NO_FLOOR, RIGHT, UP};

const TALL_GRASS: [u16; 2] = [0x02, 0x03];
const SURFABLE: [u16; 8] = [0x10, 0x12, 0x14, 0x15, 0x19, 0x22, 0x2A, 0x2B];
const WHIRLPOOL: u16 = 0x11; // HeartGold and SoulSilver
const WATERFALL: u16 = 0x13;
const BRIDGE_OVER_WATER: [u16; 3] = [0x73, 0x78, 0x7C]; // you walk over it and surf under it
// The sides you can't cross: east (0x30) to south-west (0x37), then both of two
const SHUT: [u8; 8] = [1 << RIGHT, 1 << LEFT, 1 << UP, 1 << DOWN, 1 << UP | 1 << RIGHT, 1 << UP | 1 << LEFT, 1 << DOWN | 1 << RIGHT, 1 << DOWN | 1 << LEFT];
const UP_DOWN: u8 = 1 << UP | 1 << DOWN;
const SIDEWAYS: u8 = 1 << LEFT | 1 << RIGHT;

const SURF: u16 = 57;
const LAND: u8 = 3; // the heights reach.rs gets on and off the water at
const SEA: u8 = 1;
const BRIDGE: u8 = 15;

// The scripts that use a move on the ground itself; the trees, rocks and boulders are in people4.rs.
const GROUND_SCRIPTS: std::ops::RangeInclusive<u16> = 10003..=10016;

/// What decides which way round you go in one game: the blocks and boats of its story, by map.
struct Story {
    start: &'static str,
    surf_badge: u16, // the one badge the games check outside their scripts
    gates: &'static [(&'static str, &'static str)], // a map that's closed until you've been to the second
    sleepers: &'static [(i64, &'static str)],       // the same for a Pokémon in the way
    rides: &'static [(&'static str, &'static str)], // boats
    lifts: &'static [&'static str],                 // maps with a floor that carries you up and down
}

// The ship and the road to Kanto and the Battle Frontier are for champions, Mt. Silver for who has been to Professor Oak there. The odd
// tree on Route 36 wants the SquirtBottle from Goldenrod, Snorlax a radio channel you get in Lavender.
const HGSS: Story = Story {
    start: "h60", // New Bark Town
    surf_badge: 4,
    gates: &[("h330", "h58"), ("h27", "h58"), ("h411", "h58"), ("h32", "h49")], // Olivine's port, Route 22, the way to the Battle Frontier, Route 28
    sleepers: &[(185, "h76"), (143, "h53")],
    rides: &[],
    lifts: &[],
};
// Canalave's boat to Iron Island, and Snowpoint's to the Battle Zone, once you're in the Hall of Fame.
const PT: Story = Story {
    start: "h411", // Twinleaf Town
    surf_badge: 4,
    gates: &[],
    sleepers: &[],
    rides: &[("h33", "h288"), ("h187", "h188")],
    lifts: &["h291", "h294"], // Iron Island
};

fn cell(v: u16) -> Cell {
    let (kind, blocked) = (v & 0xFF, v & BLOCKED != 0);
    let (ground, height) = match kind {
        0x38 => (Ground::Over(RIGHT), LAND),
        0x39 => (Ground::Over(LEFT), LAND),
        0x3A => (Ground::Over(UP), LAND),
        0x3B => (Ground::Over(DOWN), LAND),
        0x4B | 0x4C => (Ground::Climb, 0),
        WATERFALL => (Ground::Waterfall, SEA),
        WHIRLPOOL => (Ground::Whirlpool, SEA),
        _ if blocked => (Ground::Wall, LAND),
        0x50 => (Ground::Current(RIGHT), SEA),
        0x51 => (Ground::Current(LEFT), SEA),
        0x52 => (Ground::Current(UP), SEA),
        0x53 => (Ground::Current(DOWN), SEA),
        k if SURFABLE.contains(&k) => (Ground::Water, SEA),
        k if BRIDGE_OVER_WATER.contains(&k) => (Ground::Floor, BRIDGE),
        _ => (Ground::Floor, LAND),
    };
    let shut = match kind {
        0x30..=0x37 => SHUT[kind as usize - 0x30],
        0x49 | 0x4C => UP_DOWN,
        0x4A | 0x4B => SIDEWAYS,
        _ => 0,
    };
    let wild = match ground {
        Ground::Water | Ground::Current(_) => 2,
        Ground::Floor if TALL_GRASS.contains(&kind) => 1,
        _ => 0,
    };
    Cell { height, shut, wild, ..Cell::new(ground) }
}

/// Every step of a placed map, and the floors there.
fn ground(maps: &Maps, w: &World, p: &Placed, wild: bool) -> (Vec<Cell>, Vec<[i16; 4]>) {
    let (width, height) = (p.map.width, p.map.height);
    let mut out = vec![Cell::new(Ground::Void); (width * height) as usize];
    let mut floors = vec![[NO_FLOOR; 4]; out.len()];
    for (cx, cy, cid) in maps.map_cells(w, p) {
        let up = surfaces(maps, cid).unwrap_or_default();
        for (t, v) in maps.perm(cid).into_iter().enumerate() {
            let (x, y) = (cx * CHUNK - p.x + t as i64 % CHUNK, cy * CHUNK - p.y + t as i64 / CHUNK);
            if (0..width).contains(&x) && (0..height).contains(&y) {
                let at = (y * width + x) as usize;
                out[at] = cell(v);
                for (floor, h) in floors[at].iter_mut().zip(up.get(t).into_iter().flatten()) {
                    *floor = *h;
                }
            }
        }
    }
    // Without tall grass, a cave's: wild Pokémon are anywhere on its floor.
    if wild && !out.iter().any(|c| c.wild == 1) {
        for c in out.iter_mut().filter(|c| c.ground == Ground::Floor) {
            c.wild = 1;
        }
    }
    (out, floors)
}

/// The surfaces you can stand on in a chunk, one above the other where a bridge crosses: their heights at the
/// middle of each tile, in units (16 to a tile), lowest first. From the chunk's BDHC: flat and sloping rectangles.
fn surfaces(maps: &Maps, cid: usize) -> Option<Vec<Vec<i16>>> {
    let d = maps.surface_data(cid)?;
    let count = |k: usize| d.u16_at(4 + k * 2).map(|n| n as usize);
    let (points, normals, heights, plates) = (count(0)?, count(1)?, count(2)?, count(3)?);
    let at_points = 16;
    let at_normals = at_points + points * 8;
    let at_heights = at_normals + normals * 12;
    let at_plates = at_heights + heights * 4;
    let fx = |at: usize| d.i32_at(at).map(|v| v as f64 / 4096.0);
    let mut out = vec![Vec::new(); (CHUNK * CHUNK) as usize];
    let half = (CHUNK * 8) as f64; // measured from the middle of the chunk
    for k in 0..plates {
        let index = |n: usize| d.u16_at(at_plates + k * 8 + n * 2).map(|v| v as usize);
        let (a, b) = (at_points + index(0)? * 8, at_points + index(1)? * 8);
        let (x0, z0, x1, z1) = (fx(a)?.min(fx(b)?), fx(a + 4)?.min(fx(b + 4)?), fx(a)?.max(fx(b)?), fx(a + 4)?.max(fx(b + 4)?));
        let n = at_normals + index(2)? * 12;
        let (nx, ny, nz, far) = (fx(n)?, fx(n + 4)?, fx(n + 8)?, fx(at_heights + index(3)? * 4)?);
        if ny == 0.0 {
            continue;
        }
        for t in 0..CHUNK * CHUNK {
            let (x, z) = ((t % CHUNK * 16 + 8) as f64 - half, (t / CHUNK * 16 + 8) as f64 - half);
            if (x0..=x1).contains(&x) && (z0..=z1).contains(&z) {
                out[t as usize].push((-(nx * x + nz * z + far) / ny).round() as i16);
            }
        }
    }
    for tile in &mut out {
        tile.sort();
        tile.dedup();
    }
    Some(out)
}

/// Where a bike ramp throws you (Platinum): from the step before it to the third one after it.
fn ramps(maps: &Maps, w: &World, p: &Placed, out: &mut Atlas) {
    for (cx, cy, cid) in maps.map_cells(w, p) {
        for (t, v) in maps.perm(cid).into_iter().enumerate() {
            let way = match v & 0xFF {
                0xD7 => 1,
                0xD8 => -1,
                _ => continue,
            };
            let (x, y) = ((cx * CHUNK) as i32 + t as i32 % CHUNK as i32, (cy * CHUNK) as i32 + t as i32 / CHUNK as i32);
            out.doors.push(((w.id.clone(), x - way, y), (w.id.clone(), x + 3 * way, y), 0));
        }
    }
}

/// Every door, by the header it belongs to: those of a room's unused copies lead nowhere you can be.
fn doors(maps: &Maps, out: &mut Atlas) {
    for h in 0..maps.headers.len() as i64 {
        let Some(w) = maps.world_of_header(h).map(|i| &maps.worlds[i]) else { continue };
        if !w.placed.iter().any(|p| p.map.header == h) && !w.matrix.headers.as_ref().is_some_and(|hs| hs.contains(&h)) {
            continue;
        }
        for wp in maps.warps(h).iter() {
            let Some(to) = maps.world_of_header(wp.dest).map(|i| &maps.worlds[i]) else { continue };
            let there = maps.warps(wp.dest);
            let Some(t) = there.get(wp.anchor) else { continue };
            out.doors.push(((w.id.clone(), wp.x as i32, wp.y as i32), (to.id.clone(), t.x as i32, t.y as i32), 0));
        }
    }
}

impl DsGame {
    /// The maps as reach.rs walks them; None for Black and White, whose ground isn't read yet.
    pub(super) fn atlas4(&mut self) -> Option<Atlas> {
        let story = match self.code().get(..3)? {
            "IPK" | "IPG" => &HGSS,
            "CPU" => &PT,
            _ => return None,
        };
        let mut out = Atlas::new(story.start.into());
        for w in &self.maps.worlds {
            for p in &w.placed {
                let wild = self.enc.as_ref().is_some_and(|e| e.get(&p.map.key).is_some());
                let (cells, heights) = ground(&self.maps, w, p, wild);
                // Gyms, the League and the Lighthouse have lifts and moving floors too: indoors, only caves go by height.
                let moving = (w.id != "w0" && !wild) || story.lifts.contains(&p.map.key.as_str());
                ramps(&self.maps, w, p, &mut out);
                out.areas.push(Area { key: p.map.key.clone(), world: w.id.clone(), x: p.x as i32, y: p.y as i32, w: p.map.width as i32, h: p.map.height as i32, town: false, cells, floors: Some(Floors { heights, moving, tilt: TILT as f32 }), apart: vec![] });
            }
        }
        doors(&self.maps, &mut out);
        let people = json!(self.talk().0);
        out.note_obstacles(&people);
        out.note_things(&people, &["npcs"]);
        for route in ["items", "events", "trainers"] {
            if let Some(Reply::Json(v)) = self.answer(&[route], "") {
                out.note_things(&v["maps"], &[]);
                if route == "events" {
                    for (species, key) in story.sleepers {
                        out.sleeper(&v["maps"], *species, key);
                    }
                }
            }
        }
        let people = self.people.as_ref()?.as_ref()?;
        let scripts = people.talk_scripts(&self.maps)?;
        let leaders = scripts.leaders(&self.maps.rom);
        for script in GROUND_SCRIPTS {
            let badge = (scripts.obstacle(&self.maps.rom, script).is_some_and(|o| o.0 == SURF)).then_some(story.surf_badge);
            if let Some((id, v)) = needs(&self.maps, &scripts, people, &leaders, script, badge).and_then(|(mv, v)| Some((id_of(mv as i64)?, v))) {
                out.add_move(id, &v);
            }
        }
        out.gates.extend(story.gates.iter().map(|(map, key)| Gate { map: map.to_string(), step: None, key: key.to_string() }));
        out.rides = story.rides.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        Some(out)
    }
}
