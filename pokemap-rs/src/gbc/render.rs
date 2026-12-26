//! Drawing Gold, Silver and Crystal's maps: tilesets (LZ, with each town's roof), the palettes
//! the game sets for the map's environment by day, and the tileset's animation script run the way
//! the game runs it. A port of the Renderer in backend/gbc/maps.py and of backend/gbc/anim.py.

use std::collections::{HashMap, HashSet};

use super::maps::{MapInfo, Maps, World, INDOOR, ROUTE, TOWN};
use super::rom::GbcRom;
use crate::gb1::render::decode_tiles;

pub const ANIM_FRAMES: usize = 8;
pub const FRAME_MS: f64 = 1000.0 / 59.7275;
pub const PAL_WATER: usize = 3;
const VTILES2: u16 = 0x9000;
const TILE_BYTES: usize = 16;
const GFX_TILES: usize = 0x80;
const ROOF_FIRST_TILE: usize = 0x0A;
const ROOF_TILES: usize = 9;
const PAL_ROOF: usize = 6;
const PALETTE_AUTO: u8 = 0;
const PALETTE_DAY: u8 = 1;
const PALETTE_NITE: u8 = 2;
const PALETTE_MORN: u8 = 3;

fn rgb555(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c & 31) as u8, ((c >> 5) & 31) as u8, ((c >> 10) & 31) as u8);
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// A tileset's animation script: (routine, parameter) pairs, one a frame, until "done".
pub struct TileAnim {
    ops: Vec<(&'static str, u16)>,
    pub steps: usize,
    pub water_pal: Option<Vec<usize>>,
    pub tiles: HashSet<usize>,
    pub moves: bool,
    frames: HashMap<Vec<u8>, Vec<Vec<u8>>>,
}

impl TileAnim {
    fn new(rom: &GbcRom, script: u16) -> Self {
        let bank = rom.int("TileAnimBank").unwrap() as u8;
        let kinds = rom.names("TileAnims");
        let kind = |f: u16| kinds.iter().find(|(a, _)| *a == f).map(|(_, n)| *n);
        let mut ops = Vec::new();
        let mut o = GbcRom::offset(bank, script);
        while ops.len() < 64 {
            let (arg, f) = (rom.u16(o), rom.u16(o + 2));
            ops.push((kind(f).unwrap_or("wait"), arg));
            o += 4;
            if kind(f) == Some("done") {
                break;
            }
        }
        let names: HashSet<&str> = ops.iter().map(|o| o.0).collect();
        let moves = names.iter().any(|n| !matches!(*n, "wait" | "done" | "tick" | "tick8" | "cave_palette"));
        let mut a = TileAnim {
            steps: ops.len(),
            water_pal: names.contains("water_palette").then(|| vec![0; ANIM_FRAMES]),
            ops, tiles: HashSet::new(), moves, frames: HashMap::new(),
        };
        if a.moves {
            a.run(rom, &vec![0u8; GFX_TILES * TILE_BYTES], true);
        }
        a
    }

    fn tile(addr: u16) -> Option<usize> {
        (VTILES2..VTILES2 + (GFX_TILES * TILE_BYTES) as u16).contains(&addr).then(|| ((addr - VTILES2) as usize) / TILE_BYTES)
    }

    fn src(rom: &GbcRom, addr: u16, offset: usize) -> Vec<u8> {
        let bank = rom.int("TileAnimBank").unwrap() as u8;
        let o = GbcRom::offset(bank, addr) + offset;
        rom.data[o..o + TILE_BYTES].to_vec()
    }

    pub fn frame_gfx(&mut self, rom: &GbcRom, gfx: &[u8], frame: usize) -> Vec<u8> {
        if !self.frames.contains_key(gfx) {
            let f = self.run(rom, gfx, false);
            self.frames.insert(gfx.to_vec(), f);
        }
        self.frames[gfx][frame % ANIM_FRAMES].clone()
    }

