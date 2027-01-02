//! The DS games' maps (Platinum, HeartGold, SoulSilver; Black, White): map matrices, chunks and
//! their 3D models. A port of backend/ds/maps.py (Gen4 and Gen5 there are one type here).
//!
//! The world is a grid (map matrix) of 32×32-tile chunks. Each chunk file in land_data holds its
//! collision, building placements, a terrain model and height data. Terrain textures come from the
//! area's texture set, named by the map header that owns the grid cell.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use super::nds::{Bytes, Narc, NdsRom};
use super::nsbmd::{is_eye, load_models, load_texset, transform, Image, Model, TexSet};
use super::raster::{level, Canvas};
use super::text::{decode_msgs, decode_msgs5, py_strip};

pub const SEASON: usize = 2; // Black/White outdoor texture set within its group of four
pub const TILT: f64 = 0.7; // seen from the south at an angle, like the games' camera
pub const CHUNK: i64 = 32; // tiles per chunk side
pub const UNITS: f64 = 16.0; // model units per tile
pub const HEADER_SIZE: usize = 24;
/// Pixels above a world's first row its tall things can reach, seen at the TILT angle.
pub const TOP: i32 = 192;
const HEADER5: usize = 48;
const AREA5: usize = 10;
const WILD5: u16 = 0x1FFF; // Black 2 and White 2 keep something else in the bits above

#[derive(Clone, Debug)]
pub struct Header {
    pub area: usize,
    pub matrix: usize,
    pub name: usize,
    pub weather: u8,
    pub wild: usize,
    pub events: usize,
    pub tex: usize,
    pub music: u16,
    pub open: bool,    // under the open sky
    pub indoors: bool, // in a building
}

pub struct Matrix {
    pub id: usize,
    pub width: i64,
    pub height: i64,
    pub headers: Option<Vec<i64>>, // header id per cell (-1 none; Gen 5 filler: -2 - header)
    pub chunks: Vec<i64>,          // map file id per cell (-1 = none)
    pub heights: Option<Vec<u8>>,  // Gen 4: how high the game lifts a cell's model, in steps
}

impl Matrix {
    pub fn chunk(&self, cx: i64, cy: i64) -> i64 {
        if 0 <= cx && cx < self.width && 0 <= cy && cy < self.height {
            self.chunks[(cy * self.width + cx) as usize]
        } else {
            -1
        }
    }
    /// How far up the game lifts a cell's model, in model units: HeartGold, SoulSilver and
    /// Platinum lift the filler between places (trees, sea) to meet the ground around them,
    /// 8 units a step. Places themselves have their height in their model.
    pub fn altitude(&self, cx: i64, cy: i64) -> f64 {
        match &self.heights {
            Some(h) if 0 <= cx && cx < self.width && 0 <= cy && cy < self.height => h[(cy * self.width + cx) as usize] as f64 * 8.0,
            _ => 0.0,
        }
    }
    pub fn header_at(&self, cx: i64, cy: i64) -> Option<i64> {
        self.headers.as_ref().map(|h| h[(cy * self.width + cx) as usize])
    }
}

#[derive(Clone)]
pub struct DsMap {
    pub key: String,
    pub name: String,
    pub header: i64,
    pub width: i64,
    pub height: i64,
    pub weather: u8,
}

pub struct Placed {
    pub map: DsMap,
    pub x: i64,
    pub y: i64,
}

pub struct World {
    pub id: String,
    pub name: String,
    pub base: String, // the place it belongs to: "Castelia City" for its Gym
    pub kind: &'static str,
    pub matrix: Matrix,
    pub header: i64, // the owning header for single-header worlds (interiors)
    pub placed: Vec<Placed>,
}

impl World {
    pub fn width(&self) -> i64 {
        self.matrix.width * CHUNK
    }
    pub fn height(&self) -> i64 {
        self.matrix.height * CHUNK
    }
}

struct Profile {
    region: &'static str,
    names: (&'static str, usize),
    events: &'static str,
    matrix: &'static str,
    land: &'static str,
    map_tex: &'static str,
    build_tex: &'static str,
    // Gen 4
    headers_at: usize,
    count: usize,
    areas: &'static str,
    build_models: &'static str,
    fields: (usize, usize, usize, usize, usize, Option<usize>),
    land_extra: bool,
    /// Rooms number their furniture in a list of their own; byte 6 of an area says which list.
    indoor_models: &'static str,
    // Gen 5
    headers_narc: &'static str,
    build_packs: &'static str,
    indoor_packs: &'static str,
    indoor_tex: &'static str,
    indoor_from: usize,
    /// Which building pack goes with a texture set; the first pair goes by the set's number.
    area_table: &'static str,
}

const PT: Profile = Profile {
    region: "Sinnoh", names: ("msgdata/pl_msg.narc", 433), events: "fielddata/eventdata/zone_event.narc",
    matrix: "fielddata/mapmatrix/map_matrix.narc", land: "fielddata/land_data/land_data.narc",
    map_tex: "fielddata/areadata/area_map_tex/map_tex_set.narc", build_tex: "fielddata/areadata/area_build_model/areabm_texset.narc",
    headers_at: 0xE601C, count: 593, areas: "fielddata/areadata/area_data.narc", build_models: "fielddata/build_model/build_model.narc",
    fields: (0, 2, 14, 16, 18, Some(20)), land_extra: false, indoor_models: "",
    headers_narc: "", build_packs: "", indoor_packs: "", indoor_tex: "", indoor_from: 0, area_table: "",
};
const HGSS: Profile = Profile {
    region: "Johto & Kanto", names: ("a/0/2/7", 279), events: "a/0/3/2", matrix: "a/0/4/1", land: "a/0/6/5",
    map_tex: "a/0/4/4", build_tex: "a/0/7/0", headers_at: 0xF6BE0, count: 540, areas: "a/0/4/2", build_models: "a/0/4/0",
    fields: (1, 4, 0, 16, 18, None), land_extra: true, indoor_models: "a/1/4/8",
    headers_narc: "", build_packs: "", indoor_packs: "", indoor_tex: "", indoor_from: 0, area_table: "",
};
const BW: Profile = Profile {
    region: "Unova", names: ("a/0/0/2", 89), events: "a/1/2/5", matrix: "a/0/0/9", land: "a/0/0/8", map_tex: "a/0/1/4",
    build_tex: "a/1/7/6", headers_at: 0, count: 0, areas: "", build_models: "", fields: (0, 0, 0, 0, 0, None), land_extra: false, indoor_models: "",
    headers_narc: "a/0/1/2", build_packs: "a/2/2/9", indoor_packs: "a/2/3/0", indoor_tex: "a/1/7/7", indoor_from: 210, area_table: "",
};
const BW2: Profile = Profile {
    names: ("a/0/0/2", 109), events: "a/1/2/6", build_tex: "a/1/7/4", build_packs: "a/2/2/5", indoor_packs: "a/2/2/6", indoor_tex: "a/1/7/5",
    indoor_from: 282, area_table: "a/0/1/3", ..BW
};

fn profile(code: &str) -> Option<&'static Profile> {
    match code {
        "CPUE" => Some(&PT),
        "IPKE" | "IPGE" => Some(&HGSS),
        "IRBO" | "IRAO" => Some(&BW),
        "IREO" | "IRDO" => Some(&BW2),
        _ => None,
    }
}

