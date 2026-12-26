//! Drawing Gen 3 maps: 4bpp tiles, the tilesets' palettes, metatiles of two layers, and the
//! animated tiles (water, shores, waterfalls...), whose frame tables are found by their shape and
//! matched against the tilesets' own tiles. A port of backend/gba/maps/render.py and anim.py.

use std::collections::HashMap;
use std::rc::Rc;

use super::rom::{lz77, MapInfo, Rom, ROM_BASE};

const NUM_TILES_TOTAL: usize = 1024;
const NUM_METATILES_TOTAL: usize = 1024;
const TILE_BYTES: usize = 32;
const MAX_FRAMES: usize = 16;
const NEARBY: usize = 0x10000;
const MIN_SIMILARITY: f64 = 0.85;

pub struct TileAnim {
    pub tileset: usize,
    pub dest: usize,
    pub count: usize,
    pub frames: Vec<usize>,
}

fn pixels(raw: &[u8]) -> Vec<u8> {
    raw.iter().flat_map(|&b| [b & 0x0F, b >> 4]).collect()
}

/// Each tileset's raw tiles (as many as it can have) and whether it's a secondary one, in the
/// order the maps first use them.
fn tileset_tiles(rom: &Rom) -> Vec<(usize, Vec<u8>, bool)> {
    let d = &rom.data;
    let mut out: Vec<(usize, Vec<u8>, bool)> = Vec::new();
    for m in rom.maps_in_order() {
        for (off, secondary) in [(m.primary, false), (m.secondary, true)] {
            if out.iter().any(|e| e.0 == off) {
                continue;
            }
            let n = if secondary { 1024 - rom.tiles_primary } else { rom.tiles_primary };
            let (compressed, tiles) = (d[off] != 0, rom.ptr(off + 4).unwrap());
            let raw = if compressed { lz77(d, tiles).unwrap_or_default() } else { d[tiles..(tiles + n * 32).min(d.len())].to_vec() };
            out.push((off, raw[..raw.len().min(n * TILE_BYTES)].to_vec(), secondary));
        }
    }
    out
}

/// Pointer arrays (2..16 entries) whose targets are equal-sized blocks of tile data.
fn candidates(rom: &Rom) -> Vec<(usize, Vec<usize>, usize)> {
    let n = rom.size() / 4;
    let is_ptr = |i: usize| rom.is_ptr(rom.word(i));
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !is_ptr(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && is_ptr(i) {
            i += 1;
        }
        let len = i - start;
        if !(2..=MAX_FRAMES).contains(&len) || rom.word(start).wrapping_sub(rom.word(start + 1)) % TILE_BYTES as u32 != 0 {
            continue;
        }
        let arr: Vec<usize> = (start..start + len).map(|k| (rom.word(k) - ROM_BASE) as usize).collect();
        let mut u = arr.clone();
        u.sort();
        u.dedup();
        if u.len() >= 2 {
            let size = u.windows(2).map(|w| w[1] - w[0]).min().unwrap();
            if size % TILE_BYTES == 0 && (TILE_BYTES..=0x2000).contains(&size) && u.iter().all(|x| (x - u[0]) % size == 0) && (u[u.len() - 1] - u[0]) / size < MAX_FRAMES {
                out.push((start * 4, arr, size));
            }
        }
    }
    out
}

