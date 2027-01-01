//! The battle screen's and the summary screen's own graphics: backgrounds, health boxes, HP bars,
//! the text box, fonts, back sprites, summary pages and type icons, found by their shape. A port
//! of backend/gba/data/battle_art.py and summary_art.py.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::{json, Map, Value};

use super::dex::Dex;
use super::rom::{decode_text, find, lz77, Rom, ROM_BASE};
use super::sprites::{bgr555, decode_sprite};
use super::trainers::Trainers;

type Img = (usize, usize, Vec<u8>);

const TAG_BOX_ME: u16 = 0xD6FF;
const TAG_PAIR_ME: u16 = 0xD700;
const RS_NORMAL: usize = 1; // stand in for a letter's size in Ruby and Sapphire's own format
const RS_SMALL: usize = 2;
const TAG_BOX_FOE: u16 = 0xD701;
const TAG_BAR: u16 = 0xD704;
const BG_ENTRY: usize = 20;
const PIC_ENTRIES: usize = 440;
const STATUS_COLORS: [[u32; 3]; 5] = [[24, 12, 24], [23, 23, 3], [20, 20, 17], [17, 22, 28], [28, 14, 10]];
const LETTERS: std::ops::Range<usize> = 0xBB..0xEF;

/// 4bpp tiles as colour numbers, 64 per tile.
fn tiles4(raw: &[u8]) -> Vec<[u8; 64]> {
    raw[..raw.len() / 32 * 32].chunks(32).map(|t| {
        let mut out = [0u8; 64];
        for (i, &b) in t.iter().enumerate() {
            out[i * 2] = b & 15;
            out[i * 2 + 1] = b >> 4;
        }
        out
    }).collect()
}

/// 2bpp font tiles: each row a halfword, the leftmost pixel in the top bits.
fn tiles2(raw: &[u8]) -> Vec<[u8; 64]> {
    raw.chunks(16).filter(|c| c.len() == 16).map(|t| {
        let mut out = [0u8; 64];
        for r in 0..8 {
            let row = u16::from_le_bytes([t[r * 2], t[r * 2 + 1]]);
            for (c, s) in (0..8).zip((0..=14).rev().step_by(2)) {
                out[r * 8 + c] = (row >> s & 3) as u8;
            }
        }
        out
    }).collect()
}

/// Draw a tilemap's tiles (flips, palette banks); returns colour indexes and whether it's ink.
fn tilemap_pixels(entries: &[u16], cols: usize, rows: usize, tiles: &[[u8; 64]], keep_missing: bool, bank: &dyn Fn(u16, u8) -> usize) -> Vec<(usize, u8)> {
    let (w, h) = (cols * 8, rows * 8);
    let mut out = vec![(0usize, 0u8); w * h];
    for (k, &e) in entries.iter().enumerate().take(cols * rows) {
        let t = (e & 1023) as usize;
        let tile = if t < tiles.len() { Some(&tiles[t]) } else if keep_missing { None } else { tiles.last() };
        for y in 0..8 {
            for x in 0..8 {
                let sx = if e & 0x400 != 0 { 7 - x } else { x };
                let sy = if e & 0x800 != 0 { 7 - y } else { y };
                let c = tile.map(|t| t[sy * 8 + sx]).unwrap_or(0);
                out[((k / cols) * 8 + y) * w + (k % cols) * 8 + x] = (bank(e, c), c);
            }
        }
    }
    out
}

fn crop_rgba(px: &[[u8; 4]], w: usize, x0: usize, y0: usize, cw: usize, ch: usize) -> Img {
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in y0..y0 + ch {
        for x in x0..x0 + cw {
            out.extend_from_slice(&px[y * w + x]);
        }
    }
    (cw, ch, out)
}

fn lz_size(d: &[u8], o: usize) -> Option<usize> {
    (o + 4 < d.len() && d[o] == 0x10).then(|| d[o + 1] as usize | (d[o + 2] as usize) << 8 | (d[o + 3] as usize) << 16).filter(|&s| s != 0)
}

