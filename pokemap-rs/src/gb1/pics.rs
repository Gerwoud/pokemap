//! Red, Blue and Yellow's pictures: Pokémon and trainer pictures (the games' own compression,
//! undone), menu icons, overworld sprites and walking sheets, in the map's colours.
//! A port of backend/gb1/pics.py and sprites.py, and of the bits of Pillow they use (a Lanczos
//! resize with its fixed-point arithmetic), so the pixels are the same as the Python server's.

use super::render::decode_tiles;
use super::rom::Gb1Rom;

pub type Rgba = (usize, usize, Vec<u8>); // width, height, pixels

const RUN: [usize; 16] = [1, 3, 7, 15, 31, 63, 127, 255, 511, 1023, 2047, 4095, 8191, 16383, 32767, 65535];
const CODES: [[u8; 16]; 2] = [
    [0x0, 0x1, 0x3, 0x2, 0x7, 0x6, 0x4, 0x5, 0xF, 0xE, 0xC, 0xD, 0x8, 0x9, 0xB, 0xA],
    [0xF, 0xE, 0xC, 0xD, 0x8, 0x9, 0xB, 0xA, 0x0, 0x1, 0x3, 0x2, 0x7, 0x6, 0x4, 0x5],
];
const OBP0: [usize; 4] = [0, 0, 1, 3];
const MEW: u8 = 0x15;
const FOSSIL_KABUTOPS: u8 = 0xB6;
const TANGELA: u8 = 0x1E;
const MOLTRES: u8 = 0x49;
const BEEDRILL: u8 = 0x72;
const STARMIE: u8 = 0x98;

struct Bits<'a> {
    data: &'a [u8],
    o: usize,
    bit: i32,
}

impl Bits<'_> {
    fn read(&mut self, n: usize) -> Option<usize> {
        let mut v = 0;
        for _ in 0..n {
            if self.bit < 0 {
                self.o += 1;
                self.bit = 7;
            }
            v = (v << 1) | ((*self.data.get(self.o)? >> self.bit) & 1) as usize;
            self.bit -= 1;
        }
        Some(v)
    }
}

fn plane(bits: &mut Bits, w: usize, h: usize) -> Option<Vec<u8>> {
    let size = w * h * 0x20;
    let mut pairs = vec![0u8; size];
    let mut n = 0;
    let mut data_mode = bits.read(1)?;
    while n < size {
        if data_mode != 0 {
            while n < size {
                let g = bits.read(2)?;
                if g == 0 {
                    break;
                }
                pairs[n] = g as u8;
                n += 1;
            }
        } else {
            let mut k = 0;
            while bits.read(1)? != 0 {
                k += 1;
            }
            if k >= RUN.len() {
                return None;
            }
            n = size.min(n + RUN[k] + bits.read(k + 1)?);
        }
        data_mode ^= 1;
    }
    let mut ram = vec![0u8; w * h * 8];
    let mut i = 0;
    for y in 0..w {
        for x in 0..h * 8 {
            ram[i] = pairs[(y * 4) * h * 8 + x] << 6 | pairs[(y * 4 + 1) * h * 8 + x] << 4 | pairs[(y * 4 + 2) * h * 8 + x] << 2 | pairs[(y * 4 + 3) * h * 8 + x];
            i += 1;
        }
    }
    Some(ram)
}

fn undelta(ram: &mut [u8], w: usize, h: usize) {
    for x in 0..h * 8 {
        let mut bit = 0usize;
        for y in 0..w {
            let i = y * h * 8 + x;
            let hi = CODES[bit][(ram[i] >> 4) as usize];
            bit = (hi & 1) as usize;
            let lo = CODES[bit][(ram[i] & 0xF) as usize];
            bit = (lo & 1) as usize;
            ram[i] = hi << 4 | lo;
        }
    }
}