    fn run(&mut self, rom: &GbcRom, gfx: &[u8], record: bool) -> Vec<Vec<u8>> {
        let d = &rom.data;
        let bank = rom.int("TileAnimBank").unwrap() as u8;
        let mut vram = gfx.to_vec();
        let mut buf = vec![0u8; TILE_BYTES];
        let (mut timer, mut pal) = (0u32, 0usize);
        let mut out = Vec::new();
        let addr = |name: &str| rom.addr_of(name).1;
        for round in 0..ANIM_FRAMES {
            for &(kind, arg) in &self.ops.clone() {
                let put = |vram: &mut Vec<u8>, buf: &mut Vec<u8>, tiles: &mut HashSet<usize>, a: u16, data: &[u8]| match Self::tile(a) {
                    None => buf.copy_from_slice(data),
                    Some(t) => {
                        vram[t * TILE_BYTES..(t + 1) * TILE_BYTES].copy_from_slice(data);
                        if record {
                            tiles.insert(t);
                        }
                    }
                };
                let get = |vram: &Vec<u8>, buf: &Vec<u8>, a: u16| -> Vec<u8> {
                    match Self::tile(a) {
                        None => buf.clone(),
                        Some(t) => vram[t * TILE_BYTES..(t + 1) * TILE_BYTES].to_vec(),
                    }
                };
                let tiles = &mut self.tiles;
                match kind {
                    "tick8" => timer = (timer + 1) & 7,
                    "tick" => timer = (timer + 1) & 0xFF,
                    "scroll_right_left" => {
                        timer = (timer + 1) & 7;
                        let left = timer & 4 != 0;
                        let t: Vec<u8> = get(&vram, &buf, arg).iter().map(|&b| if left { b.rotate_left(1) } else { b.rotate_right(1) }).collect();
                        put(&mut vram, &mut buf, tiles, arg, &t);
                    }
                    "scroll_down" => {
                        let t = get(&vram, &buf, arg);
                        let r: Vec<u8> = t[t.len() - 2..].iter().chain(&t[..t.len() - 2]).copied().collect();
                        put(&mut vram, &mut buf, tiles, arg, &r);
                    }
                    "read_buffer" => buf = get(&vram, &buf, arg),
                    "write_buffer" => {
                        let b = buf.clone();
                        put(&mut vram, &mut buf, tiles, arg, &b);
                    }
                    "water" => put(&mut vram, &mut buf, tiles, arg, &Self::src(rom, addr("WaterTileFrames"), ((timer & 6) * 8) as usize)),
                    "flower" => put(&mut vram, &mut buf, tiles, VTILES2 + 3 * TILE_BYTES as u16, &Self::src(rom, addr("FlowerTileFrames"), (((timer & 2) + 1) * 16) as usize)),
                    "lava1" => {
                        let a = (((timer & 6) >> 1) + 2) & 3;
                        put(&mut vram, &mut buf, tiles, VTILES2 + 0x5B * TILE_BYTES as u16, &Self::src(rom, addr("LavaBubbleTileFrames"), (a * 16) as usize));
                    }
                    "lava2" => put(&mut vram, &mut buf, tiles, VTILES2 + 0x38 * TILE_BYTES as u16, &Self::src(rom, addr("LavaBubbleTileFrames"), ((timer & 6) * 8) as usize)),
                    "pillar" | "whirlpool" => {
                        let o = GbcRom::offset(bank, arg);
                        let (dest, src) = (rom.u16(o), rom.u16(o + 2));
                        let off = if kind == "pillar" { d[rom.at("TowerPillarTileFrameOffsets") + (timer & 7) as usize] as usize } else { ((timer & 3) * 16) as usize };
                        put(&mut vram, &mut buf, tiles, dest, &Self::src(rom, src, off));
                    }
                    "fountain" => {
                        let o = rom.at("FountainTileFramePointers") + 2 * (timer & 7) as usize;
                        put(&mut vram, &mut buf, tiles, arg, &Self::src(rom, rom.u16(o), 0));
                    }
                    "tree_left" | "tree_right" => {
                        let (src, t) = if kind == "tree_left" { (addr("ForestTreeLeftFrames"), 0x0C) } else { (addr("ForestTreeRightFrames"), 0x0F) };
                        put(&mut vram, &mut buf, tiles, VTILES2 + t * TILE_BYTES as u16, &Self::src(rom, src, 0));
                    }
                    "water_palette" if timer & 1 == 0 => pal = match timer & 6 { 0 => 0, 2 => 1, 4 => 2, _ => 1 },
                    _ => {}
                }
            }
            out.push(vram.clone());
            if record {
                if let Some(w) = self.water_pal.as_mut() {
                    w[round] = pal;
                }
            }
        }
        out
    }
}

pub struct Renderer {
    tiles: HashMap<(u8, i32, usize), Vec<[u8; 64]>>,
    blocks: HashMap<(u8, u8, u8, u8, usize), Vec<u8>>,
    images: HashMap<(String, usize), Vec<u8>>,
    anims: HashMap<u8, Option<TileAnim>>,
    tile_pals: HashMap<(u8, u8), [u8; 256]>,
}

impl Renderer {
    pub fn new() -> Self {
        Renderer { tiles: HashMap::new(), blocks: HashMap::new(), images: HashMap::new(), anims: HashMap::new(), tile_pals: HashMap::new() }
    }

