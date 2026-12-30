//! Nitro 3D models (NSBMD) and textures (NSBTX/TEX0), as the DS Pokémon games use them: a port
//! of backend/ds/nsbmd.py, number for number.
//!
//! A model is a list of shapes, each a GPU display list of vertices, texture coordinates and
//! colours, drawn with a material that names a texture and palette. Map models in D/P/Pt keep
//! their textures in a separate NSBTX per area.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::nds::Bytes;

/// A Nitro name dictionary: [(name, data)] in order.
pub fn nitro_dict(d: &[u8], o: usize) -> Option<Vec<(String, &[u8])>> {
    let n = d.u8_at(o + 1)? as usize;
    if n == 0 {
        return Some(vec![]);
    }
    let mut p = o + d.u16_at(o + 6)? as usize; // skip the lookup tree
    let unit = d.u16_at(p)? as usize;
    p += 4;
    let names = p + unit * n;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let raw = d.cut(names + i * 16, names + i * 16 + 16);
        let raw = raw.split(|&b| b == 0).next().unwrap_or(&[]);
        out.push((raw.iter().map(|&b| b as char).collect(), d.cut(p + i * unit, p + (i + 1) * unit)));
    }
    Some(out)
}

/// Block offsets of a Nitro file (BMD0/BTX0): {"MDL0": off, "TEX0": off}.
pub fn blocks(d: &[u8]) -> Option<Vec<([u8; 4], usize)>> {
    let n = d.u16_at(0x0E)? as usize;
    let mut out: Vec<([u8; 4], usize)> = Vec::new();
    for i in 0..n {
        let o = d.u32_at(0x10 + i * 4)? as usize;
        let mut name = [0u8; 4];
        for (k, b) in d.cut(o, o + 4).iter().enumerate() {
            name[k] = *b;
        }
        match out.iter_mut().find(|e| e.0 == name) {
            Some(e) => e.1 = o,
            None => out.push((name, o)),
        }
    }
    Some(out)
}

fn block(b: &[([u8; 4], usize)], name: &[u8; 4]) -> Option<usize> {
    b.iter().find(|e| &e.0 == name).map(|e| e.1)
}

/// BGR555 to 8-bit RGB, as bgr555() does: c * 255 // 31.
pub fn bgr555(v: u16) -> [u8; 3] {
    let (r, g, b) = (v & 31, (v >> 5) & 31, (v >> 10) & 31);
    [(r as u32 * 255 / 31) as u8, (g as u32 * 255 / 31) as u8, (b as u32 * 255 / 31) as u8]
}

/// An RGBA picture.
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// An ordered dict: a later name replaces the value but keeps the first one's place, like Python's.
fn ordered<V>(items: Vec<(String, V)>) -> Vec<(String, V)> {
    let mut out: Vec<(String, V)> = Vec::with_capacity(items.len());
    for (k, v) in items {
        match out.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = v,
            None => out.push((k, v)),
        }
    }
    out
}

/// The textures and palettes of a TEX0 block, decoded to RGBA on demand.
pub struct TexSet {
    d: Rc<Vec<u8>>,
    tex_data: usize,
    comp_data: usize,
    comp_info: usize,
    pal_data: usize,
    pub textures: Vec<(String, (u32, u32))>,
    pub palettes: Vec<(String, u16)>,
    tex_index: HashMap<String, usize>,
    pal_index: HashMap<String, usize>,
    cache: RefCell<HashMap<(String, Option<String>), Option<Rc<Image>>>>,
}

impl TexSet {
    pub fn new(d: Rc<Vec<u8>>, o: usize) -> Option<Self> {
        let b = &d[..];
        let tex_data = o + b.u32_at(o + 0x14)? as usize;
        let comp_data = o + b.u32_at(o + 0x24)? as usize;
        let comp_info = o + b.u32_at(o + 0x28)? as usize;
        let pal_data = o + b.u32_at(o + 0x38)? as usize;
        let mut textures = Vec::new();
        for (name, v) in nitro_dict(b, o + b.u16_at(o + 0x0E)? as usize)? {
            textures.push((name, (v.u32_at(0)?, v.u32_at(4)?)));
        }
        let mut palettes = Vec::new();
        for (name, v) in nitro_dict(b, o + b.u32_at(o + 0x34)? as usize)? {
            palettes.push((name, v.u16_at(0)?));
        }
        let textures = ordered(textures);
        let palettes = ordered(palettes);
        let tex_index = textures.iter().enumerate().map(|(i, t)| (t.0.clone(), i)).collect();
        let pal_index = palettes.iter().enumerate().map(|(i, t)| (t.0.clone(), i)).collect();
        Some(TexSet { tex_data, comp_data, comp_info, pal_data, textures, palettes, tex_index, pal_index, cache: RefCell::new(HashMap::new()), d })
    }

