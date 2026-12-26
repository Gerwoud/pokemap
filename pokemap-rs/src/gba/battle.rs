//! What the team simulator needs: move data, the type chart, base stats and learnsets, every
//! trainer's team as the game builds it, and the trainers' AI scripts. A port of
//! backend/gba/data/battle.py and battle_ai.py.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use super::dex::Dex;
use super::items::ItemInfo;
use super::rom::{decode_text, encode_text, find, Rom, ROM_BASE};
use super::trainers::Trainers;

const MOVE_SIZE: usize = 12;
const STATS_SIZE: usize = 28;
const TRAINER_SIZE: usize = 40;
const MAX_MOVE: i64 = 354;
const NUM_TMS: usize = 50;
const SPECIES_NAME_LEN: usize = 11;

// ---------- the AI scripts ----------
const FLAGS: usize = 32;
const GOTO: u8 = 0x59;
const END: u8 = 0x5A;
const LAST: u8 = 0x62;

fn ai_args(op: u8) -> &'static str {
    match op {
        0x00..=0x03 | 0x11..=0x14 | 0x26..=0x29 | 0x31 | 0x37 | 0x38 | 0x44 | 0x5B | 0x61 => "bp",
        0x04 | 0x22 | 0x25 | 0x2C | 0x2F | 0x48..=0x4B | 0x4D | 0x51 => "b",
        0x05..=0x08 | 0x41..=0x43 => "bbp",
        0x09..=0x10 | 0x34 | 0x35 => "bwp",
        0x15..=0x18 => "vp",
        0x19 | 0x1A => "hp",
        0x1B | 0x1C => "Bp",
        0x1D | 0x1E => "Hp",
        0x1F | 0x20 | 0x3D | 0x3E | 0x46 | 0x58 | 0x59 | 0x5C..=0x5E => "p",
        0x39..=0x3C => "bbbp",
        0x3F | 0x40 | 0x62 => "bhp",
        0x5F | 0x60 => "bb",
        _ => "",
    }
}

fn find_scripts(d: &[u8]) -> Option<Vec<usize>> {
    let le = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap());
    let mut at = 0;
    while at + FLAGS * 4 < d.len() {
        let first = ROM_BASE + (at + FLAGS * 4) as u32;
        if d[at + 3] == 8 && le(at) == first {
            let starts: Vec<u32> = (0..FLAGS).map(|k| le(at + k * 4)).collect();
            let mid: BTreeSet<u32> = starts[10..29].iter().copied().collect();
            if starts.iter().all(|&x| first <= x && x < first + 0x4000) && mid.len() == 1 {
                return Some(starts.iter().map(|&x| (x - ROM_BASE) as usize).collect());
            }
        }
        at += 4;
    }
    None
}

fn read_list(d: &[u8], mut at: usize, size: usize) -> Vec<u64> {
    let stop = (1u64 << (8 * size)) - 1;
    let mut out = Vec::new();
    loop {
        let Some(b) = d.get(at..at + size) else { break };
        let n = b.iter().rev().fold(0u64, |a, &x| a << 8 | x as u64);
        if n == stop {
            break;
        }
        out.push(n);
        at += size;
    }
    out
}

enum Arg {
    Num(u64),
    List(Vec<u64>),
    To(i64),
}

fn read_ai(d: &[u8]) -> Option<Map<String, Value>> {
    let starts = find_scripts(d)?;
    let mut seen: BTreeMap<usize, (u8, Vec<Arg>)> = BTreeMap::new();
    let mut todo: Vec<usize> = starts.clone();
    while let Some(mut at) = todo.pop() {
        while !seen.contains_key(&at) {
            let op = *d.get(at)?;
            if op > LAST {
                return None;
            }
            let mut args = Vec::new();
            let mut i = at + 1;
            for kind in ai_args(op).chars() {
                let size = match kind { 'b' => 1, 'h' => 2, _ => 4 };
                let n = d.get(i..i + size)?.iter().rev().fold(0u64, |a, &x| a << 8 | x as u64);
                i += size;
                args.push(match kind {
                    'p' => {
                        let to = if n != 0 { n as i64 - ROM_BASE as i64 } else { -1 };
                        if to >= 0 {
                            todo.push(to as usize);
                        }
                        Arg::To(to)
                    }
                    'B' | 'H' => Arg::List(read_list(d, (n as i64 - ROM_BASE as i64).max(0) as usize, if kind == 'B' { 1 } else { 2 })),
                    _ => Arg::Num(n),
                });
            }
            seen.insert(at, (op, args));
            if op == GOTO || op == END {
                break;
            }
            at = i;
        }
    }
    let index: BTreeMap<usize, i64> = seen.keys().enumerate().map(|(k, &at)| (at, k as i64)).collect();
    let idx = |to: i64| if to < 0 { Some(-1) } else { index.get(&(to as usize)).copied() };
    let code: Vec<Value> = seen.values().map(|(op, args)| {
        let mut row = vec![json!(op)];
        for a in args {
            row.push(match a { Arg::Num(n) => json!(n), Arg::List(l) => json!(l), Arg::To(t) => json!(idx(*t)) });
        }
        Value::Array(row)
    }).collect();
    let mut out = Map::new();
    out.insert("start".into(), json!(starts.iter().map(|&s| index[&s]).collect::<Vec<_>>()));
    out.insert("code".into(), json!(code));
    Some(out)
}

