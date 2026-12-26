//! Gold, Silver and Crystal's pictures: overworld sprites (big ones, and Pokémon standing in the
//! world drawn with their menu icon) and walking sheets, menu icons, trainer pictures, in their
//! colours. A port of backend/gbc/sprites.py.

use crate::gb1::pics::{outside, Rgba};
use crate::gb1::render::decode_tiles;

use super::rom::GbcRom;

pub const SHINY_SPRITE: i64 = 0x100;

fn rgb555(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c & 31) as u8, ((c >> 5) & 31) as u8, ((c >> 10) & 31) as u8);
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// (y, x, flip, tile) for each 8×8 piece of a 32×32 sprite.
fn big(sprite: i64) -> Option<Vec<(usize, usize, bool, usize)>> {
    let sym: Vec<(usize, usize, bool, usize)> = [0, 8, 16, 24].iter().flat_map(|&y| [0, 8].iter().map(move |&x| (y, x, false, (y / 8) * 2 + x / 8))).collect();
    match sprite {
        0x33 | 0x47 => {
            let mut v = sym.clone();
            v.extend(sym.iter().map(|&(y, x, _, t)| (y, 24 - x, true, t)));
            Some(v)
        }
        0x50 => Some(vec![(0, 0, false, 0), (0, 8, false, 1), (8, 0, false, 4), (8, 8, false, 5), (16, 8, false, 7), (24, 8, false, 0xA),
                          (0, 24, false, 3), (0, 16, false, 2), (8, 24, true, 2), (8, 16, false, 6), (16, 24, false, 9), (16, 16, false, 8),
                          (24, 24, true, 4), (24, 16, false, 0xB)]),
        _ => None,
    }
}

/// Clear, the Pokémon's light and dark colour, and black.
fn mon_palette(rom: &GbcRom, species: i64, shiny: bool) -> [[u8; 4]; 4] {
    let p = rom.at("PokemonPalettes") + species as usize * 8 + if shiny { 4 } else { 0 };
    let (a, b) = (rgb555(rom.u16(p)), rgb555(rom.u16(p + 2)));
    [[0, 0, 0, 0], [a[0], a[1], a[2], 255], [b[0], b[1], b[2], 255], [16, 16, 24, 255]]
}

fn icon_tiles(rom: &GbcRom, species: i64) -> Vec<[u8; 64]> {
    let icon = rom.data[rom.at("MonMenuIcons") + species as usize - 1];
    let o = GbcRom::offset(rom.bank("Icons"), rom.u16(rom.at("IconPointers") + 2 * icon as usize));
    decode_tiles(&rom.data[o..o + 8 * 16])
}

fn grid16(tiles: &[[u8; 64]], first: usize) -> Vec<u8> {
    let mut img = vec![0u8; 256];
    for i in 0..4 {
        for r in 0..8 {
            for c in 0..8 {
                img[((i / 2) * 8 + r) * 16 + (i % 2) * 8 + c] = tiles[first + i][r * 8 + c];
            }
        }
    }
    img
}

fn colour(img: &[u8], pal: &[[u8; 4]; 4], w: usize, h: usize) -> Rgba {
    (w, h, img.iter().flat_map(|&c| pal[c as usize]).collect())
}

fn flip(img: &[u8], w: usize) -> Vec<u8> {
    img.chunks_exact(w).flat_map(|r| r.iter().rev().copied().collect::<Vec<_>>()).collect()
}

/// The menu icon: one frame 16×16; two frames the GBA sheet layout, 32×64, each doubled.
pub fn icon(rom: &GbcRom, species: i64, frames: usize) -> Option<Rgba> {
    if !(1..=251).contains(&species) {
        return None;
    }
    let tiles = icon_tiles(rom, species);
    let mut img = vec![0u8; 32 * 16];
    for i in 0..8 {
        for r in 0..8 {
            for c in 0..8 {
                img[((i / 2) * 8 + r) * 16 + (i % 2) * 8 + c] = tiles[i][r * 8 + c];
            }
        }
    }
    let pal = mon_palette(rom, species, false);
    if frames == 1 {
        return Some(colour(&img[..256], &pal, 16, 16));
    }
    let mut big = vec![0u8; 64 * 32];
    for y in 0..64 {
        for x in 0..32 {
            big[y * 32 + x] = img[(y / 2) * 16 + x / 2];
        }
    }
    Some(colour(&big, &pal, 32, 64))
}

