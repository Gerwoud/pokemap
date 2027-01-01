//! A small software rasterizer for DS map models, seen from above at an angle: a port of
//! backend/ds/raster.py that keeps numpy's arithmetic (float64 for positions and weights, float32
//! for the colour and height buffers), so the pictures match the Python server's.
//!
//! The camera looks down: x goes right, z goes down the image and y (height) decides which surface
//! is seen. Opaque triangles are drawn with a height buffer; translucent ones (water, shadows) are
//! blended over them afterwards, lowest first.

use std::rc::Rc;

use super::nsbmd::Image;

/// A texture coordinate as a texel. Every texture's side is a power of two (8 << n), so the
/// remainder is a mask: a division for each pixel would take a good part of the drawing.
#[inline(always)]
fn wrap(c: f64, size: usize, repeat: u32, flip: u32) -> usize {
    let c = c.floor() as i64;
    let size = size as i64;
    if repeat != 0 && size & (size - 1) == 0 {
        if flip != 0 {
            let m = c & (size * 2 - 1);
            return (if m >= size { size * 2 - 1 - m } else { m }) as usize;
        }
        return (c & (size - 1)) as usize;
    }
    if repeat == 0 {
        return c.clamp(0, size - 1) as usize;
    }
    if flip != 0 {
        let m = c.rem_euclid(size * 2);
        return (if m >= size { size * 2 - 1 - m } else { m }) as usize;
    }
    c.rem_euclid(size) as usize
}

type Tri3 = [[f64; 3]; 3];
type Uv3 = [[f64; 2]; 3];

struct Batch {
    pos: Vec<Tri3>,
    uv: Vec<Uv3>,
    col: Vec<Tri3>,
    tex: Option<Rc<Image>>,
    repeat: (u32, u32),
    flip: (u32, u32),
    alpha: f64,
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    x0: f64,
    z0: f64,
    tilt: f64,
    /// Pixels per world unit: 1, or less for a quick small picture.
    pub scale: f64,
    rgb: Vec<f32>,
    height: Vec<f32>,
    cover: Vec<bool>,
    translucent: Vec<Batch>,
    /// Only keep how high up the canvas anything is drawn, in `highest`.
    pub measure: bool,
    pub highest: f64,
}

