//! PokéMap's picture writer: RGBA pixels in, a PNG out, fast.
//!
//! Map tiles and sprites use few colours (a tile of Kanto has about 20), so a picture with 256
//! colours or fewer is written as an indexed PNG: one byte per pixel instead of four (half a byte
//! with 16 colours or fewer), with transparency in its tRNS chunk, so zlib has a quarter of the
//! data to squeeze. Pictures with more colours (zoomed-out tiles) are written as RGBA. Either way
//! the pixels come back exactly.
//!
//! The same library serves the server (a native library loaded with ctypes) and the static site
//! (WebAssembly, called from the Python worker), through the C functions at the bottom.

use std::collections::HashMap;

/// How hard zlib works: 3 keeps the files about as small as Pillow's at a fraction of the time
/// (map tiles repeat 16-pixel blocks, which LZ77 finds even at low levels).
const LEVEL: u8 = 3;

/// A PNG of `width` × `height` RGBA pixels.
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    assert_eq!(rgba.len(), width as usize * height as usize * 4, "RGBA buffer of the wrong size");
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(rgba.len() / 8 + 1024);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    let raw: Vec<u8>;
    match palette(rgba) {
        Some((colours, indices)) => {
            let depth: u8 = if colours.len() <= 16 { 4 } else { 8 };
            ihdr.extend_from_slice(&[depth, 3, 0, 0, 0]); // indexed
            chunk(&mut out, b"IHDR", &ihdr);
            chunk(&mut out, b"PLTE", &colours.iter().flat_map(|c| [c[0], c[1], c[2]]).collect::<Vec<u8>>());
            if let Some(last) = colours.iter().rposition(|c| c[3] != 255) {
                // tRNS: each colour's alpha, up to the last one that isn't opaque
                chunk(&mut out, b"tRNS", &colours[..=last].iter().map(|c| c[3]).collect::<Vec<u8>>());
            }
            let row = if depth == 4 { (w + 1) / 2 } else { w };
            let mut r = Vec::with_capacity((row + 1) * h);
            for line in indices.chunks_exact(w) {
                r.push(0); // no filter: what suits indexed pictures
                if depth == 4 {
                    r.extend(line.chunks(2).map(|p| p[0] << 4 | p.get(1).copied().unwrap_or(0)));
                } else {
                    r.extend_from_slice(line);
                }
            }
            raw = r;
        }
        None => {
            ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // RGBA
            chunk(&mut out, b"IHDR", &ihdr);
            let mut r = Vec::with_capacity((w * 4 + 1) * h);
            for line in rgba.chunks_exact(w * 4) {
                r.push(1); // Sub: each byte minus the one a pixel to its left
                r.extend_from_slice(&line[..4]);
                r.extend(line[4..].iter().zip(line).map(|(a, b)| a.wrapping_sub(*b)));
            }
            raw = r;
        }
    }
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, LEVEL));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
}

/// The picture's colours (256 at most) and each pixel's index into them; None with more.
/// Fully transparent pixels all become one colour, (0, 0, 0, 0).
fn palette(rgba: &[u8]) -> Option<(Vec<[u8; 4]>, Vec<u8>)> {
    let mut colours: Vec<[u8; 4]> = Vec::new();
    let mut index: HashMap<u32, u8> = HashMap::new();
    let mut indices = Vec::with_capacity(rgba.len() / 4);
    let (mut last, mut last_i) = (u32::MAX, 0u8); // neighbours are mostly the same colour
    for px in rgba.chunks_exact(4) {
        let c = if px[3] == 0 { [0, 0, 0, 0] } else { [px[0], px[1], px[2], px[3]] };
        let key = u32::from_le_bytes(c);
        if key != last {
            last_i = match index.get(&key) {
                Some(&i) => i,
                None => {
                    if colours.len() == 256 {
                        return None;
                    }
                    let i = colours.len() as u8;
                    colours.push(c);
                    index.insert(key, i);
                    i
                }
            };
            last = key;
        }
        indices.push(last_i);
    }
    Some((colours, indices))
}

// ----- the C interface: the same for the native library and WebAssembly -----

/// Room for `len` bytes, for the caller to fill (WebAssembly: the page writes into it).
#[no_mangle]
pub extern "C" fn tiles_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Give back what tiles_alloc or tiles_encode_png handed out.
///
/// # Safety
/// `ptr` and `len` must be exactly what one of them returned, given back once.
#[no_mangle]
pub unsafe extern "C" fn tiles_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// A PNG of the RGBA pixels at `rgba` (width × height × 4 bytes). Returns the PNG's bytes and
/// writes their number to `out_len`; free them with tiles_free(ptr, out_len).
///
/// # Safety
/// `rgba` must point to width × height × 4 readable bytes, `out_len` to a writable usize.
#[no_mangle]
pub unsafe extern "C" fn tiles_encode_png(rgba: *const u8, width: u32, height: u32, out_len: *mut usize) -> *mut u8 {
    let pixels = std::slice::from_raw_parts(rgba, width as usize * height as usize * 4);
    let mut png = encode_png(pixels, width, height);
    png.shrink_to_fit();
    *out_len = png.len();
    let p = png.as_mut_ptr();
    std::mem::forget(png);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut dec = png::Decoder::new(png);
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut r = dec.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    fn picture(w: u32, h: u32, colours: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                let c = (i * 7 + i / w * 3) % colours;
                if c == 0 { [0, 0, 0, 0] } else { [(c * 37) as u8, (c * 11) as u8, (c * 5) as u8, if c % 5 == 0 { 128 } else { 255 }] }
            })
            .collect()
    }

    #[test]
    fn pixels_come_back_exactly() {
        for (w, h, colours) in [(256, 256, 12), (256, 2048, 200), (17, 9, 3), (64, 64, 5000)] {
            let rgba = picture(w, h, colours);
            let (dw, dh, back) = decode(&encode_png(&rgba, w, h));
            assert_eq!((dw, dh), (w, h));
            assert_eq!(back, rgba, "{w}x{h}, {colours} colours");
        }
    }
}