    pub fn has_texture(&self, tex: &str) -> bool {
        self.tex_index.contains_key(tex)
    }

    pub fn has_palette(&self, pal: &str) -> bool {
        self.pal_index.contains_key(pal)
    }

    pub fn rgba(&self, tex: &str, pal: Option<&str>) -> Option<Rc<Image>> {
        let key = (tex.to_string(), pal.map(|p| p.to_string()));
        if let Some(v) = self.cache.borrow().get(&key) {
            return v.clone();
        }
        let v = self.decode(tex, pal).map(Rc::new);
        self.cache.borrow_mut().insert(key, v.clone());
        v
    }

    fn palette_at(&self, pal: Option<&str>) -> Option<usize> {
        let i = *self.pal_index.get(pal?)?;
        Some(self.pal_data + self.palettes[i].1 as usize * 8)
    }

    /// n colours from a palette, zeros past the file's end.
    fn palette(&self, pal: Option<&str>, n: usize) -> Option<Vec<[u8; 3]>> {
        let off = self.palette_at(pal)?;
        let d = &self.d[..];
        Some((0..n).map(|k| bgr555(d.u16_at(off + k * 2).unwrap_or(0))).collect())
    }

    fn decode(&self, tex: &str, pal: Option<&str>) -> Option<Image> {
        let p = self.textures[*self.tex_index.get(tex)?].1 .0;
        let fmt = (p >> 26) & 7;
        let (w, h) = (8usize << ((p >> 20) & 7), 8usize << ((p >> 23) & 7));
        let off = ((p & 0xFFFF) as usize) << 3;
        let transp0 = p & (1 << 29) != 0;
        let d = &self.d[..];
        let n = w * h;
        let mut out = vec![0u8; n * 4];
        if fmt == 7 {
            // direct colour
            let at = self.tex_data + off;
            d.get(at..at + n * 2)?;
            for i in 0..n {
                let v = d.u16_at(at + i * 2)?;
                out[i * 4..i * 4 + 3].copy_from_slice(&bgr555(v));
                out[i * 4 + 3] = if v & 0x8000 != 0 { 255 } else { 0 };
            }
            return Some(Image { w, h, px: out });
        }
        if fmt == 5 {
            return self.decode_4x4(off, w, h, pal);
        }
        let bits = match fmt {
            1 | 4 | 6 => 8,
            2 => 2,
            3 => 4,
            _ => return None,
        };
        let at = self.tex_data + off;
        let raw = d.get(at..at + n * bits / 8)?;
        let mut idx = Vec::with_capacity(n);
        if bits == 8 {
            idx.extend(raw.iter().map(|&b| b as usize));
        } else {
            for &b in raw {
                for k in 0..8 / bits {
                    idx.push(((b >> (bits * k)) & ((1 << bits) - 1)) as usize);
                }
            }
        }
        let mut alpha = vec![255u8; n];
        let colors;
        if fmt == 1 {
            // A3I5
            for i in 0..n {
                alpha[i] = (((idx[i] >> 5) * 255) as u8) / 7; // numpy's uint8 wraps, as in the Python reader
                idx[i] &= 31;
            }
            colors = self.palette(pal, 32)?;
        } else if fmt == 6 {
            // A5I3
            for i in 0..n {
                alpha[i] = (((idx[i] >> 3) * 255) as u8) / 31;
                idx[i] &= 7;
            }
            colors = self.palette(pal, 8)?;
        } else {
            colors = self.palette(pal, 1 << bits)?;
            if transp0 {
                for i in 0..n {
                    alpha[i] = if idx[i] == 0 { 0 } else { 255 };
                }
            }
        }
        for i in 0..n {
            out[i * 4..i * 4 + 3].copy_from_slice(colors.get(idx[i])?);
            out[i * 4 + 3] = alpha[i];
        }
        Some(Image { w, h, px: out })
    }

