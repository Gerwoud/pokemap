//! 4bpp sprites and BGR555 palettes (a port of the helpers in backend/gba/maps/sprites.py).

/// BGR555 colours to RGB.
pub fn bgr555(raw: &[u8]) -> Vec<[u8; 3]> {
    raw.chunks_exact(2).map(|c| {
        let v = u16::from_le_bytes([c[0], c[1]]) as u32;
        let f = |x: u32| ((x * 255 + 15) / 31) as u8;
        [f(v & 0x1F), f((v >> 5) & 0x1F), f((v >> 10) & 0x1F)]
    }).collect()
}

/// A 4bpp sprite of row-major 8×8 tiles as RGBA, colour 0 transparent. None when the data is
/// too short or a colour is missing from the palette (where Python raises).
pub fn decode_sprite(raw: &[u8], pal: &[[u8; 3]], w: usize, h: usize) -> Option<Vec<u8>> {
    if raw.len() < w * h / 2 {
        return None;
    }
    let tw = w / 8;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (((y / 8) * tw + x / 8) * 8 + y % 8) * 8 + x % 8;
            let b = raw[i / 2];
            let c = if i % 2 == 0 { b & 0xF } else { b >> 4 } as usize;
            let rgb = pal.get(c)?;
            let o = (y * w + x) * 4;
            out[o..o + 3].copy_from_slice(rgb);
            out[o + 3] = if c == 0 { 0 } else { 255 };
        }
    }
    Some(out)
}

use super::rom::{Rom, ROM_BASE};

const PAL_TAG_MIN: u32 = 0x1100;
const PAL_TAG_MAX: u32 = 0x11FF;
const FLDEFFOBJ_ARROW: usize = 8;
const PLAYER_PAL_TAG: u32 = 0x1100;

