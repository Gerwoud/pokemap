//! Doors and their opening animations, arrow warps, Dive spots and weather areas. A port of
//! backend/gba/maps/doors.py, dive.py (the Dive part) and weather.py.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{json, Value};

use super::buildings::Warp;
use super::render::Renderer;
use super::rom::{MapInfo, Rom, ROM_BASE};
use super::scripts::{cmd_len, ScriptWalker};

const ENTRY_SIZE: usize = 12;
const MB_WARP_DOOR: u16 = 0x69;
const FRAMES: usize = 3;

fn arrow_warp(beh: u16) -> Option<&'static str> {
    match beh {
        0x62 | 0x6C | 0x6E => Some("right"),
        0x63 | 0x6D | 0x6F => Some("left"),
        0x64 => Some("up"),
        0x65 => Some("down"),
        _ => None,
    }
}

fn block_at(rom: &Rom, m: &MapInfo, x: i64, y: i64) -> Option<u16> {
    (0 <= x && x < m.width as i64 && 0 <= y && y < m.height as i64)
        .then(|| rom.u16(m.blocks_ptr + ((y * m.width as i64 + x) * 2) as usize) & 0x3FF)
}

fn behavior(rom: &Rom, m: &MapInfo, block: u16) -> Option<u16> {
    rom.metatile_behaviors(m).get(block as usize).copied()
}

pub struct Doors {
    by_metatile: HashMap<u16, (u8, usize, usize)>, // metatile -> (size, tiles, palette numbers)
}

impl Doors {
    pub fn new(rom: &Rom) -> Self {
        let mut by_metatile = HashMap::new();
        if let Some(mut o) = Self::find_table(rom) {
            while Self::entry_ok(rom, o) {
                let (mt, size) = (rom.u16(o), rom.u8(o + 3));
                by_metatile.entry(mt).or_insert((size, rom.u32(o + 4) as usize - ROM_BASE as usize, rom.u32(o + 8) as usize - ROM_BASE as usize));
                o += ENTRY_SIZE;
            }
        }
        Doors { by_metatile }
    }

    fn entry_ok(rom: &Rom, o: usize) -> bool {
        if o + ENTRY_SIZE > rom.size() {
            return false;
        }
        let (mt, sound, size, tiles, pals) = (rom.u16(o), rom.u8(o + 2), rom.u8(o + 3), rom.u32(o + 4), rom.u32(o + 8));
        if !(0 < mt && mt < 1024 && sound <= 1 && size <= 1 && rom.is_ptr(tiles) && rom.is_ptr(pals)) {
            return false;
        }
        let p = (pals - ROM_BASE) as usize;
        rom.data[p..(p + 8).min(rom.size())].iter().all(|&b| b < 13)
    }

    fn find_table(rom: &Rom) -> Option<usize> {
        let nw = rom.size() / 4;
        let ok = |i: usize| {
            let w = rom.word(i);
            w & 0xFEFE_FC00 == 0 && w & 0x3FF != 0 && rom.is_ptr(rom.word(i + 1)) && rom.is_ptr(rom.word(i + 2))
        };
        for i in 0..nw.saturating_sub(8) {
            if !(ok(i) && ok(i + 3) && ok(i + 6)) {
                continue;
            }
            let o = i * 4;
            if (0..3).all(|k| Self::entry_ok(rom, o + k * ENTRY_SIZE)) {
                let mut n = 3;
                while Self::entry_ok(rom, o + n * ENTRY_SIZE) {
                    n += 1;
                }
                if n >= 10 {
                    return Some(o);
                }
            }
        }
        None
    }