pub struct Build {
    pub model: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub turn: f64,
}

pub struct Chunk {
    pub terrain: Option<Model>,
    pub builds: Vec<Build>,
}

type Building = Option<(Rc<Model>, Option<Rc<TexSet>>)>;

pub struct Maps {
    pub rom: NdsRom,
    pub gen5: bool,
    pf: &'static Profile,
    pub headers: Vec<Header>,
    pub place_names: Vec<String>,
    matrices: Narc,
    pub land: Narc,
    areas: Narc,
    map_tex: Narc,
    build_tex: Narc,
    build_models: Narc,
    indoor_models: Narc,
    build_packs: Narc,
    indoor_packs: Narc,
    indoor_tex: Narc,
    events: Option<Narc>,
    packs_of: Vec<u8>,
    pub worlds: Vec<World>,
    texsets: RefCell<HashMap<(u8, usize), Option<Rc<TexSet>>>>,
    any_tex: RefCell<HashMap<(String, Option<String>), Option<Rc<Image>>>>,
    buildings: RefCell<HashMap<(usize, usize), Building>>,
    chunks: RefCell<HashMap<usize, Rc<Chunk>>>,
    packs: RefCell<HashMap<usize, Rc<HashMap<usize, (usize, usize)>>>>,
    faces: RefCell<HashMap<usize, Rc<Vec<[[f64; 3]; 3]>>>>,
    warps: RefCell<HashMap<i64, Rc<Vec<Warp>>>>,
    tops: RefCell<HashMap<String, i32>>,
    world_of: HashMap<i64, usize>, // the world each header's map is drawn in
}

#[derive(Clone, Copy, Debug)]
pub struct Warp {
    pub x: i64,
    pub y: i64,
    pub dest: i64,
    pub anchor: usize,
    /// Gen 5: how many steps wide and deep.
    pub size: (i64, i64),
    /// Gen 5: on a curved walkway, where x and y say how far along it, not which step.
    pub walkway: bool,
}

const LAYER: usize = (CHUNK * CHUNK * 8) as usize; // bytes
const LONG_STEP: usize = 24;
const SIDES: &[u8] = b"\x20\x00\x20\x00"; // 32 by 32: how a layer starts
const MAP_TEX: u8 = 0;
const BUILD_TEX: u8 = 1;
const INDOOR_TEX: u8 = 2;

impl Maps {
    pub fn new(mut rom: NdsRom) -> Result<Self, String> {
        let pf = profile(&rom.code).ok_or_else(|| format!("DS game {} is not supported yet", rom.code))?;
        let gen5 = !pf.headers_narc.is_empty();
        let mut headers = Vec::new();
        if gen5 {
            let narc = rom.narc(pf.headers_narc).ok_or("no map headers")?;
            let table = rom.sub(&narc, 0).ok_or("no map headers")?;
            for k in 0..table.len() / HEADER5 {
                let o = k * HEADER5;
                headers.push(Header {
                    tex: table.u16_at(o + 2).unwrap() as usize,
                    matrix: table.u16_at(o + 4).unwrap() as usize,
                    name: table[o + 0x1A] as usize,
                    weather: 0,
                    area: 0,
                    wild: (table.u16_at(o + 0x14).unwrap() & WILD5) as usize,
                    events: table.u16_at(o + 0x16).unwrap() as usize,
                    music: table.u16_at(o + 12).unwrap(),
                    open: table[o + 31] & 0x80 != 0,
                    indoors: table[o + 31] & 0x80 == 0,
                });
            }
        } else {
            let a9 = rom.arm9();
            let (f_area, f_mx, f_wild, f_ev, f_name, f_weather) = pf.fields;
            for k in 0..pf.count {
                let o = pf.headers_at + k * HEADER_SIZE;
                let byte = |at: usize| a9.u8_at(at).ok_or("cut-off map headers");
                let word = |at: usize| a9.u16_at(at).ok_or("cut-off map headers");
                headers.push(Header {
                    area: byte(o + f_area)? as usize,
                    matrix: word(o + f_mx)? as usize,
                    name: byte(o + f_name)? as usize,
                    weather: match f_weather {
                        Some(f) => byte(o + f)?,
                        None => 0,
                    },
                    wild: if f_wild == 0 { byte(o)? as usize } else { word(o + f_wild)? as usize },
                    events: word(o + f_ev)? as usize,
                    tex: 0,
                    music: word(o + if pf.land_extra { 12 } else { 10 })?,
                    // HeartGold and SoulSilver: where you can fly from, and a building or a gate
                    open: if pf.land_extra { byte(o + 23)? & 0x10 != 0 } else { matches!(byte(o + 22)? & 0xF, 1 | 2) },
                    indoors: if pf.land_extra { matches!(byte(o + 23)? & 0x1F, 4 | 6) } else { byte(o + 22)? & 0xF == 4 },
                });
            }
        }
        let (path, idx) = pf.names;
        let names_narc = rom.narc(path).ok_or("no place names")?;
        let raw = rom.sub(&names_narc, idx).ok_or("no place names")?;
        let place_names = if gen5 { decode_msgs5(raw) } else { decode_msgs(raw) }.ok_or("cut-off place names")?;
        let narc = |p: &str| -> Result<Narc, String> {
            if p.is_empty() {
                Ok(Narc::default())
            } else {
                rom.narc(p).ok_or_else(|| format!("no archive {p}"))
            }
        };
        let matrices = narc(pf.matrix)?;
        let land = narc(pf.land)?;
        let areas = narc(pf.areas)?;
        let map_tex = narc(pf.map_tex)?;
        let build_tex = narc(pf.build_tex)?;
        let build_models = narc(pf.build_models)?;
        let indoor_models = narc(pf.indoor_models)?;
        let build_packs = narc(pf.build_packs)?;
        let indoor_packs = narc(pf.indoor_packs)?;
        let indoor_tex = narc(pf.indoor_tex)?;
        let events = rom.narc(pf.events);
        let packs_of = rom.file(pf.area_table).unwrap_or_default().to_vec();
        let mut maps = Maps {
            rom, gen5, pf, headers, place_names, matrices, land, areas, map_tex, build_tex, build_models, indoor_models, build_packs, indoor_packs, indoor_tex, events, packs_of,
            worlds: Vec::new(), texsets: Default::default(), any_tex: Default::default(), buildings: Default::default(), tops: Default::default(), world_of: Default::default(), chunks: Default::default(),
            packs: Default::default(), faces: Default::default(), warps: Default::default(),
        };
        maps.worlds = maps.build_worlds()?;
        maps.index_worlds();
        for (id, (place, name)) in super::buildings::names(&maps) {
            let w = maps.worlds.iter_mut().find(|w| w.id == id).unwrap();
            w.placed[0].map.name = name.clone();
            (w.base, w.name) = (place, name);
        }
        Ok(maps)
    }