pub struct BattleArt {
    backgrounds: usize,
    count: usize,
    box_me: usize,
    box_foe: usize,
    pair_me: usize, // the lower boxes of double battles
    pair_foe: usize,
    box_pal: usize,
    bar_pal: usize,
    textbox: [usize; 3],
    fonts: Vec<(String, usize, usize, Vec<u8>)>, // name, at, size (or RS_NORMAL/RS_SMALL), widths
    small_map: usize, // Ruby and Sapphire: which tiles each letter of the small font uses
    backs: usize,
}

impl BattleArt {
    pub fn new(rom: &Rom, dex: &Dex) -> Option<Self> {
        let (backgrounds, count) = Self::find_backgrounds(rom)?;
        let tagged = |a: u16, b: u16| -> Option<usize> {
            let want = [a.to_le_bytes(), b.to_le_bytes()].concat();
            let mut at = 0;
            while let Some(p) = find(&rom.data, &want, at + 1) {
                at = p;
                if p % 4 == 0 && p >= 4 && rom.is_ptr(rom.u32(p - 4)) {
                    return Some((rom.u32(p - 4) - ROM_BASE) as usize);
                }
            }
            None
        };
        let (fonts, small_map) = match Self::rs_fonts(rom) { Some(f) => f, None => (Self::find_fonts(rom)?, 0) };
        Some(BattleArt {
            backgrounds, count,
            box_me: tagged(0x1000, TAG_BOX_ME)?, box_foe: tagged(0x1000, TAG_BOX_FOE)?,
            pair_me: tagged(0x800, TAG_PAIR_ME)?, pair_foe: tagged(0x800, TAG_BOX_FOE)?,
            box_pal: tagged(TAG_BOX_ME, 0)?, bar_pal: tagged(TAG_BAR, 0)?,
            textbox: Self::find_textbox(rom)?, fonts, small_map, backs: Self::find_backs(rom, dex.pics?)?,
        })
    }

    /// Unpacked size if a word points at compressed data.
    fn lz(rom: &Rom, ptr: u32) -> Option<usize> {
        let o = (ptr as i64) - ROM_BASE as i64;
        if o % 4 != 0 || o < 0 || o as usize >= rom.size() - 4 || rom.data[o as usize] != 0x10 {
            return None;
        }
        let o = o as usize;
        Some(rom.data[o + 1] as usize | (rom.data[o + 2] as usize) << 8 | (rom.data[o + 3] as usize) << 16)
    }

    fn find_backgrounds(rom: &Rom) -> Option<(usize, usize)> {
        let nw = rom.size() / 4;
        let ok = |i: usize| -> bool {
            if i + 5 > nw {
                return false;
            }
            let s: Vec<usize> = (0..5).map(|k| Self::lz(rom, rom.word(i + k)).unwrap_or(0)).collect();
            s[0] != 0 && s[1] == 0x1000 && s[2] != 0 && s[3] != 0 && s[4] == 0x60
        };
        for i in 0..nw.saturating_sub(4) {
            if !(0..5).all(|k| rom.is_ptr(rom.word(i + k))) || !ok(i) {
                continue;
            }
            let mut n = 1;
            while ok(i + n * 5) {
                n += 1;
            }
            if n >= 10 {
                return Some((i * 4, n));
            }
        }
        None
    }

    fn find_textbox(rom: &Rom) -> Option<[usize; 3]> {
        let nw = rom.size() / 4;
        (2..nw).find(|&i| rom.is_ptr(rom.word(i)) && Self::lz(rom, rom.word(i)) == Some(0x40) && Self::lz(rom, rom.word(i - 1)) == Some(0x1000) && Self::lz(rom, rom.word(i - 2)) == Some(0x2000))
            .map(|i| [rom.word(i - 2) as usize - ROM_BASE as usize, rom.word(i - 1) as usize - ROM_BASE as usize, rom.word(i) as usize - ROM_BASE as usize])
            .or_else(|| Self::rs_textbox(rom))
    }

