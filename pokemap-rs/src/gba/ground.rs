//! What each step of a GBA map is to someone walking, surfing or diving, for reach.rs: from the collision
//! and elevation in the map's blocks and the metatiles' behaviors (MB_... in pret's metatile_behaviors.h).

use super::places::{dive_to, DIVEABLE, NO_SURFACING};
use super::rom::{MapInfo, Rom};
use crate::reach::{Cell, Ground, DOWN, LEFT, RIGHT, UP};

const MAP_TYPE_UNDERWATER: u8 = 5;
const MB_WATERFALL: u16 = 0x13;
const SURFABLE: [u16; 6] = [0x10, 0x11, 0x12, 0x14, 0x15, 0x22]; // ponds to ocean, seaweed
const MB_CYCLING_ROAD_WATER: u16 = 0x1A; // FireRed and LeafGreen
// The sides you can't cross: MB_IMPASSABLE_EAST (0x30) to ..._SOUTHWEST (0x37)
const SHUT: [u8; 8] = [1 << RIGHT, 1 << LEFT, 1 << UP, 1 << DOWN, 1 << UP | 1 << RIGHT, 1 << UP | 1 << LEFT, 1 << DOWN | 1 << RIGHT, 1 << DOWN | 1 << LEFT];

pub fn cells(rom: &Rom, m: &MapInfo, encounters: &[u8]) -> Vec<Cell> {
    let beh = super::npcs::tile_behaviors(rom, m);
    (0..(m.width * m.height) as usize).map(|i| {
        let block = rom.u16(m.blocks_ptr + i * 2);
        let wall = (block >> 10) & 3 != 0;
        let wet = m.map_type != MAP_TYPE_UNDERWATER;
        let ground = match beh[i] {
            0x38 => Ground::Over(RIGHT),
            0x39 => Ground::Over(LEFT),
            0x3A => Ground::Over(UP),
            0x3B => Ground::Over(DOWN),
            _ if wall => Ground::Wall,
            MB_WATERFALL if wet => Ground::Waterfall,
            0x50 if wet => Ground::Current(RIGHT),
            0x51 if wet => Ground::Current(LEFT),
            0x52 if wet => Ground::Current(UP),
            0x53 if wet => Ground::Current(DOWN),
            b if wet && (SURFABLE.contains(&b) || (rom.frlg && b == MB_CYCLING_ROAD_WATER)) => Ground::Water,
            _ => Ground::Floor,
        };
        let shut = if (0x30..0x38).contains(&beh[i]) { SHUT[beh[i] as usize - 0x30] } else { 0 };
        Cell { ground, height: (block >> 12) as u8, shut, tile: 0, wild: if wall { 0 } else { encounters[i] } }
    }).collect()
}

type Dive = ((i32, i32), (String, i32, i32), bool); // from, to (map, x, y), down or up

/// Every step where you can dive or come up, and where that brings you.
pub fn dives(rom: &Rom, m: &MapInfo) -> Vec<Dive> {
    let beh = super::npcs::tile_behaviors(rom, m);
    let walk = super::npcs::walkable(rom, m);
    let mut out = Vec::new();
    for down in [true, false] {
        let Some((dest, fixed)) = dive_to(rom, m, down) else { continue };
        for i in 0..beh.len() {
            if !walk[i] || !(if down { DIVEABLE.contains(&beh[i]) } else { !NO_SURFACING.contains(&beh[i]) }) {
                continue;
            }
            let at = (i as i32 % m.width, i as i32 / m.width);
            let (x, y) = fixed.unwrap_or(at);
            if x < dest.width && y < dest.height {
                out.push((at, (dest.key(), x, y), down));
            }
        }
    }
    out
}