    pub fn region(&self) -> &'static str {
        self.pf.region
    }

    // ---------- layout ----------
    pub fn matrix(&self, mid: usize) -> Result<Matrix, String> {
        let d = self.rom.sub(&self.matrices, mid).ok_or("no such matrix")?;
        let short = || "cut-off map matrix".to_string();
        if self.gen5 {
            let has_h = d.u32_at(0).ok_or_else(short)?;
            let (w, h) = (d.u16_at(4).ok_or_else(short)? as i64, d.u16_at(6).ok_or_else(short)? as i64);
            let n = (w * h) as usize;
            let mut chunks = Vec::with_capacity(n);
            for i in 0..n {
                let v = d.u32_at(8 + i * 4).ok_or_else(short)?;
                chunks.push(if v == 0xFFFFFFFF { -1 } else { v as i64 });
            }
            let mut headers = None;
            if has_h != 0 {
                let mut hs = Vec::with_capacity(n);
                for i in 0..n {
                    let v = d.u32_at(8 + 4 * n + i * 4).ok_or_else(short)?;
                    hs.push(if v == 0xFFFFFFFF || v as usize >= self.headers.len() { -1 } else { v as i64 });
                }
                headers = Some(fill_headers(&hs, &chunks, w));
            }
            return Ok(Matrix { id: mid, width: w, height: h, headers, chunks, heights: None });
        }
        let (w, h, has_h, has_z, nl) = (d.u8_at(0).ok_or_else(short)? as i64, d.u8_at(1).ok_or_else(short)? as i64, d.u8_at(2).ok_or_else(short)?, d.u8_at(3).ok_or_else(short)?, d.u8_at(4).ok_or_else(short)? as usize);
        let n = (w * h) as usize;
        let mut o = 5 + nl;
        let mut headers = None;
        if has_h != 0 {
            let mut hs = Vec::with_capacity(n);
            for i in 0..n {
                hs.push(d.u16_at(o + i * 2).ok_or_else(short)? as i64);
            }
            headers = Some(hs);
            o += 2 * n;
        }
        let mut heights = None;
        if has_z != 0 {
            heights = Some(d.get(o..o + n).ok_or_else(short)?.to_vec());
            o += n;
        }
        let mut chunks = Vec::with_capacity(n);
        for i in 0..n {
            let v = d.u16_at(o + i * 2).ok_or_else(short)?;
            chunks.push(if v == 0xFFFF { -1 } else { v as i64 });
        }
        Ok(Matrix { id: mid, width: w, height: h, headers, chunks, heights })
    }

    pub fn header_name(&self, hid: i64) -> String {
        let n = if 0 <= hid && (hid as usize) < self.headers.len() { self.headers[hid as usize].name } else { 0 };
        let name = if n < self.place_names.len() { py_strip(&self.place_names[n]).to_string() } else { String::new() };
        if name.trim_matches(|c| c == '-' || c == '－' || c == ' ').is_empty() || name == "Mystery Zone" {
            return format!("Unnamed map {hid}");
        }
        name
    }

    fn weather(&self, hid: i64) -> u8 {
        self.headers[hid as usize].weather
    }

    fn build_worlds(&self) -> Result<Vec<World>, String> {
        let mut worlds = Vec::new();
        let over = self.matrix(0)?;
        let mut w = World { id: "w0".into(), name: self.pf.region.into(), base: self.pf.region.into(), kind: "overworld", matrix: over, header: 0, placed: Vec::new() };
        if let Some(hs) = &w.matrix.headers {
            let mut cells: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
            for y in 0..w.matrix.height {
                for x in 0..w.matrix.width {
                    let i = (y * w.matrix.width + x) as usize;
                    if w.matrix.chunks[i] >= 0 {
                        cells.entry(hs[i]).or_default().push((x, y));
                    }
                }
            }
            for (hid, cs) in cells {
                if hid <= 0 || hid as usize >= self.headers.len() {
                    continue; // filler around the playable area
                }
                let (x0, x1) = (cs.iter().map(|c| c.0).min().unwrap(), cs.iter().map(|c| c.0).max().unwrap());
                let (y0, y1) = (cs.iter().map(|c| c.1).min().unwrap(), cs.iter().map(|c| c.1).max().unwrap());
                let m = DsMap { key: format!("h{hid}"), name: self.header_name(hid), header: hid, width: (x1 - x0 + 1) * CHUNK, height: (y1 - y0 + 1) * CHUNK, weather: self.weather(hid) };
                w.placed.push(Placed { map: m, x: x0 * CHUNK, y: y0 * CHUNK });
            }
        }
        worlds.push(w);
        // Every other matrix belongs to the headers that point at it: interiors, caves, etc.
        let mut by_matrix: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
        for (hid, h) in self.headers.iter().enumerate() {
            if h.matrix != 0 && h.matrix < self.matrices.len() {
                by_matrix.entry(h.matrix).or_default().push(hid as i64);
            }
        }
        let rooms = self.rooms(&worlds[0].matrix)?;
        for (mid, hids) in by_matrix {
            let mx = self.matrix(mid)?;
            if !mx.chunks.iter().any(|&c| c >= 0) {
                continue;
            }
            let hid = hids.iter().copied().find(|h| rooms.contains(h)).unwrap_or(hids[0]);
            // The first header can be one the game leaves unnamed (Pal Park's, Floaroma Meadow's):
            // the place is called by the first that has a name.
            let name = hids.iter().map(|&h| self.header_name(h)).find(|n| !n.starts_with("Unnamed map")).unwrap_or_else(|| self.header_name(hid));
            let m = DsMap { key: format!("h{hid}"), name: name.clone(), header: hid, width: mx.width * CHUNK, height: mx.height * CHUNK, weather: self.weather(hid) };
            let mut placed = self.areas_of(&mx, &name);
            if placed.is_empty() {
                placed.push(Placed { map: m, x: 0, y: 0 });
            }
            let alone = mx.headers.is_none();
            worlds.push(World { id: format!("m{mid}"), base: name.clone(), name, kind: "interior", matrix: mx, header: hid, placed });
            // Houses in different towns can share one floor plan: each has its own people, doors and name.
            for &h in hids.iter().filter(|&&h| alone && h != hid && rooms.contains(&h)) {
                let (mx, name) = (self.matrix(mid)?, self.header_name(h));
                let m = DsMap { key: format!("h{h}"), name: name.clone(), header: h, width: mx.width * CHUNK, height: mx.height * CHUNK, weather: self.weather(h) };
                worlds.push(World { id: format!("m{mid}-{h}"), base: name.clone(), name, kind: "interior", matrix: mx, header: h, placed: vec![Placed { map: m, x: 0, y: 0 }] });
            }
        }
        Ok(worlds)
    }

    /// The headers that are places of their own: those you can walk to from the region through
    /// doors, and in Gen 5 also rooms with people in them, which an elevator or a scene takes you
    /// to. What's left is unused (Platinum's spare Turnback Caves) or belongs to the second copy of
    /// Unova, a grid nobody walks into.
    fn rooms(&self, over: &Matrix) -> Result<HashSet<i64>, String> {
        let real = |h: i64| 0 <= h && (h as usize) < self.headers.len();
        let mut found: HashSet<i64> = over.headers.iter().flatten().copied().filter(|&h| h > 0 && real(h)).collect();
        let mut queue: Vec<i64> = found.iter().copied().collect();
        while let Some(h) = queue.pop() {
            for w in self.warps(h).iter() {
                if real(w.dest) && found.insert(w.dest) {
                    queue.push(w.dest);
                }
            }
        }
        if self.gen5 {
            let mut copy = HashSet::new();
            for (h, hd) in self.headers.iter().enumerate() {
                if hd.matrix != 0 && hd.matrix < self.matrices.len() && !found.contains(&(h as i64)) && self.matrix(hd.matrix)?.headers.is_some() {
                    copy.insert(h as i64);
                }
            }
            let peopled: Vec<i64> = (0..self.headers.len() as i64)
                .filter(|h| !copy.contains(h) && self.event_file(*h).is_some_and(|d| d.get(5).is_some_and(|&n| n > 0)))
                .filter(|&h| !self.warps(h).iter().any(|w| copy.contains(&w.dest)))
                .collect();
            found.extend(peopled);
        }
        Ok(found)
    }

    /// Which world each header's map is drawn in: its own, else the one with its floor plan.
    fn index_worlds(&mut self) {
        let by_id: HashMap<&str, usize> = self.worlds.iter().enumerate().map(|(i, w)| (w.id.as_str(), i)).collect();
        self.world_of = (0..self.headers.len() as i64).filter_map(|h| {
            let mid = self.headers[h as usize].matrix;
            let plan = if mid == 0 { "w0".to_string() } else { format!("m{mid}") };
            by_id.get(format!("{plan}-{h}").as_str()).or_else(|| by_id.get(plan.as_str())).map(|&i| (h, i))
        }).collect();
    }

    /// One place split in areas that each have a header on the grid (Platinum's Great Marsh),
    /// named by where they lie.
    fn areas_of(&self, mx: &Matrix, name: &str) -> Vec<Placed> {
        let Some(hs) = &mx.headers else { return vec![] };
        let mut hids: Vec<i64> = hs.iter().zip(&mx.chunks).filter(|(_, &c)| c >= 0).map(|(&h, _)| h).collect();
        hids.sort();
        hids.dedup();
        hids.retain(|&h| 0 <= h && (h as usize) < self.headers.len() && self.headers[h as usize].matrix == mx.id);
        let names: std::collections::HashSet<String> = hids.iter().map(|&h| self.header_name(h)).collect();
        if hids.len() < 2 || names.len() != 1 || !names.contains(name) {
            return vec![];
        }
        let mut boxes: Vec<(i64, (i64, i64, i64, i64))> = Vec::new();
        for &h in &hids {
            let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
            for y in 0..mx.height {
                for x in 0..mx.width {
                    let i = (y * mx.width + x) as usize;
                    if hs[i] == h && mx.chunks[i] >= 0 {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                    }
                }
            }
            boxes.push((h, (x0, y0, x1 + 1, y1 + 1)));
        }
        let side = |at: i64, all: Vec<i64>, names: [&'static str; 3]| {
            let mut spots = all;
            spots.sort();
            spots.dedup();
            if at == spots[0] {
                names[0]
            } else if at == *spots.last().unwrap() {
                names[2]
            } else {
                names[1]
            }
        };
        let mut out = Vec::new();
        for &(h, (x0, y0, x1, y1)) in &boxes {
            let row = side(y0, boxes.iter().map(|b| b.1 .1).collect(), ["north", "middle", "south"]);
            let col = side(x0, boxes.iter().map(|b| b.1 .0).collect(), ["west", "middle", "east"]);
            let m = DsMap {
                key: format!("h{h}"),
                name: format!("{name} ({row}-{col})").replace("middle-", ""),
                header: h,
                width: (x1 - x0) * CHUNK,
                height: (y1 - y0) * CHUNK,
                weather: self.weather(h),
            };
            out.push(Placed { map: m, x: x0 * CHUNK, y: y0 * CHUNK });
        }
        out
    }

    // ---------- assets ----------
    fn texset(&self, kind: u8, idx: usize) -> Option<Rc<TexSet>> {
        let (kind, idx) = if kind == BUILD_TEX && self.gen5 && idx >= 1000 { (INDOOR_TEX, idx - 1000) } else { (kind, idx) };
        if let Some(t) = self.texsets.borrow().get(&(kind, idx)) {
            return t.clone();
        }
        let arc = match kind {
            MAP_TEX => &self.map_tex,
            BUILD_TEX => &self.build_tex,
            _ => &self.indoor_tex,
        };
        let t = self.rom.sub(arc, idx).and_then(load_texset).map(Rc::new);
        self.texsets.borrow_mut().insert((kind, idx), t.clone());
        t
    }

    /// A texture missing from the area's set: filler cells borrow from other areas.
    fn any_texture(&self, tex: &str, pal: Option<&str>) -> Option<Rc<Image>> {
        let key = (tex.to_string(), pal.map(|p| p.to_string()));
        if let Some(t) = self.any_tex.borrow().get(&key) {
            return t.clone();
        }
        let mut found = None;
        'all: for (kind, n) in [(MAP_TEX, self.map_tex.len()), (BUILD_TEX, self.build_tex.len())] {
            for i in 0..n {
                if let Some(ts) = self.texset(kind, i) {
                    if ts.has_texture(tex) && pal.is_none_or(|p| ts.has_palette(p)) {
                        found = ts.rgba(tex, pal);
                        if found.is_some() {
                            break 'all;
                        }
                    }
                }
            }
        }
        self.any_tex.borrow_mut().insert(key, found.clone());
        found
    }

    /// (building pack, terrain texture set) of a header.
    pub fn area_tex(&self, hid: i64) -> (usize, usize) {
        let valid = 0 <= hid && (hid as usize) < self.headers.len();
        if self.gen5 {
            // Outdoors each area has four texture sets, one per season, sharing one building pack;
            // indoor sets (from 210 on) have a pack each, numbered from 1000 here.
            let tex = if valid { self.headers[hid as usize].tex } else { 0 };
            let first = self.pf.indoor_from;
            if let Some(pack) = self.packs_of.u16_at(tex * AREA5) {
                return (pack as usize + if tex >= first { 1000 } else { 0 }, tex);
            }
            if tex >= first {
                return (1000 + tex - first, tex);
            }
            return (tex / 4, tex / 4 * 4 + SEASON);
        }
        let area = if valid { self.headers[hid as usize].area } else { 0 };
        match self.rom.sub(&self.areas, area) {
            Some(d) => (d.u16_at(0).unwrap_or(0) as usize, d.u16_at(2).unwrap_or(0) as usize),
            None => (0, 0),
        }
    }

    /// Where a land_data file's sections start (HG/SS put a sound-trigger section first).
    fn land_base(&self, d: &[u8]) -> usize {
        if self.pf.land_extra {
            0x14 + d.u16_at(0x12).unwrap_or(0) as usize
        } else {
            16
        }
    }

    /// The terrain model and building placements of a land_data file.
    pub fn chunk(&self, cid: usize) -> Rc<Chunk> {
        if let Some(c) = self.chunks.borrow().get(&cid) {
            return c.clone();
        }
        let d = self.rom.sub(&self.land, cid).unwrap_or(&[]);
        let mut builds = Vec::new();
        let terrain;
        if self.gen5 {
            let n = d.u16_at(2).unwrap_or(0) as usize;
            let offs: Vec<usize> = (0..=n).map(|k| d.u32_at(4 + k * 4).unwrap_or(0) as usize).collect();
            // Sections: model, one or two collision layers (32×32), then buildings if any.
            let o = if n >= 3 { offs[n - 1] } else { d.len() };
            if o + 4 <= d.len() && &d[o..o + 4] != b"\x20\x00\x20\x00" {
                let count = d.u32_at(o).unwrap_or(0) as i64;
                let room = (offs[n] as i64 - o as i64 - 4).div_euclid(16);
                for k in 0..count.min(room).max(0) as usize {
                    let e = o + 4 + k * 16;
                    let (Some(x), Some(y), Some(z), Some(turn)) = (d.i32_at(e), d.i32_at(e + 4), d.i32_at(e + 8), d.u16_at(e + 12)) else { break };
                    // Building z runs the other way from the terrain model's z (north is +z),
                    // which mirrors the turn too.
                    let Some(&model) = d.get(e + 15) else { break };
                    builds.push(Build { model: model as usize, x: x as f64 / 4096.0, y: y as f64 / 4096.0, z: -(z as i64) as f64 / 4096.0, turn: -(turn as i64) as f64 / 65536.0 });
                }
            }
            terrain = if n >= 1 { load_models(d.cut(offs[0], offs[1])).and_then(|(m, _)| m.into_iter().next()) } else { None };
        } else {
            let (perm, bld, mdl) = (d.u32_at(0).unwrap_or(0) as usize, d.u32_at(4).unwrap_or(0) as usize, d.u32_at(8).unwrap_or(0) as usize);
            let base = self.land_base(d);
            for k in 0..bld / 0x30 {
                let e = base + perm + k * 0x30;
                let (Some(mid), Some(x), Some(y), Some(z)) = (d.u32_at(e), d.i32_at(e + 4), d.i32_at(e + 8), d.i32_at(e + 12)) else { break };
                builds.push(Build { model: mid as usize, x: x as f64 / 4096.0, y: y as f64 / 4096.0, z: z as f64 / 4096.0, turn: 0.0 });
            }
            let at = base + perm + bld;
            terrain = load_models(d.cut(at, at + mdl)).and_then(|(m, _)| m.into_iter().next());
        }
        let c = Rc::new(Chunk { terrain, builds });
        self.chunks.borrow_mut().insert(cid, c.clone());
        c
    }

    /// An 'AB' building pack: n info records (u16 building id first), then n models.
    fn pack(&self, pack: usize) -> Rc<HashMap<usize, (usize, usize)>> {
        if let Some(p) = self.packs.borrow().get(&pack) {
            return p.clone();
        }
        let mut out = HashMap::new();
        let (arc, i) = if pack >= 1000 { (&self.indoor_packs, pack - 1000) } else { (&self.build_packs, pack) };
        if let Some(d) = self.rom.sub(arc, i) {
            let base = arc.files[i].0;
            let cnt = d.u16_at(2).unwrap_or(0) as usize;
            let offs: Vec<usize> = (0..=cnt).map(|k| d.u32_at(4 + k * 4).unwrap_or(0) as usize).collect();
            let half = cnt / 2;
            for k in 0..half {
                if let Some(bid) = d.u16_at(offs[k]) {
                    let (a, b) = (offs[half + k].min(d.len()), offs[half + k + 1].min(d.len()));
                    out.insert(bid as usize, (base + a, base + b.max(a)));
                }
            }
        }
        let p = Rc::new(out);
        self.packs.borrow_mut().insert(pack, p.clone());
        p
    }

    /// Whether a header's area takes its buildings from the rooms' list (HeartGold, SoulSilver).
    fn indoor(&self, hid: i64) -> bool {
        let area = if 0 <= hid && (hid as usize) < self.headers.len() { self.headers[hid as usize].area } else { 0 };
        !self.pf.indoor_models.is_empty() && self.rom.sub(&self.areas, area as usize).and_then(|a| a.get(6).copied()) == Some(0)
    }

    fn building(&self, mid: usize, pack: usize, indoor: bool) -> Building {
        let key = if self.gen5 { (pack, mid) } else { (indoor as usize, mid) };
        if let Some(b) = self.buildings.borrow().get(&key) {
            return b.clone();
        }
        let b = if self.gen5 {
            self.pack(pack).get(&mid).and_then(|&(a, b)| load_models(&self.rom.data[a..b])).and_then(|(m, _)| m.into_iter().next()).map(|m| (Rc::new(m), None))
        } else {
            self.rom
                .sub(if indoor { &self.indoor_models } else { &self.build_models }, mid)
                .and_then(load_models)
                .and_then(|(m, t)| m.into_iter().next().map(|m| (m, t)))
                // a sky behind the windows (Falkner's gym): seen from above it only hides the room
                .filter(|(m, _)| m.materials.is_empty() || !m.materials.iter().all(|mt| mt.name.contains("sky")))
                .map(|(m, t)| (Rc::new(m), t.map(Rc::new)))
        };
        self.buildings.borrow_mut().insert(key, b.clone());
        b
    }

    // ---------- warps ----------
    fn event_file(&self, hid: i64) -> Option<&[u8]> {
        let i = self.headers.get(usize::try_from(hid).ok()?)?.events;
        self.rom.sub(self.events.as_ref()?, i)
    }

    pub fn event_data(&self, hid: i64) -> Option<&[u8]> {
        self.event_file(hid)
    }

    /// A header's warps: tile x, y on its matrix, destination header and the warp you arrive at.
    pub fn warps(&self, hid: i64) -> Rc<Vec<Warp>> {
        if let Some(w) = self.warps.borrow().get(&hid) {
            return w.clone();
        }
        let w = Rc::new(self.read_warps(hid));
        self.warps.borrow_mut().insert(hid, w.clone());
        w
    }

    fn read_warps(&self, hid: i64) -> Vec<Warp> {
        let Some(d) = self.event_file(hid).filter(|d| !d.is_empty()) else { return vec![] };
        if self.gen5 {
            // u32 size, u8 counts (objects, people, warps, triggers), then objects (20 bytes),
            // people (36) and warps (20: destination, arrival warp, ..., x and y in 16ths of a tile)
            if d.len() < 8 {
                return vec![];
            }
            let (n_obj, n_npc, n_warp) = (d[4] as usize, d[5] as usize, d[6] as usize);
            let o = 8 + n_obj * 0x14 + n_npc * 0x24;
            let mut out = Vec::new();
            for k in 0..n_warp {
                let e = o + k * 0x14;
                if e + 0x14 > d.len() {
                    break;
                }
                let (dest, anchor) = (d.u16_at(e).unwrap(), d.u16_at(e + 2).unwrap());
                let (x, y) = (d.u16_at(e + 8).unwrap(), d.u16_at(e + 12).unwrap());
                out.push(Warp { x: (x >> 4) as i64, y: (y >> 4) as i64, dest: dest as i64, anchor: anchor as usize, size: (d.u16_at(e + 14).unwrap() as i64, d.u16_at(e + 16).unwrap() as i64), walkway: d[e + 6] != 0 });
            }
            return out;
        }
        // Zone events: signs (20 bytes each), people (32), warps (12), triggers (16), each after a u32 count.
        let read = || -> Option<Vec<Warp>> {
            let mut o = 0;
            for size in [20, 32] {
                o += 4 + d.u32_at(o)? as usize * size;
            }
            let n = d.u32_at(o)? as usize;
            let mut out = Vec::with_capacity(n.min(1024));
            for k in 0..n {
                let e = o + 4 + k * 12;
                out.push(Warp { x: d.u16_at(e)? as i64, y: d.u16_at(e + 2)? as i64, dest: d.u16_at(e + 4)? as i64, anchor: d.u16_at(e + 6)? as usize, size: (1, 1), walkway: false });
            }
            Some(out)
        };
        read().unwrap_or_default()
    }

    /// Whether a header is one of those a world shows, not an unused copy's.
    pub fn in_use(&self, w: &World, hid: i64) -> bool {
        w.placed.iter().any(|p| p.map.header == hid) || w.matrix.headers.as_ref().is_some_and(|hs| hs.contains(&hid))
    }

    /// The id of the world a header's map is drawn in.
    pub fn world_of_header(&self, hid: i64) -> Option<usize> {
        self.world_of.get(&hid).copied()
    }

    /// Every header drawn in a world: a room's own, and its unused copies.
    pub fn headers_of(&self, w: &World) -> Vec<i64> {
        (0..self.headers.len() as i64).filter(|&h| self.world_of_header(h).is_some_and(|i| self.worlds[i].id == w.id)).collect()
    }

    /// (32, 32) u16 tile permissions of a Gen 4 chunk: low byte behaviour, bit 15 blocked.
    pub fn perm(&self, cid: usize) -> Vec<u16> {
        let d = self.rom.sub(&self.land, cid).unwrap_or(&[]);
        let base = self.land_base(d);
        (0..(CHUNK * CHUNK) as usize).map(|i| d.u16_at(base + i * 2).unwrap_or(0)).collect()
    }

    /// Gen 4: what you can stand on in a chunk, and how high it is (BDHC).
    pub fn surface_data(&self, cid: usize) -> Option<&[u8]> {
        let d = self.rom.sub(&self.land, cid)?;
        let size = |k: usize| d.u32_at(k * 4).map(|n| n as usize);
        let at = self.land_base(d) + size(0)? + size(1)? + size(2)?;
        Some(d.cut(at, at + size(3)?)).filter(|d| d.starts_with(b"BDHC"))
    }

    /// Gen 5: the chunk's collision layers, 32×32×4 u16 each: slope, height, behaviour, flags.
    pub fn collision(&self, cid: usize) -> Vec<Vec<u16>> {
        if let Some(d) = self.long_steps(cid) {
            return vec![d.chunks_exact(LONG_STEP).flat_map(|s| [0, 0, s.u16_at(20).unwrap(), s.u16_at(22).unwrap()]).collect()];
        }
        self.layers(cid).into_iter().map(|d| (0..LAYER / 2).map(|i| d.u16_at(i * 2).unwrap()).collect()).collect()
    }

    /// Gen 5: what comes after each of those layers, 8 bytes for each step that has two slopes.
    pub fn corners(&self, cid: usize) -> Vec<&[u8]> {
        self.layers(cid).into_iter().map(|d| &d[LAYER..]).collect()
    }

    /// Gen 5: a few maps (Black City, Join Avenue) have one layer with the slopes written out: two
    /// directions (three 16-bit numbers each), two distances (32 bits), then behaviour and flags.
    pub fn long_steps(&self, cid: usize) -> Option<&[u8]> {
        let d = self.rom.sub(&self.land, cid).filter(|d| d.starts_with(b"RD"))?;
        let at = d.u32_at(8)? as usize;
        d.get(at..)?.strip_prefix(SIDES)?.get(..LAYER / 8 * LONG_STEP)
    }

    fn layers(&self, cid: usize) -> Vec<&[u8]> {
        let d = self.rom.sub(&self.land, cid).unwrap_or(&[]);
        let start = |k: usize| d.u32_at(4 + k * 4).map(|o| o as usize);
        (1..d.u16_at(2).unwrap_or(0) as usize).filter_map(|k| {
            let o = start(k)?;
            let end = start(k + 1).filter(|&e| e >= o + 4 + LAYER).unwrap_or(d.len());
            d.get(o..end.min(d.len()))?.strip_prefix(SIDES).filter(|l| l.len() >= LAYER)
        }).collect()
    }

    /// Height of the ground at the middle of a world tile, in tiles: the highest level surface of
    /// the terrain model there (0 without one), or what's just under it, since grass is a layer
    /// half a tile above the ground. On water it's always the surface.
    pub fn ground_height(&self, world: &World, x: i64, y: i64, water: bool) -> f64 {
        let (cx, cy) = (x.div_euclid(CHUNK), y.div_euclid(CHUNK));
        let cid = world.matrix.chunk(cx, cy);
        if cid < 0 {
            return 0.0;
        }
        let tri = self.level_faces(cid as usize);
        let px = (x.rem_euclid(CHUNK) as f64 + 0.5 - CHUNK as f64 / 2.0) * UNITS;
        let pz = (y.rem_euclid(CHUNK) as f64 + 0.5 - CHUNK as f64 / 2.0) * UNITS;
        let mut found = Vec::new();
        for t in tri.iter() {
            let (a, b, c) = (t[0], t[1], t[2]);
            if !(a[0].min(b[0]).min(c[0]) <= px && a[0].max(b[0]).max(c[0]) >= px && a[2].min(b[2]).min(c[2]) <= pz && a[2].max(b[2]).max(c[2]) >= pz) {
                continue;
            }
            let area = (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
            let w0 = ((b[0] - px) * (c[2] - pz) - (b[2] - pz) * (c[0] - px)) / area;
            let w1 = ((c[0] - px) * (a[2] - pz) - (c[2] - pz) * (a[0] - px)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-6 && w1 >= -1e-6 && w2 >= -1e-6 {
                found.push((w0 * a[1] + w1 * b[1] + w2 * c[1]) / UNITS);
            }
        }
        if found.is_empty() {
            return 0.0;
        }
        let top = found.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        if water {
            return top;
        }
        found.iter().cloned().filter(|&f| f >= top - 0.75).fold(f64::INFINITY, f64::min)
    }

    /// How far up the picture (in tiles) the camera angle moves the ground of a tile.
    pub fn lift(&self, world: &World, x: i64, y: i64, water: bool) -> f64 {
        round2(TILT * self.ground_height(world, x, y, water))
    }

    /// The triangles of a chunk's terrain that are close to level.
    fn level_faces(&self, cid: usize) -> Rc<Vec<[[f64; 3]; 3]>> {
        if let Some(f) = self.faces.borrow().get(&cid) {
            return f.clone();
        }
        let chunk = self.chunk(cid);
        let mut out = Vec::new();
        if let Some(model) = &chunk.terrain {
            for &(mi, si, ni) in &model.draws {
                if mi >= model.materials.len() || si >= model.shapes.len() {
                    continue;
                }
                let mut pos = model.triangles(si, model.materials[mi].color, model.materials[mi].lit).pos.clone();
                if !pos.is_empty() && ni < model.nodes.len() {
                    transform(&mut pos, &model.nodes[ni]);
                }
                out.extend(pos.into_iter().filter(|t| {
                    let n1 = {
                        let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
                        let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
                        u[2] * v[0] - u[0] * v[2]
                    };
                    level(t, 0.9) && n1.abs() > 1e-6
                }));
            }
        }
        let f = Rc::new(out);
        self.faces.borrow_mut().insert(cid, f.clone());
        f
    }

    /// (cx, cy, chunk id) of the grid cells that belong to a placed map, in world cells.
    pub fn map_cells(&self, world: &World, placed: &Placed) -> Vec<(i64, i64, usize)> {
        let (mx, hid) = (&world.matrix, placed.map.header);
        let mut out = Vec::new();
        for cy in placed.y / CHUNK..(placed.y + placed.map.height) / CHUNK {
            for cx in placed.x / CHUNK..(placed.x + placed.map.width) / CHUNK {
                let cid = mx.chunk(cx, cy);
                if cid < 0 {
                    continue;
                }
                if let Some(h) = mx.header_at(cx, cy) {
                    if (world.id == "w0" || world.placed.len() > 1) && h != hid {
                        continue;
                    }
                }
                out.push((cx, cy, cid as usize));
            }
        }
        out
    }

    // ---------- rendering ----------
    fn cell_header(&self, world: &World, cx: i64, cy: i64) -> i64 {
        match world.matrix.header_at(cx, cy) {
            None => world.header,
            Some(v) if self.gen5 => {
                if v == -1 {
                    world.header
                } else if v >= 0 {
                    v
                } else {
                    -2 - v
                }
            }
            // Filler (header 0) takes the textures of where the player stands in the game:
            // here the nearest place's.
            Some(0) => self.nearest_place(world, cx, cy),
            Some(v) => {
                if v < 0 {
                    world.header
                } else {
                    v
                }
            }
        }
    }

    /// The header of the nearest cell that belongs to a place (ring by ring, row by row).
    fn nearest_place(&self, world: &World, cx: i64, cy: i64) -> i64 {
        let mx = &world.matrix;
        for r in 1..mx.width.max(mx.height) {
            for y in cy - r..=cy + r {
                for x in cx - r..=cx + r {
                    if (x - cx).abs().max((y - cy).abs()) == r && mx.chunk(x, y) >= 0 {
                        if let Some(h) = mx.header_at(x, y) {
                            if h > 0 {
                                return h;
                            }
                        }
                    }
                }
            }
        }
        0
    }

    /// A cell with a picture: one with a chunk, or an empty one (also the row above the
    /// world) that the tall things of the cells south of it reach into.
    fn drawn_cell(world: &World, cx: i64, cy: i64) -> bool {
        let mx = &world.matrix;
        if !(0 <= cx && cx < mx.width && -1 <= cy && cy < mx.height) {
            return false;
        }
        mx.chunk(cx, cy) >= 0 || (cy + 1 < mx.height && (-1..=1).any(|dx| mx.chunk(cx + dx, cy + 1) >= 0))
    }

    /// What a cell's image depends on: identical filler cells share one render.
    pub fn signature(&self, world: &World, cx: i64, cy: i64) -> Option<Vec<(i64, i64, i64, usize, usize, u64)>> {
        if !Self::drawn_cell(world, cx, cy) {
            return None;
        }
        let mut parts = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (nx, ny) = (cx + dx, cy + dy);
                let c = world.matrix.chunk(nx, ny);
                if c >= 0 {
                    let (b, t) = self.area_tex(self.cell_header(world, nx, ny));
                    parts.push((dx, dy, c, b, t, world.matrix.altitude(nx, ny).to_bits()));
                }
            }
        }
        Some(parts)
    }

    /// Pixels above a world's first row that its tall things reach, seen at the TILT angle:
    /// at least TOP, at most a cell (Falkner's gym, whose walkways are far up).
    pub fn top(&self, world: &World) -> i32 {
        if let Some(&t) = self.tops.borrow().get(&world.id) {
            return t;
        }
        let mx = &world.matrix;
        let sf = CHUNK as f64 * UNITS;
        let size = sf as usize;
        let mut cv = Canvas::measuring(3 * size, 2 * size, -1.5 * sf, -1.5 * sf, TILT);
        for cx in 0..mx.width as i64 {
            let c = mx.chunk(cx, 0);
            if c < 0 {
                continue;
            }
            let hid = self.cell_header(world, cx, 0);
            let (build, map_tex) = self.area_tex(hid);
            let chunk = self.chunk(c as usize);
            let alt = mx.altitude(cx, 0);
            if let Some(terrain) = &chunk.terrain {
                self.draw_model(&mut cv, terrain, None, self.texset(MAP_TEX, map_tex), [0.0, alt, 0.0], 0.0);
            }
            for b in &chunk.builds {
                let Some((model, own_tex)) = self.building(b.model, build, self.indoor(hid)) else { continue };
                self.draw_model(&mut cv, &model, own_tex.as_deref(), self.texset(BUILD_TEX, build), [b.x, b.y + alt, b.z], b.turn);
            }
        }
        let reach = if cv.highest < f64::INFINITY { sf - cv.highest } else { 0.0 };
        let t = (sf as i32).min(TOP.max(((reach / 16.0).ceil() * 16.0) as i32));
        self.tops.borrow_mut().insert(world.id.clone(), t);
        t
    }

    /// RGBA (512×512) of one grid cell, with the buildings that reach into it; `shrink` (a power
    /// of two) draws it that many times smaller, with one point of the model per pixel.
    pub fn render_chunk(&self, world: &World, cx: i64, cy: i64, shrink: usize) -> Option<Vec<u8>> {
        let mx = &world.matrix;
        if !Self::drawn_cell(world, cx, cy) {
            return None;
        }
        let own = mx.chunk(cx, cy);
        let size = (CHUNK as f64 * UNITS) as usize;
        let sf = size as f64;
        let px = size / shrink;
        let mut cv = Canvas::new(px, px, -sf / 2.0, -sf / 2.0, TILT);
        cv.scale = 1.0 / shrink as f64;
        if own >= 0 {
            let (_build_ts, map_ts) = self.area_tex(self.cell_header(world, cx, cy));
            let chunk = self.chunk(own as usize);
            if let Some(terrain) = &chunk.terrain {
                self.draw_model(&mut cv, terrain, None, self.texset(MAP_TEX, map_ts), [0.0, mx.altitude(cx, cy), 0.0], 0.0);
            }
        }
        for dy in -1..=1i64 {
            for dx in -1..=1i64 {
                let (nx, ny) = (cx + dx, cy + dy);
                let nc = mx.chunk(nx, ny);
                if nc < 0 {
                    continue;
                }
                let nb_hid = self.cell_header(world, nx, ny);
                let (nb_build, nb_tex) = self.area_tex(nb_hid);
                let indoor = self.indoor(nb_hid);
                let nb = self.chunk(nc as usize);
                let alt = mx.altitude(nx, ny);
                if dx != 0 || dy != 0 {
                    if let Some(t) = &nb.terrain {
                        // edges that reach over the border
                        self.draw_model(&mut cv, t, None, self.texset(MAP_TEX, nb_tex), [dx as f64 * sf, alt, dy as f64 * sf], 0.0);
                    }
                }
                for b in &nb.builds {
                    let Some((model, own_tex)) = self.building(b.model, nb_build, indoor) else { continue };
                    self.draw_model(&mut cv, &model, own_tex.as_deref(), self.texset(BUILD_TEX, nb_build), [b.x + dx as f64 * sf, b.y + alt, b.z + dy as f64 * sf], b.turn);
                }
            }
        }
        let mut img = cv.finish();
        if own < 0 {
            return if img.chunks_exact(4).any(|p| p[3] != 0) { Some(img) } else { None };
        }
        let raised = (-1..=1i64).any(|dy| (-1..=1i64).any(|dx| mx.altitude(cx + dx, cy + dy) != 0.0));
        if raised {
            close_gaps(&mut img, px, px, GAP / shrink, mx.chunk(cx, cy + 1) >= 0);
        }
        Some(img)
    }

    /// Draw a model moved by offset and turned by `turn` (a fraction of a full turn) about y.
    fn draw_model(&self, cv: &mut Canvas, model: &Model, own_tex: Option<&TexSet>, area_tex: Option<Rc<TexSet>>, off: [f64; 3], turn: f64) {
        let ang = turn * 2.0 * std::f64::consts::PI;
        let (c, s) = (ang.cos(), ang.sin());
        for &(mi, si, ni) in &model.draws {
            if mi >= model.materials.len() || si >= model.shapes.len() {
                continue;
            }
            let mat = &model.materials[mi];
            let tris = model.triangles(si, mat.color, mat.lit);
            if tris.pos.is_empty() {
                continue;
            }
            let mut pos = tris.pos.clone();
            if ni < model.nodes.len() && !is_eye(&model.nodes[ni]) {
                transform(&mut pos, &model.nodes[ni]); // the node's scale, rotation and position
            }
            let mut tex = None;
            if let Some(name) = &mat.tex {
                for ts in [own_tex, area_tex.as_deref()].into_iter().flatten() {
                    if ts.has_texture(name) {
                        tex = ts.rgba(name, mat.pal.as_deref());
                        if tex.is_some() {
                            break;
                        }
                    }
                }
                if tex.is_none() {
                    tex = self.any_texture(name, mat.pal.as_deref());
                }
                if tex.is_none() {
                    continue; // better nothing than a white patch
                }
            }
            for t in pos.iter_mut() {
                for v in t.iter_mut() {
                    if turn != 0.0 {
                        let [x, y, z] = *v;
                        // pos @ [[c, 0, -s], [0, 1, 0], [s, 0, c]]
                        *v = [x * c + y * 0.0 + z * s, x * 0.0 + y * 1.0 + z * 0.0, x * -s + y * 0.0 + z * c];
                    }
                    for k in 0..3 {
                        v[k] += off[k];
                    }
                }
            }
            cv.draw(pos, &tris.uv, &tris.col, tex, mat.repeat, mat.flip, mat.alpha);
        }
    }
}

