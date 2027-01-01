//! A Game Boy Color Pokémon ROM (Gold, Silver, Crystal): banked addresses, the games' LZ
//! compression, their text, script commands, and where the tables are (src/gbc/tables.rs, by the
//! ROM's SHA-1). A port of backend/gbc/rom.py.

use super::tables;

pub struct Layout {
    pub addrs: &'static [(&'static str, u8, u16)],
    pub ints: &'static [(&'static str, i64)],
    pub strs: &'static [(&'static str, &'static str)],
    pub sets: &'static [(&'static str, &'static [u8])],
    pub tables: &'static [(&'static str, &'static [(u8, u8, u16)])],
    pub names: &'static [(&'static str, &'static [(u16, &'static str)])],
    pub save: &'static [(&'static str, u32)],
}

const GS_JUMPTEXT: u8 = 0x52;
const GS_WAITBUTTON: u8 = 0x53;
const GS_VERBOSEGIVEITEM: u8 = 0x9D;
const GS_SWARM: u8 = 0x9E;

pub struct GbcRom {
    pub data: Vec<u8>,
    pub layout: Layout,
    pub title: String,
    pub game: &'static str,
    pub code: &'static str,
    pub version: u8,
    pub crystal: bool,
    ops: Vec<(u8, usize)>,
}

pub fn known(data: &[u8]) -> bool {
    data.len() <= crate::gb1::rom::GB_MAX && tables::layout(&crate::gb1::rom::sha1_hex(data)).is_some()
}

/// For each command byte: the Gold/Silver command it is and how many bytes follow (0xFF: none).
fn script_ops(crystal: bool) -> Vec<(u8, usize)> {
    let args = tables::SCRIPT_ARGS;
    let n = args.len();
    (0..256usize)
        .map(|raw| {
            if !crystal {
                return if raw < n { (raw as u8, args[raw] as usize) } else { (0xFF, 0) };
            }
            match raw {
                r if r < 0x52 => (r as u8, args[r] as usize),
                0x52 => (GS_JUMPTEXT, 3),
                r if r <= 0x9E => ((r - 1) as u8, args[r - 1] as usize),
                0x9F => (GS_VERBOSEGIVEITEM, 2),
                0xA0 => (GS_SWARM, 3),
                r if r <= 0xA3 => ((r - 2) as u8, args[r - 2] as usize),
                r if r <= 0xA9 => (GS_WAITBUTTON, [1, 2, 2, 3, 1, 0][r - 0xA4]),
                _ => (0xFF, 0),
            }
        })
        .collect()
}