/// The picture at file offset o: (pixels 0-3, (h*8) rows of (w*8), w and h in tiles).
pub fn uncompress(data: &[u8], o: usize) -> Option<(Vec<u8>, usize, usize)> {
    let mut bits = Bits { data, o, bit: 7 };
    let (w, h) = (bits.read(4)?, bits.read(4)?);
    let order = bits.read(1)?;
    let first = plane(&mut bits, w, h)?;
    let mut mode = bits.read(1)?;
    if mode != 0 {
        mode += bits.read(1)?;
    }
    let second = plane(&mut bits, w, h)?;
    let mut rams = if order == 0 { [first, second] } else { [second, first] };
    undelta(&mut rams[order], w, h);
    if mode != 1 {
        undelta(&mut rams[order ^ 1], w, h);
    }
    if mode != 0 {
        let a = rams[order].clone();
        for (b, x) in rams[order ^ 1].iter_mut().zip(a) {
            *b ^= x;
        }
    }
    // each plane is the picture's columns of 8-pixel-wide strips, top to bottom
    let (pw, ph) = (w * 8, h * 8);
    let mut px = vec![0u8; pw * ph];
    for col in 0..w {
        for row in 0..ph {
            let (lo, hi) = (rams[0][col * ph + row], rams[1][col * ph + row]);
            for bit in 0..8 {
                px[row * pw + col * 8 + bit] = ((lo >> (7 - bit)) & 1) | (((hi >> (7 - bit)) & 1) << 1);
            }
        }
    }
    Some((px, w, h))
}

/// The picture as the game shows it: in a 7×7-tile box, at the bottom and centred.
fn in_box(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let size = 7;
    let mut out = vec![0u8; 56 * 56];
    let (top, left) = ((size as i64 - h as i64) * 8, ((size as i64 + 1 - w as i64) / 2) * 8);
    // out[top:top + h*8, left:left + w*8] = px[:(size - top/8)*8, :(size - left/8)*8], with numpy's
    // clipping of slices that run off either array
    let rows = (h * 8) as i64;
    let cols = (w * 8) as i64;
    let take_r = ((size as i64 - top.div_euclid(8)) * 8).min(rows).max(0);
    let take_c = ((size as i64 - left.div_euclid(8)) * 8).min(cols).max(0);
    for r in 0..take_r {
        let oy = top + r;
        if !(0..56).contains(&oy) {
            continue;
        }
        for c in 0..take_c {
            let ox = left + c;
            if (0..56).contains(&ox) {
                out[oy as usize * 56 + ox as usize] = px[r as usize * w * 8 + c as usize];
            }
        }
    }
    out
}

/// The blank pixels joined to the picture's edge (common/images.py: outside).
pub fn outside(blank: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut seen = vec![false; w * h];
    for x in 0..w {
        seen[x] = blank[x];
        seen[(h - 1) * w + x] = blank[(h - 1) * w + x];
    }
    for y in 0..h {
        seen[y * w] = blank[y * w];
        seen[y * w + w - 1] = blank[y * w + w - 1];
    }
    loop {
        let mut grow = seen.clone();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let n = (y > 0 && seen[i - w]) || (y + 1 < h && seen[i + w]) || (x > 0 && seen[i - 1]) || (x + 1 < w && seen[i + 1]);
                grow[i] = (seen[i] || n) && blank[i];
            }
        }
        if grow == seen {
            return seen;
        }
        seen = grow;
    }
}

fn rgb555(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c & 31) as u8, ((c >> 5) & 31) as u8, ((c >> 10) & 31) as u8);
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// Palette pal's four colours (Game Boy Color ones in Yellow, Super Game Boy ones else).
pub fn colours(rom: &Gb1Rom, pal: u8) -> [[u8; 3]; 4] {
    let table = if rom.has("CGBBasePalettes") { "CGBBasePalettes" } else { "SuperPalettes" };
    let o = rom.at(table) + 8 * pal as usize;
    [0, 1, 2, 3].map(|k| rgb555(rom.u16(o + 2 * k)))
}

fn pic(rom: &Gb1Rom, o: usize, pal: u8) -> Option<Rgba> {
    let (raw, w, h) = uncompress(&rom.data, o)?;
    let px = in_box(&raw, w, h);
    let cols = colours(rom, pal);
    let blank: Vec<bool> = px.iter().map(|&p| p == 0).collect();
    let clear = outside(&blank, 56, 56);
    let mut out = vec![0u8; 56 * 56 * 4];
    for i in 0..56 * 56 {
        out[i * 4..i * 4 + 3].copy_from_slice(&cols[px[i] as usize]);
        out[i * 4 + 3] = if clear[i] { 0 } else { 255 };
    }
    Some((56, 56, out))
}