pub fn find_anims(rom: &Rom) -> HashMap<usize, Vec<TileAnim>> {
    let d = &rom.data;
    let tilesets = tileset_tiles(rom);
    let mut index: HashMap<&[u8], Vec<(usize, usize)>> = HashMap::new(); // tile bytes -> (tileset number, tile)
    for (k, (_, raw, _)) in tilesets.iter().enumerate() {
        for t in 0..raw.len() / TILE_BYTES {
            let blk = &raw[t * TILE_BYTES..(t + 1) * TILE_BYTES];
            if blk.iter().any(|&b| b != 0) {
                index.entry(blk).or_default().push((k, t));
            }
        }
    }
    let mut found: HashMap<usize, Vec<TileAnim>> = HashMap::new();
    let mut add = |k: usize, t: usize, arr: &[usize], size: usize| {
        let (off, _, secondary) = &tilesets[k];
        let base = if *secondary { rom.tiles_primary } else { 0 };
        found.entry(*off).or_default().push(TileAnim { tileset: *off, dest: base + t, count: size / TILE_BYTES, frames: arr.to_vec() });
    };
    let mut exact_at = Vec::new();
    let mut rest = Vec::new();
    for (at, arr, size) in candidates(rom) {
        let mut hit = None;
        'frames: for &p in &arr {
            let frame = &d[p..(p + size).min(d.len())];
            if frame.len() < TILE_BYTES {
                continue;
            }
            for &(k, t) in index.get(&frame[..TILE_BYTES]).map(|v| v.as_slice()).unwrap_or(&[]) {
                let raw = &tilesets[k].1;
                if raw.get(t * TILE_BYTES..(t * TILE_BYTES + size).min(raw.len())) == Some(frame) {
                    hit = Some((k, t));
                    break 'frames;
                }
            }
        }
        match hit {
            Some((k, t)) => {
                add(k, t, &arr, size);
                exact_at.push(at);
            }
            None => rest.push((at, arr, size)),
        }
    }
    // Frames whose static tiles differ slightly: the closest match, only near the known tables.
    let pix: Vec<Vec<u8>> = tilesets.iter().map(|(_, raw, _)| pixels(raw)).collect();
    for (at, arr, size) in rest {
        if !exact_at.iter().any(|&e| (at as i64 - e as i64).unsigned_abs() < NEARBY as u64) {
            continue;
        }
        let ntiles = size / TILE_BYTES;
        let mut uniq: Vec<usize> = Vec::new();
        for &p in &arr {
            if !uniq.contains(&p) {
                uniq.push(p);
            }
        }
        let frames: Vec<Vec<u8>> = uniq.iter().map(|&p| pixels(&d[p..(p + size).min(d.len())])).collect();
        let mut best: (f64, Option<(usize, usize)>) = (0.0, None);
        let npx = ntiles * 64;
        let part = npx / 3;
        for (k, tp) in pix.iter().enumerate() {
            let n = tp.len() / 64;
            if n < ntiles {
                continue;
            }
            for f in &frames {
                if f.len() < npx {
                    continue;
                }
                let mut best_here: Option<(usize, usize)> = None; // (matches, window)
                for w in 0..=n - ntiles {
                    let win = &tp[w * 64..w * 64 + npx];
                    let wrong = win[..part].iter().zip(&f[..part]).filter(|(a, b)| a != b).count();
                    if wrong as f64 > (1.0 - MIN_SIMILARITY) * npx as f64 + 1.0 {
                        continue;
                    }
                    let same = win.iter().zip(f.iter()).filter(|(a, b)| a == b).count();
                    if best_here.is_none_or(|b| same > b.0) {
                        best_here = Some((same, w));
                    }
                }
                if let Some((same, w)) = best_here {
                    let sim = same as f64 / npx as f64;
                    if sim > best.0 {
                        best = (sim, Some((k, w)));
                    }
                }
            }
        }
        if best.0 >= MIN_SIMILARITY {
            if let Some((k, w)) = best.1 {
                add(k, w, &arr, size);
            }
        }
    }
    found
}

/// Steps before the picture repeats; long cycles are capped.
pub fn cycle(anims: &[&TileAnim]) -> usize {
    let gcd = |mut a: usize, mut b: usize| { while b != 0 { (a, b) = (b, a % b); } a };
    let mut n = 1;
    for a in anims {
        n = n * a.frames.len() / gcd(n, a.frames.len());
    }
    if n <= MAX_FRAMES { n } else { anims.iter().map(|a| a.frames.len()).max().unwrap() }
}

pub struct Renderer {
    tiles: HashMap<usize, Rc<Vec<u8>>>, // tileset -> (tiles × 64) colour indices
    entries: HashMap<(usize, usize), Rc<Vec<u16>>>,
    metatiles: HashMap<(usize, usize, Option<usize>), Rc<Vec<u8>>>,
    maps: HashMap<String, Rc<Vec<u8>>>,
    anim_masks: HashMap<(usize, usize), Vec<(usize, Vec<bool>)>>, // (anim index in for_pair, metatiles using it)
    pub anims: Option<HashMap<usize, Vec<TileAnim>>>,
    anims_on: bool,
}

impl Renderer {
    pub fn new(animate: bool) -> Self {
        Renderer { tiles: HashMap::new(), entries: HashMap::new(), metatiles: HashMap::new(), maps: HashMap::new(),
                   anim_masks: HashMap::new(), anims: None, anims_on: animate }
    }