// ---------- the data ----------
pub fn battle_json(rom: &Rom, dex: &mut Dex, trainers: &Trainers, items: &BTreeMap<i64, ItemInfo>) -> Option<Value> {
    let d = &rom.data;
    let (stats, moves_base) = (dex.stats?, dex.moves?);
    let bulba = encode_text("BULBASAUR");
    let mut at = find(d, &bulba, 0);
    let mut names_base = None;
    while let Some(a) = at {
        if decode_text(d, a + SPECIES_NAME_LEN, SPECIES_NAME_LEN, false).as_deref() == Some("IVYSAUR") {
            names_base = Some(a - SPECIES_NAME_LEN);
            break;
        }
        at = find(d, &bulba, a + 1);
    }
    let names_base = names_base?;
    let holds: Map<String, Value> = items.iter().filter(|(_, v)| v.hold != 0).map(|(k, v)| (k.to_string(), json!(v.hold))).collect();
    let mut ai = read_ai(d);
    if let Some(ai) = ai.as_mut() {
        ai.insert("kanto".into(), json!(matches!(rom.code.get(..3), Some("BPR") | Some("BPG"))));
        let at = moves_base + 0xFFFF * MOVE_SIZE;
        ai.insert("noMove".into(), json!(if at + 3 <= d.len() { d[at..at + 3].to_vec() } else { vec![0, 0, 0] }));
    }
    // the type chart, in the ROM's order (the game rounds down after each)
    let mut at = find(d, &[0, 5, 5, 0, 8, 5, 10, 10, 5], 0)?;
    let mut chart = Vec::new();
    while d[at] != 0xFF {
        if d[at] != 0xFE {
            chart.push(json!(d[at..at + 3].to_vec()));
        }
        at += 3;
    }
    let mut moves = Map::new();
    for m in 1..=MAX_MOVE {
        let b = &d[moves_base + m as usize * MOVE_SIZE..moves_base + m as usize * MOVE_SIZE + 9];
        moves.insert(m.to_string(), json!({"name": dex.move_name(rom, m), "effect": b[0], "power": b[1], "type": b[2], "acc": b[3], "pp": b[4],
                                           "chance": b[5], "target": b[6], "prio": b[7] as i8, "flags": b[8]}));
    }
    let level_moves = |dex: &Dex, sp: i64| -> Vec<(i64, i64)> {
        dex.learnset(rom, sp).iter().map(|m| (m["level"].as_i64().unwrap(), m["id"].as_i64().unwrap())).collect()
    };
    let mut species = Map::new();
    for sp in 1..dex.count {
        if !dex.valid(rom, sp) {
            continue;
        }
        let o = stats + sp as usize * STATS_SIZE;
        let weight = dex.entries.map(|e| rom.u16(e + dex.national_no(rom, sp) as usize * dex.entry_size + 14)).unwrap_or(0);
        let tmhm = dex.tmhm(rom, sp);
        let detail = dex.detail(rom, sp).unwrap();
        let other: BTreeSet<i64> = tmhm.iter().chain(detail["eggMoves"].as_array().unwrap()).map(|m| m["id"].as_i64().unwrap()).collect();
        let tms: Vec<i64> = tmhm.iter().filter_map(|m| m["tm"].as_str().unwrap().strip_prefix("TM").map(|n| n.parse::<i64>().unwrap())).collect();
        let evo = |pick: &dyn Fn(u16) -> bool| -> Map<String, Value> {
            let mut out = Map::new();
            for k in 0..5 {
                let Some(base) = dex.evolutions else { break };
                let e = base + sp as usize * 40 + k * 8;
                let (method, param, target) = (rom.u16(e), rom.u16(e + 2), rom.u16(e + 4));
                if target != 0 && pick(method) {
                    out.insert(target.to_string(), json!(param));
                }
            }
            out
        };
        species.insert(sp.to_string(), json!({
            "name": detail["name"], "stats": d[o..o + 6].to_vec(), "types": d[o + 6..o + 8].to_vec(),
            "abilities": d[o + 22..o + 24].iter().filter(|&&a| a != 0).collect::<Vec<_>>(),
            "gender": d[o + 16], "growth": d[o + 19], "expYield": d[o + 9], "weight": weight,
            "learn": level_moves(dex, sp).iter().map(|&(l, m)| json!([l, m])).collect::<Vec<_>>(),
            "other": other, "tms": tms,
            "evolves": dex.evo_list(rom, sp).iter().map(|e| e["species"].clone()).collect::<Vec<_>>(),
            "evolvesAt": evo(&|m| matches!(m, 4 | 8..=13)), "evolvesBy": evo(&|m| m == 7),
        }));
    }
    let raw_sum = |at: usize, most: usize| -> u64 {
        let s = &d[at..at + most];
        let end = s.iter().position(|&b| b == 0xFF).unwrap_or(most);
        s[..end].iter().map(|&b| b as u64).sum()
    };
    let mut teams = Map::new();
    for t in 1..trainers.count {
        let o = trainers.table + t * TRAINER_SIZE;
        if !Trainers::entry_ok(rom, o) {
            continue;
        }
        let (flags, gender_music, size, party) = (d[o], d[o + 2], d[o + 32] as usize, rom.ptr(o + 36).unwrap_or(0));
        let stride = if flags & 1 != 0 { 16 } else { 8 };
        let double = d[o + 24] != 0;
        let low: u64 = if double { 0x80 } else if gender_music & 0x80 != 0 { 0x78 } else { 0x88 };
        let mut name_sum = 0u64;
        let mut mons = Vec::new();
        for k in 0..size {
            let p = party + k * stride;
            let (iv, level, sp) = (rom.u16(p) as u64, (rom.u16(p + 2) & 0xFF) as i64, rom.u16(p + 4) as i64);
            name_sum += raw_sum(o + 4, 12) + raw_sum(names_base + sp as usize * SPECIES_NAME_LEN, SPECIES_NAME_LEN);
            let personality = (low + (name_sum << 8)) & 0xFFFF_FFFF;
            let item = if flags & 2 != 0 { rom.u16(p + 6) } else { 0 };
            let mv: Vec<i64> = if flags & 1 != 0 {
                let at = p + if flags & 2 != 0 { 8 } else { 6 };
                (0..4).map(|j| rom.u16(at + j * 2) as i64).filter(|&m| m != 0).collect()
            } else {
                let mut known: Vec<i64> = Vec::new();
                for (lv, m) in level_moves(dex, sp) {
                    if lv > level {
                        break;
                    }
                    if !known.contains(&m) {
                        known.push(m);
                        if known.len() > 4 {
                            known.remove(0);
                        }
                    }
                }
                known
            };
            mons.push(json!({"species": sp, "level": level, "iv": (iv & 0xFF) * 31 / 255, "nature": personality % 25, "item": item, "moves": mv}));
        }
        let about = trainers.trainer(rom, t as i64);
        let items: Vec<u16> = (0..4).map(|k| rom.u16(o + 16 + k * 2)).filter(|&i| i != 0).collect();
        teams.insert(t.to_string(), json!({"class": about["class"], "name": about["name"], "pic": about["pic"], "ai": rom.u32(o + 28),
                                           "double": double, "items": items, "mons": mons}));
    }
    Some(json!({
        "types": (0..18).map(|t| dex.type_name(rom, t)).collect::<Vec<_>>(), "chart": chart, "moves": moves, "species": species,
        "abilities": (0..78).map(|a| dex.ability_name(rom, a)).collect::<Vec<_>>(), "holds": holds, "ai": ai,
        "tmMoves": dex.tmhm_moves.iter().take(NUM_TMS).collect::<Vec<_>>(), "trainers": teams,
    }))
}