    /// (gfx, blocks, palette map) file offsets of a tileset.
    pub fn tileset(rom: &GbcRom, ts: u8) -> (usize, usize, usize) {
        let o = rom.at("Tilesets") + 15 * ts as usize;
        (rom.far(o), rom.far(o + 3), GbcRom::offset(rom.int("PalMapBank").unwrap() as u8, rom.u16(o + 13)))
    }

    fn roof(rom: &GbcRom, ts: u8, group: u8) -> i32 {
        if !rom.set("RoofTilesets").contains(&ts) {
            return -1;
        }
        let r = rom.data[rom.at("MapGroupRoofs") + group as usize];
        if r == 0xFF { -1 } else { r as i32 }
    }

    /// The tileset's tiles as the game loads them (2bpp), with the town's roof.
    fn gfx(rom: &GbcRom, ts: u8, group: u8) -> Vec<u8> {
        let roof = Self::roof(rom, ts, group);
        let raw = rom.lz(Self::tileset(rom, ts).0);
        let mut gfx = if rom.crystal {
            let half = 0x60 * TILE_BYTES;
            let part = |a: usize, b: usize| -> Vec<u8> {
                let mut v = raw.get(a.min(raw.len())..b.min(raw.len())).unwrap_or(&[]).to_vec();
                v.resize(half, 0);
                v
            };
            let mut g = part(0, half);
            g.extend(vec![0u8; 0x20 * TILE_BYTES]);
            g.extend(part(half, 2 * half));
            g.extend(vec![0u8; 0x20 * TILE_BYTES]);
            g
        } else {
            let mut g = raw.clone();
            g.resize(g.len().max(GFX_TILES * TILE_BYTES), 0);
            g.truncate(GFX_TILES * TILE_BYTES);
            g
        };
        if roof >= 0 {
            let src = rom.at("Roofs") + roof as usize * ROOF_TILES * 16;
            gfx[ROOF_FIRST_TILE * 16..(ROOF_FIRST_TILE + ROOF_TILES) * 16].copy_from_slice(&rom.data[src..src + ROOF_TILES * 16]);
        }
        gfx
    }

    pub fn anim(&mut self, rom: &GbcRom, ts: u8) -> Option<&mut TileAnim> {
        self.anims.entry(ts).or_insert_with(|| {
            let a = TileAnim::new(rom, rom.u16(rom.at("Tilesets") + 15 * ts as usize + 9));
            a.moves.then_some(a)
        }).as_mut()
    }

    pub fn moves(&mut self, rom: &GbcRom, ts: u8) -> bool {
        self.anim(rom, ts).is_some()
    }

    pub fn step_ms(&mut self, rom: &GbcRom, ts: u8) -> f64 {
        self.anim(rom, ts).map(|a| a.steps as f64 * FRAME_MS).unwrap_or(0.0)
    }

    fn tiles(&mut self, rom: &GbcRom, ts: u8, group: u8, frame: usize) -> Vec<[u8; 64]> {
        let roof = Self::roof(rom, ts, group);
        let moving = self.moves(rom, ts);
        let frame = if moving { frame % ANIM_FRAMES } else { 0 };
        let key = (ts, roof, frame);
        if !self.tiles.contains_key(&key) {
            let base = Self::gfx(rom, ts, group);
            let gfx = match self.anim(rom, ts) {
                Some(a) => a.frame_gfx(rom, &base, frame),
                None => base,
            };
            self.tiles.insert(key, decode_tiles(&gfx));
        }
        self.tiles[&key].clone()
    }

    fn pals_at(rom: &GbcRom, o: usize, n: usize) -> Vec<[[u8; 3]; 4]> {
        (0..n).map(|p| [0, 1, 2, 3].map(|c| rgb555(rom.u16(o + p * 8 + c * 2)))).collect()
    }