/// Cells without a header (scenery between routes) borrow the nearest one's textures; they stay
/// marked as filler (-2 - header) so they are not listed as maps.
fn fill_headers(headers: &[i64], chunks: &[i64], w: i64) -> Vec<i64> {
    let mut out = headers.to_vec();
    let known: Vec<(i64, i64)> = (0..headers.len()).filter(|&i| headers[i] >= 0).map(|i| (i as i64 / w, i as i64 % w)).collect();
    if known.is_empty() {
        return out;
    }
    for i in 0..headers.len() {
        if headers[i] < 0 && chunks[i] >= 0 {
            let (y, x) = (i as i64 / w, i as i64 % w);
            let mut best = 0;
            let mut best_d = i64::MAX;
            for (k, &(ky, kx)) in known.iter().enumerate() {
                let d = (ky - y) * (ky - y) + (kx - x) * (kx - x);
                if d < best_d {
                    best_d = d;
                    best = k;
                }
            }
            let (ky, kx) = known[best];
            out[i] = -2 - headers[(ky * w + kx) as usize];
        }
    }
    out
}

/// Python's round(x, 2).
/// The most pixels a raised filler cell's edge can leave open: 0.7 × 8 units × 32 steps.
const GAP: usize = 192;

/// Where a raised filler cell meets lower ground the tilted view leaves an empty strip under
/// the filler's edge (the game has no side wall there, and never shows it). Fill each short
/// empty run in a column with the ground just below it, else (when there is a cell below,
/// `below`) the edge above it.
fn close_gaps(img: &mut [u8], w: usize, h: usize, gap: usize, below: bool) {
    let empty = |img: &[u8], x: usize, y: usize| img[(y * w + x) * 4 + 3] == 0;
    for x in 0..w {
        let mut y = 0;
        while y < h {
            if !empty(img, x, y) {
                y += 1;
                continue;
            }
            let mut end = y;
            while end < h && empty(img, x, end) {
                end += 1;
            }
            if y > 0 && end - y <= gap && (end < h || below) {
                let from = if end < h { end } else { y - 1 };
                let px: [u8; 4] = img[(from * w + x) * 4..(from * w + x) * 4 + 4].try_into().unwrap();
                for yy in y..end {
                    img[(yy * w + x) * 4..(yy * w + x) * 4 + 4].copy_from_slice(&px);
                }
            }
            y = end;
        }
    }
}

pub fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse().unwrap()
}