    /// Ruby and Sapphire don't pack the tilemap. In the ROM: tiles, palette, tilemap, right behind each other.
    fn rs_textbox(rom: &Rom) -> Option<[usize; 3]> {
        let at: BTreeSet<u32> = (0..rom.size() / 4).map(|i| rom.word(i)).filter(|&w| rom.is_ptr(w) && w % 4 == 0).collect();
        let at: Vec<u32> = at.into_iter().collect();
        for (k, &tiles) in at.iter().enumerate() {
            if Self::lz(rom, tiles) != Some(0x2000) {
                continue;
            }
            for j in k + 1..at.len().saturating_sub(1) {
                let (pal, map) = (at[j], at[j + 1]);
                if pal - tiles > 0x1000 {
                    break;
                }
                if Self::lz(rom, pal) != Some(0x40) || map - pal > 0x48 {
                    continue;
                }
                let m = (map - ROM_BASE) as usize;
                let Some(raw) = rom.data.get(m..m + 0x1000) else { continue };
                let used: HashSet<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) & 1023).collect();
                if used.iter().all(|&t| t < 0x2000 / 32) && used.len() > 8 {
                    return Some([(tiles - ROM_BASE) as usize, m, (pal - ROM_BASE) as usize]);
                }
            }
        }
        None
    }

    /// Ruby and Sapphire's text engine: a table of 14 fonts {u32 type, pointer, u16 size, u16 lower half},
    /// recognised by its types and sizes. Behind the braille font come the tables to look letters up in.
    fn rs_fonts(rom: &Rom) -> Option<(Vec<(String, usize, usize, Vec<u8>)>, usize)> {
        const FONTS: [(u32, u32); 14] = [(0, 16), (1, 8), (2, 8), (4, 64), (1, 32), (2, 32), (3, 8), (0, 16), (1, 8), (2, 8), (0, 64), (1, 32), (2, 32), (3, 8)];
        let d = &rom.data;
        let i = (0..(rom.size() / 4).saturating_sub(FONTS.len() * 3)).find(|&i| FONTS.iter().enumerate().all(|(k, f)| rom.word(i + k * 3) == f.0 && rom.word(i + k * 3 + 2) & 0xFFFF == f.1))?;
        let font = |k: usize| rom.ptr((i + k * 3 + 1) * 4);
        let (braille, normal, small) = (font(6)?, font(10)?, font(11)?);
        let map = braille + 0x700;
        let (small_widths, widths) = (map + 0x3CA, map + 0x5A4);
        let wide = |x: u8| x.min(8);
        let w: Vec<u8> = (0..256).map(|g| if g < 254 { wide(d[widths + g]) } else { 0 }).collect();
        let sw: Vec<u8> = (0..256).map(|g| wide(d[small_widths + if g < 247 { d[map + g * 2 + 1] as usize } else { 0 }])).collect();
        Some((vec![("font".into(), normal, RS_NORMAL, w), ("smallfont".into(), small, RS_SMALL, sw)], map))
    }

    /// One letter as 16x16 of 0 nothing, 1 ink, 2 shadow.
    fn letter_of(&self, d: &[u8], at: usize, size: usize, g: usize) -> [u8; 256] {
        // Ruby and Sapphire: two tiles on top of each other, with 15 for ink and 14 for its shadow
        let tiles = match size {
            RS_NORMAL if g < 254 => [at + g * 64, at + g * 64 + 32],
            RS_SMALL if g < 247 => [0, 1].map(|k| at + d[self.small_map + g * 2 + k] as usize * 32),
            RS_NORMAL | RS_SMALL => return [0; 256],
            _ => return Self::letter(d, at, size, g),
        };
        // The small letters stand on the floor of their cell; in the other games they're 4 px higher.
        let up = if size == RS_SMALL { 12 } else { 0 };
        let mut out = [0u8; 256];
        for (k, o) in tiles.into_iter().enumerate() {
            for (n, v) in tiles4(&d[o..o + 32])[0].iter().enumerate() {
                out[(k * 8 + n / 8 + up) % 16 * 16 + n % 8] = match v { 15 => 1, 14 => 2, _ => 0 };
            }
        }
        out
    }

    fn letter(d: &[u8], at: usize, size: usize, g: usize) -> [u8; 256] {
        let t = tiles2(&d[at + g * size..at + (g + 1) * size]);
        let mut out = [0u8; 256];
        for y in 0..16 {
            for x in 0..16 {
                let v = if size == 0x20 {
                    if x < 8 { t[y / 8][(y % 8) * 8 + x] } else { 0 }
                } else {
                    t[(y / 8) * 2 + x / 8][(y % 8) * 8 + x % 8]
                };
                out[y * 16 + x] = v;
            }
        }
        out
    }

    fn find_fonts(rom: &Rom) -> Option<Vec<(String, usize, usize, Vec<u8>)>> {
        let d = &rom.data;
        let nw = rom.size() / 4;
        let targets: BTreeSet<usize> = (0..nw).map(|i| rom.word(i)).filter(|&w| rom.is_ptr(w) && w % 4 == 0).map(|w| (w - ROM_BASE) as usize).collect();
        let mut found: Vec<(usize, usize, Vec<u8>, usize, usize)> = Vec::new(); // at, size, widths, tall, wide
        for size in [0x20usize, 0x40] {
            for &o in &targets {
                if o + 512 * size + 512 >= d.len() {
                    continue;
                }
                if !d[o..o + size].iter().all(|&b| (b ^ (b >> 1)) & 0x55 == 0) {
                    continue;
                }
                if !LETTERS.clone().all(|g| (3..=8).contains(&d[o + 512 * size + g])) {
                    continue;
                }
                let shapes: HashSet<&[u8]> = LETTERS.clone().map(|g| &d[o + g * size..o + (g + 1) * size]).collect();
                if shapes.len() < 50 {
                    continue;
                }
                let w = d[o + 512 * size..o + 512 * size + 256].to_vec();
                let a = Self::letter(d, o, size, LETTERS.start);
                let tall = (0..16).filter(|&y| (0..16).any(|x| a[y * 16 + x] == 1)).count();
                let wide: usize = LETTERS.clone().map(|g| w[g] as usize).sum();
                found.push((o, size, w, tall, wide));
            }
        }
        let big: Vec<&(usize, usize, Vec<u8>, usize, usize)> = found.iter().filter(|f| f.1 == 0x40).collect();
        let normal = big.iter().copied().fold(None::<&(usize, usize, Vec<u8>, usize, usize)>, |b, f| if b.is_none_or(|b| (f.3, f.4) > (b.3, b.4)) { Some(f) } else { b })?;
        let small = found.iter().fold(None::<&(usize, usize, Vec<u8>, usize, usize)>, |b, f| if b.is_none_or(|b| (f.1, f.4) < (b.1, b.4)) { Some(f) } else { b })?;
        Some(vec![("font".into(), normal.0, normal.1, normal.2.clone()), ("smallfont".into(), small.0, small.1, small.2.clone())])
    }

    fn find_backs(rom: &Rom, pics: usize) -> Option<usize> {
        let first = pics / 4;
        let nw = rom.size() / 4;
        (first + PIC_ENTRIES * 2..first + PIC_ENTRIES * 2 + 0x2000).find(|&i| {
            i + PIC_ENTRIES * 2 + 2 < nw && rom.word(i + 1) == 0x800 && rom.word(i + 3) == 0x10800 && Self::lz(rom, rom.word(i)).is_some_and(|s| s != 0)
                && (0..PIC_ENTRIES).all(|k| rom.word(i + k * 2 + 1) == 0x800 + ((k as u32) << 16))
        }).map(|i| i * 4)
    }

    /// The left 256×256 of a background, RGB as RGBA.
    fn tilemap(tilemap: &[u8], tiles: &[[u8; 64]], pal: &[[u8; 3]], first_pal: i32) -> Vec<[u8; 4]> {
        let e: Vec<u16> = tilemap[..tilemap.len().min(0x800)].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let px = tilemap_pixels(&e, 32, 32, tiles, true, &|e, c| {
            let bank = ((e >> 12) as i32 - first_pal).max(0) as usize * 16;
            if c == 0 { 0 } else { (c as usize + bank).min(pal.len() - 1) }
        });
        px.iter().map(|&(i, _)| { let p = pal[i]; [p[0], p[1], p[2], 255] }).collect()
    }

    fn unpack(rom: &Rom, o: Option<usize>) -> Option<Vec<u8>> {
        lz77(&rom.data, o?)
    }

    pub fn background(&self, rom: &Rom, n: usize) -> Option<Img> {
        if n >= self.count {
            return None;
        }
        let part = |k: usize| Self::unpack(rom, rom.ptr(self.backgrounds + n * BG_ENTRY + k * 4));
        let (tiles, map, pal) = (part(0)?, part(1)?, part(4)?);
        let px = Self::tilemap(&map, &tiles4(&tiles), &bgr555(&pal), 2);
        Some(crop_rgba(&px, 256, 0, 0, 240, 112))
    }

    pub fn health_box(&self, rom: &Rom, mine: bool, pair: bool) -> Option<Img> {
        let h = if mine && !pair { 64 } else { 32 };
        let at = match (mine, pair) { (true, false) => self.box_me, (false, false) => self.box_foe, (true, true) => self.pair_me, (false, true) => self.pair_foe };
        let raw = lz77(&rom.data, at)?;
        let pal = bgr555(&rom.data[self.box_pal..self.box_pal + 32]);
        let half = 64 * h / 2;
        let a = decode_sprite(raw.get(..half)?, &pal, 64, h)?;
        let b = decode_sprite(raw.get(half..2 * half)?, &pal, 64, h)?;
        let mut out = Vec::with_capacity(128 * h * 4);
        for y in 0..h {
            out.extend_from_slice(&a[y * 256..(y + 1) * 256]);
            out.extend_from_slice(&b[y * 256..(y + 1) * 256]);
        }
        Some((128, h, out))
    }

    pub fn text_box(&self, rom: &Rom) -> Option<Img> {
        let [t, m, p] = self.textbox;
        let map = if rom.data[m] == 0x10 { lz77(&rom.data, m)? } else { rom.data.get(m..m + 0x1000)?.to_vec() };
        let (tiles, pal) = (lz77(&rom.data, t)?, lz77(&rom.data, p)?);
        let px = Self::tilemap(&map, &tiles4(&tiles), &bgr555(&pal), 0);
        Some(crop_rgba(&px, 256, 0, 112, 240, 48))
    }

    /// Rows of 8 px: the HP label, the bar's 9 pieces in green, yellow and red, the 5 status labels.
    pub fn bars(&self, rom: &Rom) -> Img {
        let start = self.bar_pal + 32;
        let tiles = tiles4(&rom.data[start..start + 72 * 32]);
        let pal = bgr555(&rom.data[self.bar_pal..self.bar_pal + 32]);
        let mut out = vec![0u8; 72 * 72 * 4];
        let mut put = |row: usize, first: usize, n: usize, colors: &[[u8; 3]]| {
            for k in 0..n {
                for y in 0..8 {
                    for x in 0..8 {
                        let c = tiles[first + k][y * 8 + x] as usize;
                        let o = ((row * 8 + y) * 72 + k * 8 + x) * 4;
                        out[o..o + 3].copy_from_slice(&colors[c]);
                        out[o + 3] = if c == 0 { 0 } else { 255 };
                    }
                }
            }
        };
        put(0, 1, 2, &pal);
        for (row, first) in [(1, 3), (2, 47), (3, 56)] {
            put(row, first, 9, &pal);
        }
        for (k, rgb) in STATUS_COLORS.iter().enumerate() {
            let first = 21 + k * 3;
            let mut colors = pal.clone();
            let mut counts = [0usize; 16];
            for &c in tiles[first + 1].iter() {
                counts[c as usize] += 1;
            }
            let most = (1..16).fold(1, |b, i| if counts[i] > counts[b] { i } else { b });
            colors[most] = [(rgb[0] * 255 / 31) as u8, (rgb[1] * 255 / 31) as u8, (rgb[2] * 255 / 31) as u8];
            put(4 + k, first, 3, &colors);
        }
        (72, 72, out)
    }

    /// 256 letters in cells of 16×16, 16 to a row.
    pub fn font(&self, rom: &Rom, name: &str) -> Option<Img> {
        let (ink, shadow): ([u8; 3], [u8; 3]) = match name {
            "font" => ([248, 248, 248], [104, 112, 128]),
            "smallfont" => ([64, 64, 64], [216, 208, 176]),
            _ => ([80, 80, 88], [216, 216, 208]),
        };
        let f = self.fonts.iter().find(|f| f.0 == if name == "darkfont" { "font" } else { name })?;
        let mut out = vec![0u8; 256 * 256 * 4];
        for g in 0..256 {
            let cell = self.letter_of(&rom.data, f.1, f.2, g);
            for y in 0..16 {
                for x in 0..16 {
                    let o = (((g / 16) * 16 + y) * 256 + (g % 16) * 16 + x) * 4;
                    match cell[y * 16 + x] {
                        1 => out[o..o + 4].copy_from_slice(&[ink[0], ink[1], ink[2], 255]),
                        2 => out[o..o + 4].copy_from_slice(&[shadow[0], shadow[1], shadow[2], 255]),
                        _ => {}
                    }
                }
            }
        }
        Some((256, 256, out))
    }

    pub fn back(&self, rom: &Rom, dex: &Dex, sp: i64) -> Option<Img> {
        if !dex.valid(rom, sp) {
            return None;
        }
        let raw = lz77(&rom.data, rom.ptr(self.backs + sp as usize * 8)?)?;
        let pal = bgr555(&lz77(&rom.data, rom.ptr(dex.pals? + sp as usize * 8)?)?);
        decode_sprite(&raw[..raw.len().min(0x800)], &pal, 64, 64).map(|px| (64, 64, px))
    }

    fn scene(&self, rom: &Rom, trainers: &Trainers, t: i64, key: Option<&String>) -> i64 {
        let about = trainers.trainer(rom, t);
        let cls = about["class"].as_str().unwrap_or("");
        let frlg = self.count > 10;
        if frlg && cls == "Leader" {
            return 12;
        }
        if frlg && cls == "Champion" {
            return 19;
        }
        let Some(m) = key.and_then(|k| rom.map(k)) else {
            return if matches!(cls, "Leader" | "Elite Four" | "Champion") { 8 } else { 9 };
        };
        let special = rom.data[m.header_offset + 27];
        if special != 0 {
            return if frlg { match special { 1 => 11, 2 => 14, 3 => 13, 4 => 15, 5 => 16, 6 => 17, 7 => 18, 8 => 19, _ => 8 } } else { 8 };
        }
        if (cls.starts_with("Swimmer") || cls.starts_with("Tuber")) && matches!(m.map_type, 1 | 2 | 3 | 6) {
            return 4;
        }
        match m.map_type { 4 => 7, 5 => 3, 6 => 4, 8 => 8, _ => 9 }
    }

    pub fn to_json(&self, rom: &Rom, dex: &Dex, trainers: &Trainers) -> Option<Value> {
        let d = &rom.data;
        let front = dex.pics? - PIC_ENTRIES * 4;
        let back = self.backs - PIC_ENTRIES * 4;
        let mut where_: BTreeMap<i64, String> = BTreeMap::new();
        for (key, ts) in &trainers.by_map {
            for t in ts.as_array().into_iter().flatten() {
                where_.insert(t["trainerId"].as_i64().unwrap(), key.clone());
            }
        }
        for (key, ts) in &trainers.by_map {
            for t in ts.as_array().into_iter().flatten() {
                for other in t.get("variants").and_then(|v| v.as_array()).into_iter().flatten().chain(t.get("rematches").and_then(|v| v.as_array()).into_iter().flatten()) {
                    if let Some(id) = other["trainerId"].as_i64() {
                        where_.entry(id).or_insert_with(|| key.clone());
                    }
                }
            }
        }
        let mut letters = Map::new();
        for g in 0..256usize {
            let c = if g == 0 { Some(" ".to_string()) } else { decode_text(&[g as u8, 0xFF], 0, 2, false) };
            if let Some(c) = c.filter(|c| c.chars().count() == 1) {
                if !letters.contains_key(&c) {
                    letters.insert(c, json!(g));
                }
            }
        }
        letters.insert("'".into(), json!(0xB4));
        let widths: Map<String, Value> = self.fonts.iter().map(|f| (f.0.clone(), json!(f.3))).collect();
        let y: Map<String, Value> = (1..dex.count).filter(|&sp| dex.valid(rom, sp)).map(|sp| (sp.to_string(), json!([d[front + sp as usize * 4 + 1], d[back + sp as usize * 4 + 1]]))).collect();
        let scenes: Map<String, Value> = (1..trainers.count).filter(|&t| Trainers::entry_ok(rom, trainers.table + t * 40))
            .map(|t| (t.to_string(), json!(self.scene(rom, trainers, t as i64, where_.get(&(t as i64)))))).collect();
        Some(json!({"letters": letters, "widths": widths, "y": y, "scenes": scenes}))
    }
}