    /// The direction of an arrow warp (exit mats, gangways).
    pub fn arrow_at(&self, rom: &Rom, m: &MapInfo, x: i64, y: i64) -> Option<&'static str> {
        block_at(rom, m, x, y).and_then(|b| behavior(rom, m, b)).and_then(arrow_warp)
    }

    fn is_warp_tile(rom: &Rom, m: &MapInfo, x: i64, y: i64) -> bool {
        block_at(rom, m, x, y).and_then(|b| behavior(rom, m, b)).is_some_and(|b| (0x60..=0x6F).contains(&b))
    }

    /// Warp events that never fire: on a non-warp tile, next to a working warp to the same map.
    pub fn dead_warps(&self, rom: &Rom, m: &MapInfo, warps: &[Warp]) -> HashSet<usize> {
        let live: Vec<bool> = warps.iter().map(|w| Self::is_warp_tile(rom, m, w.x, w.y)).collect();
        (0..warps.len()).filter(|&i| !live[i] && warps.iter().enumerate().any(|(j, o)| {
            j != i && live[j] && o.dest == warps[i].dest && (o.x - warps[i].x).abs().max((o.y - warps[i].y).abs()) <= 1
        })).collect()
    }

    /// Height in metatiles (1 or 2) if the tile is an animated door.
    pub fn door_at(&self, rom: &Rom, m: &MapInfo, x: i64, y: i64) -> Option<i64> {
        let block = block_at(rom, m, x, y)?;
        let door = self.by_metatile.get(&block)?;
        (behavior(rom, m, block) == Some(MB_WARP_DOOR)).then_some(door.0 as i64 + 1)
    }

    /// Closed (from the map) and the 3 opening frames side by side, RGBA: (width, height, pixels).
    pub fn sheet(&self, rom: &Rom, drawing: &mut Renderer, m: &MapInfo, x: i64, y: i64) -> Option<(usize, usize, Vec<u8>)> {
        let ht = self.door_at(rom, m, x, y)? as usize;
        let block = block_at(rom, m, x, y)?;
        let &(_, tiles_off, pals_off) = self.by_metatile.get(&block)?;
        let (x, y) = (x as usize, y as usize);
        let top = y as i64 - (ht as i64 - 1);
        let (h, n_tiles, ow) = (16 * ht, 4 * ht, 16 * (FRAMES + 1));
        let pals = Renderer::map_palettes(rom, m.primary, m.secondary);
        let palnums = &rom.data[pals_off..pals_off + n_tiles];
        let mut out = vec![0u8; h * ow * 4];
        let y0 = top.max(0) as usize * 16;
        let img = drawing.render_map(rom, m);
        let mw = m.width as usize * 16;
        let rows = (y + 1) * 16 - y0;
        for r in 0..rows {
            for c in 0..16 {
                let s = ((y0 + r) * mw + x * 16 + c) * 3;
                let o = ((h - rows + r) * ow + c) * 4;
                out[o..o + 3].copy_from_slice(&img[s..s + 3]);
                out[o + 3] = 255;
            }
        }
        let frame_bytes = n_tiles * 32;
        for f in 0..FRAMES {
            let raw = &rom.data[tiles_off + f * frame_bytes..tiles_off + (f + 1) * frame_bytes];
            let fx = 16 * (f + 1);
            for r in 0..h {
                let (a, b) = ((r * ow) * 4, (r * ow + fx) * 4);
                out.copy_within(a..a + 64, b);
            }
            for t in 0..n_tiles {
                let (mt, q) = (t / 4, t % 4);
                let (ty, tx) = (mt * 16 + (q / 2) * 8, (q % 2) * 8);
                for py in 0..8 {
                    for px in 0..8 {
                        let i = t * 64 + py * 8 + px;
                        let byte = raw[i / 2];
                        let c = if i % 2 == 0 { byte & 0xF } else { byte >> 4 } as usize;
                        if c != 0 {
                            let o = ((ty + py) * ow + fx + tx + px) * 4;
                            out[o..o + 3].copy_from_slice(&pals[palnums[t] as usize * 16 + c]);
                        }
                    }
                }
            }
        }
        Some((ow, h, out))
    }
}

// ---------- Dive ----------
const CONNECTION_DIVE: u8 = 5;
const CONNECTION_EMERGE: u8 = 6;
pub const DIVEABLE: [u16; 3] = [0x11, 0x12, 0x14];
pub const NO_SURFACING: [u16; 2] = [0x19, 0x2A];
const SPACING: usize = 16;
const MAP_TYPE_UNDERWATER: u8 = 5;

