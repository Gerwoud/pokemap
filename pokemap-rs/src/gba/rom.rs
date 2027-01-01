//! A Gen 3 ROM (FireRed, LeafGreen, Emerald, Ruby, Sapphire): nothing is fixed per revision; the
//! map group table and the region map's names are found by scanning the ROM for their structure.
//! A port of backend/gba/rom.py.

use std::collections::{BTreeMap, HashMap, HashSet};

pub const ROM_BASE: u32 = 0x0800_0000;
const FRLG_CODES: [&str; 2] = ["BPR", "BPG"];
const RSE_CODES: [&str; 3] = ["BPE", "AXV", "AXP"];

pub fn char_of(b: u8) -> Option<&'static str> {
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const UPPER: [&str; 26] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
    const LOWER: [&str; 26] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z"];
    Some(match b {
        0xA1..=0xAA => DIGITS[(b - 0xA1) as usize],
        0xBB..=0xD4 => UPPER[(b - 0xBB) as usize],
        0xD5..=0xEE => LOWER[(b - 0xD5) as usize],
        0x00 => " ", 0xAB => "!", 0xAC => "?", 0xAD => ".", 0xAE => "-", 0xB0 => "...", 0xB1 | 0xB2 => "\"", 0xB3 | 0xB4 => "'",
        0xB5 => "♂", 0xB6 => "♀", 0xB8 => ",", 0xBA => "/", 0x1B => "é", 0x5C => "(", 0x5D => ")", 0xB9 => ":", 0xFA | 0xFB | 0xFE => " ",
        0x2D => "&", 0x5A => "%",
        _ => return None,
    })
}

/// Gen 3 text up to 0xFF; None if an unknown byte comes first (unless lenient) or no end in reach.
pub fn decode_text(data: &[u8], start: usize, limit: usize, lenient: bool) -> Option<String> {
    let mut out = String::new();
    for &b in data.iter().take((start + limit).min(data.len())).skip(start) {
        if b == 0xFF {
            return Some(out);
        }
        if b == 0xFC {
            continue;
        }
        match char_of(b) {
            Some(c) => out.push_str(c),
            None if lenient => {}
            None => return None,
        }
    }
    None
}

/// The first `needle` in `data` at or after `from` (Python's bytes.find).
pub fn find(data: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    memchr::memmem::find(data.get(from..)?, needle).map(|p| p + from)
}

pub fn encode_text(s: &str) -> Vec<u8> {
    let mut out: Vec<u8> = s.chars().map(|c| {
        let cs = c.to_string();
        // the first byte that decodes to it (" " is 0x00)
        (0..=255u8).find(|&b| char_of(b) == Some(cs.as_str())).unwrap()
    }).collect();
    out.push(0xFF);
    out
}

/// Python's str.title(): a letter after a non-letter goes upper case, the others lower.
pub fn py_title(s: &str) -> String {
    let mut out = String::new();
    let mut prev_cased = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            if prev_cased { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
            prev_cased = true;
        } else {
            out.push(c);
            prev_cased = false;
        }
    }
    out
}

/// GBA BIOS LZ77 (type 0x10).
pub fn lz77(data: &[u8], off: usize) -> Option<Vec<u8>> {
    if *data.get(off)? != 0x10 {
        return None;
    }
    let size = data[off + 1] as usize | (data[off + 2] as usize) << 8 | (data[off + 3] as usize) << 16;
    let mut out: Vec<u8> = Vec::with_capacity(size);
    let mut src = off + 4;
    while out.len() < size {
        let flags = *data.get(src)?;
        src += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (0x80 >> bit) != 0 {
                let (b1, b2) = (*data.get(src)?, *data.get(src + 1)?);
                src += 2;
                let length = (b1 >> 4) as usize + 3;
                let disp = ((((b1 & 0xF) as usize) << 8) | b2 as usize) + 1;
                for _ in 0..length {
                    let v = *out.get(out.len().checked_sub(disp)?)?;
                    out.push(v);
                }
            } else {
                out.push(*data.get(src)?);
                src += 1;
            }
        }
    }
    out.truncate(size);
    Some(out)
}

#[derive(Clone)]
pub struct Connection {
    pub direction: u8,
    pub offset: i32,
    pub group: u8,
    pub num: u8,
}

#[derive(Clone)]
pub struct MapInfo {
    pub group: usize,
    pub num: usize,
    pub header_offset: usize,
    pub layout_offset: usize,
    pub width: i32,
    pub height: i32,
    pub blocks_ptr: usize,
    pub primary: usize,
    pub secondary: usize,
    pub mapsec: u8,
    pub map_type: u8,
    pub connections: Vec<Connection>,
    pub name: String,
}

impl MapInfo {
    pub fn key(&self) -> String {
        format!("{}.{}", self.group, self.num)
    }
}

