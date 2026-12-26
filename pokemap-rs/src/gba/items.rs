//! Items lying on the ground and hidden, with names, descriptions and bag icons; TM names; all
//! tables found by their structure. A port of backend/gba/data/items.py.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::rom::{decode_text, lz77, py_title, Rom};

const ITEM_SIZE: usize = 44;
const MOVE_NAME_LEN: usize = 13;
const FLAG_HIDDEN_ITEMS_START: i64 = 0x3E8;

#[derive(Clone)]
pub struct ItemInfo {
    pub name: String,
    pub desc: String,
    pub price: u16,
    pub pocket: u8,
    pub hold: u8,
}

fn is_machine(s: &str) -> bool {
    s.len() == 4 && (s.starts_with("TM") || s.starts_with("HM")) && s[2..].chars().all(|c| c.is_ascii_digit())
}

fn pretty(name: &str) -> String {
    if is_machine(name) {
        return name.to_string();
    }
    let out = py_title(name).replace("'S", "'s").replace("Pp", "PP").replace("Hp", "HP").replace("Tm ", "TM ");
    // re.sub(r"\bX\b", "X", out): a lone x is X
    let chars: Vec<char> = out.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    chars.iter().enumerate().map(|(i, &c)| if (c == 'x' || c == 'X') && !word(if i > 0 { chars.get(i - 1) } else { None }) && !word(chars.get(i + 1)) { 'X' } else { c }).collect()
}

