//! The terrain overlay every generation draws: walls, water and grass tinted, and an arrow on
//! each ledge for the way you jump. A port of backend/common/terrain.py.

const PX: usize = 8; // overlay pixels per step
const BLOCKED: [u8; 4] = [220, 60, 60, 95];
const WATER: [u8; 4] = [60, 150, 255, 120];
const GRASS: [u8; 4] = [90, 220, 90, 110];
const LEDGE: [u8; 4] = [255, 210, 60, 200];

/// A small triangle pointing `way`, PX × PX.
fn arrow(way: &str) -> [[bool; PX]; PX] {
    let mut down = [[false; PX]; PX];
    for i in 0..PX / 2 {
        for x in 1 + i..PX - 1 - i {
            down[2 + i][x] = true;
        }
    }
    let mut out = [[false; PX]; PX];
    for y in 0..PX {
        for x in 0..PX {
            out[y][x] = match way {
                "up" => down[PX - 1 - y][x],
                "right" => down[x][y],              // a.T
                "left" => down[PX - 1 - x][y],      // a.T[:, ::-1]
                _ => down[y][x],
            };
        }
    }
    out
}

/// The overlay, PX pixels a step: masks are h rows of w; ledges (y, x, way).
pub fn paint(w: usize, h: usize, blocked: &[bool], water: &[bool], grass: &[bool], ledges: &[(usize, usize, &str)]) -> (usize, usize, Vec<u8>) {
    let (bw, bh) = (w * PX, h * PX);
    let mut out = vec![0u8; bw * bh * 4];
    for i in 0..w * h {
        let c = if blocked[i] { BLOCKED } else if grass[i] { GRASS } else if water[i] { WATER } else { continue };
        let (x, y) = (i % w, i / w);
        for py in 0..PX {
            for px in 0..PX {
                let o = ((y * PX + py) * bw + x * PX + px) * 4;
                out[o..o + 4].copy_from_slice(&c);
            }
        }
    }
    for &(y, x, way) in ledges {
        let mask = arrow(way);
        for py in 0..PX {
            for px in 0..PX {
                let o = ((y * PX + py) * bw + x * PX + px) * 4;
                out[o..o + 4].copy_from_slice(if mask[py][px] { &LEDGE } else { &[0, 0, 0, 0] });
            }
        }
    }
    (bw, bh, out)
}