pub struct Rom {
    pub data: Vec<u8>,
    pub title: String,
    pub code: String,
    pub version: u8,
    pub frlg: bool,
    pub emerald: bool,
    pub tiles_primary: usize,
    pub metatiles_primary: usize,
    pub pals_primary: usize,
    pub pals_total: usize,
    pub maps: BTreeMap<(usize, usize), MapInfo>,
    pub map_order: Vec<String>,
    pub mapsec_names: HashMap<u8, String>,
    pub encounter_behaviors: Option<(HashSet<u16>, HashSet<u16>)>,
}

impl Rom {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < 0x200 {
            return Err("too small".into());
        }
        let title = String::from_utf8_lossy(&data[0xA0..0xAC]).trim_end_matches('\0').to_string();
        let code = String::from_utf8_lossy(&data[0xAC..0xB0]).to_string();
        let head = code.get(..3).unwrap_or("");
        if !FRLG_CODES.contains(&head) && !RSE_CODES.contains(&head) {
            return Err(format!("Unsupported ROM {code:?}"));
        }
        let frlg = FRLG_CODES.contains(&head);
        let mut rom = Rom {
            version: data[0xBC], title, emerald: head == "BPE", frlg,
            tiles_primary: if frlg { 640 } else { 512 }, metatiles_primary: if frlg { 640 } else { 512 }, pals_primary: if frlg { 7 } else { 6 }, pals_total: 13,
            code, data, maps: BTreeMap::new(), map_order: vec![], mapsec_names: HashMap::new(), encounter_behaviors: None,
        };
        rom.load_maps()?;
        rom.load_names();
        Ok(rom)
    }

    pub fn size(&self) -> usize {
        self.data.len()
    }
    // Reads past the end give 0: a changed or damaged game can point anywhere.
    pub fn u8(&self, o: usize) -> u8 {
        self.data.get(o).copied().unwrap_or(0)
    }
    pub fn u16(&self, o: usize) -> u16 {
        self.data.get(o..o + 2).map_or(0, |b| u16::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn u32(&self, o: usize) -> u32 {
        self.data.get(o..o + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn s32(&self, o: usize) -> i32 {
        self.u32(o) as i32
    }
    pub fn word(&self, i: usize) -> u32 {
        self.u32(i * 4)
    }
    pub fn is_ptr(&self, v: u32) -> bool {
        v >= ROM_BASE && ((v - ROM_BASE) as usize) < self.size()
    }
    pub fn ptr(&self, o: usize) -> Option<usize> {
        if o + 4 > self.size() {
            return None;
        }
        let v = self.u32(o);
        self.is_ptr(v).then(|| (v - ROM_BASE) as usize)
    }
    pub fn map(&self, key: &str) -> Option<&MapInfo> {
        let (g, n) = key.split_once('.')?;
        self.maps.get(&(g.parse().ok()?, n.parse().ok()?))
    }
    pub fn maps_in_order(&self) -> impl Iterator<Item = &MapInfo> {
        self.maps.values()
    }

    fn tileset_ok(&self, off: Option<usize>, secondary: bool) -> bool {
        let Some(off) = off else { return false };
        if off & 3 != 0 || off + 24 > self.size() {
            return false;
        }
        if self.data[off] > 1 || self.data[off + 1] != secondary as u8 {
            return false;
        }
        [4, 8, 12].iter().all(|o| self.ptr(off + o).is_some())
    }

    fn layout_ok(&self, off: Option<usize>) -> bool {
        let Some(off) = off else { return false };
        if off & 3 != 0 || off + 24 > self.size() {
            return false;
        }
        let (w, h) = (self.s32(off), self.s32(off + 4));
        if !((1..=1024).contains(&w) && (1..=1024).contains(&h)) {
            return false;
        }
        let Some(blocks) = self.ptr(off + 12) else { return false };
        if blocks + (w * h * 2) as usize > self.size() {
            return false;
        }
        self.tileset_ok(self.ptr(off + 16), false) && self.tileset_ok(self.ptr(off + 20), true)
    }

    fn header_ok(&self, off: Option<usize>) -> bool {
        let Some(off) = off else { return false };
        if off & 3 != 0 || off + 28 > self.size() {
            return false;
        }
        self.layout_ok(self.ptr(off))
    }

    /// gMapGroups: four pointers in a row, the first to another pointer, whose first four groups
    /// each start with valid headers.
    fn find_map_groups(&self) -> Option<usize> {
        let n = self.size() / 4;
        let is_ptr = |i: usize| self.is_ptr(self.word(i));
        for i in 0..n.saturating_sub(8) {
            let w = self.word(i);
            if !(self.is_ptr(w) && w & 3 == 0 && is_ptr(i + 1) && is_ptr(i + 2) && is_ptr(i + 3)) {
                continue;
            }
            let target = ((w - ROM_BASE) >> 2) as usize;
            if target >= n || !(self.is_ptr(self.word(target)) && self.word(target) & 3 == 0) {
                continue;
            }
            if (0..4).all(|g| self.ptr((i + g) * 4).is_some_and(|gp| self.header_ok(self.ptr(gp)))) {
                return Some(i * 4);
            }
        }
        None
    }

    fn load_maps(&mut self) -> Result<(), String> {
        let table = self.find_map_groups().ok_or("Could not locate the map group table in this ROM")?;
        let mut group_ptrs = Vec::new();
        loop {
            match self.ptr(table + group_ptrs.len() * 4) {
                Some(gp) if self.header_ok(self.ptr(gp)) => group_ptrs.push(gp),
                _ => break,
            }
        }
        let starts: HashSet<usize> = group_ptrs.iter().copied().collect();
        for (gi, &gp) in group_ptrs.iter().enumerate() {
            let mut num = 0;
            loop {
                let entry = gp + num * 4;
                if num > 0 && starts.contains(&entry) {
                    break;
                }
                let hdr = self.ptr(entry);
                if !self.header_ok(hdr) {
                    break;
                }
                let m = self.read_map(gi, num, hdr.unwrap());
                self.map_order.push(m.key());
                self.maps.insert((gi, num), m);
                num += 1;
            }
        }
        Ok(())
    }

    fn read_map(&self, group: usize, num: usize, hdr: usize) -> MapInfo {
        let layout = self.ptr(hdr).unwrap();
        let mut conns = Vec::new();
        if let Some(cptr) = self.ptr(hdr + 12) {
            let count = self.s32(cptr);
            if let Some(arr) = self.ptr(cptr + 4) {
                if 0 < count && count < 32 {
                    for k in 0..count as usize {
                        let c = arr + k * 12;
                        conns.push(Connection { direction: self.u8(c), offset: self.s32(c + 4), group: self.u8(c + 8), num: self.u8(c + 9) });
                    }
                }
            }
        }
        MapInfo {
            group, num, header_offset: hdr, layout_offset: layout, width: self.s32(layout), height: self.s32(layout + 4),
            blocks_ptr: self.ptr(layout + 12).unwrap(), primary: self.ptr(layout + 16).unwrap(), secondary: self.ptr(layout + 20).unwrap(),
            mapsec: self.u8(hdr + 20), map_type: self.u8(hdr + 23), connections: conns, name: String::new(),
        }
    }

    fn find_bytes(&self, needle: &[u8], from: usize) -> Option<usize> {
        if from >= self.size() {
            return None;
        }
        find(&self.data, needle, from)
    }

    /// The region map's section names, found by their first two names.
    fn load_names(&mut self) {
        let (first, second, first_mapsec, stride, last) = if self.frlg {
            ("PALLET TOWN", "VIRIDIAN CITY", 0x58usize, 4usize, 0xC5usize)
        } else {
            ("LITTLEROOT TOWN", "OLDALE TOWN", 0, 8, 0xD5)
        };
        let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let plain = encode_text(first);
        // Ruby and Sapphire write a control code before the space: LITTLEROOT{NAME_END} TOWN.
        let coded: Vec<u8> = plain.iter().flat_map(|&b| if b == 0 { vec![0xFC, 0, 0] } else { vec![b] }).collect();
        let mut table = None;
        for needle in [plain, coded] {
            let mut pos = self.find_bytes(&needle, 0);
            while let (Some(p), None) = (pos, table) {
                let ptr_bytes = ((p as u32) + ROM_BASE).to_le_bytes();
                let mut r = self.find_bytes(&ptr_bytes, 0);
                while let Some(rf) = r {
                    let nxt = if rf % 4 == 0 { self.ptr(rf + stride) } else { None };
                    if nxt.and_then(|n| decode_text(&self.data, n, 64, false)).is_some_and(|s| words(&s) == second) {
                        table = Some(rf);
                        break;
                    }
                    r = self.find_bytes(&ptr_bytes, rf + 1);
                }
                pos = self.find_bytes(&needle, p + 1);
            }
        }
        if let Some(table) = table {
            for k in 0..last - first_mapsec {
                let Some(sp) = self.ptr(table + k * stride) else { break };
                let Some(s) = decode_text(&self.data, sp, 64, true) else { break };
                if !s.trim().is_empty() {
                    self.mapsec_names.insert((first_mapsec + k) as u8, words(&py_title(&s).replace("'S", "'s")));
                }
            }
        }
        let keys: Vec<(usize, usize)> = self.maps.keys().copied().collect();
        for k in &keys {
            let ms = self.maps[k].mapsec;
            let name = self.mapsec_names.get(&ms).cloned().unwrap_or_else(|| format!("Area {ms:#04x}"));
            self.maps.get_mut(k).unwrap().name = name;
        }
        if !self.frlg {
            for k in &keys {
                if self.maps[k].mapsec == 0x57 {
                    let n = self.name_via_warps(&self.maps[k].key(), &mut HashSet::new()).unwrap_or_else(|| "Building".into());
                    self.maps.get_mut(k).unwrap().name = n;
                }
            }
        }
    }

    fn name_via_warps(&self, key: &str, seen: &mut HashSet<String>) -> Option<String> {
        let mut seen2 = seen.clone();
        seen2.insert(key.to_string());
        let m = self.map(key)?;
        let ev = self.ptr(m.header_offset + 4)?;
        let warps = self.ptr(ev + 8)?;
        for i in 0..(self.data[ev + 1] as usize).min(64) {
            let (num, group) = (self.data[warps + i * 8 + 6], self.data[warps + i * 8 + 7]);
            let dk = format!("{group}.{num}");
            let Some(dest) = self.map(&dk) else { continue };
            if seen2.contains(&dk) {
                continue;
            }
            if dest.mapsec != 0x57 {
                return self.mapsec_names.get(&dest.mapsec).cloned();
            }
            if let Some(n) = self.name_via_warps(&dk, &mut seen2.clone()) {
                return Some(n);
            }
        }
        None
    }

    /// A tileset's metatile attributes (FRLG u32 at +0x14, RSE u16 at +0x10).
    fn attributes_ptr(&self, ts: usize) -> Option<usize> {
        let v = self.u32(ts + if self.frlg { 20 } else { 16 });
        (self.is_ptr(v) && v & 1 == 0).then(|| (v - ROM_BASE) as usize)
    }

    /// The attributes of all 1024 metatiles of a map's tileset pair.
    pub fn attributes(&self, m: &MapInfo) -> Vec<u32> {
        let mut out = vec![0u32; 1024];
        let size = if self.frlg { 4 } else { 2 };
        for (ts, first, count) in [(m.primary, 0, self.metatiles_primary), (m.secondary, self.metatiles_primary, 1024 - self.metatiles_primary)] {
            let Some(a) = self.attributes_ptr(ts) else { continue };
            let count = count.min((self.size() - a) / size);
            for k in 0..count {
                out[first + k] = if self.frlg { self.u32(a + 4 * k) } else { self.u16(a + 2 * k) as u32 };
            }
        }
        out
    }

    pub fn metatile_behaviors(&self, m: &MapInfo) -> Vec<u16> {
        self.attributes(m).iter().map(|&a| (a & if self.frlg { 0x1FF } else { 0xFF }) as u16).collect()
    }

    /// Each of the 1024 metatiles' encounter type: 0 none, 1 land, 2 water.
    pub fn metatile_encounters(&mut self, m_key: &str) -> Vec<u8> {
        let m = self.map(m_key).unwrap();
        if self.frlg {
            return self.attributes(m).iter().map(|&a| ((a >> 24) & 7) as u8).collect();
        }
        if self.encounter_behaviors.is_none() {
            self.encounter_behaviors = Some(self.find_tile_flags());
        }
        let m = self.map(m_key).unwrap();
        let beh = self.metatile_behaviors(m);
        let (enc, surf) = self.encounter_behaviors.as_ref().unwrap();
        beh.iter().map(|b| if surf.contains(b) && enc.contains(b) { 2 } else if enc.contains(b) { 1 } else { 0 }).collect()
    }

    /// RSE: sTileBitAttributes, one byte of flags per behavior, found by its pattern.
    fn find_tile_flags(&self) -> (HashSet<u16>, HashSet<u16>) {
        let d = &self.data;
        let mut i = 0;
        while i + 256 < self.size() {
            let t = &d[i..i + 256];
            i += 4;
            if !(t[2] == t[3] && t[0x10] == t[0x11] && t[0x11] == t[0x12] && t[2] != t[0] && t[0x10] != t[0] && t[0x10] != t[2]) {
                continue;
            }
            if t[..0xC0].iter().copied().max().unwrap() >= 8 || t[0] == 0 || t[2] & !t[0] == 0 {
                continue;
            }
            let enc = t[2] & !t[0];
            let surf = t[0x10] & !t[2];
            if surf == 0 || t[0x10] & enc == 0 {
                continue;
            }
            if t[7] != t[0] || t[8] != t[2] || t[0x13] != t[0] | surf {
                continue;
            }
            return ((0..0xF0u16).filter(|&b| t[b as usize] & enc != 0).collect(), (0..0xF0u16).filter(|&b| t[b as usize] & surf != 0).collect());
        }
        (HashSet::new(), HashSet::new())
    }
}