fn find(d: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    d.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

pub fn encode(s: &str) -> Vec<u8> {
    s.chars().map(|c| match c { ' ' => 0x00, 'A'..='Z' => 0xBB + (c as u8 - b'A'), 'a'..='z' => 0xD5 + (c as u8 - b'a'), '0'..='9' => 0xA1 + (c as u8 - b'0'), '-' => 0xAE, '.' => 0xAD, _ => 0x00 }).collect()
}

pub struct Items {
    pub items: BTreeMap<i64, ItemInfo>,
    pub move_names_base: Option<usize>,
    pub tm_moves: Vec<String>,
    icon_table: Option<usize>,
    pub ball_gfx_id: Option<i64>,
    pub by_map: Map<String, Value>,
}

impl Items {
    pub fn new(rom: &Rom) -> Self {
        let mut it = Items { items: Self::load_items(rom), move_names_base: None, tm_moves: vec![], icon_table: None, ball_gfx_id: None, by_map: Map::new() };
        it.load_tm_moves(rom);
        for info in it.items.values_mut() {
            if is_machine(&info.name) {
                let n = info.name[2..].parse::<usize>().unwrap() - 1 + if info.name.starts_with("HM") { 50 } else { 0 };
                if n < it.tm_moves.len() {
                    info.name = format!("{} {}", info.name, it.tm_moves[n]);
                }
            }
        }
        it.icon_table = it.find_icon_table(rom);
        for m in rom.maps_in_order() {
            let found = it.map_items(rom, m);
            if !found.is_empty() {
                it.by_map.insert(m.key(), json!(found));
            }
        }
        it
    }

    pub fn name(&self, item: i64) -> String {
        self.items.get(&item).map(|i| i.name.clone()).unwrap_or_else(|| format!("Item {item}"))
    }

    fn load_items(rom: &Rom) -> BTreeMap<i64, ItemInfo> {
        let d = &rom.data;
        let mut needle = encode("MASTER BALL");
        needle.push(0xFF);
        let mut p = find(d, &needle, 0);
        while let Some(at) = p {
            if rom.u16(at + 14) == 1 {
                break;
            }
            p = find(d, &needle, at + 1);
        }
        let Some(p) = p else { return BTreeMap::new() };
        let base = p - ITEM_SIZE;
        let mut items = BTreeMap::new();
        let mut misses = 0;
        for i in 1..512usize {
            let o = base + i * ITEM_SIZE;
            if o + ITEM_SIZE > d.len() || rom.u16(o + 14) as usize != i {
                misses += 1;
                if misses >= 48 {
                    break;
                }
                continue;
            }
            misses = 0;
            let mut name = decode_text(d, o, 14, true).unwrap_or_default().trim().to_string();
            if name.is_empty() {
                name = format!("Item {i}");
            }
            if i == 273 && name == "CASE" {
                name = "TM CASE".into();
            }
            let desc = rom.ptr(o + 20).and_then(|dp| decode_text(d, dp, 200, true)).unwrap_or_default();
            items.insert(i as i64, ItemInfo { name: pretty(&name), desc: desc.split_whitespace().collect::<Vec<_>>().join(" "),
                                              price: rom.u16(o + 16), pocket: d[o + 26], hold: d[o + 18] });
        }
        items
    }

    fn load_tm_moves(&mut self, rom: &Rom) {
        let d = &rom.data;
        let sig: Vec<u8> = [264u16, 337, 352].iter().flat_map(|v| v.to_le_bytes()).collect();
        let tm = find(d, &sig, 0);
        let mut pound = encode("POUND");
        pound.push(0xFF);
        let mut mv = find(d, &pound, 0);
        while let Some(at) = mv {
            if decode_text(d, at + MOVE_NAME_LEN, MOVE_NAME_LEN, false).as_deref() == Some("KARATE CHOP") {
                break;
            }
            mv = find(d, &pound, at + 1);
        }
        let (Some(tm), Some(mv)) = (tm, mv) else { return };
        let base = mv - MOVE_NAME_LEN;
        self.move_names_base = Some(base);
        self.tm_moves = (0..58).map(|k| {
            let m = rom.u16(tm + k * 2) as usize;
            py_title(&decode_text(d, base + m * MOVE_NAME_LEN, MOVE_NAME_LEN, false).unwrap_or_else(|| "?".into()))
        }).collect();
    }

    fn icon_run_ok(rom: &Rom, off: usize) -> bool {
        if off + 40 * 8 > rom.size() {
            return false;
        }
        (0..40).all(|k| match (rom.ptr(off + k * 8), rom.ptr(off + k * 8 + 4)) {
            (Some(pic), Some(pal)) => rom.data[pic] == 0x10 && rom.data.get(pal..pal + 4) == Some(&[0x10, 0x20, 0, 0][..]),
            _ => false,
        })
    }

    fn find_icon_table(&self, rom: &Rom) -> Option<usize> {
        (0..rom.size() / 4).find(|&i| {
            rom.ptr(i * 4).is_some_and(|t| rom.data.get(t..t + 4) == Some(&[0x10, 0x20, 0x01, 0x00][..])) && Self::icon_run_ok(rom, i * 4)
        }).map(|i| i * 4)
    }

    fn entry(&self, item: i64, qty: i64, hidden: bool) -> Value {
        let (name, desc) = self.items.get(&item).map(|i| (i.name.clone(), i.desc.clone())).unwrap_or_else(|| (format!("Item {item}"), String::new()));
        json!({"item": item, "name": name, "qty": qty, "hidden": hidden, "desc": desc})
    }

    fn map_items(&mut self, rom: &Rom, m: &super::rom::MapInfo) -> Vec<Value> {
        let d = &rom.data;
        let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
        let mut out = Vec::new();
        let (n_obj, n_bg) = (d[ev] as usize, d[ev + 3] as usize);
        let (objs, bgs) = (rom.ptr(ev + 4), rom.ptr(ev + 16));
        let mut ball_gfx: Vec<(i64, usize)> = Vec::new();
        if let (Some(objs), true) = (objs, n_obj < 128) {
            for i in 0..n_obj {
                let o = objs + i * 24;
                let Some(s) = rom.ptr(o + 16) else { continue };
                // finditem: setorcopyvar VAR_0x8000, item; setorcopyvar VAR_0x8001, amount; callstd STD_FIND_ITEM
                let ok = d.get(s..s + 12).is_some_and(|b| b[0] == 0x1A && b[1] == 0x00 && b[2] == 0x80 && b[5] == 0x1A && b[6] == 0x01 && b[7] == 0x80 && b[10] == 0x09 && b[11] == 0x01);
                if !ok {
                    continue;
                }
                let (item, qty) = (rom.u16(s + 3) as i64, rom.u16(s + 8) as i64);
                if !self.items.contains_key(&item) {
                    continue;
                }
                let (x, y) = (rom.u16(o + 4) as i16, rom.u16(o + 6) as i16);
                let g = d[o + 1] as i64;
                match ball_gfx.iter_mut().find(|e| e.0 == g) {
                    Some(e) => e.1 += 1,
                    None => ball_gfx.push((g, 1)),
                }
                let mut e = self.entry(item, qty, false);
                e["x"] = json!(x);
                e["y"] = json!(y);
                e["flag"] = json!(rom.u16(o + 20));
                out.push(e);
            }
        }
        if let (Some(bgs), true) = (bgs, n_bg < 128) {
            for i in 0..n_bg {
                let o = bgs + i * 12;
                let (x, y, kind) = (rom.u16(o) as i16, rom.u16(o + 2) as i16, d[o + 5]);
                if kind != 7 {
                    continue;
                }
                let item = rom.u16(o + 8) as i64;
                let (qty, flag) = if rom.frlg {
                    (match (d[o + 11] & 0x7F) as i64 { 0 => 1, q => q }, FLAG_HIDDEN_ITEMS_START + d[o + 10] as i64)
                } else {
                    (1, rom.u16(o + 10) as i64)
                };
                if self.items.contains_key(&item) {
                    let mut e = self.entry(item, qty, true);
                    e["x"] = json!(x);
                    e["y"] = json!(y);
                    e["flag"] = json!(flag);
                    out.push(e);
                }
            }
        }
        if !ball_gfx.is_empty() && self.ball_gfx_id.is_none() {
            // Counter.most_common(1): the most, the first seen on ties
            self.ball_gfx_id = ball_gfx.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|e| e.0);
        }
        out
    }

    /// A bag icon, 24×24.
    pub fn icon(&self, rom: &Rom, item: i64) -> Option<(usize, usize, Vec<u8>)> {
        let table = self.icon_table?;
        if !self.items.contains_key(&item) {
            return None;
        }
        let (pic, pal) = (rom.ptr(table + item as usize * 8)?, rom.ptr(table + item as usize * 8 + 4)?);
        let raw = lz77(&rom.data, pic)?;
        let palraw = lz77(&rom.data, pal)?;
        let pal: Vec<[u8; 3]> = palraw.chunks_exact(2).map(|c| {
            let v = u16::from_le_bytes([c[0], c[1]]) as u32;
            let f = |x: u32| ((x * 255 + 15) / 31) as u8;
            [f(v & 0x1F), f((v >> 5) & 0x1F), f((v >> 10) & 0x1F)]
        }).collect();
        if raw.len() < 288 {
            return None;
        }
        let pix: Vec<u8> = raw[..288].iter().flat_map(|&b| [b & 0xF, b >> 4]).collect();
        let mut out = vec![0u8; 24 * 24 * 4];
        for ty in 0..3 {
            for tx in 0..3 {
                for y in 0..8 {
                    for x in 0..8 {
                        let c = pix[((ty * 3 + tx) * 8 + y) * 8 + x] as usize;
                        let o = ((ty * 8 + y) * 24 + tx * 8 + x) * 4;
                        let rgb = pal.get(c).copied()?;
                        out[o..o + 3].copy_from_slice(&rgb);
                        out[o + 3] = if c == 0 { 0 } else { 255 };
                    }
                }
            }
        }
        Some((24, 24, out))
    }
}
