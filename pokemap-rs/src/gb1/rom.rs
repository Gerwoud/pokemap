//! A Game Boy Pokémon ROM of the first generation (Red, Blue, Yellow): banked addresses and where
//! the tables are (src/gb1/tables.rs, by the ROM's SHA-1). A port of backend/gb1/rom.py.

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

pub struct Gb1Rom {
    pub data: Vec<u8>,
    pub layout: Layout,
    pub title: String,
    pub game: &'static str,
    pub code: &'static str,
    pub version: u8,
}

pub fn sha1_hex(data: &[u8]) -> String {
    sha1_smol::Sha1::from(data).digest().to_string()
}

/// Whether these bytes are one of the Red, Blue or Yellow ROMs Better Town Map knows.
pub fn known(data: &[u8]) -> bool {
    data.len() <= GB_MAX && tables::layout(&sha1_hex(data)).is_some()
}

impl Gb1Rom {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let sha = sha1_hex(&data);
        let layout = tables::layout(&sha)
            .ok_or_else(|| format!("unknown Game Boy ROM (sha1 {sha}); only Pokémon Red, Blue and Yellow (USA, Europe)"))?;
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
