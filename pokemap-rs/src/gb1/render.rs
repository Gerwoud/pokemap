//! Drawing Red, Blue and Yellow's maps block by block in the map's colours (Super Game Boy ones
//! for Red and Blue, Game Boy Color ones for Yellow), with the water and flower animation.
//! A port of the Renderer in backend/gb1/maps.py.

use std::collections::HashMap;

use super::maps::{outside_of, palette_of, MapInfo, Maps, World};
use super::rom::Gb1Rom;

const TILESET_SIZE: usize = 12;
const COLLISION_BANK: u8 = 1; // the lists of walkable tiles: bank 1 in Yellow; Red and Blue have them in the home bank, where any bank will do
const GFX_TILES: usize = 128;
const WATER_TILE: usize = 0x14;
const FLOWER_TILE: usize = 0x03;
pub const ANIM_WATER_FLOWER: u8 = 2;
pub const ANIM_FRAMES: usize = 8;
const WATER_SHIFT: [i32; 8] = [0, 1, 2, 3, 2, 1, 0, -1];
const FLOWER_OF_FRAME: [usize; 8] = [0, 0, 1, 2, 0, 0, 1, 2];

/// 2bpp tile data as colour numbers 0-3, 64 a tile (a partial tile at the end is left out).
pub fn decode_tiles(gfx: &[u8]) -> Vec<[u8; 64]> {
    gfx.chunks_exact(16)
        .map(|t| {
            let mut px = [0u8; 64];
            for row in 0..8 {
                let (lo, hi) = (t[row * 2], t[row * 2 + 1]);
                for col in 0..8 {
                    let bit = 7 - col;
                    px[row * 8 + col] = ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1);
                }
            }
            px
        })
        .collect()
}

fn rgb555(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c & 31) as u8, ((c >> 5) & 31) as u8, ((c >> 10) & 31) as u8);
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// An RGB picture: width × height × 3 bytes.
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

pub struct Renderer {
    pub outside: HashMap<u8, u8>,
    blocks: HashMap<(u8, [u8; 12], usize), Vec<u8>>, // (tileset, palette, frame) -> n blocks × 32×32×3
    images: HashMap<(u8, usize), Rgb>,
    block_count: HashMap<u8, usize>,
}

impl Renderer {
    pub fn new(maps: &Maps) -> Self {
        Renderer { outside: outside_of(maps), blocks: HashMap::new(), images: HashMap::new(), block_count: HashMap::new() }
    }

    /// (blocks, gfx, collision) file offsets and the grass tile of tileset t.
    pub fn tileset(rom: &Gb1Rom, t: u8) -> (usize, usize, usize, u8) {
        let o = rom.at("Tilesets") + TILESET_SIZE * t as usize;
        let bank = rom.data[o];
        (rom.ptr(bank, o + 1), rom.ptr(bank, o + 3), rom.ptr(COLLISION_BANK, o + 5), rom.data[o + 10])
    }

    /// The tileset's animation: none, water, or water and flowers.
    pub fn anim(rom: &Gb1Rom, t: u8) -> u8 {
        rom.data[rom.at("Tilesets") + TILESET_SIZE * t as usize + 11]
    }

    pub fn palette(&self, rom: &Gb1Rom, maps: &Maps, m: &MapInfo) -> [[u8; 3]; 4] {
        let outside = self.outside.get(&m.id).and_then(|o| maps.get(o));
        let p = palette_of(m, outside) as usize;
        let table = if rom.has("CGBBasePalettes") { "CGBBasePalettes" } else { "SuperPalettes" };
        let o = rom.at(table) + 8 * p;
        [0, 1, 2, 3].map(|k| rgb555(rom.u16(o + 2 * k)))
    }

    fn frame(rom: &Gb1Rom, m: &MapInfo, step: usize) -> usize {
        if Self::anim(rom, m.tileset) != 0 { step % ANIM_FRAMES } else { 0 }
    }

    fn block_count(&mut self, maps: &Maps, m: &MapInfo) -> usize {
        let n = *self.block_count.entry(m.tileset).or_insert_with(|| {
            maps.values().filter(|mm| mm.tileset == m.tileset).map(|mm| mm.blocks.iter().copied().max().unwrap_or(0) as usize).max().unwrap_or(0) + 1
        });
        n.max(m.border as usize + 1)
    }