    fn decode_4x4(&self, off: usize, w: usize, h: usize, pal: Option<&str>) -> Option<Image> {
        let d = &self.d[..];
        let (bw, bh) = (w / 4, h / 4);
        let nb = bw * bh;
        let texels = d.get(self.comp_data + off..self.comp_data + off + nb * 4)?;
        let info = d.get(self.comp_info + off / 2..self.comp_info + off / 2 + nb * 2)?;
        let pbase = self.palette_at(pal)?;
        let pal_all = |k: usize| -> [i32; 3] {
            let k = k.min(0x8000 - 1);
            let c = bgr555(d.u16_at(pbase + k * 2).unwrap_or(0));
            [c[0] as i32, c[1] as i32, c[2] as i32]
        };
        let mut out = vec![0u8; w * h * 4];
        for b in 0..nb {
            let inf = info.u16_at(b * 2)? as usize;
            let po = (inf & 0x3FFF) * 2;
            let mode = inf >> 14;
            let mut c = [pal_all(po), pal_all(po + 1), pal_all(po + 2), pal_all(po + 3)];
            let mut a = [255i32; 4];
            if mode == 1 {
                for k in 0..3 {
                    c[2][k] = (c[0][k] + c[1][k]) / 2;
                }
            }
            if mode == 3 {
                for k in 0..3 {
                    c[2][k] = (c[0][k] * 5 + c[1][k] * 3) / 8;
                    c[3][k] = (c[0][k] * 3 + c[1][k] * 5) / 8;
                }
            }
            if mode == 0 || mode == 1 {
                a[3] = 0;
            }
            let t = texels.u32_at(b * 4)?;
            let (by, bx) = (b / bw, b % bw);
            for k in 0..16 {
                let sel = ((t >> (2 * k)) & 3) as usize;
                let (y, x) = (by * 4 + k / 4, bx * 4 + k % 4);
                let o = (y * w + x) * 4;
                out[o] = c[sel][0] as u8;
                out[o + 1] = c[sel][1] as u8;
                out[o + 2] = c[sel][2] as u8;
                out[o + 3] = a[sel] as u8;
            }
        }
        Some(Image { w, h, px: out })
    }
}

pub fn load_texset(d: &[u8]) -> Option<TexSet> {
    let b = blocks(d)?;
    let o = block(&b, b"TEX0")?;
    TexSet::new(Rc::new(d.to_vec()), o)
}

// ---------------------------------------------------------------- models

fn gx_params(c: u8) -> Option<usize> {
    Some(match c {
        0x00 => 0,
        0x10 => 1,
        0x11 => 0,
        0x12 | 0x13 | 0x14 => 1,
        0x15 => 0,
        0x16 => 16,
        0x17 => 12,
        0x18 => 16,
        0x19 => 12,
        0x1A => 9,
        0x1B | 0x1C => 3,
        0x20 | 0x21 | 0x22 => 1,
        0x23 => 2,
        0x24..=0x2B => 1,
        0x30..=0x33 => 1,
        0x34 => 32,
        0x40 => 1,
        0x41 => 0,
        0x50 | 0x60 => 1,
        0x70 => 3,
        0x71 => 2,
        0x72 => 1,
        _ => return None,
    })
}

fn sx(v: u32, bits: u32) -> i64 {
    let v = v as i64;
    if v & (1 << (bits - 1)) != 0 {
        v - (1 << bits)
    } else {
        v
    }
}

#[derive(Clone)]
pub struct Material {
    pub name: String,
    pub color: [f64; 3],
    /// A light is on: each NORMAL command sets the vertex colour to `color`, whatever COLOR said.
    pub lit: bool,
    pub alpha: f64,
    pub repeat: (u32, u32),
    pub flip: (u32, u32),
    pub tex: Option<String>,
    pub pal: Option<String>,
}

/// A 4×4 matrix as the Python reader keeps it: m[i][j], the last column the position.
pub type Mat4 = [[f64; 4]; 4];

pub const EYE: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// np.allclose(m, np.eye(4))
pub fn is_eye(m: &Mat4) -> bool {
    (0..4).all(|i| (0..4).all(|j| (m[i][j] - EYE[i][j]).abs() <= 1e-8 + 1e-5 * EYE[i][j].abs()))
}

/// Triangles of one shape: positions (n of 3 × xyz), texcoords (3 × uv in texels), colours (3 × rgb 0-1).
#[derive(Default, Clone)]
pub struct Tris {
    pub pos: Vec<[[f64; 3]; 3]>,
    pub uv: Vec<[[f64; 2]; 3]>,
    pub col: Vec<[[f64; 3]; 3]>,
}