// ---------- the summary screen (FireRed, LeafGreen) ----------
const ICON_FIRST: [u8; 8] = [12, 12, 0, 0, 32, 12, 32, 0];
const ICON_TYPES: usize = 18;

/// Where compressed data that starts at `off` ends, padded to 4 bytes.
fn lz_end(d: &[u8], off: usize) -> Option<usize> {
    if *d.get(off)? != 0x10 {
        return None;
    }
    let size = d[off + 1] as usize | (d[off + 2] as usize) << 8 | (d[off + 3] as usize) << 16;
    let (mut src, mut n) = (off + 4, 0);
    while n < size {
        let flags = *d.get(src)?;
        src += 1;
        for bit in 0..8 {
            if n >= size {
                break;
            }
            if flags & (0x80 >> bit) != 0 {
                n += (*d.get(src)? >> 4) as usize + 3;
                src += 2;
            } else {
                n += 1;
                src += 1;
            }
        }
    }
    Some((src + 3) & !3)
}

pub struct SummaryArt {
    info: usize,
    skills: usize,
    moves: usize,
    gfx: usize,
    pal: usize,
    back: usize,
    icons: Vec<[u8; 3]>,
    sheet: usize,
    icon_pals: [usize; 2],
}

impl SummaryArt {
    pub fn new(rom: &Rom) -> Option<Self> {
        let d = &rom.data;
        let nw = rom.size() / 4;
        let targets: BTreeSet<usize> = (0..nw).map(|i| rom.word(i)).filter(|&w| rom.is_ptr(w)).map(|w| (w - ROM_BASE) as usize).collect();
        let lz: BTreeMap<usize, usize> = targets.iter().filter_map(|&o| lz_size(d, o).map(|s| (o, s))).collect();
        let size_at = |o: usize| lz.get(&o).copied().or_else(|| lz_size(d, o));
        let chain = |mut o: usize, sizes: &[usize]| -> bool {
            for &s in sizes {
                if lz.get(&o) != Some(&s) && lz_size(d, o) != Some(s) {
                    return false;
                }
                match lz_end(d, o) {
                    Some(e) => o = e,
                    None => return false,
                }
            }
            true
        };
        let _ = size_at;
        let info = *lz.iter().find(|(&o, &s)| s == 0x500 && chain(o, &[0x500, 0x500, 0x800, 0x500, 0x500]))?.0;
        let skills = lz_end(d, info)?;
        let moves = lz_end(d, skills)?;
        let (mut gfx, mut pal) = (None, None);
        for (&o, &s) in &lz {
            if s != 0x4000 {
                continue;
            }
            let Some(e) = lz_end(d, o).filter(|&e| e != 0) else { continue };
            if lz_size(d, e + 0xE0) == Some(0x180) {
                let bar = lz_end(d, e + 0xE0).and_then(|x| lz_end(d, x));
                if bar.is_some_and(|b| b + 0x20 == info) {
                    gfx = Some(o);
                    pal = Some(e);
                    break;
                }
            }
        }
        let (gfx, pal) = (gfx?, pal?);
        let full = |o: usize| -> bool {
            let Some(raw) = lz77(d, o) else { return false };
            if raw.len() < 0x800 {
                return false;
            }
            let e = |y: usize, x: usize| u16::from_le_bytes([raw[(y * 32 + x) * 2], raw[(y * 32 + x) * 2 + 1]]);
            let max = (0..20).flat_map(|y| (0..30).map(move |x| (y, x))).map(|(y, x)| e(y, x) & 1023).max().unwrap();
            let nonzero = (0..20).flat_map(|y| (0..30).map(move |x| (y, x))).filter(|&(y, x)| e(y, x) != 0).count();
            max < 512 && nonzero as f64 / 600.0 > 0.95
        };
        let back = lz.iter().filter(|(_, &s)| s == 0x500).filter_map(|(&o, _)| lz_end(d, o).filter(|&e| e != 0).map(|e| (o, e)))
            .find(|&(o, e)| lz.get(&e) == Some(&0x800) && o != info && o != skills && e != moves && full(e))?.1;
        // the type icons: {width, height, first tile, 0}, "?" first
        let mut at = find(d, &ICON_FIRST, 0);
        while let Some(a) = at.filter(|a| a % 4 != 0) {
            at = find(d, &ICON_FIRST, a + 1);
        }
        let at = at?;
        let icons: Vec<[u8; 3]> = (0..=ICON_TYPES).map(|k| [d[at + k * 4], d[at + k * 4 + 1], d[at + k * 4 + 2]]).collect();
        let want = at as u32 + ROM_BASE;
        let sheet = (0..nw.saturating_sub(1)).filter(|&i| rom.word(i) == want).map(|i| rom.word(i + 1) as i64 - ROM_BASE as i64)
            .find(|&n| 0 <= n && (n as usize) < d.len() - 0x2000)? as usize;
        Some(SummaryArt { info, skills, moves, gfx, pal, back, icons, sheet, icon_pals: [sheet - 0x40, sheet - 0x20] })
    }