    fn roof_pals(rom: &GbcRom, pals: &mut [[[u8; 3]; 4]], environment: u8, group: u8, time: usize) {
        if environment == TOWN || environment == ROUTE {
            let roof = rom.at("RoofPals") + group as usize * 8 + if time >= 2 { 4 } else { 0 };
            for c in 0..2 {
                pals[PAL_ROOF][c + 1] = rgb555(rom.u16(roof + c * 2));
            }
        }
    }

    /// The 8 background palettes as the game sets them for this map in the daytime.
    fn palettes(rom: &GbcRom, environment: u8, palette: u8, group: u8, tileset: u8) -> Vec<[[u8; 3]; 4]> {
        let special = rom.table("SpecialPals").iter().find(|e| e.0 == tileset);
        let ice = rom.int("IcePathTileset").unwrap_or(-1);
        if let Some(&(_, b, a)) = special {
            if !(tileset as i64 == ice && environment == INDOOR) {
                let mut pals = Self::pals_at(rom, GbcRom::offset(b, a), 8);
                if tileset as i64 == rom.int("MansionTileset").unwrap_or(-1) {
                    for &(p, b, a) in rom.table("MansionPals") {
                        pals[p as usize] = Self::pals_at(rom, GbcRom::offset(b, a), 1)[0];
                    }
                }
                Self::roof_pals(rom, &mut pals, environment, group, 1);
                return pals;
            }
        }
        let time = match palette { PALETTE_AUTO | PALETTE_DAY => 1, PALETTE_NITE => 2, PALETTE_MORN => 0, 4 => 2, _ => 1 };
        let ptrs = rom.at("EnvironmentColorsPointers");
        let bank = rom.bank("EnvironmentColorsPointers");
        let row = GbcRom::offset(bank, rom.u16(ptrs + 2 * environment as usize)) + 8 * time;
        let base = rom.at("TilesetBGPalette");
        let mut pals: Vec<[[u8; 3]; 4]> = (0..8).map(|p| {
            let idx = rom.data[row + p] as usize;
            [0, 1, 2, 3].map(|c| rgb555(rom.u16(base + idx * 8 + c * 2)))
        }).collect();
        Self::roof_pals(rom, &mut pals, environment, group, time);
        pals
    }

    /// Each tile's palette.
    fn tile_pals(&mut self, rom: &GbcRom, m: &MapInfo) -> [u8; 256] {
        *self.tile_pals.entry((m.tileset, m.group)).or_insert_with(|| {
            let palmap = Self::tileset(rom, m.tileset).2;
            let group_pal = rom.data[rom.at("MapGroupPalettes") + m.group as usize - 1];
            let mut out = [0u8; 256];
            for t in 0..256 {
                let b = rom.data[palmap + t / 2];
                let v = (if t & 1 != 0 { b >> 4 } else { b }) & 0x0F;
                out[t] = if rom.crystal { v & 0x07 } else { (if v & 0x08 != 0 { group_pal } else { v }) & 0x07 };
            }
            out
        })
    }

