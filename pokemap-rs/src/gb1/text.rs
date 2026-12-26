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