/// A Pokémon's front picture, 56×56, in its colours (MonsterPalettes).
pub fn mon_pic(rom: &Gb1Rom, internal: Option<u8>, species: u8) -> Option<Rgba> {
    let internal = internal?;
    let d = &rom.data;
    let mew_apart = rom.has("MewBaseStats");
    let base = if species == 151 && mew_apart { rom.at("MewBaseStats") } else { rom.at("BaseStats") + 28 * (species as usize - 1) };
    if d[base] != species {
        return None;
    }
    let bank = if internal == MEW && mew_apart { 1 } else if internal == FOSSIL_KABUTOPS { 0x0B } else if internal <= TANGELA { 0x09 }
        else if internal <= MOLTRES { 0x0A } else if internal <= BEEDRILL + 1 { 0x0B } else if internal <= STARMIE { 0x0C } else { 0x0D };
    pic(rom, rom.ptr(bank, base + 11), d[rom.at("MonsterPalettes") + species as usize])
}

/// A trainer class's picture, in the colours trainers get in battle.
pub fn trainer_pic(rom: &Gb1Rom, cls: i64, classes: usize) -> Option<Rgba> {
    if !(1..=classes as i64).contains(&cls) {
        return None;
    }
    let o = rom.ptr(rom.bank("TrainerPics"), rom.at("TrainerPicAndMoneyPointers") + 5 * (cls as usize - 1));
    pic(rom, o, rom.data[rom.at("MonsterPalettes")])
}

// ----- Pillow's resize (Resample.c), for the menu icons -----
const PRECISION_BITS: u32 = 32 - 8 - 2;

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let x = x * std::f64::consts::PI;
    x.sin() / x
}

