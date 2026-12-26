//! Mirage Island (Ruby, Sapphire, Emerald): Route 130's other layout, the one with the island on
//! it, found as a second layout header of the same size and tilesets. A port of find_mirage in
//! backend/gba/maps/dive.py.

use super::rom::{Rom, ROM_BASE};

/// (Route 130's key, the blocks of its layout with Mirage Island on it), or None.
pub fn find_mirage(rom: &Rom) -> Option<(String, usize)> {
    if rom.frlg {
        return None;
    }
    let m = rom.maps_in_order().find(|x| x.name == "Route 130")?;
    let n = rom.size() / 4;
    for i in 0..n.saturating_sub(5) {
        if rom.word(i) == m.width as u32 && rom.word(i + 1) == m.height as u32
            && rom.word(i + 4) == m.primary as u32 + ROM_BASE && rom.word(i + 5) == m.secondary as u32 + ROM_BASE {
            let ptr = rom.word(i + 3).wrapping_sub(ROM_BASE) as usize;
            if ptr != m.blocks_ptr && ptr < rom.size() {
                return Some((m.key(), ptr));
            }
        }
    }
    None
}