/// Where coming up from an underwater room leads, from its on-dive-warp map script.
fn fixed_dive_warp(rom: &Rom, m: &MapInfo) -> Option<(String, i64, i64)> {
    let d = &rom.data;
    let mut o = rom.ptr(m.header_offset + 8)?;
    for _ in 0..16 {
        let kind = d[o];
        if kind == 0 {
            break;
        }
        if let (true, Some(mut s)) = (kind == 5 || kind == 6, rom.ptr(o + 1)) {
            for _ in 0..32 {
                let op = d[s];
                if op == 0x40 {
                    let key = format!("{}.{}", d[s + 1], d[s + 2]);
                    if rom.map(&key).is_some() {
                        return Some((key, rom.u16(s + 4) as i64, rom.u16(s + 6) as i64));
                    }
                    break;
                }
                let Some(n) = cmd_len(op).filter(|_| op != 0x02 && op != 0x03) else { break };
                s += n;
            }
        }
        o += 5;
    }
    None
}

/// The map you get to by diving (`down`) or coming up here, and the spot if it's always the same one.
pub fn dive_to<'a>(rom: &'a Rom, m: &MapInfo, down: bool) -> Option<(&'a MapInfo, Option<(i32, i32)>)> {
    let kind = if down { CONNECTION_DIVE } else { CONNECTION_EMERGE };
    if let Some(c) = m.connections.iter().find(|c| c.direction == kind) {
        return Some((rom.map(&format!("{}.{}", c.group, c.num))?, None));
    }
    if down == (m.map_type == MAP_TYPE_UNDERWATER) {
        return None;
    }
    let (dest, x, y) = fixed_dive_warp(rom, m)?;
    Some((rom.map(&dest)?, Some((x as i32, y as i32))))
}

