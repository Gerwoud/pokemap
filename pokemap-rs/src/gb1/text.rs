//! Red, Blue and Yellow's text: names, and dialogue with its control codes and far text followed.
//! A port of backend/gb1/text.py and common/names.py.

use super::rom::Gb1Rom;

pub fn char_of(b: u8) -> &'static str {
    const LETTERS: [&str; 26] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
    const SMALL: [&str; 26] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z"];
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    match b {
        0x80..=0x99 => LETTERS[(b - 0x80) as usize],
        0xA0..=0xB9 => SMALL[(b - 0xA0) as usize],
        0xF6..=0xFF => DIGITS[(b - 0xF6) as usize],
        0x7F => " ", 0x9A => "(", 0x9B => ")", 0x9C => ":", 0x9D => ";", 0x9E => "[", 0x9F => "]", 0xBA => "é",
        0xBB => "'d", 0xBC => "'l", 0xBD => "'s", 0xBE => "'t", 0xBF => "'v", 0xE0 => "'", 0xE1 => "Pk", 0xE2 => "Mn",
        0xE3 => "-", 0xE4 => "'r", 0xE5 => "'m", 0xE6 => "?", 0xE7 => "!", 0xE8 => ".", 0xEF => "♂", 0xF0 => "¥",
        0xF1 => "×", 0xF2 => ".", 0xF3 => "/", 0xF4 => ",", 0xF5 => "♀", 0x70 => "‘", 0x71 => "’", 0x72 => "“",
        0x73 => "”", 0x75 => "…", 0x4A => "POKéMON", 0x52 => "PLAYER", 0x53 => "RIVAL", 0x54 => "POKé", 0x56 => "……",
        0x5B => "PC", 0x5C => "TM", 0x5D => "TRAINER", 0x5E => "ROCKET", 0x5F => ".", 0x4F => "\n", 0x51 => "\n\n",
        0x55 => "\n", 0x49 => "\n\n", 0x4E => "\n",
        _ => "",
    }
}

/// Characters up to "@" (0x50), at most `limit` bytes.
pub fn chars(rom: &Gb1Rom, o: usize, limit: usize) -> String {
    let mut out = String::new();
    for &b in rom.data.iter().skip(o).take(limit) {
        if b == 0x50 {
            break;
        }
        out.push_str(char_of(b));
    }
    out
}

/// `count` names ended by "@", one after the other.
pub fn names(rom: &Gb1Rom, at: usize, count: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(count);
    let mut o = at;
    for _ in 0..count {
        let end = o + rom.data[o..].iter().position(|&b| b == 0x50).unwrap();
        out.push(chars(rom, o, end - o + 1));
        o = end + 1;
    }
    out
}

/// Python's str.capitalize(): the first character upper case, the rest lower.
fn capitalize(w: &str) -> String {
    let mut cs = w.chars();
    match cs.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &cs.as_str().to_lowercase(),
        None => String::new(),
    }
}

/// "BUG CATCHER" -> "Bug Catcher"; "POTION" -> "Potion"; "HO-OH" -> "Ho-Oh"; "MR.MIME" -> "Mr. Mime".
pub fn nice_name(s: &str) -> String {
    const KEEP: [&str; 7] = ["TM", "HM", "PP", "HP", "S.S.", "PC", "GS"];
    let s = s.replace("POKé", "Poké");
    let mut words = Vec::new();
    for w in s.split(' ') {
        let is_machine = w.len() > 2 && (w.starts_with("TM") || w.starts_with("HM")) && w[2..].chars().all(|c| c.is_ascii_digit());
        if KEEP.contains(&w) || is_machine {
            words.push(w.to_string());
            continue;
        }
        // re.sub(r"\.(?=[A-Za-z])", ". ", w.capitalize())
        let cap: Vec<char> = capitalize(w).chars().collect();
        let mut spaced = Vec::new();
        for (i, &c) in cap.iter().enumerate() {
            spaced.push(c);
            if c == '.' && cap.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic()) {
                spaced.push(' ');
            }
        }
        // a small letter after "- ", ". " or "-" becomes capital
        let mut out = String::new();
        for (i, &c) in spaced.iter().enumerate() {
            let after = (i >= 2 && spaced[i - 1] == ' ' && (spaced[i - 2] == '-' || spaced[i - 2] == '.'))
                || (i >= 1 && spaced[i - 1] == '-');
            if after && c.is_ascii_lowercase() {
                out.push(c.to_ascii_uppercase());
            } else {
                out.push(c);
            }
        }
        words.push(out);
    }
    words.join(" ").replace("S. S. ", "S.S. ")
}

/// Text commands and how many bytes follow them (macros/scripts/text.asm).
fn tx_args(c: u8) -> Option<usize> {
    match c {
        0x01 => Some(2),
        0x02 => Some(3),
        0x03 => Some(2),
        0x04 => Some(4),
        0x09 => Some(3),
        0x0C => Some(1),
        0x05..=0x07 | 0x0A | 0x0B | 0x0D..=0x16 => Some(0),
        _ => None,
    }
}

fn tidy(out: &[String]) -> String {
    let joined: String = out.concat();
    let s = joined.replace("\n\n", "\x00").replace('\n', " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.replace('\x00', "\n").replace(" \n", "\n").replace("\n ", "\n")
}

fn is_alpha(s: &str) -> bool {
    !s.is_empty() && s.chars().all(char::is_alphabetic)
}

/// A text script as plain text, following text_far, up to its end or the first bit of code.
/// ram: what the game would have put at the addresses text_ram prints (names).
pub fn text_at(rom: &Gb1Rom, mut o: usize, depth: u32, ram: Option<&std::collections::HashMap<u16, String>>) -> String {
    let d = &rom.data;
    let mut out: Vec<String> = Vec::new();
    for _ in 0..64 {
        if o + 8 >= d.len() {
            break;
        }
        let c = d[o];
        if c == 0x00 {
            o += 1;
            while o < d.len() && d[o] != 0x50 {
                let b = d[o];
                if b == 0x57 || b == 0x58 {
                    return tidy(&out);
                }
                if b == 0x5F {
                    out.push(".".into());
                    return tidy(&out);
                }
                if matches!(b, 0x4E | 0x4F | 0x55 | 0x49) && out.len() > 1 && out[out.len() - 1] == "-" && is_alpha(&out[out.len() - 2]) {
                    out.pop(); // a word broken over two lines
                } else {
                    out.push(char_of(b).to_string());
                }
                o += 1;
            }
            o += 1;
        } else if c == 0x17 && depth < 4 {
            out.push(text_at(rom, Gb1Rom::offset(d[o + 3], rom.u16(o + 1)), depth + 1, ram));
            o += 4;
        } else if let Some(n) = tx_args(c) {
            let addr = rom.u16(o + 1);
            if c == 0x01 && ram.is_some_and(|r| r.contains_key(&addr)) {
                out.push(ram.unwrap()[&addr].clone());
            } else if matches!(c, 0x01 | 0x02 | 0x09) {
                out.push("…".into());
            }
            o += 1 + n;
        } else {
            break;
        }
    }
    tidy(&out)
}