fn lanczos(x: f64) -> f64 {
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

/// Per output pixel: first input pixel, count, and fixed-point weights.
fn coeffs(in_size: usize, out_size: usize) -> (Vec<(usize, usize)>, Vec<Vec<i32>>) {
    let (in0, in1) = (0.0f32 as f64, in_size as f32 as f64);
    let scale = (in1 - in0) / out_size as f64;
    let filterscale = scale.max(1.0);
    let support = 3.0 * filterscale;
    let mut bounds = Vec::new();
    let mut kk = Vec::new();
    for xx in 0..out_size {
        let center = in0 + (xx as f64 + 0.5) * scale;
        let ss = 1.0 / filterscale;
        let xmin = ((center - support + 0.5) as i64).max(0) as usize;
        let xmax = ((center + support + 0.5) as i64).min(in_size as i64) as usize - xmin;
        let mut k: Vec<f64> = (0..xmax).map(|x| lanczos((x as f64 + xmin as f64 - center + 0.5) * ss)).collect();
        let ww: f64 = k.iter().sum();
        if ww != 0.0 {
            for v in k.iter_mut() {
                *v /= ww;
            }
        }
        let fixed = k.iter().map(|&v| if v < 0.0 { (-0.5 + v * (1u32 << PRECISION_BITS) as f64) as i32 } else { (0.5 + v * (1u32 << PRECISION_BITS) as f64) as i32 }).collect();
        bounds.push((xmin, xmax));
        kk.push(fixed);
    }
    (bounds, kk)
}

fn clip8(v: i64) -> u8 {
    (v >> PRECISION_BITS).clamp(0, 255) as u8
}

fn premultiply(c: u32, a: u32) -> u8 {
    let t = c * a + 128;
    (((t >> 8) + t) >> 8) as u8
}

/// `Image.fromarray(rgba).resize((w2, h2), Image.LANCZOS)`: premultiplied, horizontal pass then
/// vertical, back to straight alpha.
fn resize_lanczos(src: &Rgba, w2: usize, h2: usize) -> Rgba {
    let (w, h, px) = src;
    let pre: Vec<u8> = px.chunks_exact(4).flat_map(|p| [premultiply(p[0] as u32, p[3] as u32), premultiply(p[1] as u32, p[3] as u32), premultiply(p[2] as u32, p[3] as u32), p[3]]).collect();
    let (hb, hk) = coeffs(*w, w2);
    let (mut vb, vk) = coeffs(*h, h2);
    let (first, last) = (vb[0].0, vb[h2 - 1].0 + vb[h2 - 1].1);
    // horizontal (only if the width changes), over the rows the vertical pass uses
    let (tw, th, tmp) = if w2 != *w {
        for b in vb.iter_mut() {
            b.0 -= first;
        }
        let th = last - first;
        let mut tmp = vec![0u8; w2 * th * 4];
        for y in 0..th {
            for (xx, &(xmin, xmax)) in hb.iter().enumerate() {
                for c in 0..4 {
                    let mut ss: i64 = 1 << (PRECISION_BITS - 1);
                    for x in 0..xmax {
                        ss += pre[((y + first) * w + x + xmin) * 4 + c] as i64 * hk[xx][x] as i64;
                    }
                    tmp[(y * w2 + xx) * 4 + c] = clip8(ss);
                }
            }
        }
        (w2, th, tmp)
    } else {
        (*w, *h, pre)
    };
    let out = if h2 != *h || th != h2 {
        let mut out = vec![0u8; tw * h2 * 4];
        for (yy, &(ymin, ymax)) in vb.iter().enumerate() {
            for x in 0..tw {
                for c in 0..4 {
                    let mut ss: i64 = 1 << (PRECISION_BITS - 1);
                    for y in 0..ymax {
                        ss += tmp[((y + ymin) * tw + x) * 4 + c] as i64 * vk[yy][y] as i64;
                    }
                    out[(yy * tw + x) * 4 + c] = clip8(ss);
                }
            }
        }
        out
    } else {
        tmp
    };
    // RGBa -> RGBA
    let straight = out.chunks_exact(4).flat_map(|p| {
        let a = p[3] as u32;
        if a == 0 || a == 255 { [p[0], p[1], p[2], p[3]] } else { [((255 * p[0] as u32) / a).min(255) as u8, ((255 * p[1] as u32) / a).min(255) as u8, ((255 * p[2] as u32) / a).min(255) as u8, p[3]] }
    }).collect();
    (tw, h2, straight)
}

/// Python's round(): ties to even.
fn py_round(x: f64) -> i64 {
    super::dex::py_round(x)
}

/// The front picture cut to the Pokémon and fitted in 16×16 (one frame) or 32×32; two frames are
/// the GBA sheet layout, 32×64, the second a step up.
pub fn icon(pic: &Rgba, frames: usize) -> Rgba {
    let (w, _h, px) = pic;
    let opaque: Vec<(usize, usize)> = (0..px.len() / 4).filter(|i| px[i * 4 + 3] != 0).map(|i| (i % w, i / w)).collect();
    let (x0, x1) = (opaque.iter().map(|p| p.0).min().unwrap(), opaque.iter().map(|p| p.0).max().unwrap());
    let (y0, y1) = (opaque.iter().map(|p| p.1).min().unwrap(), opaque.iter().map(|p| p.1).max().unwrap());
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut crop = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        crop[y * cw * 4..(y + 1) * cw * 4].copy_from_slice(&px[((y0 + y) * w + x0) * 4..((y0 + y) * w + x1 + 1) * 4]);
    }
    let size = if frames == 2 { 32 } else { 16 };
    let k = (size as f64 - 2.0) / cw.max(ch) as f64;
    let (nw, nh) = (py_round(cw as f64 * k).max(1) as usize, py_round(ch as f64 * k).max(1) as usize);
    let (aw, ah, mut a) = resize_lanczos(&(cw, ch, crop), nw, nh);
    for p in a.chunks_exact_mut(4) {
        p[3] = if p[3] >= 128 { 255 } else { 0 };
    }
    let mut out = vec![0u8; size * size * 4];
    let (oy, ox) = (size - 1 - ah, (size - aw) / 2);
    for y in 0..ah {
        out[((oy + y) * size + ox) * 4..((oy + y) * size + ox + aw) * 4].copy_from_slice(&a[y * aw * 4..(y + 1) * aw * 4]);
    }
    if frames == 1 {
        return (size, size, out);
    }
    let mut sheet = out.clone();
    let mut hop = vec![0u8; size * size * 4];
    hop[..(size - 1) * size * 4].copy_from_slice(&out[size * 4..]);
    sheet.extend(hop);
    (size, size * 2, sheet)
}

// ----- overworld sprites -----
/// (bank, address, size in bytes) of an overworld sprite (SpriteSheetPointerTable).
pub fn sprite_entry(rom: &Gb1Rom, sprite: i64) -> Option<(u8, u16, u8)> {
    let d = &rom.data;
    let o = rom.at("SpriteSheetPointerTable") as i64 + 4 * (sprite - 1);
    if sprite < 1 || o < 0 {
        return None;
    }
    let o = o as usize;
    if !(d[o + 2] == 0x40 || d[o + 2] == 0xC0) || !(1 <= d[o + 3] as usize && (d[o + 3] as usize) < d.len() / 0x4000) {
        return None;
    }
    Some((d[o + 3], rom.u16(o), d[o + 2]))
}