/// A trainer class's picture, 56×56, in its colours.
pub fn trainer_pic(rom: &GbcRom, group: i64, classes: usize) -> Option<Rgba> {
    if !(1..=classes as i64).contains(&group) {
        return None;
    }
    let d = &rom.data;
    let e = rom.at("TrainerPicPointers") + 3 * (group as usize - 1);
    let bank = rom.pic_bank(d[e]);
    let raw = rom.lz(GbcRom::offset(bank, rom.u16(e + 1)));
    let tiles = decode_tiles(&raw[..raw.len().min(49 * 16)]);
    let mut img = vec![0u8; 56 * 56];
    for i in 0..49.min(tiles.len()) {
        for r in 0..8 {
            for c in 0..8 {
                img[((i % 7) * 8 + r) * 56 + (i / 7) * 8 + c] = tiles[i][r * 8 + c];
            }
        }
    }
    let p = rom.at("TrainerPalettes") + 4 * group as usize;
    let (a, b) = (rgb555(rom.u16(p)), rgb555(rom.u16(p + 2)));
    let pal = [[248, 248, 248, 255], [a[0], a[1], a[2], 255], [b[0], b[1], b[2], 255], [16, 16, 24, 255]];
    let clear = outside(&img.iter().map(|&p| p == 0).collect::<Vec<_>>(), 56, 56);
    Some((56, 56, (0..56 * 56).flat_map(|i| { let mut c = pal[img[i] as usize]; if clear[i] { c[3] = 0; } c }).collect()))
}

/// Frames (16×16, or 32×32 for the big ones) and the palette they're drawn with: a map object
/// palette, or -species (+ SHINY_SPRITE) for a Pokémon drawn with its icon.
fn frames(rom: &GbcRom, sprite: i64) -> Option<(Vec<Vec<u8>>, usize, i64)> {
    let shiny = sprite >= SHINY_SPRITE;
    let s = sprite % SHINY_SPRITE;
    if (0x80..0xE0).contains(&s) {
        let species = rom.data[rom.at("SpriteMons") + s as usize - 0x80] as i64;
        if !(1..=251).contains(&species) {
            return None;
        }
        let tiles = icon_tiles(rom, species);
        let (a, b) = (grid16(&tiles, 0), grid16(&tiles, 4));
        return Some((vec![a.clone(), a.clone(), a, b.clone(), b.clone(), b], 16, -(species + if shiny { SHINY_SPRITE } else { 0 })));
    }
    if !(1..=rom.int("OverworldSpriteCount").unwrap()).contains(&s) {
        return None;
    }
    let o = rom.at("OverworldSprites") + 6 * (s as usize - 1);
    let (ptr, length, bank, pal) = (rom.u16(o), rom.data[o + 2] as usize, rom.data[o + 3], rom.data[o + 5] as i64);
    let at = GbcRom::offset(bank, ptr);
    let tiles = decode_tiles(&rom.data[at..(at + length * 16).min(rom.data.len())]);
    if let Some(pieces) = big(s) {
        let mut img = vec![0u8; 32 * 32];
        for (y, x, fl, t) in pieces {
            if t < tiles.len() {
                for r in 0..8 {
                    for c in 0..8 {
                        img[(y + r) * 32 + x + c] = tiles[t][r * 8 + if fl { 7 - c } else { c }];
                    }
                }
            }
        }
        return Some((vec![img; 6], 32, pal));
    }
    let fs: Vec<Vec<u8>> = (0..tiles.len() / 4).map(|f| grid16(&tiles, f * 4)).collect();
    if fs.is_empty() {
        return None;
    }
    Some((fs, 16, pal))
}

fn ob_palette(rom: &GbcRom, p: i64) -> [[u8; 4]; 4] {
    if p < 0 {
        return mon_palette(rom, (-p) % SHINY_SPRITE, -p >= SHINY_SPRITE);
    }
    let base = rom.at("MapObjectPals") + 8 * 8;
    [0, 1, 2, 3].map(|c| {
        let v = rgb555(rom.u16(base + (p as usize & 7) * 8 + c * 2));
        [v[0], v[1], v[2], if c == 0 { 0 } else { 255 }]
    })
}

pub fn sprite(rom: &GbcRom, gfx: i64, facing: &str) -> Option<Rgba> {
    let (fs, size, pal) = frames(rom, gfx)?;
    let pick = match facing { "up" => 1, "left" | "right" => 2, _ => 0 }.min(fs.len() - 1);
    let mut img = fs[pick].clone();
    if facing == "right" && fs.len() > 2 {
        img = flip(&img, size);
    }
    Some(colour(&img, &ob_palette(rom, pal), size, size))
}

/// Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step.
pub fn sheet(rom: &GbcRom, gfx: i64) -> Option<Rgba> {
    let (fs, size, pal) = frames(rom, gfx)?;
    let f = |i: usize| fs[i.min(fs.len() - 1)].clone();
    let fl = |v: Vec<u8>| flip(&v, size);
    let mut rows = vec![vec![f(0), f(3), fl(f(3))], vec![f(1), f(4), fl(f(4))], vec![f(2), f(5), f(2)]];
    rows.push(rows[2].iter().map(|x| fl(x.clone())).collect());
    let (w, h) = (size * 3, size * 4);
    let mut img = vec![0u8; w * h];
    for (r, row) in rows.iter().enumerate() {
        for (c, frame) in row.iter().enumerate() {
            for y in 0..size {
                img[(r * size + y) * w + c * size..(r * size + y) * w + c * size + size].copy_from_slice(&frame[y * size..(y + 1) * size]);
            }
        }
    }
    Some(colour(&img, &ob_palette(rom, pal), w, h))
}