/// The spot nearest (cx, cy) among `ok` cells of a w×h grid, row by row (numpy's argmin).
fn nearest(ok: &dyn Fn(usize, usize) -> bool, w: usize, h: usize, cx: f64, cy: f64) -> Option<(usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for y in 0..h {
        for x in 0..w {
            if ok(x, y) {
                let dd = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                if best.is_none_or(|b| dd < b.0) {
                    best = Some((dd, x, y));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Where to dive or come up on this map, with the map it leads to. In map tiles.
pub fn dive_spots(rom: &Rom, m: &MapInfo) -> Vec<Value> {
    let (w, h) = (m.width as usize, m.height as usize);
    let blocks: Vec<u16> = (0..w * h).map(|k| rom.u16(m.blocks_ptr + k * 2)).collect();
    let behs = rom.metatile_behaviors(m);
    let beh: Vec<u16> = blocks.iter().map(|&b| behs.get((b & 0x3FF) as usize).copied().unwrap_or(0)).collect();
    let surfacing = |i: usize| !NO_SURFACING.contains(&beh[i]) && (blocks[i] >> 10) & 3 == 0;
    let mut out = Vec::new();
    let has = |dir: u8| m.connections.iter().any(|c| c.direction == dir);
    if m.map_type == MAP_TYPE_UNDERWATER && !has(CONNECTION_EMERGE) {
        if let Some((dest, dx, dy)) = fixed_dive_warp(rom, m) {
            if let Some((x, y)) = nearest(&|x, y| surfacing(y * w + x), w, h, w as f64 / 2.0, h as f64 / 2.0) {
                out.push(json!({"x": x, "y": y, "dest": dest, "kind": "emerge", "destX": dx, "destY": dy}));
            }
        }
    }
    if m.map_type != MAP_TYPE_UNDERWATER && !has(CONNECTION_DIVE) {
        if let Some((dest, dx, dy)) = fixed_dive_warp(rom, m) {
            if let Some((x, y)) = nearest(&|x, y| DIVEABLE.contains(&beh[y * w + x]), w, h, w as f64 / 2.0, h as f64 / 2.0) {
                out.push(json!({"x": x, "y": y, "dest": dest, "kind": "dive", "destX": dx, "destY": dy}));
            }
        }
    }
    for c in &m.connections {
        if c.direction != CONNECTION_DIVE && c.direction != CONNECTION_EMERGE {
            continue;
        }
        let Some(dest) = rom.map(&format!("{}.{}", c.group, c.num)) else { continue };
        let dive = c.direction == CONNECTION_DIVE;
        let ok = |x: usize, y: usize| {
            let i = y * w + x;
            (if dive { DIVEABLE.contains(&beh[i]) } else { surfacing(i) }) && (x as i32) < dest.width && (y as i32) < dest.height
        };
        for by in (0..h).step_by(SPACING) {
            for bx in (0..w).step_by(SPACING) {
                let (cw, ch) = (SPACING.min(w - bx), SPACING.min(h - by));
                if let Some((x, y)) = nearest(&|x, y| ok(bx + x, by + y), cw, ch, SPACING as f64 / 2.0, SPACING as f64 / 2.0) {
                    out.push(json!({"x": bx + x, "y": by + y, "dest": dest.key(), "kind": if dive { "dive" } else { "emerge" }}));
                }
            }
        }
    }
    out
}

// ---------- weather ----------
fn coord_weather(v: u16) -> Option<i64> {
    Some(match v { 1 => 1, 2 => 2, 3 | 20 => 3, 4 => 4, 5 => 5, 6 => 6, 7 => 9, 8 => 7, 9 => 8, 10 => 11, 21 => 2, _ => return None })
}

/// {weather: [[x, y, run length], ...]}: row runs of the tiles each weather covers.
pub fn weather_areas(rom: &Rom, walker: &mut ScriptWalker, m: &MapInfo) -> Value {
    let d = &rom.data;
    let empty = json!({});
    let Some(ev) = rom.ptr(m.header_offset + 4) else { return empty };
    let Some(coords) = rom.ptr(ev + 12).filter(|_| d[ev + 2] < 128) else { return empty };
    let (w, h) = (m.width as i64, m.height as i64);
    let mut triggers: Vec<((i64, i64), i64)> = Vec::new();
    let set = |t: &mut Vec<((i64, i64), i64)>, k: (i64, i64), v: i64| match t.iter_mut().find(|e| e.0 == k) {
        Some(e) => e.1 = v,
        None => t.push((k, v)),
    };
    for i in 0..d[ev + 2] as usize {
        let o = coords + i * 16;
        let (x, y) = (rom.u16(o) as i16 as i64, rom.u16(o + 2) as i16 as i64);
        let (var, script) = (rom.u16(o + 6), rom.ptr(o + 12));
        if !(0 <= x && x < w && 0 <= y && y < h) {
            continue;
        }
        match script {
            None => {
                if let Some(cw) = coord_weather(var) {
                    set(&mut triggers, (x, y), cw);
                }
            }
            Some(s) => {
                if let Some(f) = walker.walk(rom, s, 3000).iter().find(|f| f.kind == "weather") {
                    set(&mut triggers, (x, y), f.weather);
                }
            }
        }
    }
    let clear = |v: i64| (0..=2).contains(&v);
    if triggers.is_empty() || triggers.iter().all(|t| clear(t.1)) {
        return empty;
    }
    let (wu, hu) = (w as usize, h as usize);
    let walkable: Vec<bool> = (0..wu * hu).map(|k| (rom.u16(m.blocks_ptr + k * 2) >> 10) & 3 == 0).collect();
    let at: HashSet<(i64, i64)> = triggers.iter().map(|t| t.0).collect();
    let kinds: std::collections::BTreeSet<i64> = triggers.iter().map(|t| t.1).filter(|&v| !clear(v)).collect();
    let mut out: BTreeMap<i64, Vec<[i64; 3]>> = BTreeMap::new();
    for wt in kinds {
        let mut mask = vec![false; wu * hu];
        let mut todo: VecDeque<(i64, i64)> = triggers.iter().filter(|t| t.1 == wt).map(|t| t.0).collect();
        for &(x, y) in &todo {
            mask[(y * w + x) as usize] = true;
        }
        while let Some((x, y)) = todo.pop_front() {
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if 0 <= nx && nx < w && 0 <= ny && ny < h {
                    let i = (ny * w + nx) as usize;
                    if !mask[i] && walkable[i] && !at.contains(&(nx, ny)) {
                        mask[i] = true;
                        todo.push_back((nx, ny));
                    }
                }
            }
        }
        // fill in the trees and rocks inside the area (two passes)
        for _ in 0..2 {
            let m0 = mask.clone();
            let get = |x: i64, y: i64| 0 <= x && x < w && 0 <= y && y < h && m0[(y * w + x) as usize];
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    let around = [get(x, y - 1), get(x, y + 1), get(x - 1, y), get(x + 1, y)].iter().filter(|&&b| b).count();
                    if !walkable[i] && around >= 2 {
                        mask[i] = true;
                    }
                }
            }
        }
        let mut runs = Vec::new();
        for y in 0..h {
            let mut x = 0;
            while x < w {
                if mask[(y * w + x) as usize] {
                    let start = x;
                    while x < w && mask[(y * w + x) as usize] {
                        x += 1;
                    }
                    runs.push([start, y, x - start]);
                } else {
                    x += 1;
                }
            }
        }
        if !runs.is_empty() {
            out.insert(wt, runs);
        }
    }
    json!(out.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<String, Value>>())
}

// ---------- Fly ----------
fn outdoor(t: u8) -> bool {
    matches!(t, 1..=3)
}

/// Fly destinations: the heal location table, the longest run of entries on distinct outdoor
/// maps with positions inside them (FRLG entries are 8 bytes, RSE 6).
pub fn find_fly_spots(rom: &Rom) -> Vec<Value> {
    let keys: HashMap<(u8, u8), &MapInfo> = rom.maps_in_order().filter(|m| m.group < 256 && m.num < 256).map(|m| ((m.group as u8, m.num as u8), m)).collect();
    let mut size_of = vec![None::<(i32, i32)>; 65536];
    for (&(g, n), m) in &keys {
        if outdoor(m.map_type) {
            size_of[g as usize | (n as usize) << 8] = Some((m.width, m.height));
        }
    }
    let arr: Vec<u16> = rom.data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let town: Vec<bool> = arr.iter().map(|&v| size_of[v as usize].is_some()).collect();
    let mut best = Vec::new();
    for size in [8usize, 6] {
        let found = fly_spots(rom, size, &keys, &size_of, &arr, &town);
        if found.len() > best.len() {
            best = found;
        }
    }
    best
}

fn fly_spots(rom: &Rom, entry: usize, keys: &HashMap<(u8, u8), &MapInfo>, size_of: &[Option<(i32, i32)>], arr: &[u16], town: &[bool]) -> Vec<Value> {
    let d = &rom.data;
    let n = arr.len();
    let (town, arr) = (|i: usize| town[i], |i: usize| arr[i]);
    let step = entry / 2;
    let differs = |i: usize| arr(i) != arr(i + step);
    let mut best: Vec<Value> = Vec::new();
    for i in 0..n.saturating_sub(step + 2) {
        if !(town(i) && town(i + step) && (differs(i) || differs(i + 1) || differs(i + 2))) {
            continue;
        }
        if i * 2 >= d.len().saturating_sub(entry * 8) || !(2..=4).all(|k| town(i + step * k)) {
            continue;
        }
        let (w, h) = size_of[arr(i) as usize].unwrap();
        if !((arr(i + 1) as i32) < w && (arr(i + 2) as i32) < h) {
            continue;
        }
        let o = i * 2;
        let mut run: Vec<(String, String, i64, i64)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        loop {
            let p = o + entry * run.len();
            if p + 6 > d.len() {
                break;
            }
            let Some(m) = keys.get(&(d[p], d[p + 1])).filter(|m| outdoor(m.map_type)) else { break };
            let key = m.key();
            if seen.contains(&key) {
                let repeats = run.windows(2).filter(|ab| ab[0].0 == ab[1].0).count();
                if run.last().unwrap().0 != key || repeats >= 2 || (run.len() > 1 && run[run.len() - 2].0 == key) {
                    break;
                }
            }
            let (x, y) = (rom.u16(p + 2) as i16 as i64, rom.u16(p + 4) as i16 as i64);
            if !(0 <= x && x < m.width as i64 && 0 <= y && y < m.height as i64) {
                break;
            }
            if run.last().is_some_and(|l| l.0 == key && (l.2, l.3) == (x, y)) {
                break;
            }
            seen.insert(key.clone());
            run.push((key, m.name.clone(), x, y));
        }
        if run.len() > best.len() {
            best = run.into_iter().map(|(k, name, x, y)| json!({"map": k, "name": name, "x": x, "y": y})).collect();
        }
    }
    if best.len() >= 5 { best } else { vec![] }
}

// ---------- roamers ----------
/// ({roaming species: when it's the one that roams}, its level).
pub fn roamer_notes(rom: &Rom, species: &dyn Fn(i64) -> String) -> (Vec<(i64, String)>, i64) {
    let code = rom.code.get(..3).unwrap_or("");
    if rom.frlg {
        return ([(243, 7), (244, 1), (245, 4)].iter().map(|&(sp, st)| (sp, format!("if you picked {}", species(st)))).collect(), 50);
    }
    match code {
        "BPE" => (vec![(407, "if you told your mom the Pokémon on TV was red".into()), (408, "if you told your mom the Pokémon on TV was blue".into())], 40),
        "AXV" => (vec![(408, "in Ruby".into())], 40),
        _ => (vec![(407, "in Sapphire".into())], 40),
    }
}

/// The routes a roaming legendary moves between: the first column of the roamer location
/// table (rows of a route and its neighbours, padded with 0xFF; FRLG rows are 7, RSE 6).
/// Python looks group by group (in order), then offset by offset, keeping a longer run only:
/// here every group at once, each byte's groups as bits, the longest run, the first on ties.
pub fn find_roamer_routes(rom: &Rom) -> Vec<String> {
    let mut routes: HashMap<(usize, u8), String> = HashMap::new();
    for m in rom.maps_in_order() {
        if (m.map_type == 3 || m.map_type == 6) && m.num < 256 && m.group < 64 {
            routes.insert((m.group, m.num as u8), m.key());
        }
    }
    let mut mask = [0u64; 256]; // byte -> the groups in which it's a route
    for &(g, n) in routes.keys() {
        mask[n as usize] |= 1 << g;
    }
    let mut pad = mask;
    pad[0xFF] = u64::MAX;
    let d = &rom.data;
    let mut best: Vec<String> = Vec::new();
    for row in [7usize, 6] {
        let row_ok = |o: usize, g: usize| -> bool {
            let Some(r) = d.get(o..o + row) else { return false };
            let k = r.iter().take_while(|&&b| b != 0xFF).count();
            if k < 2 || r[k..].iter().any(|&b| b != 0xFF) || !r[..k].iter().all(|&b| mask[b as usize] >> g & 1 == 1) {
                return false;
            }
            (0..k).all(|i| !r[..i].contains(&r[i]))
        };
        let mut found: Option<(usize, usize, usize)> = None; // (n, group, offset)
        for o in 0..d.len().saturating_sub(row * 2 - 1) {
            let (a, b, after) = (d[o], d[o + 1], d[o + row]);
            if a == b || after == a {
                continue;
            }
            let mut m = mask[a as usize] & mask[b as usize] & mask[after as usize];
            if m == 0 {
                continue;
            }
            for k in 0..row * 2 {
                m &= pad[d[o + k] as usize];
            }
            while m != 0 {
                let g = m.trailing_zeros() as usize;
                m &= m - 1;
                let mut n = 0;
                while row_ok(o + row * n, g) {
                    n += 1;
                }
                let end = o + row * n;
                if n > 0 && d.get(end..end + row).is_some_and(|r| r.iter().all(|&b| b == 0xFF))
                    && found.is_none_or(|f| n > f.0 || (n == f.0 && (g, o) < (f.1, f.2))) {
                    found = Some((n, g, o));
                }
            }
        }
        let found: Vec<String> = match found {
            Some((n, g, o)) if n >= 5 => (0..n).map(|i| routes[&(g, d[o + row * i])].clone()).collect(),
            _ => vec![],
        };
        if found.len() > best.len() {
            best = found;
        }
    }
    best
}