    fn anims(&mut self, rom: &Rom) -> &HashMap<usize, Vec<TileAnim>> {
        if self.anims.is_none() {
            self.anims = Some(if self.anims_on { find_anims(rom) } else { HashMap::new() });
        }
        self.anims.as_ref().unwrap()
    }

    pub fn for_pair(&mut self, rom: &Rom, primary: usize, secondary: usize) -> Vec<&TileAnim> {
        let a = self.anims(rom);
        a.get(&primary).into_iter().flatten().chain(a.get(&secondary).into_iter().flatten()).collect()
    }

    fn palettes(rom: &Rom, ptr: usize, first: usize, count: usize) -> Vec<[u8; 3]> {
        (0..count * 16).map(|k| {
            let v = rom.u16(ptr + 2 * (16 * first + k)) as u32;
            let c = |x: u32| ((x * 255 + 15) / 31) as u8;
            [c(v & 0x1F), c((v >> 5) & 0x1F), c((v >> 10) & 0x1F)]
        }).collect()
    }

    /// The 16 BG palettes (16 colours each) as loaded in VRAM.
    pub fn map_palettes(rom: &Rom, primary: usize, secondary: usize) -> Vec<[u8; 3]> {
        let (np, nt) = (rom.pals_primary, rom.pals_total);
        let mut pals = vec![[0u8; 3]; 16 * 16];
        let pp = rom.ptr(primary + 8).unwrap();
        let sp = rom.ptr(secondary + 8).unwrap();
        pals[..np * 16].copy_from_slice(&Self::palettes(rom, pp, 0, np));
        pals[np * 16..nt * 16].copy_from_slice(&Self::palettes(rom, sp, np, nt - np));
        pals
    }

    fn tiles(&mut self, rom: &Rom, ts: usize, max_tiles: usize) -> Rc<Vec<u8>> {
        self.tiles.entry(ts).or_insert_with(|| {
            let d = &rom.data;
            let tp = rom.ptr(ts + 4).unwrap();
            let raw = if d[ts] != 0 { lz77(d, tp).unwrap_or_default() } else { d[tp..(tp + max_tiles * 32).min(d.len())].to_vec() };
            let raw = &raw[..raw.len().min(max_tiles * 32)];
            let px = pixels(raw);
            let n = px.len() / 64;
            let mut out = vec![0u8; max_tiles * 64];
            out[..n * 64].copy_from_slice(&px[..n * 64]);
            Rc::new(out)
        }).clone()
    }

    pub fn entries(&mut self, rom: &Rom, primary: usize, secondary: usize) -> Rc<Vec<u16>> {
        self.entries.entry((primary, secondary)).or_insert_with(|| {
            let read = |ts: usize, count: usize| -> Vec<u16> {
                let ptr = rom.ptr(ts + 12).unwrap();
                let count = count.min((rom.size() - ptr) / 16);
                (0..count * 8).map(|k| rom.u16(ptr + 2 * k)).collect()
            };
            let np = rom.metatiles_primary;
            let mut e = vec![0u16; NUM_METATILES_TOTAL * 8];
            let pe = read(primary, np);
            let se = read(secondary, NUM_METATILES_TOTAL - np);
            e[..pe.len()].copy_from_slice(&pe);
            e[np * 8..np * 8 + se.len()].copy_from_slice(&se);
            Rc::new(e)
        }).clone()
    }

    /// For each animation of the pair that shows on some metatile: its index, and those metatiles.
    pub fn anim_masks(&mut self, rom: &Rom, primary: usize, secondary: usize) -> Vec<(usize, Vec<bool>)> {
        if let Some(v) = self.anim_masks.get(&(primary, secondary)) {
            return v.clone();
        }
        let e = self.entries(rom, primary, secondary);
        let pairs: Vec<(usize, usize)> = self.for_pair(rom, primary, secondary).iter().map(|a| (a.dest, a.count)).collect();
        let mut out = Vec::new();
        for (k, (dest, count)) in pairs.into_iter().enumerate() {
            let used: Vec<bool> = (0..NUM_METATILES_TOTAL).map(|m| e[m * 8..m * 8 + 8].iter().any(|&x| { let t = (x & 0x3FF) as usize; t >= dest && t < dest + count })).collect();
            if used.iter().any(|&u| u) {
                out.push((k, used));
            }
        }
        self.anim_masks.insert((primary, secondary), out.clone());
        out
    }