    fn block_ids<'a>(rom: &'a GbcRom, m: &MapInfo) -> &'a [u8] {
        let meta = Self::tileset(rom, m.tileset).1;
        &rom.data[meta..meta + 256 * 16]
    }

    fn blocks(&mut self, rom: &GbcRom, m: &MapInfo, frame: usize) -> Vec<u8> {
        let moving = self.moves(rom, m.tileset);
        let frame = if moving { frame % ANIM_FRAMES } else { 0 };
        let key = (m.tileset, m.group, m.environment, m.palette, frame);
        if !self.blocks.contains_key(&key) {
            let tiles = self.tiles(rom, m.tileset, m.group, frame);
            let mut pals = Self::palettes(rom, m.environment, m.palette, m.group, m.tileset);
            if let Some(w) = self.anim(rom, m.tileset).and_then(|a| a.water_pal.clone()) {
                pals[PAL_WATER][0] = pals[PAL_WATER][w[frame]];
            }
            let tile_pal = self.tile_pals(rom, m);
            let ids = Self::block_ids(rom, m);
            let mut out = vec![0u8; 256 * 32 * 32 * 3];
            for b in 0..256 {
                for ty in 0..4 {
                    for tx in 0..4 {
                        let t = ids[b * 16 + ty * 4 + tx] as usize;
                        let px = &tiles[t % tiles.len()];
                        let pal = &pals[tile_pal[t] as usize];
                        for y in 0..8 {
                            for x in 0..8 {
                                let o = ((b * 32 + ty * 8 + y) * 32 + tx * 8 + x) * 3;
                                out[o..o + 3].copy_from_slice(&pal[px[y * 8 + x] as usize]);
                            }
                        }
                    }
                }
            }
            self.blocks.insert(key, out);
        }
        self.blocks[&key].clone()
    }

    /// Which blocks change as the tileset animates.
    fn animated_blocks(&mut self, rom: &GbcRom, m: &MapInfo) -> Vec<bool> {
        let tile_pal = self.tile_pals(rom, m);
        let Some(a) = self.anim(rom, m.tileset) else { return vec![false; 256] };
        let mut moving = [false; 256];
        for &t in &a.tiles {
            moving[t] = true;
        }
        if a.water_pal.is_some() {
            for t in 0..256 {
                moving[t] |= tile_pal[t] as usize == PAL_WATER;
            }
        }
        let ids = Self::block_ids(rom, m);
        (0..256).map(|b| ids[b * 16..b * 16 + 16].iter().any(|&t| moving[t as usize])).collect()
    }

    /// The whole map, RGB (H*32 × W*32 × 3).
    fn map_image(&mut self, rom: &GbcRom, m: &MapInfo, frame: usize) -> &Vec<u8> {
        let moving = self.moves(rom, m.tileset);
        let key = (m.key.clone(), if moving { frame % ANIM_FRAMES } else { 0 });
        if !self.images.contains_key(&key) {
            let blocks = self.blocks(rom, m, key.1);
            let w = m.blocks_w * 32;
            let mut px = vec![0u8; w * m.blocks_h * 32 * 3];
            for by in 0..m.blocks_h {
                for bx in 0..m.blocks_w {
                    let b = m.blocks[by * m.blocks_w + bx] as usize;
                    for y in 0..32 {
                        let src = (b * 32 + y) * 32 * 3;
                        let dst = ((by * 32 + y) * w + bx * 32) * 3;
                        px[dst..dst + 96].copy_from_slice(&blocks[src..src + 96]);
                    }
                }
            }
            self.images.insert(key.clone(), px);
        }
        &self.images[&key]
    }

    pub fn animates(&mut self, rom: &GbcRom, maps: &Maps, w: &World, tx: i32, ty: i32, size: i32) -> bool {
        let (x0, y0) = (tx * size, ty * size);
        for p in &w.placed {
            let m = &maps[p.map.as_str()];
            if !self.moves(rom, m.tileset) {
                continue;
            }
            let (px, py) = (p.x * 16, p.y * 16);
            let (ax, ay) = (x0.max(px), y0.max(py));
            let (bx, by) = ((x0 + size).min(px + m.width() * 16), (y0 + size).min(py + m.height() * 16));
            if ax >= bx || ay >= by {
                continue;
            }
            let moving = self.animated_blocks(rom, m);
            for cy in ((ay - py) / 32) as usize..((by - py + 31) / 32) as usize {
                for cx in ((ax - px) / 32) as usize..((bx - px + 31) / 32) as usize {
                    if moving[m.blocks[cy * m.blocks_w + cx] as usize] {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn world_tile(&mut self, rom: &GbcRom, maps: &Maps, w: &World, tx: i32, ty: i32, size: i32, frame: usize) -> Option<Vec<u8>> {
        let (x0, y0) = (tx * size, ty * size);
        let s = size as usize;
        let mut out: Option<Vec<u8>> = None;
        for p in &w.placed {
            let m = &maps[p.map.as_str()];
            let (px, py) = (p.x * 16, p.y * 16);
            let (ax, ay) = (x0.max(px), y0.max(py));
            let (bx, by) = ((x0 + size).min(px + m.width() * 16), (y0 + size).min(py + m.height() * 16));
            if ax >= bx || ay >= by {
                continue;
            }
            let iw = m.blocks_w * 32;
            let buf = out.get_or_insert_with(|| vec![0u8; s * s * 4]);
            let img = self.map_image(rom, m, frame);
            for y in ay..by {
                let src = ((y - py) as usize * iw + (ax - px) as usize) * 3;
                let dst = ((y - y0) as usize * s + (ax - x0) as usize) * 4;
                for i in 0..(bx - ax) as usize {
                    buf[dst + i * 4..dst + i * 4 + 3].copy_from_slice(&img[src + i * 3..src + i * 3 + 3]);
                    buf[dst + i * 4 + 3] = 255;
                }
            }
        }
        out
    }
}
