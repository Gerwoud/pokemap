//! Gen 3 dialogue (signs, people, trainers): the whole English charset, line breaks, placeholders
//! like {PLAYER} and the control codes. A port of backend/gba/text.py.

use std::collections::HashMap;

pub fn char_of(b: u8) -> Option<&'static str> {
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const UPPER: [&str; 26] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
    const LOWER: [&str; 26] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z"];
    Some(match b {
        0xA1..=0xAA => DIGITS[(b - 0xA1) as usize],
        0xBB..=0xD4 => UPPER[(b - 0xBB) as usize],
        0xD5..=0xEE => LOWER[(b - 0xD5) as usize],
        0x00 => " ", 0x01 => "À", 0x02 => "Á", 0x03 => "Â", 0x04 => "Ç", 0x05 => "È", 0x06 => "É", 0x07 => "Ê", 0x08 => "Ë",
        0x09 => "Ì", 0x0B => "Î", 0x0C => "Ï", 0x0D => "Ò", 0x0E => "Ó", 0x0F => "Ô", 0x10 => "Œ", 0x11 => "Ù", 0x12 => "Ú",
        0x13 => "Û", 0x14 => "Ñ", 0x15 => "ß", 0x16 => "à", 0x17 => "á", 0x19 => "ç", 0x1A => "è", 0x1B => "é", 0x1C => "ê",
        0x1D => "ë", 0x1E => "ì", 0x20 => "î", 0x21 => "ï", 0x22 => "ò", 0x23 => "ó", 0x24 => "ô", 0x25 => "œ", 0x26 => "ù",
        0x27 => "ú", 0x28 => "û", 0x29 => "ñ", 0x2A => "º", 0x2B => "ª", 0x2D => "&", 0x2E => "+", 0x34 => "Lv", 0x35 => "=",
        0x36 => ";", 0x51 => "¿", 0x52 => "¡", 0x53 => "PK", 0x54 => "MN", 0x5A => "Í", 0x5B => "%", 0x5C => "(", 0x5D => ")",
        0x68 => "â", 0x6F => "í", 0x79 => "↑", 0x7A => "↓", 0x7B => "←", 0x7C => "→", 0x85 => "<", 0x86 => ">",
        0xAB => "!", 0xAC => "?", 0xAD => ".", 0xAE => "-", 0xAF => "·", 0xB0 => "…", 0xB1 => "“", 0xB2 => "”", 0xB3 => "‘",
        0xB4 => "’", 0xB5 => "♂", 0xB6 => "♀", 0xB7 => "₽", 0xB8 => ",", 0xB9 => "×", 0xBA => "/", 0xEF => "▶", 0xF0 => ":",
        0xF1 => "Ä", 0xF2 => "Ö", 0xF3 => "Ü", 0xF4 => "ä", 0xF5 => "ö", 0xF6 => "ü",
        _ => return None,
    })
}

fn control_args(code: u8) -> usize {
    match code { 0x01..=0x03 | 0x05 | 0x06 | 0x08 | 0x0C..=0x0E | 0x11..=0x14 => 1, 0x04 => 3, 0x0B | 0x10 => 2, _ => 0 }
}

/// A text box string; None where the bytes don't look like text. strvars fills STR_VAR_1-3.
pub fn decode_dialogue(data: &[u8], start: usize, limit: usize, version: &str, strvars: Option<&HashMap<u8, String>>) -> Option<String> {
    let mut out = String::new();
    let end = (start + limit).min(data.len());
    let mut i = start;
    let mut unknown = 0;
    let at = |i: usize| if i < end { data[i] } else { 0 };
    while i < end {
        let b = data[i];
        i += 1;
        match b {
            0xFF => {
                let t = out.trim().to_string();
                return (!t.is_empty() && unknown <= 2).then_some(t);
            }
            0xFE | 0xFA => out.push('\n'),
            0xFB => out.push_str("\n\n"),
            0xFD => {
                let ph = at(i);
                i += 1;
                match strvars.and_then(|s| s.get(&ph)) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(if ph == 7 && !version.is_empty() { version } else {
                        match ph { 1 => "{PLAYER}", 2..=4 => "…", 6 => "{RIVAL}", 7 => "{VERSION}", 8 => "AQUA", 9 => "MAGMA", 10 => "ARCHIE",
                                   11 => "MAXIE", 12 => "KYOGRE", 13 => "GROUDON", _ => "" }
                    }),
                }
            }
            0xFC => {
                let code = at(i);
                i += 1 + control_args(code);
            }
            0xF8 => {
                out.push_str(match at(i) { 0 => "A", 1 => "B", 2 => "L", 3 => "R", 4 => "START", 5 => "SELECT", 6..=9 => "+", _ => "" });
                i += 1;
            }
            0xF9 => i += 1,
            _ => match char_of(b) {
                Some(c) => out.push_str(c),
                None => unknown += 1,
            },
        }
    }
    None
}

pub fn version_name(code: &str) -> &'static str {
    match code.get(..3).unwrap_or("") { "BPR" => "FIRE RED", "BPG" => "LEAF GREEN", "AXV" => "RUBY", "AXP" => "SAPPHIRE", "BPE" => "EMERALD", _ => "" }
}

/// Paragraphs separated by blank lines; lines within a paragraph joined.
pub fn tidy(text: &str) -> String {
    text.split("\n\n")
        .map(|p| p.split('\n').map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .map(|p| p.replace("POKéMON", "Pokémon").replace("PKMN", "Pokémon"))
        .collect::<Vec<_>>()
        .join("\n\n")
}