impl GbcRom {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let sha = crate::gb1::rom::sha1_hex(&data);
        let layout = tables::layout(&sha).ok_or_else(|| format!("unknown Game Boy Color ROM (sha1 {sha})"))?;
        let raw = &data[0x134..0x143];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let title = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        let crystal = layout.ints.iter().any(|(k, v)| *k == "Crystal" && *v != 0);
        let (game, code) = (Self::str_of(&layout, "game"), Self::str_of(&layout, "code"));
        let version = data[0x14C];
        Ok(GbcRom { data, layout, title, game, code, version, crystal, ops: script_ops(crystal) })
    }

    fn str_of(l: &Layout, k: &str) -> &'static str {
        l.strs.iter().find(|(n, _)| *n == k).map(|(_, v)| *v).unwrap_or("")
    }
    pub fn str(&self, k: &str) -> &'static str {
        Self::str_of(&self.layout, k)
    }
    pub fn has(&self, name: &str) -> bool {
        self.layout.addrs.iter().any(|(k, _, _)| *k == name)
    }
    pub fn addr_of(&self, name: &str) -> (u8, u16) {
        self.layout.addrs.iter().find(|(k, _, _)| *k == name).map(|(_, b, a)| (*b, *a)).unwrap_or_else(|| panic!("no {name}"))
    }
    pub fn at(&self, name: &str) -> usize {
        let (b, a) = self.addr_of(name);
        Self::offset(b, a)
    }
    pub fn bank(&self, name: &str) -> u8 {
        self.addr_of(name).0
    }
    pub fn int(&self, name: &str) -> Option<i64> {
        self.layout.ints.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }
    pub fn set(&self, name: &str) -> &'static [u8] {
        self.layout.sets.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or(&[])
    }
    pub fn table(&self, name: &str) -> &'static [(u8, u8, u16)] {
        self.layout.tables.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or(&[])
    }
    pub fn names(&self, name: &str) -> &'static [(u16, &'static str)] {
        self.layout.names.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or(&[])
    }

    pub fn offset(bank: u8, addr: u16) -> usize {
        if addr < 0x4000 { addr as usize } else { bank as usize * 0x4000 + (addr as usize - 0x4000) }
    }
    pub fn u16(&self, o: usize) -> u16 {
        self.data[o] as u16 | (self.data[o + 1] as u16) << 8
    }
    pub fn s8(&self, o: usize) -> i32 {
        self.data[o] as i8 as i32
    }
    pub fn ptr(&self, bank: u8, o: usize) -> usize {
        Self::offset(bank, self.u16(o))
    }
    /// A 3-byte bank + pointer ("dba") at o.
    pub fn far(&self, o: usize) -> usize {
        Self::offset(self.data[o], self.u16(o + 1))
    }
    /// The script command at o, as Gold and Silver number it, and how many bytes follow it.
    pub fn op(&self, o: usize) -> (u8, usize) {
        self.ops[self.data[o] as usize]
    }

    pub fn text(&self, o: usize, limit: usize) -> String {
        let mut out = String::new();
        for &b in self.data.iter().skip(o).take(limit) {
            if b == 0x50 {
                break;
            }
            out.push_str(char_of(b));
        }
        out
    }

    /// The Gold/Silver/Crystal LZ variant ("lz3").
    pub fn lz(&self, mut o: usize) -> Vec<u8> {
        let d = &self.data;
        let mut out: Vec<u8> = Vec::new();
        while d[o] != 0xFF {
            let b = d[o];
            let mut cmd = b >> 5;
            let n;
            if cmd == 7 {
                cmd = (b >> 2) & 7;
                n = ((((b & 3) as usize) << 8) | d[o + 1] as usize) + 1;
                o += 2;
            } else {
                n = (b & 31) as usize + 1;
                o += 1;
            }
            match cmd {
                0 => {
                    out.extend_from_slice(&d[o..o + n]);
                    o += n;
                }
                1 => {
                    out.extend(std::iter::repeat(d[o]).take(n));
                    o += 1;
                }
                2 => {
                    let pair = [d[o], d[o + 1]];
                    out.extend((0..n).map(|i| pair[i & 1]));
                    o += 2;
                }
                3 => out.extend(std::iter::repeat(0).take(n)),
                _ => {
                    let start: i64 = if d[o] & 0x80 != 0 {
                        let s = out.len() as i64 - (d[o] & 0x7F) as i64 - 1;
                        o += 1;
                        s
                    } else {
                        let s = ((d[o] as i64) << 8) | d[o + 1] as i64;
                        o += 2;
                        s
                    };
                    for i in 0..n as i64 {
                        let v = match cmd {
                            4 => out[py_index(start + i, out.len())],
                            5 => out[py_index(start + i, out.len())].reverse_bits(),
                            _ => out[py_index(start - i, out.len())],
                        };
                        out.push(v);
                    }
                }
            }
        }
        out
    }

    /// A Pokémon or trainer picture's real bank from the one its pointer stores (FixPicBank).
    pub fn pic_bank(&self, stored: u8) -> u8 {
        if self.has("PicsBanks") {
            let base = self.data[self.at("FixPicBank") + 3];
            return self.data[(self.at("PicsBanks") as i64 + stored as i64 - base as i64) as usize];
        }
        let fix = self.at("FixPicBankTable");
        (0..3).find(|i| self.data[fix + 2 * i] == stored).map(|i| self.data[fix + 2 * i + 1]).unwrap_or(stored)
    }

    pub fn dex_entry_bank(&self, sp: usize) -> u8 {
        if self.has("DexEntryBanks") {
            return self.data[self.at("DexEntryBanks") + ((sp - 1) >> 6)];
        }
        (self.int("DexEntryBank").unwrap() as usize + ((sp - 1) >> 6)) as u8
    }
}

/// A Python index into a list (negative counts from the end).
fn py_index(i: i64, len: usize) -> usize {
    if i < 0 { (len as i64 + i) as usize } else { i as usize }
}

pub fn char_of(b: u8) -> &'static str {
    match tables::CHARS.binary_search_by_key(&b, |(k, _)| *k) {
        Ok(i) => tables::CHARS[i].1,
        Err(_) => "",
    }
}