/// (start word, length) of each run of words that point at structs starting with tile tag
/// 0xFFFF that pass `ok`.
fn pointer_runs(rom: &Rom, ok: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let n = rom.size() / 4;
    let mut good: std::collections::HashMap<usize, bool> = std::collections::HashMap::new();
    let mut runs = Vec::new();
    let mut start = None;
    for i in 0..=n {
        let hit = i < n && {
            let v = rom.word(i);
            rom.is_ptr(v) && {
                let t = (v - ROM_BASE) as usize;
                t + 1 < rom.size() && rom.data[t] == 0xFF && rom.data[t + 1] == 0xFF && *good.entry(t).or_insert_with(|| ok(t))
            }
        };
        match (hit, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                runs.push((s, i - s));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

fn flip(img: &mut [u8], w: usize, h: usize) {
    for y in 0..h {
        for x in 0..w / 2 {
            for c in 0..4 {
                img.swap((y * w + x) * 4 + c, (y * w + w - 1 - x) * 4 + c);
            }
        }
    }
}

/// Overworld sprites: gObjectEventGraphicsInfoPointers, the object palettes and the field
/// effect templates (for the warp arrow), found by structure.
pub struct ObjectSprites {
    table: Option<usize>,
    pub palettes: std::collections::HashMap<u32, usize>,
    effects: Option<usize>,
}

impl ObjectSprites {
    pub fn new(rom: &Rom) -> Self {
        let table = pointer_runs(rom, &|p| Self::info_ok(rom, p)).into_iter().find(|r| r.1 >= 100).map(|r| r.0 * 4);
        let effects = pointer_runs(rom, &|p| Self::template_ok(rom, p)).into_iter()
            .fold(None::<(usize, usize)>, |b, r| if b.is_none_or(|b| r.1 > b.1) { Some(r) } else { b })
            .filter(|r| r.1 > FLDEFFOBJ_ARROW).map(|r| r.0 * 4);
        ObjectSprites { table, palettes: Self::find_palettes(rom), effects }
    }

    fn info_ok(rom: &Rom, p: usize) -> bool {
        if p + 36 > rom.size() {
            return false;
        }
        let (tag, size, w, h) = (rom.u16(p), rom.u16(p + 6), rom.u16(p + 8) as i16, rom.u16(p + 10) as i16);
        tag == 0xFFFF && (8..=128).contains(&w) && (8..=128).contains(&h) && w % 8 == 0 && h % 8 == 0 && 0 < size && size <= 0x2000 && size % 32 == 0
    }

    fn template_ok(rom: &Rom, p: usize) -> bool {
        if p + 24 > rom.size() {
            return false;
        }
        let v = |k: usize| rom.u32(p + 4 + k * 4);
        rom.u16(p) == 0xFFFF && rom.is_ptr(v(0)) && rom.is_ptr(v(1)) && rom.is_ptr(v(2)) && rom.is_ptr(v(4)) && v(4) & 1 == 1
    }

    fn find_palettes(rom: &Rom) -> std::collections::HashMap<u32, usize> {
        let entry = |o: i64| -> Option<(u32, usize)> {
            if o < 0 || o as usize + 8 > rom.size() {
                return None;
            }
            let o = o as usize;
            let (ptr, tag, pad) = (rom.u32(o), rom.u16(o + 4) as u32, rom.u16(o + 6));
            (rom.is_ptr(ptr) && pad == 0 && (PAL_TAG_MIN..=PAL_TAG_MAX).contains(&tag)).then(|| (tag, (ptr - ROM_BASE) as usize))
        };
        let n = rom.size() / 4;
        let ok = |i: usize| rom.is_ptr(rom.word(i)) && (PAL_TAG_MIN..=PAL_TAG_MAX).contains(&rom.word(i + 1));
        let first = (0..n.saturating_sub(6)).find(|&i| ok(i) && ok(i + 2) && ok(i + 4) && rom.word(i + 3) == rom.word(i + 1) + 1 && rom.word(i + 5) == rom.word(i + 3) + 1);
        let mut out = std::collections::HashMap::new();
        let Some(first) = first else { return out };
        let mut start = first as i64 * 4;
        while entry(start - 8).is_some() {
            start -= 8;
        }
        while let Some((tag, off)) = entry(start) {
            out.entry(tag).or_insert(off);
            start += 8;
        }
        out
    }

    /// (width, height, palette, images) of a graphics id.
    fn info(&self, rom: &Rom, gfx: i64) -> Option<(usize, usize, Vec<[u8; 3]>, usize)> {
        let table = self.table?;
        if !(0..=0x3FFF_FFFF).contains(&gfx) {
            return None;
        }
        let gi = rom.ptr(table + gfx as usize * 4).filter(|&g| Self::info_ok(rom, g))?;
        let (pal_tag, w, h) = (rom.u16(gi + 2) as u32, rom.u16(gi + 8) as usize, rom.u16(gi + 10) as usize);
        let pal_off = *self.palettes.get(&pal_tag)?;
        let images = rom.ptr(gi + 28)?;
        Some((w, h, bgr555(rom.data.get(pal_off..pal_off + 32)?), images))
    }

    pub fn render(&self, rom: &Rom, gfx: i64, facing: &str) -> Option<(usize, usize, Vec<u8>)> {
        let (w, h, pal, images) = self.info(rom, gfx)?;
        let (frame, mut mirror) = match facing { "up" => (1, false), "left" => (2, false), "right" => (2, true), _ => (0, false) };
        let mut fptr = rom.ptr(images + frame * 8);
        if fptr.is_none() || rom.u16(images + frame * 8 + 4) as usize != w * h / 2 {
            fptr = rom.ptr(images);
            mirror = false;
        }
        let fp = fptr?;
        let mut img = decode_sprite(rom.data.get(fp..fp + w * h / 2)?, &pal, w, h)?;
        if mirror {
            flip(&mut img, w, h);
        }
        Some((w, h, img))
    }

    /// Walking sheet: rows down, up, left, right; columns standing and two steps.
    pub fn sheet(&self, rom: &Rom, gfx: i64) -> Option<(usize, usize, Vec<u8>)> {
        let (w, h, pal, images) = self.info(rom, gfx)?;
        let frame = |k: usize, fallback: usize| -> Option<Vec<u8>> {
            for idx in [k, fallback, 0] {
                if let Some(fp) = rom.ptr(images + idx * 8) {
                    if rom.u16(images + idx * 8 + 4) as usize == w * h / 2 {
                        return decode_sprite(rom.data.get(fp..fp + w * h / 2)?, &pal, w, h);
                    }
                }
            }
            None
        };
        let (ow, oh) = (w * 3, h * 4);
        let mut out = vec![0u8; ow * oh * 4];
        for (row, (stand, a, b)) in [(0, 3, 4), (1, 5, 6), (2, 7, 8), (2, 7, 8)].into_iter().enumerate() {
            for (col, k) in [stand, a, b].into_iter().enumerate() {
                let mut img = frame(k, stand)?;
                if row == 3 {
                    flip(&mut img, w, h);
                }
                for y in 0..h {
                    let o = ((row * h + y) * ow + col * w) * 4;
                    out[o..o + w * 4].copy_from_slice(&img[y * w * 4..(y + 1) * w * 4]);
                }
            }
        }
        Some((ow, oh, out))
    }

    /// The 8 warp-arrow frames side by side (16×16 each).
    pub fn arrow_sheet(&self, rom: &Rom) -> Option<(usize, usize, Vec<u8>)> {
        let tmpl = rom.ptr(self.effects? + FLDEFFOBJ_ARROW * 4)?;
        let images = rom.ptr(tmpl + 12)?;
        let pal = *self.palettes.get(&PLAYER_PAL_TAG)?;
        let palette = bgr555(&rom.data[pal..pal + 32]);
        let mut out = vec![0u8; 16 * 128 * 4];
        for f in 0..8 {
            let fp = rom.ptr(images + f * 8)?;
            if rom.u16(images + f * 8 + 4) != 128 {
                return None;
            }
            let img = decode_sprite(&rom.data[fp..fp + 128], &palette, 16, 16)?;
            for y in 0..16 {
                let o = (y * 128 + f * 16) * 4;
                out[o..o + 64].copy_from_slice(&img[y * 64..(y + 1) * 64]);
            }
        }
        Some((128, 16, out))
    }
}