/// pos @ m[:3, :3].T + m[:3, 3]
pub fn transform(pos: &mut [[[f64; 3]; 3]], m: &Mat4) {
    for t in pos.iter_mut() {
        for v in t.iter_mut() {
            let [x, y, z] = *v;
            for i in 0..3 {
                v[i] = (x * m[i][0] + y * m[i][1] + z * m[i][2]) + m[i][3];
            }
        }
    }
}

pub struct Model {
    d: Rc<Vec<u8>>,
    pos_scale: f64,
    pub nodes: Vec<Mat4>,
    pub materials: Vec<Material>,
    pub shapes: Vec<usize>,
    pub draws: Vec<(usize, usize, usize)>, // (material, shape, node)
    tri_cache: RefCell<HashMap<(usize, [u64; 3], bool), Rc<Tris>>>,
}

impl Model {
    fn new(d: Rc<Vec<u8>>, m: usize) -> Option<Self> {
        let b = &d[..];
        let sbc = m + b.u32_at(m + 4)? as usize;
        let mats = m + b.u32_at(m + 8)? as usize;
        let shps = m + b.u32_at(m + 12)? as usize;
        let pos_scale = b.i32_at(m + 0x1C)? as f64 / 4096.0;
        let nodes = Self::read_nodes(b, m + 0x40)?;
        let materials = Self::read_materials(b, mats)?;
        let mut shapes = Vec::new();
        for (_name, v) in nitro_dict(b, shps)? {
            shapes.push(shps + v.u32_at(0)? as usize);
        }
        let draws = Self::read_sbc(b, sbc, mats)?;
        Some(Model { d, pos_scale, nodes, materials, shapes, draws, tri_cache: RefCell::new(HashMap::new()) })
    }