    fn layer(&self, rom: &Rom, off: usize) -> Option<Vec<[u8; 4]>> {
        let tiles = tiles4(&lz77(&rom.data, self.gfx)?);
        let pal = bgr555(&rom.data[self.pal..self.pal + 0xE0]);
        let raw = lz77(&rom.data, off)?;
        let e: Vec<u16> = raw.chunks_exact(2).take(32 * 20).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        if e.len() < 32 * 20 {
            return None;
        }
        let px = tilemap_pixels(&e, 32, 20, &tiles, false, &|e, c| ((e >> 12) as usize * 16 + c as usize).min(pal.len() - 1));
        Some(px.iter().map(|&(i, c)| { let p = pal[i]; [p[0], p[1], p[2], if c == 0 { 0 } else { 255 }] }).collect())
    }

    /// A whole page without its words: the background, the page's own panels on top.
    pub fn page(&self, rom: &Rom, name: &str) -> Option<Img> {
        let top = match name { "info" => self.info, "skills" => self.skills, "moves" => self.moves, _ => return None };
        let mut out = self.layer(rom, self.back)?;
        let over = self.layer(rom, top)?;
        for (o, v) in out.iter_mut().zip(&over) {
            if v[3] > 0 {
                *o = *v;
            }
            o[3] = 255;
        }
        Some(crop_rgba(&out, 256, 0, 0, 240, 160))
    }

    /// The type icons one under the other, 32×12 each.
    pub fn types(&self, rom: &Rom) -> Option<Img> {
        let tiles = tiles4(&rom.data[self.sheet..self.sheet + 0x2000]);
        let pal = bgr555(&rom.data[self.icon_pals[1]..self.icon_pals[1] + 0x20]);
        let mut out = vec![0u8; 12 * ICON_TYPES * 32 * 4];
        for k in 0..ICON_TYPES {
            let first = self.icons[k + 1][2] as usize;
            for ty in 0..2 {
                for tx in 0..4 {
                    let t = tiles.get(first + ty * 16 + tx)?;
                    for y in 0..(8usize).min(12 - ty * 8) {
                        for x in 0..8 {
                            let c = t[y * 8 + x] as usize;
                            let o = ((k * 12 + ty * 8 + y) * 32 + tx * 8 + x) * 4;
                            out[o..o + 3].copy_from_slice(&pal[c]);
                            out[o + 3] = if c == 0 { 0 } else { 255 };
                        }
                    }
                }
            }
        }
        Some((32, 12 * ICON_TYPES, out))
    }
}
