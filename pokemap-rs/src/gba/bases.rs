//! Ruby, Sapphire and Emerald's secret bases: the spots where Secret Power opens one, the 24 rooms they lead to and
//! every decoration, for the base editor. A port of backend/gba/data/secret_bases.py.

use serde_json::{json, Map, Value};

use super::dex::title_words;
use super::render::Renderer;
use super::rom::{decode_text, encode_text, find, Rom};

const DECOR_SIZE: usize = 32;
const KINDS: [&str; 6] = ["Red cave", "Brown cave", "Blue cave", "Yellow cave", "Tree", "Shrub"];
const PERMISSIONS: [&str; 5] = ["floor", "floor-pass", "floor-behind", "wall", "sprite"];
const SHAPES: [(usize, usize); 10] = [(1, 1), (2, 1), (3, 1), (4, 2), (2, 2), (1, 2), (1, 3), (2, 4), (3, 3), (3, 2)];
const CATEGORIES: [&str; 8] = ["Desk", "Chair", "Plant", "Ornament", "Mat", "Poster", "Doll", "Cushion"];
const COMPUTERS: [(u8, u8); 24] = [(1, 3), (5, 9), (1, 3), (7, 13), (2, 3), (9, 2), (13, 4), (1, 2), (1, 3), (1, 2), (3, 15), (3, 14),
                                   (9, 3), (8, 7), (3, 6), (5, 9), (2, 3), (5, 6), (15, 3), (4, 10), (3, 3), (1, 2), (7, 8), (9, 6)];

pub struct SecretBases {
    entrances: usize,
    group: usize,
    pub decorations: Vec<Value>,
    pub by_map: Map<String, Value>,
}

impl SecretBases {
    pub fn new(rom: &Rom) -> Option<Self> {
        if rom.frlg {
            return None;
        }
        let d = &rom.data;
        // the decorations: the first two entries are both "SMALL DESK"
        let name = encode_text("SMALL DESK");
        let mut table = None;
        let mut from = 0;
        while let Some(p) = find(d, &name, from) {
            from = p + name.len();
            if p == 0 {
                continue;
            }
            let o = p - 1;
            if rom.u8(o) == 0 && rom.u8(o + DECOR_SIZE) == 1 && d.get(o + DECOR_SIZE + 1..o + DECOR_SIZE + 1 + name.len()) == Some(&name[..]) {
                table = Some(o);
                break;
            }
        }
        let table = table?;
        let entrances = (0..d.len().saturating_sub(96)).find(|&o| COMPUTERS.iter().enumerate().all(|(k, &(x, y))| d[o + 4 * k + 1] == 0 && d[o + 4 * k + 2] == x && d[o + 4 * k + 3] == y))?;
        let group = rom.maps_in_order().find(|m| m.name == "Secret Base").map(|m| m.group).unwrap_or(25);
        let mut decorations = Vec::new();
        for i in 1..256usize {
            let o = table + DECOR_SIZE * i;
            if rom.u8(o) as usize != i {
                break;
            }
            let (perm, shape, cat) = (rom.u8(o + 17) as usize, rom.u8(o + 18) as usize, rom.u8(o + 19) as usize);
            let (w, h) = SHAPES.get(shape).copied().unwrap_or((1, 1));
            let sprite = PERMISSIONS.get(perm) == Some(&"sprite");
            let n = if sprite { 1 } else { w * h };
            let tiles: Vec<u16> = rom.ptr(o + 28).map(|t| (0..n).map(|k| rom.u16(t + k * 2)).collect()).unwrap_or_default();
            let desc = rom.ptr(o + 24).and_then(|p| decode_text(d, p, 200, true)).unwrap_or_default();
            let dname = decode_text(d, o + 1, 16, false).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Decoration {i}"));
            decorations.push(json!({"id": i, "name": title_words(&dname),
                "permission": PERMISSIONS.get(perm).copied().unwrap_or("floor"), "w": w, "h": h,
                "category": CATEGORIES.get(cat).copied().unwrap_or(""), "price": rom.u16(o + 20),
                "desc": desc.split_whitespace().collect::<Vec<_>>().join(" ").replace("POKéMON", "Pokémon"),
                "tiles": if sprite { vec![] } else { tiles.clone() },
                "sprite": if sprite { tiles.first().copied() } else { None }}));
        }
        let mut by_map = Map::new();
        for m in rom.maps_in_order() {
            let Some(ev) = rom.ptr(m.header_offset + 4) else { continue };
            let Some(bgs) = rom.ptr(ev + 16).filter(|_| rom.u8(ev + 3) < 128) else { continue };
            let mut spots = Vec::new();
            for i in 0..d[ev + 3] as usize {
                let o = bgs + 12 * i;
                if rom.u8(o + 5) != 8 {
                    continue;
                }
                let base = rom.u32(o + 8) as usize;
                let room = base / 10;
                if room >= COMPUTERS.len() {
                    continue;
                }
                spots.push(json!({"x": rom.u16(o) as i16, "y": rom.u16(o + 2) as i16, "id": base, "kind": KINDS[room / 4], "layout": room % 4 + 1}));
            }
            if !spots.is_empty() {
                by_map.insert(m.key(), json!(spots));
            }
        }
        Some(SecretBases { entrances, group, decorations, by_map })
    }

    pub fn room_map(&self, rom: &Rom, base: usize) -> Option<String> {
        let room = base / 10;
        if room >= COMPUTERS.len() {
            return None;
        }
        rom.map(&format!("{}.{}", self.group, rom.data[self.entrances + 4 * room])).map(|m| m.key())
    }

    pub fn room(&self, rom: &Rom, base: usize) -> Option<Value> {
        let key = self.room_map(rom, base)?;
        let m = rom.map(&key)?;
        let room = base / 10;
        let e = self.entrances + 4 * room;
        let blocks: Vec<u16> = (0..(m.width * m.height) as usize).map(|k| rom.u16(m.blocks_ptr + k * 2) & 0x3FF).collect();
        let beh = rom.metatile_behaviors(m);
        Some(json!({"id": base, "map": key, "kind": KINDS[room / 4], "layout": room % 4 + 1, "width": m.width, "height": m.height,
                    "computer": [rom.data[e + 2], rom.data[e + 3]], "blocks": blocks, "behaviors": beh.iter().take(1024).collect::<Vec<_>>(),
                    "maxDecorations": 16}))
    }

    /// The room's secondary metatiles (512 on), 32 a row.
    pub fn atlas(&self, rom: &Rom, drawing: &mut Renderer, base: usize) -> Option<(usize, usize, Vec<u8>)> {
        let m = rom.map(&self.room_map(rom, base)?)?;
        let mt = drawing.metatiles(rom, m.primary, m.secondary, None);
        let blocks: Vec<u16> = (512..1024).collect();
        let rgb = Renderer::compose(&mt, &blocks, 32, 16);
        Some((512, 256, rgb.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()))
    }
}