    /// RGB images of all 1024 metatiles (16×16×3 each), at an animation step or still.
    pub fn metatiles(&mut self, rom: &Rom, primary: usize, secondary: usize, step: Option<usize>) -> Rc<Vec<u8>> {
        let masks = if step.is_some() { self.anim_masks(rom, primary, secondary) } else { vec![] };
        let key = (primary, secondary, if masks.is_empty() { None } else { step });
        if let Some(v) = self.metatiles.get(&key) {
            return v.clone();
        }
        let mut tiles: Vec<u8> = self.tiles(rom, primary, rom.tiles_primary).to_vec();
        tiles.extend(self.tiles(rom, secondary, NUM_TILES_TOTAL - rom.tiles_primary).iter());
        if let Some(step) = step {
            let anims: Vec<(usize, usize, usize)> = {
                let pair = self.for_pair(rom, primary, secondary);
                masks.iter().map(|(k, _)| { let a = pair[*k]; (a.dest, a.count, a.frames[step % a.frames.len()]) }).collect()
            };
            for (dest, count, frame) in anims {
                let n = count.min(NUM_TILES_TOTAL - dest);
                let px = pixels(&rom.data[frame..(frame + count * TILE_BYTES).min(rom.data.len())]);
                let m = n.min(px.len() / 64);
                tiles[dest * 64..(dest + m) * 64].copy_from_slice(&px[..m * 64]);
            }
        }
        let pals = Self::map_palettes(rom, primary, secondary);
        let e = self.entries(rom, primary, secondary);
        let mut out = vec![0u8; NUM_METATILES_TOTAL * 256 * 3];
        for m in 0..NUM_METATILES_TOTAL {
            for y in 0..16 {
                for x in 0..16 {
                    out[(m * 256 + y * 16 + x) * 3..(m * 256 + y * 16 + x) * 3 + 3].copy_from_slice(&pals[0]);
                }
            }
            for layer in 0..2 {
                for q in 0..4 {
                    let entry = e[m * 8 + layer * 4 + q];
                    let (t, hflip, vflip, pal) = ((entry & 0x3FF) as usize, (entry >> 10) & 1 != 0, (entry >> 11) & 1 != 0, (entry >> 12) as usize);
                    let (ys, xs) = ((q / 2) * 8, (q % 2) * 8);
                    for y in 0..8 {
                        for x in 0..8 {
                            let (sy, sx) = (if vflip { 7 - y } else { y }, if hflip { 7 - x } else { x });
                            let c = tiles[t * 64 + sy * 8 + sx] as usize;
                            if c != 0 {
                                let o = (m * 256 + (ys + y) * 16 + xs + x) * 3;
                                out[o..o + 3].copy_from_slice(&pals[pal * 16 + c]);
                            }
                        }
                    }
                }
            }
        }
        if self.metatiles.len() > 96 {
            self.metatiles.retain(|k, _| k.2.is_none());
        }
        let out = Rc::new(out);
        self.metatiles.insert(key, out.clone());
        out
    }

    /// The map's blocks (metatile numbers), height × width.
    pub fn blocks(rom: &Rom, m: &MapInfo) -> Vec<u16> {
        (0..(m.width * m.height) as usize).map(|k| rom.u16(m.blocks_ptr + 2 * k) & 0x3FF).collect()
    }

    /// The whole map, RGB (h*16 × w*16 × 3).
    pub fn render_map(&mut self, rom: &Rom, m: &MapInfo) -> Rc<Vec<u8>> {
        let key = m.key();
        if let Some(v) = self.maps.get(&key) {
            return v.clone();
        }
        let mt = self.metatiles(rom, m.primary, m.secondary, None);
        let img = Rc::new(Self::compose(&mt, &Self::blocks(rom, m), m.width as usize, m.height as usize));
        self.maps.insert(key, img.clone());
        img
    }

    pub fn compose(mt: &[u8], blocks: &[u16], w: usize, h: usize) -> Vec<u8> {
        let iw = w * 16;
        let mut img = vec![0u8; iw * h * 16 * 3];
        for by in 0..h {
            for bx in 0..w {
                let b = blocks[by * w + bx] as usize;
                for y in 0..16 {
                    let src = (b * 256 + y * 16) * 3;
                    let dst = ((by * 16 + y) * iw + bx * 16) * 3;
                    img[dst..dst + 48].copy_from_slice(&mt[src..src + 48]);
                }
            }
        }
        img
    }
}
