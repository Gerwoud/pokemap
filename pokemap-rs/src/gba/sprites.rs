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