    fn read_nodes(d: &[u8], o: usize) -> Option<Vec<Mat4>> {
        let mut out = Vec::new();
        for (_name, v) in nitro_dict(d, o)? {
            let p = o + v.u32_at(0)? as usize;
            let flags = d.u16_at(p)? as u32;
            let mut q = p + 4;
            let mut t = [0.0f64; 3];
            if flags & 1 == 0 {
                for k in 0..3 {
                    t[k] = d.i32_at(q + k * 4)? as f64 / 4096.0;
                }
                q += 12;
            }
            let mut r = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f64]];
            if flags & 2 == 0 && flags & 8 == 0 {
                let mut vals = [d.i16_at(p + 2)? as f64 / 4096.0; 9];
                for k in 0..8 {
                    vals[k + 1] = d.i16_at(q + k * 2)? as f64 / 4096.0;
                }
                for i in 0..3 {
                    for j in 0..3 {
                        r[i][j] = vals[i * 3 + j];
                    }
                }
                q += 16;
            } else if flags & 8 != 0 {
                // pivot-compressed rotation
                let a = d.i16_at(q)? as f64 / 4096.0;
                let b = d.i16_at(q + 2)? as f64 / 4096.0;
                q += 4;
                let (piv, neg) = ((flags >> 4) & 15, (flags >> 8) & 15);
                let one = if neg & 1 != 0 { -1.0 } else { 1.0 };
                let bb = if neg & 4 != 0 { -b } else { b };
                let bb2 = if neg & 8 != 0 { -bb } else { bb };
                if piv == 0 {
                    r = [[one, 0.0, 0.0], [0.0, a, bb], [0.0, b, bb2]]; // only the common pivots
                }
            }
            let mut s = [1.0f64; 3];
            if flags & 4 == 0 {
                for k in 0..3 {
                    s[k] = d.i32_at(q + k * 4)? as f64 / 4096.0;
                }
            }
            let mut m = EYE;
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] = r[j][i] * s[j]; // DS matrices are row-vector, scale applies first
                }
                m[i][3] = t[i];
            }
            out.push(m);
        }
        Some(out)
    }

    fn read_materials(d: &[u8], o: usize) -> Option<Vec<Material>> {
        let tex_dict = d.u16_at(o)? as usize;
        let pal_dict = d.u16_at(o + 2)? as usize;
        let mut out = Vec::new();
        for (name, v) in nitro_dict(d, o + 4)? {
            let p = o + v.u32_at(0)? as usize;
            let dif_amb = d.u32_at(p + 4)?;
            let poly_attr = d.u32_at(p + 12)?;
            let tex_params = d.u32_at(p + 20)?;
            let dif = bgr555((dif_amb & 0x7FFF) as u16);
            let amb = bgr555(((dif_amb >> 16) & 0x7FFF) as u16);
            let color = if dif_amb & 0x8000 != 0 {
                [0, 1, 2].map(|k| ((dif[k] as i64 + amb[k] as i64) as f64 / 255.0).min(1.0))
            } else {
                [1.0, 1.0, 1.0]
            };
            out.push(Material {
                name,
                color,
                lit: poly_attr & 15 != 0,
                alpha: if poly_attr != 0 { ((poly_attr >> 16) & 31) as f64 / 31.0 } else { 1.0 },
                repeat: ((tex_params >> 16) & 1, (tex_params >> 17) & 1),
                flip: ((tex_params >> 18) & 1, (tex_params >> 19) & 1),
                tex: None,
                pal: None,
            });
        }
        for (which, off) in [(0, tex_dict), (1, pal_dict)] {
            for (name, v) in nitro_dict(d, o + off)? {
                let lst = v.u16_at(0)? as usize;
                let cnt = v.u8_at(2)? as usize;
                for k in 0..cnt {
                    let mi = d.u8_at(o + lst + k)? as usize;
                    if mi < out.len() {
                        if which == 0 {
                            out[mi].tex = Some(name.clone());
                        } else {
                            out[mi].pal = Some(name.clone());
                        }
                    }
                }
            }
        }
        Some(out)
    }

    fn read_sbc(d: &[u8], mut o: usize, mats: usize) -> Option<Vec<(usize, usize, usize)>> {
        let (mut draws, mut mat, mut node) = (Vec::new(), 0usize, 0usize);
        while o < mats {
            let c = d.u8_at(o)?;
            if c == 0x01 {
                break;
            }
            match c {
                0x04 | 0x24 | 0x44 => mat = d.u8_at(o + 1)? as usize,
                0x05 => draws.push((mat, d.u8_at(o + 1)? as usize, node)),
                0x06 | 0x26 | 0x46 | 0x66 | 0x03 => node = d.u8_at(o + 1)? as usize,
                0x09 => {
                    // node mix: dest, count, then count * (matrix, mtx id, weight)
                    o += 3 + d.u8_at(o + 2)? as usize * 3;
                    continue;
                }
                _ => {}
            }
            let n = match c {
                0x00 | 0x01 | 0x0B | 0x2B => 1,
                0x02 | 0x0C | 0x0D | 0x47 | 0x48 => 3,
                0x03 | 0x04 | 0x24 | 0x44 | 0x05 | 0x07 | 0x08 => 2,
                0x06 => 4,
                0x26 | 0x46 => 5,
                0x66 => 6,
                _ => break,
            };
            o += n;
        }
        Some(draws)
    }

    /// The triangles of one shape, drawn in `color` until the display list sets another
    /// (with `lit`, a NORMAL command sets `color` again).
    pub fn triangles(&self, shape: usize, color: [f64; 3], lit: bool) -> Rc<Tris> {
        let key = (shape, color.map(|c| c.to_bits()), lit);
        if let Some(t) = self.tri_cache.borrow().get(&key) {
            return t.clone();
        }
        let t = Rc::new(self.read_triangles(shape, color, lit).unwrap_or_default());
        self.tri_cache.borrow_mut().insert(key, t.clone());
        t
    }

    fn read_triangles(&self, shape: usize, color: [f64; 3], lit: bool) -> Option<Tris> {
        let p = self.shapes[shape];
        let d = &self.d[..];
        let dl = p + d.u32_at(p + 8)? as usize;
        let dl_size = d.u32_at(p + 12)? as usize;
        let mut out = Tris::default();
        let mut verts: Vec<([i64; 3], [f64; 2], [f64; 3])> = Vec::new();
        let mut v = [0i64; 3];
        let (mut cur_uv, mut cur_c) = ([0.0f64; 2], color);
        let mut prim = 0u32;
        let pos_scale = self.pos_scale;
        let flush = |verts: &mut Vec<([i64; 3], [f64; 2], [f64; 3])>, prim: u32, out: &mut Tris| {
            let n = verts.len() as i64;
            let mut idx: Vec<(usize, usize, usize)> = Vec::new();
            match prim {
                0 => {
                    let mut i = 0;
                    while i < n - 2 {
                        idx.push((i as usize, i as usize + 1, i as usize + 2));
                        i += 3;
                    }
                }
                1 => {
                    let mut i = 0;
                    while i < n - 3 {
                        let i_ = i as usize;
                        idx.push((i_, i_ + 1, i_ + 2));
                        idx.push((i_, i_ + 2, i_ + 3));
                        i += 4;
                    }
                }
                2 => {
                    for i in 0..(n - 2).max(0) as usize {
                        idx.push(if i % 2 == 0 { (i, i + 1, i + 2) } else { (i + 1, i, i + 2) });
                    }
                }
                _ => {
                    let mut i = 0;
                    while i < n - 3 {
                        let i_ = i as usize;
                        idx.push((i_, i_ + 1, i_ + 3));
                        idx.push((i_, i_ + 3, i_ + 2));
                        i += 2;
                    }
                }
            }
            for (a, b, c) in idx {
                let p = |k: usize| verts[k].0.map(|x| x as f64 / 4096.0 * pos_scale);
                out.pos.push([p(a), p(b), p(c)]);
                out.uv.push([verts[a].1, verts[b].1, verts[c].1]);
                out.col.push([verts[a].2, verts[b].2, verts[c].2]);
            }
            verts.clear();
        };
        let (mut o, end) = (dl, dl + dl_size);
        'outer: while o + 4 <= end {
            let cmds = [d.u8_at(o)?, d.u8_at(o + 1)?, d.u8_at(o + 2)?, d.u8_at(o + 3)?];
            o += 4;
            for c in cmds {
                let Some(n) = gx_params(c) else {
                    break 'outer;
                };
                let mut w = [0u32; 32];
                for k in 0..n {
                    match d.u32_at(o + k * 4) {
                        Some(x) => w[k] = x,
                        None => break 'outer,
                    }
                }
                o += n * 4;
                match c {
                    0x40 => {
                        flush(&mut verts, prim, &mut out);
                        prim = w[0] & 3;
                    }
                    0x41 => flush(&mut verts, prim, &mut out),
                    0x20 => {
                        let x = w[0];
                        cur_c = [(x & 31) as f64 / 31.0, ((x >> 5) & 31) as f64 / 31.0, ((x >> 10) & 31) as f64 / 31.0];
                    }
                    0x21 if lit => cur_c = color,
                    0x22 => cur_uv = [sx(w[0] & 0xFFFF, 16) as f64 / 16.0, sx(w[0] >> 16, 16) as f64 / 16.0],
                    0x23..=0x28 => {
                        v = match c {
                            0x23 => [sx(w[0] & 0xFFFF, 16), sx(w[0] >> 16, 16), sx(w[1] & 0xFFFF, 16)],
                            0x24 => [sx(w[0] & 0x3FF, 10) << 6, sx((w[0] >> 10) & 0x3FF, 10) << 6, sx((w[0] >> 20) & 0x3FF, 10) << 6],
                            0x25 => [sx(w[0] & 0xFFFF, 16), sx(w[0] >> 16, 16), v[2]],
                            0x26 => [sx(w[0] & 0xFFFF, 16), v[1], sx(w[0] >> 16, 16)],
                            0x27 => [v[0], sx(w[0] & 0xFFFF, 16), sx(w[0] >> 16, 16)],
                            _ => [v[0] + sx(w[0] & 0x3FF, 10), v[1] + sx((w[0] >> 10) & 0x3FF, 10), v[2] + sx((w[0] >> 20) & 0x3FF, 10)],
                        };
                        verts.push((v, cur_uv, cur_c));
                    }
                    _ => {}
                }
            }
        }
        flush(&mut verts, prim, &mut out);
        Some(out)
    }
}

/// The models of an NSBMD, and its own textures if it has them.
pub fn load_models(d: &[u8]) -> Option<(Vec<Model>, Option<TexSet>)> {
    let b = blocks(d)?;
    let rc = Rc::new(d.to_vec());
    let mut models = Vec::new();
    if let Some(o) = block(&b, b"MDL0") {
        for (_name, v) in nitro_dict(d, o + 8)? {
            models.push(Model::new(rc.clone(), o + v.u32_at(0)? as usize)?);
        }
    }
    let tex = match block(&b, b"TEX0") {
        Some(o) => Some(TexSet::new(rc, o)?),
        None => None,
    };
    Some((models, tex))
}