pub struct Sprites {
    starts: Vec<(u8, u16)>,
}

impl Sprites {
    pub fn new(rom: &Gb1Rom) -> Self {
        Sprites { starts: (1..0x60).filter_map(|s| sprite_entry(rom, s).map(|e| (e.0, e.1))).collect() }
    }

    /// Standing down, up, left; then walking down, up, left where the sprite has them (16×16 each).
    fn frames(&self, rom: &Gb1Rom, sprite: i64) -> Option<Vec<Vec<u8>>> {
        let (bank, addr, size) = sprite_entry(rom, sprite)?;
        let o = Gb1Rom::offset(bank, addr);
        let walking = size == 0xC0 && !self.starts.iter().any(|&(b, a)| b == bank && a as u32 == addr as u32 + 0xC0);
        let n = size as usize * if walking { 2 } else { 1 };
        let tiles = decode_tiles(&rom.data[o..(o + n).min(rom.data.len())]);
        let frames: Vec<Vec<u8>> = (0..tiles.len() / 4).map(|f| {
            let mut img = vec![0u8; 256];
            for i in 0..4 {
                for r in 0..8 {
                    for c in 0..8 {
                        img[((i / 2) * 8 + r) * 16 + (i % 2) * 8 + c] = tiles[f * 4 + i][r * 8 + c];
                    }
                }
            }
            img
        }).collect();
        (!frames.is_empty()).then_some(frames)
    }

    fn palette(rom: &Gb1Rom, gfx: i64) -> [[u8; 4]; 4] {
        let cols = colours(rom, (gfx >> 8) as u8);
        let mut out = [[0u8; 4]; 4];
        for c in 1..4 {
            out[c] = [cols[OBP0[c]][0], cols[OBP0[c]][1], cols[OBP0[c]][2], 255];
        }
        out
    }

    fn flip(img: &[u8], w: usize) -> Vec<u8> {
        img.chunks_exact(w).flat_map(|row| row.iter().rev().copied().collect::<Vec<_>>()).collect()
    }

    fn colour(rom: &Gb1Rom, gfx: i64, img: &[u8], w: usize, h: usize) -> Rgba {
        let pal = Self::palette(rom, gfx);
        (w, h, img.iter().flat_map(|&c| pal[c as usize]).collect())
    }

    pub fn sprite(&self, rom: &Gb1Rom, gfx: i64, facing: &str) -> Option<Rgba> {
        let frames = self.frames(rom, gfx & 0xFF)?;
        let k = match facing { "up" => 1, "left" | "right" => 2, _ => 0 }.min(frames.len() - 1);
        let mut img = frames[k].clone();
        if facing == "right" && frames.len() > 1 {
            img = Self::flip(&img, 16);
        }
        Some(Self::colour(rom, gfx, &img, 16, 16))
    }

    /// Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step.
    pub fn sheet(&self, rom: &Gb1Rom, gfx: i64) -> Option<Rgba> {
        let frames = self.frames(rom, gfx & 0xFF)?;
        let n = frames.len();
        let f = |i: usize| -> Vec<u8> {
            if i < n { frames[i].clone() } else if i >= 3 { frames[(i - 3).min(n - 1)].clone() } else { frames[i.min(n - 1)].clone() }
        };
        let fl = |v: Vec<u8>| Self::flip(&v, 16);
        let mut rows = vec![vec![f(0), f(3), fl(f(3))], vec![f(1), f(4), fl(f(4))], vec![f(2), f(5), f(2)]];
        rows.push(rows[2].iter().map(|x| fl(x.clone())).collect());
        let mut img = vec![0u8; 48 * 64];
        for (r, row) in rows.iter().enumerate() {
            for (c, frame) in row.iter().enumerate() {
                for y in 0..16 {
                    img[(r * 16 + y) * 48 + c * 16..(r * 16 + y) * 48 + c * 16 + 16].copy_from_slice(&frame[y * 16..y * 16 + 16]);
                }
            }
        }
        Some(Self::colour(rom, gfx, &img, 48, 64))
    }
}
