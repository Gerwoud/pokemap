//! The DS cartridge's file system (FAT and FNT) and NARC archives: a port of backend/ds/nds.py.
//!
//! A DS cartridge holds a small file system: the FAT lists each file's start and end, the FNT
//! names them in folders. Pokémon games pack most data into NARC archives, each a list of
//! numbered sub-files.

use std::collections::HashMap;

/// Little-endian reads that give None past the end, as struct.error stops the Python reader.
pub trait Bytes {
    fn u8_at(&self, o: usize) -> Option<u8>;
    fn u16_at(&self, o: usize) -> Option<u16>;
    fn u32_at(&self, o: usize) -> Option<u32>;
    fn i16_at(&self, o: usize) -> Option<i16> {
        self.u16_at(o).map(|v| v as i16)
    }
    fn i32_at(&self, o: usize) -> Option<i32> {
        self.u32_at(o).map(|v| v as i32)
    }
    /// d[a:b] as Python slices it: cut at the end, empty when a >= b.
    fn cut(&self, a: usize, b: usize) -> &[u8];
}

impl Bytes for [u8] {
    fn u8_at(&self, o: usize) -> Option<u8> {
        self.get(o).copied()
    }
    fn u16_at(&self, o: usize) -> Option<u16> {
        let b = self.get(o..o.checked_add(2)?)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32_at(&self, o: usize) -> Option<u32> {
        let b = self.get(o..o.checked_add(4)?)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn cut(&self, a: usize, b: usize) -> &[u8] {
        let b = b.min(self.len());
        if a >= b {
            &[]
        } else {
            &self[a..b]
        }
    }
}

pub struct NdsRom {
    pub data: Vec<u8>,
    pub title: String,
    pub code: String,
    pub version: u8,
    pub fat: Vec<(u32, u32)>,
    pub paths: HashMap<String, usize>,
    arm9_off: usize,
    arm9_size: usize,
    arm9: Option<Vec<u8>>,
}

/// Whether a file is a DS game the engine might read (its header names a Pokémon game code).
pub fn known(data: &[u8]) -> bool {
    data.len() >= 0x200 && matches!(&data[0x0C..0x10], b"CPUE" | b"IPKE" | b"IPGE" | b"IRBO" | b"IRAO" | b"IREO" | b"IRDO")
}

impl NdsRom {
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < 0x200 {
            return Err("not a DS ROM".into());
        }
        let d = &data[..];
        let title = String::from_utf8_lossy(&d[0..12]).trim_end_matches('\0').to_string();
        let code = String::from_utf8_lossy(&d[0x0C..0x10]).to_string();
        let version = d[0x1E];
        let fnt = d.u32_at(0x40).unwrap() as usize;
        let fat = d.u32_at(0x48).unwrap() as usize;
        let fat_size = d.u32_at(0x4C).unwrap() as usize;
        let arm9_off = d.u32_at(0x20).unwrap() as usize;
        let arm9_size = d.u32_at(0x2C).unwrap() as usize;
        let mut entries = Vec::with_capacity(fat_size / 8);
        for i in 0..fat_size / 8 {
            let a = d.u32_at(fat + i * 8).ok_or("cut-off FAT")?;
            let b = d.u32_at(fat + i * 8 + 4).ok_or("cut-off FAT")?;
            entries.push((a, b));
        }
        let mut paths = HashMap::new();
        walk(d, fnt, 0xF000, "", &mut paths, 0).ok_or("cut-off file names")?;
        Ok(NdsRom { title, code, version, fat: entries, paths, arm9_off, arm9_size, arm9: None, data })
    }

    pub fn file_id(&self, id: usize) -> &[u8] {
        match self.fat.get(id) {
            Some(&(a, b)) => self.data.cut(a as usize, b as usize),
            None => &[],
        }
    }

    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.paths.get(path).map(|&id| self.file_id(id))
    }

    pub fn narc(&self, path: &str) -> Option<Narc> {
        let &id = self.paths.get(path)?;
        let &(a, b) = self.fat.get(id)?;
        if a >= b || b as usize > self.data.len() {
            return None;
        }
        // the archive's own end: a sub-file can't reach past its file
        let mut n = Narc::new(&self.data[..b as usize], a as usize)?;
        for f in n.files.iter_mut() {
            f.1 = f.1.min(b as usize).max(f.0.min(b as usize));
            f.0 = f.0.min(b as usize);
        }
        Some(n)
    }

    /// Sub-file i of an archive in this ROM.
    pub fn sub(&self, narc: &Narc, i: usize) -> Option<&[u8]> {
        narc.get(&self.data, i)
    }

    /// The main program, decompressed. HG/SS and B/W pack it with backwards LZ (BLZ); its module
    /// parameters say where the packed part ends (0 = not packed).
    pub fn arm9(&mut self) -> &[u8] {
        if self.arm9.is_none() {
            let raw = self.data.cut(self.arm9_off, self.arm9_off + self.arm9_size);
            let ram = self.data.u32_at(0x28).unwrap() as i64;
            let magic = b"\x21\x06\xc0\xde\xde\xc0\x06\x21";
            let i = memchr::memmem::find(raw, magic);
            let end = match i {
                Some(i) if i >= 8 => raw.u32_at(i - 8).unwrap_or(0) as i64,
                _ => 0,
            };
            let out = if end != 0 { blz_decompress(raw, (end - ram) as usize) } else { raw.to_vec() };
            self.arm9 = Some(out);
        }
        self.arm9.as_deref().unwrap()
    }

