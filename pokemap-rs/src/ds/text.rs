//! The DS games' message files: Gen 4's (decode_msgs in backend/ds/maps.py, decode_names in
//! ds/people.py) and Gen 5's (backend/ds/text5.py).

use super::nds::Bytes;

/// A Gen 4 character, or "" for the ones PokéMap doesn't show.
pub fn gen4_char(c: u32) -> &'static str {
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const UPPER: [&str; 26] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
    const LOWER: [&str; 26] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z"];
    match c {
        0x121..=0x12A => DIGITS[(c - 0x121) as usize],
        0x12B..=0x144 => UPPER[(c - 0x12B) as usize],
        0x145..=0x15E => LOWER[(c - 0x145) as usize],
        0x1DE => " ",
        0x188 => "é",
        0x1AB => "!",
        0x1AC => "?",
        0x1AD => ",",
        0x1AE => ".",
        0x1AF => "…",
        0x1B1 => "/",
        0x1B2 => "‘",
        0x1B3 => "’",
        0x1B4 => "“",
        0x1B5 => "”",
        0x1B9 => "(",
        0x1BA => ")",
        0x1BB => "♂",
        0x1BC => "♀",
        0x1BD => "+",
        0x1BE => "-",
        0x1BF => "*",
        0x1C0 => "#",
        0x1C1 => "=",
        0x1C2 => "&",
        0x1C3 => "~",
        0x1C4 => ":",
        0x1C5 => ";",
        0xE000 | 0x25BC | 0x25BD => "\n",
        _ => "",
    }
}

/// One entry's codes, decrypted: (offset, length) and the text are both XOR-ed.
fn gen4_codes(d: &[u8], i: usize, seed: u32) -> Option<Vec<u32>> {
    let k = seed.wrapping_mul(0x2FD).wrapping_mul(i as u32 + 1) & 0xFFFF;
    let k2 = k | (k << 16);
    let off = (d.u32_at(4 + i * 8)? ^ k2) as usize;
    let ln = (d.u32_at(8 + i * 8)? ^ k2) as usize;
    let mut key = 0x91BD3u32.wrapping_mul(i as u32 + 1) & 0xFFFF;
    let mut codes = Vec::new();
    for j in 0..ln {
        if off + j * 2 + 2 > d.len() {
            break;
        }
        codes.push(d.u16_at(off + j * 2)? as u32 ^ key);
        key = (key + 0x493D) & 0xFFFF;
    }
    Some(codes)
}

/// A Gen 4 message file: entry table and text are both XOR-encrypted.
pub fn decode_msgs(d: &[u8]) -> Option<Vec<String>> {
    let count = d.u16_at(0)? as usize;
    let seed = d.u16_at(2)? as u32;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let codes = gen4_codes(d, i, seed)?;
        let mut s = String::new();
        let mut j = 0;
        while j < codes.len() {
            let c = codes[j];
            if c == 0xFFFF {
                break;
            }
            if c == 0xFFFE && j + 2 < codes.len() {
                j += 3 + codes[j + 2] as usize; // variable: command, arg count, args
                continue;
            }
            s.push_str(gen4_char(c));
            j += 1;
        }
        out.push(s);
    }
    Some(out)
}

/// Trainer names: like other text, but each packs 9-bit characters into 15 bits per word.
pub fn decode_names(d: &[u8]) -> Option<Vec<String>> {
    let count = d.u16_at(0)? as usize;
    let seed = d.u16_at(2)? as u32;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let k = seed.wrapping_mul(0x2FD).wrapping_mul(i as u32 + 1) & 0xFFFF;
        let k2 = k | (k << 16);
        let off = (d.u32_at(4 + i * 8)? ^ k2) as usize;
        let ln = (d.u32_at(8 + i * 8)? ^ k2) as usize;
        let mut key = 0x91BD3u32.wrapping_mul(i as u32 + 1) & 0xFFFF;
        let mut codes = Vec::with_capacity(ln.min(4096));
        for j in 0..ln {
            codes.push(d.u16_at(off + j * 2)? as u32 ^ key); // struct.error past the end, as in Python
            key = (key + 0x493D) & 0xFFFF;
        }
        let (mut bits, mut n) = (0u128, 0u32);
        let mut name = String::new();
        if codes.first() == Some(&0xF100) {
            for &w in &codes[1..] {
                bits |= ((w & 0x7FFF) as u128) << n;
                n += 15;
                while n >= 9 && bits & 0x1FF != 0x1FF {
                    name.push_str(gen4_char((bits & 0x1FF) as u32));
                    bits >>= 9;
                    n -= 9;
                }
                if n >= 9 {
                    break;
                }
            }
        }
        out.push(name.trim_matches(|c| c == ' ' || c == '-').to_string());
    }
    Some(out)
}

/// Gen 5 (Black/White) message files: UTF-16 text, each string XOR-ed with a rolling key that
/// starts from its last character.
pub fn decode_msgs5(d: &[u8]) -> Option<Vec<String>> {
    let n_sections = d.u16_at(0)?;
    let n_entries = d.u16_at(2)? as usize;
    let sec_off = d.u32_at(12)? as usize;
    if n_sections == 0 {
        return Some(vec![]);
    }
    let mut out = Vec::with_capacity(n_entries);
    for i in 0..n_entries {
        let off = d.u32_at(sec_off + 4 + i * 8)? as usize;
        let ln = d.u16_at(sec_off + 8 + i * 8)? as usize;
        let p = sec_off + off;
        if ln == 0 || p + ln * 2 > d.len() {
            out.push(String::new());
            continue;
        }
        let enc: Vec<u32> = (0..ln).map(|j| d.u16_at(p + j * 2).unwrap() as u32).collect();
        let mut key = enc[ln - 1] ^ 0xFFFF;
        let mut dec = vec![0u32; ln];
        for j in (0..ln).rev() {
            dec[j] = enc[j] ^ key;
            key = ((key >> 3) | (key << 13)) & 0xFFFF;
        }
        let mut s = String::new();
        let mut j = 0;
        while j < ln {
            let c = dec[j];
            if c == 0xFFFF {
                break;
            }
            if c == 0xFFFE {
                s.push('\n');
            } else if c == 0xF000 && j + 2 < ln {
                j += 3 + dec[j + 2] as usize; // control code: command, arg count, args
                continue;
            } else if !(0xD800..0xE000).contains(&c) {
                match c {
                    0x2467 => s.push('×'),
                    0x2469 => s.push('é'),
                    _ => s.push(char::from_u32(c).unwrap_or('\u{FFFD}')),
                }
            }
            j += 1;
        }
        out.push(s);
    }
    Some(out)
}

/// Python's str.strip(): whitespace off both ends.
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}
