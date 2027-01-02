//! The DS games' message files: Gen 4's (decode_msgs in backend/ds/maps.py, decode_names in
//! ds/people.py) and Gen 5's (backend/ds/text5.py).

use std::collections::HashMap;

use super::nds::Bytes;

/// A Gen 4 character, or "" for the ones Better Town Map doesn't show.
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

/// Entry i of a Gen 5 (Black/White) message file, decrypted: UTF-16 text, each string XOR-ed with
/// a rolling key that starts from its last character. None past the end, empty for a blank.
fn gen5_codes(d: &[u8], i: usize) -> Option<Vec<u32>> {
    if d.u16_at(0)? == 0 || i >= d.u16_at(2)? as usize {
        return None;
    }
    let sec_off = d.u32_at(12)? as usize;
    let p = sec_off + d.u32_at(sec_off + 4 + i * 8)? as usize;
    let ln = d.u16_at(sec_off + 8 + i * 8)? as usize;
    if ln == 0 || p + ln * 2 > d.len() {
        return Some(vec![]);
    }
    let mut codes: Vec<u32> = (0..ln).map(|j| d.u16_at(p + j * 2).unwrap() as u32).collect();
    let mut key = codes[ln - 1] ^ 0xFFFF;
    for c in codes.iter_mut().rev() {
        *c ^= key;
        key = ((key >> 3) | (key << 13)) & 0xFFFF;
    }
    Some(if codes[0] == PACKED { unpacked(&codes[1..]) } else { codes })
}

/// Trainers' names are packed: 9 bits a letter, all ones at the end.
const PACKED: u32 = 0xF100;

fn unpacked(words: &[u32]) -> Vec<u32> {
    let bit = |k: usize| words.get(k / 16).map_or(1, |w| w >> (k % 16) & 1);
    (0..words.len() * 16 / 9).map(|i| (0..9).map(|b| bit(i * 9 + b) << b).sum()).take_while(|&c| c != 0x1FF).collect()
}

/// A Gen 5 message file, without the control codes (names, pauses, colours).
pub fn decode_msgs5(d: &[u8]) -> Option<Vec<String>> {
    if d.u16_at(0)? == 0 {
        return Some(vec![]);
    }
    (0..d.u16_at(2)? as usize).map(|i| {
        let codes = gen5_codes(d, i)?;
        let mut s = String::new();
        let mut j = 0;
        while j < codes.len() {
            match codes[j] {
                0xFFFF => break,
                0xFFFE => s.push('\n'),
                0xF000 if j + 2 < codes.len() => {
                    j += 3 + codes[j + 2] as usize; // control code: command, arg count, args
                    continue;
                }
                0xD800..=0xDFFF => {}
                0x2467 => s.push('×'),
                0x2469 => s.push('é'),
                c => s.push(char::from_u32(c).unwrap_or('\u{FFFD}')),
            }
            j += 1;
        }
        Some(s)
    }).collect()
}

/// What someone says: entry i with the names filled in ("…" for one the script finds out as you
/// play), a blank line where the game clears its text box, and each paragraph on one line.
pub fn dialogue5(d: &[u8], i: usize, names: &HashMap<u16, String>) -> Option<String> {
    let codes = gen5_codes(d, i)?;
    let mut s = String::new();
    let mut j = 0;
    let mut quoted = false; // the games close “ with a straight "
    while j < codes.len() {
        match codes[j] {
            0xFFFF => break,
            0xFFFE => s.push('\n'),
            0x201C => {
                s.push('“');
                quoted = true;
            }
            0x22 if quoted => {
                s.push('”');
                quoted = false;
            }
            0xF000 if j + 2 < codes.len() => {
                let (kind, n) = (codes[j + 1], codes[j + 2] as usize);
                let blank = codes.get(j + 3).copied().unwrap_or(0) as u16;
                match kind {
                    0xBE01 => s.push('\n'), // wait, then an empty box; the line break follows
                    0x0100 => s.push_str(names.get(&blank).map_or("{PLAYER}", |n| n)),
                    0x0101..=0x02FF => s.push_str(names.get(&blank).map_or("…", |n| n)),
                    _ => {} // pauses, colours, sounds
                }
                j += 3 + n;
                continue;
            }
            0xD800..=0xDFFF => {}
            0x2467 => s.push('×'),
            0x2469 => s.push('é'),
            0x246D => s.push('♂'),
            0x246E => s.push('♀'),
            0x2486 => s.push_str("PK"),
            0x2487 => s.push_str("MN"),
            c => s.extend(char::from_u32(c)),
        }
        j += 1;
    }
    paragraphs(&s)
}

/// Each paragraph on one line, with a blank line between them; None if nothing is left.
fn paragraphs(s: &str) -> Option<String> {
    let paragraphs: Vec<String> = s.split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect();
    (!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"))
}

/// The same for Gen 4: the game clears its text box at 0x25BC.
pub fn dialogue4(d: &[u8], i: usize, names: &HashMap<u16, String>) -> Option<String> {
    if i >= d.u16_at(0)? as usize {
        return None;
    }
    let codes = gen4_codes(d, i, d.u16_at(2)? as u32)?;
    let mut s = String::new();
    let mut j = 0;
    while j < codes.len() {
        match codes[j] {
            0xFFFF => break,
            0xFFFE if j + 2 < codes.len() => {
                let (kind, n) = (codes[j + 1], codes[j + 2] as usize);
                let blank = codes.get(j + 3).copied().unwrap_or(0) as u16;
                match kind {
                    0x0103 => s.push_str(names.get(&blank).map_or("{PLAYER}", |n| n)),
                    0x0100..=0x01FF => s.push_str(names.get(&blank).map_or("…", |n| n)),
                    _ => {} // pauses, colours, sizes, sounds
                }
                j += 3 + n;
                continue;
            }
            0x25BC => s.push_str("\n\n"),
            0x1A8 => s.push('₽'),
            0x1D2 => s.push('%'),
            c => s.push_str(gen4_char(c)),
        }
        j += 1;
    }
    paragraphs(&s)
}

/// Python's str.strip(): whitespace off both ends.
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}