    pub fn arm9_ref(&self) -> &[u8] {
        self.arm9.as_deref().unwrap_or(&[])
    }
}

fn walk(d: &[u8], fnt: usize, dir_id: usize, prefix: &str, paths: &mut HashMap<String, usize>, depth: usize) -> Option<()> {
    if depth > 64 {
        return None;
    }
    let sub = d.u32_at(fnt + (dir_id & 0xFFF) * 8)? as usize;
    let first = d.u16_at(fnt + (dir_id & 0xFFF) * 8 + 4)? as usize;
    let (mut o, mut fid) = (fnt + sub, first);
    loop {
        let ln = d.u8_at(o)? as usize;
        o += 1;
        if ln == 0 {
            break;
        }
        let name: String = d.cut(o, o + (ln & 0x7F)).iter().map(|&b| b as char).collect();
        o += ln & 0x7F;
        if ln & 0x80 != 0 {
            let child = d.u16_at(o)? as usize;
            o += 2;
            walk(d, fnt, child, &format!("{prefix}{name}/"), paths, depth + 1)?;
        } else {
            paths.insert(format!("{prefix}{name}"), fid);
            fid += 1;
        }
    }
    Some(())
}

/// Undo the DS's backwards LZ: data before the packed part stays, the rest is unpacked from the
/// end towards the start.
pub fn blz_decompress(data: &[u8], end: usize) -> Vec<u8> {
    let (Some(enc), Some(extra)) = (data.u32_at(end.wrapping_sub(8)), data.u32_at(end.wrapping_sub(4))) else {
        return data.to_vec();
    };
    let (enc_len, hdr_len) = ((enc & 0xFFFFFF) as usize, (enc >> 24) as usize);
    if end > data.len() || enc_len > end || hdr_len > enc_len {
        return data.to_vec();
    }
    let start = end - enc_len;
    let mut out = data[..end].to_vec();
    out.resize(end + extra as usize, 0);
    let (mut src, mut dst) = (end - hdr_len, end + extra as usize);
    while src > start {
        src -= 1;
        let mut flags = data[src];
        for _ in 0..8 {
            if src <= start {
                break;
            }
            if flags & 0x80 != 0 {
                if src < 2 {
                    return data.to_vec();
                }
                src -= 2;
                let v = data[src] as usize | (data[src + 1] as usize) << 8;
                let (disp, n) = ((v & 0xFFF) + 3, (v >> 12) + 3);
                for _ in 0..n {
                    if dst == 0 || dst - 1 + disp >= out.len() {
                        return data.to_vec(); // not BLZ after all
                    }
                    dst -= 1;
                    out[dst] = out[dst + disp];
                }
            } else {
                if src == 0 || dst == 0 {
                    return data.to_vec();
                }
                src -= 1;
                dst -= 1;
                out[dst] = data[src];
            }
            flags <<= 1;
        }
    }
    out.extend_from_slice(&data[end..]);
    out
}

/// A NARC archive: numbered sub-files, kept as where each lies in the ROM.
#[derive(Clone, Default)]
pub struct Narc {
    pub files: Vec<(usize, usize)>,
}

impl Narc {
    /// The archive in `data[at..]`, its sub-files' places counted from `at`.
    pub fn new(data: &[u8], at: usize) -> Option<Self> {
        let d = &data[at..];
        if d.get(..4)? != b"NARC" {
            return None;
        }
        let o = d.u16_at(0x0C)? as usize;
        if d.get(o..o + 4)? != b"BTAF" {
            return None;
        }
        let fat_size = d.u32_at(o + 4)? as usize;
        let count = d.u16_at(o + 8)? as usize;
        let mut p = o.checked_add(fat_size)?;
        p = p.checked_add(d.u32_at(p.checked_add(4)?)? as usize)?; // skip BTNF (names)
        if d.get(p..p + 4)? != b"GMIF" {
            return None;
        }
        let base = p + 8;
        let mut files = Vec::with_capacity(count);
        for i in 0..count {
            let a = d.u32_at(o + 12 + i * 8)? as usize;
            let b = d.u32_at(o + 12 + i * 8 + 4)? as usize;
            // a slice as Python cuts it: at the archive's end, empty when backwards
            let (s, e) = (at.saturating_add(base).saturating_add(a).min(data.len()), at.saturating_add(base).saturating_add(b).min(data.len()));
            files.push((s, e.max(s)));
        }
        Some(Narc { files })
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Sub-file i of the ROM's bytes, or None past the end (Python's IndexError).
    pub fn get<'a>(&self, data: &'a [u8], i: usize) -> Option<&'a [u8]> {
        self.files.get(i).map(|&(a, b)| &data[a..b])
    }
}