/// np.cross(p1 - p0, p2 - p0)
fn normal(t: &Tri3) -> [f64; 3] {
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// np.linalg.norm of a vector of three
fn norm(n: &[f64; 3]) -> f64 {
    (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}

/// Whether a triangle faces up or down rather than sideways: |n.y| > share × |n|.
pub fn level(t: &Tri3, share: f64) -> bool {
    let n = normal(t);
    n[1].abs() > share * norm(&n)
}

/// The colour of a triangle whose corners all have the same one. Mixing three equal numbers can be off
/// in their last digit, so only where that can't change the rounded result.
fn same_colour(col: &Tri3) -> Option<[f32; 3]> {
    let sure = |c: f64| (c * (1.0 - 1e-12)) as f32 == (c * (1.0 + 1e-12)) as f32;
    (col[0] == col[1] && col[0] == col[2] && col[0].iter().all(|&c| sure(c))).then(|| col[0].map(|c| c as f32))
}

/// The part of a row, in pixels from `from` to `to`, where a triangle can be: where each of its three
/// weights (k + s × gx at the pixel's middle gx) isn't clearly negative. A little wide: the
/// pixels in it are still tested one by one.
fn span(weights: [(f64, f64); 3], from: i64, to: i64) -> (i64, i64) {
    let (mut lo, mut hi) = (from as f64, to as f64);
    for (k, s) in weights {
        let edge = (-2e-4 - k) / s;
        if s > 0.0 {
            lo = lo.max(edge - 1.5);
        } else if s < 0.0 {
            hi = hi.min(edge + 1.5);
        } else if k < -2e-4 {
            return (from, from);
        }
    }
    (lo.floor() as i64, (hi.ceil() as i64).min(to))
}

impl Canvas {
    /// An image of w × h pixels whose top-left pixel is at world (x0, z0) on the ground. tilt > 0
    /// views from the south at an angle: a point at height y moves up tilt × y.
    pub fn new(w: usize, h: usize, x0: f64, z0: f64, tilt: f64) -> Self {
        Canvas { w, h, x0, z0, tilt, scale: 1.0, rgb: vec![0.0; w * h * 3], height: vec![f32::NEG_INFINITY; w * h], cover: vec![false; w * h], translucent: Vec::new(), measure: false, highest: f64::INFINITY }
    }

    /// A canvas without pixels that only keeps how high up it anything is drawn.
    pub fn measuring(w: usize, h: usize, x0: f64, z0: f64, tilt: f64) -> Self {
        Canvas { w, h, measure: true, ..Canvas::new(0, 0, x0, z0, tilt) }
    }

    fn screen(&self, p: &[f64; 3]) -> (f64, f64) {
        ((p[0] - self.x0) * self.scale, (p[2] - self.tilt * p[1] - self.z0) * self.scale)
    }

    /// Triangles: pos in world units, uv in texels, col vertex colours.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, pos: Vec<Tri3>, uv: &[Uv3], col: &[Tri3], tex: Option<Rc<Image>>, repeat: (u32, u32), flip: (u32, u32), alpha: f64) {
        if pos.is_empty() {
            return;
        }
        // Keep only triangles that reach the canvas.
        let (w, h) = (self.w as f64, self.h as f64);
        let mut keep = Vec::with_capacity(pos.len());
        for (i, t) in pos.iter().enumerate() {
            let s = t.map(|p| self.screen(&p));
            let (xmax, xmin) = (s[0].0.max(s[1].0).max(s[2].0), s[0].0.min(s[1].0).min(s[2].0));
            let (zmax, zmin) = (s[0].1.max(s[1].1).max(s[2].1), s[0].1.min(s[1].1).min(s[2].1));
            if xmax > 0.0 && xmin < w && zmax > 0.0 && zmin < h {
                keep.push(i);
            }
        }
        if keep.is_empty() {
            return;
        }
        let mut b = Batch {
            pos: keep.iter().map(|&i| pos[i]).collect(),
            uv: keep.iter().map(|&i| uv[i]).collect(),
            col: keep.iter().map(|&i| col[i]).collect(),
            tex,
            repeat,
            flip,
            alpha,
        };
        let see_through = alpha < 0.99
            || b.tex.as_ref().is_some_and(|t| {
                let n = t.w * t.h;
                let part = (0..n).filter(|&i| t.px[i * 4 + 3] > 0 && t.px[i * 4 + 3] < 250).count();
                part as f64 / n as f64 > 0.2
            });
        if see_through {
            if self.tilt != 0.0 {
                // See-through upright faces (light shafts, shadow volumes) were edge-on from
                // straight above; seen at an angle they only leave pale streaks.
                let flat: Vec<usize> = (0..b.pos.len()).filter(|&i| level(&b.pos[i], 0.8)).collect();
                if flat.is_empty() {
                    return;
                }
                b.pos = flat.iter().map(|&i| b.pos[i]).collect();
                b.uv = flat.iter().map(|&i| b.uv[i]).collect();
                b.col = flat.iter().map(|&i| b.col[i]).collect();
            }
            if self.measure {
                self.measure_batch(&b);
                return;
            }
            self.translucent.push(b);
            return;
        }
        if self.measure {
            self.measure_batch(&b);
            return;
        }
        self.raster::<false>(&b);
    }

    fn measure_batch(&mut self, b: &Batch) {
        for t in &b.pos {
            for p in t {
                self.highest = self.highest.min(self.screen(p).1);
            }
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        let mut batches = std::mem::take(&mut self.translucent);
        let mean = |b: &Batch| {
            let s: f64 = b.pos.iter().map(|t| t[0][1] + t[1][1] + t[2][1]).sum();
            s / (b.pos.len() * 3) as f64
        };
        batches.sort_by(|a, b| mean(a).partial_cmp(&mean(b)).unwrap_or(std::cmp::Ordering::Equal));
        for b in &batches {
            self.raster::<true>(b);
        }
        let mut out = vec![0u8; self.w * self.h * 4];
        for ((px, rgb), &cover) in out.chunks_exact_mut(4).zip(self.rgb.chunks_exact(3)).zip(&self.cover) {
            for k in 0..3 {
                px[k] = (rgb[k] as i32).clamp(0, 255) as u8;
            }
            px[3] = if cover { 255 } else { 0 };
        }
        out
    }

    fn raster<const BLEND: bool>(&mut self, b: &Batch) {
        let (th, tw) = b.tex.as_ref().map(|t| (t.h, t.w)).unwrap_or((1, 1));
        let alpha32 = b.alpha as f32;
        let (keep_blend, tie) = (0.02f32, 1e-3f32);
        for i in 0..b.pos.len() {
            let t = &b.pos[i];
            let s = t.map(|p| self.screen(&p));
            let (ax, ay, bx, by, cx, cy) = (s[0].0, s[0].1, s[1].0, s[1].1, s[2].0, s[2].1);
            let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            if area.abs() < 1e-6 {
                continue; // a wall seen edge-on from above
            }
            let xa = (ax.min(bx).min(cx).floor() as i64).max(0);
            let xb = (ax.max(bx).max(cx).ceil() as i64).min(self.w as i64);
            let za = (ay.min(by).min(cy).floor() as i64).max(0);
            let zb = (ay.max(by).max(cy).ceil() as i64).min(self.h as i64);
            if xa >= xb || za >= zb {
                continue;
            }
            let (py0, py1, py2) = (t[0][1], t[1][1], t[2][1]);
            let uv = &b.uv[i];
            let col = &b.col[i];
            let one_colour = same_colour(col);
            for gzi in za..zb {
                let gz = gzi as f64 + 0.5;
                let (bz, cz, az) = (by - gz, cy - gz, ay - gz);
                let (from, to) = if area.abs() > 1.0 && xb - xa > 4 {
                    let w0 = ((bx * cz - cx * bz) / area, (by - cy) / area);
                    let w1 = ((cx * az - ax * cz) / area, (cy - ay) / area);
                    span([w0, w1, (1.0 - w0.0 - w1.0, -w0.1 - w1.1)], xa, xb)
                } else {
                    (xa, xb)
                };
                if from >= to {
                    continue;
                }
                let row = gzi as usize * self.w;
                let (from, to) = (from as usize, to as usize);
                let heights = &mut self.height[row + from..row + to];
                let covers = &mut self.cover[row + from..row + to];
                let colours = self.rgb[(row + from) * 3..(row + to) * 3].chunks_exact_mut(3);
                for (n, ((height, cover), out)) in heights.iter_mut().zip(covers).zip(colours).enumerate() {
                    let gx = (from + n) as f64 + 0.5;
                    let w0 = ((bx - gx) * cz - bz * (cx - gx)) / area;
                    let w1 = ((cx - gx) * az - cz * (ax - gx)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if !(w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4) {
                        continue;
                    }
                    let hgt = w0 * py0 + w1 * py1 + w2 * py2;
                    // Strictly higher wins, like the DS depth test: on a tie the first polygon drawn stays.
                    let vis = if BLEND { hgt >= (*height - 0.01f32) as f64 } else { hgt > (*height + tie) as f64 };
                    if !vis {
                        continue;
                    }
                    let (mut rgb, a) = match &b.tex {
                        Some(tex) => {
                            let u = w0 * uv[0][0] + w1 * uv[1][0] + w2 * uv[2][0];
                            let v = w0 * uv[0][1] + w1 * uv[1][1] + w2 * uv[2][1];
                            let tu = wrap(u, tw, b.repeat.0, b.flip.0);
                            let tv = wrap(v, th, b.repeat.1, b.flip.1);
                            let o = (tv * tw + tu) * 4;
                            let px = &tex.px[o..o + 4];
                            ([px[0] as f32, px[1] as f32, px[2] as f32], px[3] as f32 / 255.0 * alpha32)
                        }
                        None => ([255.0f32; 3], alpha32),
                    };
                    if if BLEND { !(a > keep_blend) } else { !(a >= 0.5) } {
                        continue;
                    }
                    match &one_colour {
                        Some(c) => (0..3).for_each(|k| rgb[k] *= c[k]),
                        None => (0..3).for_each(|k| rgb[k] *= (w0 * col[0][k] + w1 * col[1][k] + w2 * col[2][k]) as f32),
                    }
                    if BLEND {
                        for k in 0..3 {
                            let base = if *cover { out[k] } else { rgb[k] };
                            out[k] = base * (1.0 - a) + rgb[k] * a;
                        }
                    } else {
                        out.copy_from_slice(&rgb);
                        *height = hgt as f32;
                    }
                    *cover = true;
                }
            }
        }
    }
}