    fn block_tiles<'a>(rom: &'a Gb1Rom, t: u8, n: usize) -> &'a [u8] {
        let blk = Self::tileset(rom, t).0;
        &rom.data[blk..blk + 16 * n]
    }

    /// Every block of the map's tileset in its colours (32×32×3 each), at a step of the animation.
    fn blocks(&mut self, rom: &Gb1Rom, maps: &Maps, m: &MapInfo, step: usize) -> (usize, &Vec<u8>) {
        let pal = self.palette(rom, maps, m);
        let frame = Self::frame(rom, m, step);
        let mut pal_key = [0u8; 12];
        for (i, c) in pal.iter().enumerate() {
            pal_key[i * 3..i * 3 + 3].copy_from_slice(c);
        }
        let n = self.block_count(maps, m);
        let key = (m.tileset, pal_key, frame);
        if !self.blocks.contains_key(&key) {
            let d = &rom.data;
            let gfx = Self::tileset(rom, m.tileset).1;
            let mut tiles = decode_tiles(&d[gfx..gfx + GFX_TILES * 16]);
            if frame != 0 {
                // np.roll along the columns of each row
                let shift = WATER_SHIFT[frame].rem_euclid(8) as usize;
                let t = tiles[WATER_TILE];
                for row in 0..8 {
                    for col in 0..8 {
                        tiles[WATER_TILE][row * 8 + (col + shift) % 8] = t[row * 8 + col];
                    }
                }
            }
            if Self::anim(rom, m.tileset) == ANIM_WATER_FLOWER {
                let o = rom.at("FlowerTile1") + 16 * FLOWER_OF_FRAME[frame];
                tiles[FLOWER_TILE] = decode_tiles(&d[o..o + 16])[0];
            }
            let ids = Self::block_tiles(rom, m.tileset, n);
            let mut out = vec![0u8; n * 32 * 32 * 3];
            for b in 0..n {
                for ty in 0..4 {
                    for tx in 0..4 {
                        let tile = &tiles[(ids[b * 16 + ty * 4 + tx] as usize).min(tiles.len() - 1)];
                        for py in 0..8 {
                            for px in 0..8 {
                                let c = pal[tile[py * 8 + px] as usize];
                                let o = ((b * 32 + ty * 8 + py) * 32 + tx * 8 + px) * 3;
                                out[o..o + 3].copy_from_slice(&c);
                            }
                        }
                    }
                }
            }
            self.blocks.insert(key, out);
        }
        (n, &self.blocks[&key])
    }

    /// Which of the tileset's blocks change as it animates.
    fn animated_blocks(&mut self, rom: &Gb1Rom, maps: &Maps, m: &MapInfo) -> Vec<bool> {
        let kind = Self::anim(rom, m.tileset);
        let n = self.block_count(maps, m);
        if kind == 0 {
            return vec![false; n];
        }
        let ids = Self::block_tiles(rom, m.tileset, n);
        (0..n)
            .map(|b| {
                let blk = &ids[b * 16..b * 16 + 16];
                blk.contains(&(WATER_TILE as u8)) || (kind == ANIM_WATER_FLOWER && blk.contains(&(FLOWER_TILE as u8)))
            })
            .collect()
    }

    pub fn map_image(&mut self, rom: &Gb1Rom, maps: &Maps, m: &MapInfo, step: usize) -> &Rgb {
        let key = (m.id, Self::frame(rom, m, step));
        if !self.images.contains_key(&key) {
            let (n, blocks) = self.blocks(rom, maps, m, step);
            let (w, h) = (m.blocks_w * 32, m.blocks_h * 32);
            let mut px = vec![0u8; w * h * 3];
            for by in 0..m.blocks_h {
                for bx in 0..m.blocks_w {
                    let b = (m.blocks[by * m.blocks_w + bx] as usize).min(n - 1);
                    for y in 0..32 {
                        let src = (b * 32 + y) * 32 * 3;
                        let dst = ((by * 32 + y) * w + bx * 32) * 3;
                        px[dst..dst + 96].copy_from_slice(&blocks[src..src + 96]);
                    }
                }
            }
            self.images.insert(key, Rgb { w, h, px });
        }
        &self.images[&key]
    }

    /// Whether anything in this piece of the world moves.
    pub fn animates(&mut self, rom: &Gb1Rom, maps: &Maps, w: &World, tx: i32, ty: i32, size: i32) -> bool {
        let (x0, y0) = (tx * size, ty * size);
        for p in &w.placed {
            let m = &maps[&p.map];
            if Self::anim(rom, m.tileset) == 0 {
                continue;
            }
            let (px, py) = (p.x * 16, p.y * 16);
            let (ax, ay) = (x0.max(px), y0.max(py));
            let (bx, by) = ((x0 + size).min(px + m.width() * 16), (y0 + size).min(py + m.height() * 16));
            if ax >= bx || ay >= by {
                continue;
            }
            let moving = self.animated_blocks(rom, maps, m);
            for cy in ((ay - py) / 32) as usize..((by - py + 31) / 32) as usize {
                for cx in ((ax - px) / 32) as usize..((bx - px + 31) / 32) as usize {
                    let id = (m.blocks[cy * m.blocks_w + cx] as usize).min(moving.len() - 1);
                    if moving[id] {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// A size×size RGBA piece of the world at tile (tx, ty); None where it's empty.
    pub fn world_tile(&mut self, rom: &Gb1Rom, maps: &Maps, w: &World, tx: i32, ty: i32, size: i32, step: usize) -> Option<Vec<u8>> {
        let (x0, y0) = (tx * size, ty * size);
        let s = size as usize;
        let mut out: Option<Vec<u8>> = None;
        for p in &w.placed {
            let m = &maps[&p.map];
            let (px, py) = (p.x * 16, p.y * 16);
            let (ax, ay) = (x0.max(px), y0.max(py));
            let (bx, by) = ((x0 + size).min(px + m.width() * 16), (y0 + size).min(py + m.height() * 16));
            if ax >= bx || ay >= by {
                continue;
            }
            let buf = out.get_or_insert_with(|| vec![0u8; s * s * 4]);
            let img = self.map_image(rom, maps, m, step);
            for y in ay..by {
                let src_row = ((y - py) as usize * img.w + (ax - px) as usize) * 3;
                let dst_row = ((y - y0) as usize * s + (ax - x0) as usize) * 4;
                for i in 0..(bx - ax) as usize {
                    buf[dst_row + i * 4..dst_row + i * 4 + 3].copy_from_slice(&img.px[src_row + i * 3..src_row + i * 3 + 3]);
                    buf[dst_row + i * 4 + 3] = 255;
                }
            }
        }
        out
    }
}
