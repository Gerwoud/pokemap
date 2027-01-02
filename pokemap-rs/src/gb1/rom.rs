//! A Game Boy Pokémon ROM of the first generation (Red, Blue, Yellow): banked addresses and where
//! the tables are (src/gb1/tables.rs, by the ROM's SHA-1). A port of backend/gb1/rom.py.

use super::prints::PRINTS;
use super::tables;

pub struct Layout {
    pub addrs: &'static [(&'static str, u8, u16)],
    pub ints: &'static [(&'static str, i64)],
    pub strs: &'static [(&'static str, &'static str)],
    pub save: &'static [(&'static str, u32)],
}

impl Layout {
    pub fn addr(&self, name: &str) -> Option<(u8, u16)> {
        self.addrs.iter().find(|(k, _, _)| *k == name).map(|(_, b, a)| (*b, *a))
    }
    pub fn int(&self, name: &str) -> Option<i64> {
        self.ints.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }
    pub fn str(&self, name: &str) -> &'static str {
        self.strs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or("")
    }
}

/// The biggest Game Boy game read here, so a 256 MB DS game isn't fingerprinted to find out it isn't one.
pub const GB_MAX: usize = 2 << 20;

/// How much of a changed copy must be as in the original, in percent.
const ALIKE: usize = 70;

pub struct Gb1Rom {
    pub data: Vec<u8>,
    pub layout: Layout,
    pub title: String,
    pub game: &'static str,
    pub code: &'static str,
    pub version: u8,
}

/// The SHA-1 of the original a Game Boy game is, or is a changed copy of: a randomizer writes other
/// numbers in the same places, so most of the cartridge is as it was and every table is where it
/// was. In a translation or a game built anew nearly everything has moved.
pub fn original(data: &[u8]) -> Option<&'static str> {
    if data.len() < 0x8000 || data.len() > GB_MAX {
        return None;
    }
    let same = |at: u32, sum: u32| data.get(at as usize..at as usize + 32).is_some_and(|b| b.iter().fold(0x811C9DC5u32, |h, &x| (h ^ x as u32).wrapping_mul(0x01000193)) == sum);
    PRINTS.iter().filter(|p| data[0x134..].starts_with(p.1.as_bytes()) && data[0x14C] == p.2).find(|p| {
        p.3.iter().filter(|&&(at, sum)| same(at, sum)).count() * 100 >= p.3.len() * ALIKE
    }).map(|p| p.0)
}

/// Whether these bytes are Red, Blue or Yellow (USA, Europe), or a changed copy.
pub fn known(data: &[u8]) -> bool {
    original(data).and_then(tables::layout).is_some()
}

impl Gb1Rom {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let layout = original(&data).and_then(tables::layout).ok_or("unknown Game Boy ROM; only Pokémon Red, Blue and Yellow (USA, Europe)")?;
        let raw = &data[0x134..0x144];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let title = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        let (game, code) = (layout.str("game"), layout.str("code"));
        let version = data[0x14C];
        Ok(Gb1Rom { data, layout, title, game, code, version })
    }

    pub fn offset(bank: u8, addr: u16) -> usize {
        if addr < 0x4000 { addr as usize } else { bank as usize * 0x4000 + (addr as usize - 0x4000) }
    }
    pub fn has(&self, name: &str) -> bool {
        self.layout.addr(name).is_some()
    }
    pub fn at(&self, name: &str) -> usize {
        let (b, a) = self.layout.addr(name).unwrap_or_else(|| panic!("no {name} in this ROM's layout"));
        Self::offset(b, a)
    }
    pub fn bank(&self, name: &str) -> u8 {
        self.layout.addr(name).unwrap().0
    }
    /// A RAM or code address as the game's code writes it.
    pub fn addr(&self, name: &str) -> u16 {
        self.layout.addr(name).unwrap().1
    }
    pub fn int(&self, name: &str) -> i64 {
        self.layout.int(name).unwrap_or(0)
    }
    pub fn u8(&self, o: usize) -> u8 {
        self.data[o]
    }
    pub fn u16(&self, o: usize) -> u16 {
        self.data[o] as u16 | (self.data[o + 1] as u16) << 8
    }
    pub fn s8(&self, o: usize) -> i32 {
        self.data[o] as i8 as i32
    }
    /// The file offset a 2-byte pointer at o points to, in that bank.
    pub fn ptr(&self, bank: u8, o: usize) -> usize {
        Self::offset(bank, self.u16(o))
    }
}
