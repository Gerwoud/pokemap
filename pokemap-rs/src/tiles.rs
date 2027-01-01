//! The tile pyramid: 256-px tiles at zoom -6 to 3 from a game's full-size tiles. Closer zooms are
//! a full-size tile's pixels made bigger; farther ones are four tiles averaged into one, their
//! colours weighted by how opaque they are, with Pillow's integer arithmetic (premultiply,
//! reduce 2×2, unpremultiply) so the pixels are the same as the Python server's.
//! A port of the tile part of backend/web/game.py.

use std::collections::HashMap;

pub const TILE: usize = 256;
pub const MIN_ZOOM: i32 = -6;
pub const MAX_ZOOM: i32 = 3;
/// How many moving tiles (PNGs) a game keeps.
pub const ANIM_TILES: usize = 1024;

pub type Pixels = Vec<u8>; // TILE × TILE × 4

/// Pillow's RGBA -> RGBa (premultiplied): MULDIV255.
fn premultiply(c: u32, a: u32) -> u32 {
    let t = c * a + 128;
    ((t >> 8) + t) >> 8
}

/// Four TILE tiles (None: empty) in a 2×2 square, as one tile half the size.
pub fn reduce(children: [Option<&Pixels>; 4]) -> Option<Pixels> {
    if children.iter().all(|c| c.is_none()) {
        return None;
    }
    let mut out = vec![0u8; TILE * TILE * 4];
    for oy in 0..TILE {
        for ox in 0..TILE {
            // the 2×2 block of the 512×512 canvas these four children make
            let (cx, cy) = (ox * 2, oy * 2);
            let child = (cy / TILE) * 2 + cx / TILE;
            let (lx, ly) = (cx % TILE, cy % TILE);
            let mut sum = [0u32; 4];
            if let Some(px) = children[child] {
                let (up, down) = ((ly * TILE + lx) * 4, ((ly + 1) * TILE + lx) * 4);
                let (up, down) = (&px[up..up + 8], &px[down..down + 8]);
                if up[3] & up[7] & down[3] & down[7] == 255 {
                    // all four opaque, as most are: the plain average
                    let o = (oy * TILE + ox) * 4;
                    for k in 0..3 {
                        out[o + k] = ((up[k] as u32 + up[k + 4] as u32 + down[k] as u32 + down[k + 4] as u32 + 2) >> 2) as u8;
                    }
                    out[o + 3] = 255;
                    continue;
                }
                for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let o = ((ly + dy) * TILE + lx + dx) * 4;
                    let a = px[o + 3] as u32;
                    for k in 0..3 {
                        sum[k] += premultiply(px[o + k] as u32, a);
                    }
                    sum[3] += a;
                }
            }
            let a = (sum[3] + 2) >> 2;
            let o = (oy * TILE + ox) * 4;
            for k in 0..3 {
                let v = (sum[k] + 2) >> 2;
                // Pillow's RGBa -> RGBA: as it is with alpha 0 or 255, else 255·c / alpha, clipped
                out[o + k] = if a == 0 || a == 255 { v as u8 } else { (255 * v / a).min(255) as u8 };
            }
            out[o + 3] = a as u8;
        }
    }
    Some(out)
}

/// A piece of a full-size tile made `f` times bigger: the tile at (x, y) of zoom log2(f).
pub fn enlarge(base: &Pixels, f: usize, x: usize, y: usize) -> Pixels {
    let s = TILE / f;
    let (x0, y0) = ((x % f) * s, (y % f) * s);
    let mut out = vec![0u8; TILE * TILE * 4];
    for oy in 0..TILE {
        for ox in 0..TILE {
            let i = ((y0 + oy / f) * TILE + x0 + ox / f) * 4;
            out[(oy * TILE + ox) * 4..(oy * TILE + ox) * 4 + 4].copy_from_slice(&base[i..i + 4]);
        }
    }
    out
}

/// Whether tile (x, y) of zoom z lies on a world of this size in steps (16 px each).
/// Whether a tile covers any of the world, or of the `top` pixels above its first row.
pub fn on_world(width: i32, height: i32, top: i32, z: i32, x: i64, y: i64) -> bool {
    let span = TILE as f64 * 2f64.powi(-z);
    !(x < 0 || (y + 1) as f64 * span <= -(top as f64) || x as f64 * span >= (width * 16) as f64 || y as f64 * span >= (height * 16) as f64)
}

/// Tiles already built, by (world, z, x, y): their pixels (256 KB each), for the tiles above them.
/// The zoomed-out ones have a store of their own: each took many full-size tiles to build.
#[derive(Default)]
pub struct Pyramid {
    near: HashMap<(String, i32, i64, i64), Option<Pixels>>,
    far: HashMap<(String, i32, i64, i64), Option<Pixels>>,
    /// Pixels above each world's first row that its tiles cover (the DS games' tall things).
    pub top: i32,
}

impl Pyramid {
    /// A pyramid whose tiles also cover `top` pixels above each world's first row.
    pub fn with_top(top: i32) -> Self {
        Pyramid { top, ..Pyramid::default() }
    }

    /// The tile's pixels, built with `native(x, y)` for the full-size tiles under it.
    pub fn tile(&mut self, world: &str, width: i32, height: i32, z: i32, x: i64, y: i64, native: &mut dyn FnMut(i64, i64) -> Option<Pixels>) -> Option<Pixels> {
        let key = (world.to_string(), z, x, y);
        if let Some(p) = if z < 0 { &self.far } else { &self.near }.get(&key) {
            return p.clone();
        }
        let out = if !on_world(width, height, self.top, z, x, y) {
            None
        } else if z == 0 {
            native(x, y)
        } else if z > 0 {
            let f = 1i64 << z;
            self.tile(world, width, height, 0, x.div_euclid(f), y.div_euclid(f), native).map(|b| enlarge(&b, f as usize, x.rem_euclid(f) as usize, y.rem_euclid(f) as usize))
        } else {
            let kids: Vec<Option<Pixels>> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|&(dx, dy)| self.tile(world, width, height, z + 1, x * 2 + dx, y * 2 + dy, native)).collect();
            reduce([kids[0].as_ref(), kids[1].as_ref(), kids[2].as_ref(), kids[3].as_ref()])
        };
        if z <= 0 {
            // at most about 350 MB together; a closer zoom is quickly cut from its full-size tile
            let (store, most) = if z < 0 { (&mut self.far, 1024) } else { (&mut self.near, 384) };
            if store.len() >= most {
                store.clear();
            }
            store.insert(key, out.clone());
        }
        out
    }
}
