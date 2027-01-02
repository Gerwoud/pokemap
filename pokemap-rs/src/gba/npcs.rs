//! Regular people on maps and what they say, signs, HM obstacles with the badge and HM they
//! need, and in-game trades. A port of backend/gba/data/npcs.py, obstacles.py and trades.py.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{json, Map, Value};

use super::rom::{decode_text, MapInfo, Rom};
use super::scripts::{Found, ScriptWalker};
use super::text::{decode_dialogue, tidy, version_name};
use super::trainers::{facing, Trainers};

const OBJECT_SIZE: usize = 24;
const BG_SIZE: usize = 12;
const MAX_TEXTS: usize = 4;
const LOOK_AROUND: u8 = 1;
const SKIP_KINDS: [&str; 5] = ["trainer", "wild", "gift", "egg", "mart"];
const NUM_TMS: usize = 50;
const NUM_HMS: usize = 8;
const SURF: i64 = 57;
const DIVE: i64 = 291;
const WATERFALL_HM: usize = 7;
const MB_WATERFALL: u16 = 0x13;
const MAX_MOVE: u16 = 354;
const TRADE_SIZE: usize = 60;
const MAX_SPECIES: u16 = 411;
const STAT_NAMES: [&str; 6] = ["HP", "Atk", "Def", "Spe", "SpA", "SpD"];

/// Ruby, Sapphire and Emerald: FLAG_SYS_POKEMON_GET, set by Birch's bag.
pub fn rse_pokemon_get(code: &str) -> Option<i64> {
    match code.get(..3)? { "BPE" => Some(0x860), "AXV" | "AXP" => Some(0x800), _ => None }
}

fn wander(movement: u8) -> Option<&'static [(i64, i64)]> {
    match movement {
        2 => Some(&[(0, 1), (0, -1), (-1, 0), (1, 0)]),
        3 | 4 => Some(&[(0, 1), (0, -1)]),
        5 | 6 => Some(&[(-1, 0), (1, 0)]),
        _ => None,
    }
}

fn obstacle_name(mv: i64) -> Option<&'static str> {
    match mv { 15 => Some("Small tree"), 70 => Some("Boulder"), 249 => Some("Cracked rock"), _ => None }
}

/// Every distinct text box a script can show, tidied, at most `limit`.
pub fn texts_of(rom: &Rom, found: &[Found], limit: usize, strvars: Option<&HashMap<u8, String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in found.iter().filter(|f| f.kind == "text") {
        if let Some(t) = decode_dialogue(&rom.data, f.ptr, 1200, version_name(&rom.code), strvars) {
            let t = tidy(&t);
            if !t.is_empty() && !out.contains(&t) {
                out.push(t);
            }
        }
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Offsets of a map's object events.
pub fn map_objects(rom: &Rom, m: &MapInfo) -> Vec<usize> {
    let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
    match rom.ptr(ev + 4) {
        Some(objs) if rom.data[ev] < 128 => (0..rom.data[ev] as usize).map(|i| objs + i * OBJECT_SIZE).collect(),
        _ => vec![],
    }
}

/// Each tile's metatile behavior, row by row.
pub fn tile_behaviors(rom: &Rom, m: &MapInfo) -> Vec<u16> {
    let beh = rom.metatile_behaviors(m);
    (0..(m.width * m.height) as usize).map(|k| beh.get((rom.u16(m.blocks_ptr + k * 2) & 0x3FF) as usize).copied().unwrap_or(0)).collect()
}

pub fn walkable(rom: &Rom, m: &MapInfo) -> Vec<bool> {
    (0..(m.width * m.height) as usize).map(|k| (rom.u16(m.blocks_ptr + k * 2) >> 10) & 3 == 0).collect()
}

/// The HM moves in the order of the party menu, which is the order of the badges they need: a list
/// of exactly those moves, in another order than the HMs themselves.
fn field_moves(rom: &Rom, hms: &[i64]) -> Option<Vec<i64>> {
    let list = |hms: &[i64]| {
        let n = hms.len();
        (0..rom.size().saturating_sub(2 * n)).step_by(2).filter(|&o| hms.contains(&(rom.u16(o) as i64)) && hms.contains(&(rom.u16(o + 2) as i64)))
            .map(|o| (0..n).map(|k| rom.u16(o + 2 * k) as i64).collect::<Vec<i64>>())
            .find(|l| l != hms && hms.iter().all(|m| l.contains(m)))
    };
    // FireRed and LeafGreen have no Dive in the list
    list(hms).or_else(|| hms.get(..WATERFALL_HM).and_then(list))
}

/// One spot per waterfall: the bottom-centre tile of each connected patch of waterfall tiles.
fn waterfalls(beh: &[u16], w: usize, h: usize) -> Vec<(i64, i64)> {
    let mut todo: Vec<bool> = beh.iter().map(|&b| b == MB_WATERFALL).collect();
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            if !todo[y0 * w + x0] {
                continue;
            }
            let mut patch = Vec::new();
            let mut queue = VecDeque::from([(y0, x0)]);
            todo[y0 * w + x0] = false;
            while let Some((y, x)) = queue.pop_front() {
                patch.push((y, x));
                let near = [(y as i64 + 1, x as i64), (y as i64 - 1, x as i64), (y as i64, x as i64 + 1), (y as i64, x as i64 - 1)];
                for (ny, nx) in near {
                    if 0 <= ny && ny < h as i64 && 0 <= nx && nx < w as i64 && todo[ny as usize * w + nx as usize] {
                        todo[ny as usize * w + nx as usize] = false;
                        queue.push_back((ny as usize, nx as usize));
                    }
                }
            }
            let bottom = patch.iter().map(|p| p.0).max().unwrap();
            let mut xs: Vec<usize> = patch.iter().filter(|p| p.0 == bottom).map(|p| p.1).collect();
            xs.sort();
            out.push((xs[xs.len() / 2] as i64, bottom as i64));
        }
    }
    out
}

/// The eight HM moves, from the TM/HM move table (50 TM moves then 8 HM moves, u16).
fn find_hm_moves(rom: &Rom, field_moves: &HashSet<i64>) -> Vec<i64> {
    let Some(&first) = field_moves.iter().min() else { return vec![] };
    let n = rom.size() / 2;
    let arr = |i: usize| rom.u16(i * 2);
    for i in (0..n).filter(|&i| arr(i) as i64 == first) {
        for start in i.saturating_sub(NUM_HMS - 1)..=i {
            if start < NUM_TMS || start + NUM_HMS > n {
                continue;
            }
            let hms: Vec<i64> = (start..start + NUM_HMS).map(|k| arr(k) as i64).collect();
            if !field_moves.iter().all(|m| hms.contains(m)) {
                continue;
            }
            let table: Vec<u16> = (start - NUM_TMS..start + NUM_HMS).map(arr).collect();
            let distinct: HashSet<u16> = table.iter().copied().collect();
            if table.iter().all(|&v| (1..=MAX_MOVE).contains(&v)) && distinct.len() == NUM_TMS + NUM_HMS {
                return hms;
            }
        }
    }
    vec![]
}

fn trade_entry(rom: &Rom, o: usize) -> Option<Map<String, Value>> {
    let d = &rom.data;
    if o + TRADE_SIZE > d.len() {
        return None;
    }
    let (nick, ot) = (decode_text(d, o, 11, false)?, decode_text(d, o + 43, 11, false)?);
    if nick.is_empty() || ot.is_empty() || nick.trim().is_empty() {
        return None;
    }
    let (species, request) = (rom.u16(o + 12), rom.u16(o + 56));
    let ivs = &d[o + 14..o + 20];
    if !((1..=MAX_SPECIES).contains(&species) && (1..=MAX_SPECIES).contains(&request)) || *ivs.iter().max().unwrap() > 31 || rom.u8(o + 54) > 1 {
        return None;
    }
    let ivs: Map<String, Value> = STAT_NAMES.iter().zip(ivs).map(|(k, v)| (k.to_string(), json!(v))).collect();
    let v = json!({"nickname": nick, "species": species, "request": request, "ivs": ivs, "otId": rom.u32(o + 24) & 0xFFFF,
                   "item": rom.u16(o + 40), "ot": ot, "otGender": if rom.u8(o + 54) != 0 { "female" } else { "male" }});
    v.as_object().cloned()
}

/// The in-game trade table: the longest run (3 or more) of valid 60-byte entries.
fn find_trades(rom: &Rom, species: &dyn Fn(i64) -> String, items: &BTreeMap<i64, String>) -> Vec<Map<String, Value>> {
    let d = &rom.data;
    let n = (d.len() - TRADE_SIZE) / 4;
    let mut best: Vec<Map<String, Value>> = Vec::new();
    let mut best_end = 0;
    for k in 0..n {
        let o = k * 4;
        let (sp, req) = (rom.u16(o + 12), rom.u16(o + 56));
        if !((0xBB..=0xEE).contains(&d[o]) && (1..=MAX_SPECIES).contains(&sp) && (1..=MAX_SPECIES).contains(&req)) || o < best_end {
            continue;
        }
        let mut run = Vec::new();
        let mut p = o;
        while let Some(e) = trade_entry(rom, p) {
            run.push(e);
            p += TRADE_SIZE;
        }
        if run.len() >= 3 && run.len() > best.len() {
            best = run;
            best_end = p;
        }
    }
    for e in best.iter_mut() {
        let (sp, req, item) = (e["species"].as_i64().unwrap(), e["request"].as_i64().unwrap(), e["item"].as_i64().unwrap());
        e.insert("name".into(), json!(species(sp)));
        e.insert("requestName".into(), json!(species(req)));
        e.insert("itemName".into(), json!(if item != 0 { items.get(&item).cloned().unwrap_or_default() } else { String::new() }));
    }
    best
}

pub struct Badges {
    pub by_flag: BTreeMap<i64, (i64, i64)>, // flag -> (badge, leader trainer id)
}

impl Badges {
    fn new(rom: &Rom, walker: &mut ScriptWalker, checked: &HashSet<i64>) -> Self {
        let mut set_by: BTreeMap<i64, i64> = BTreeMap::new();
        for m in rom.maps_in_order() {
            for o in map_objects(rom, m) {
                let Some(script) = rom.ptr(o + 16) else { continue };
                for f in walker.walk(rom, script, 3000) {
                    if let (true, Some(after)) = (f.kind == "trainer", f.after.filter(|&a| a != 0)) {
                        for g in walker.walk(rom, after, 3000) {
                            if g.kind == "setflag" {
                                set_by.entry(g.flag).or_insert(f.trainer);
                            }
                        }
                    }
                }
            }
        }
        let mut by_flag = BTreeMap::new();
        let mut best = 0;
        for &base in set_by.keys() {
            let run: Vec<Option<i64>> = (0..8).map(|i| set_by.get(&(base + i)).copied()).collect();
            let hits = (base..base + 8).filter(|f| checked.contains(f)).count();
            let distinct: HashSet<Option<i64>> = run.iter().copied().collect();
            if run.iter().all(|r| r.is_some()) && distinct.len() == 8 && hits > best {
                best = hits;
                by_flag = run.iter().enumerate().map(|(i, t)| (base + i as i64, (i as i64 + 1, t.unwrap()))).collect();
            }
        }
        Badges { by_flag }
    }
}

struct MapPeople {
    key: String,
    people: Vec<Value>,
    obstacles: Vec<Value>,
    unscripted: Vec<Value>,
}

pub struct Npcs {
    pub walker: ScriptWalker,
    pub badges: Badges,
    pub hm_moves: Vec<i64>,
    pub by_map: Map<String, Value>,
    pub surf: Option<Value>, // what Surf and Dive need, as on an obstacle
    pub dive: Option<Value>,
}

/// Dex.move_name: each word capitalized.
pub fn move_name(rom: &Rom, base: Option<usize>, mv: i64) -> String {
    let Some(base) = base else { return format!("Move {mv}") };
    match decode_text(&rom.data, base + mv as usize * 13, 13, true) {
        Some(n) if !n.is_empty() => crate::names::unjoin(&n.to_lowercase().split(' ').map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }).collect::<Vec<_>>().join(" ")),
        _ => format!("Move {mv}"),
    }
}

impl Npcs {
    pub fn new(rom: &Rom, mut walker: ScriptWalker, ball_gfx: Option<i64>, move_names_base: Option<usize>, trainers: Option<&Trainers>,
               items: &BTreeMap<i64, String>, species: &dyn Fn(i64) -> String) -> Self {
        let starter_flag = rse_pokemon_get(&rom.code);
        let mut item_by_name: HashMap<String, i64> = HashMap::new();
        for (&k, v) in items {
            item_by_name.insert(if v.starts_with("HM") { v.chars().take(4).collect() } else { v.clone() }, k);
        }
        let trades = find_trades(rom, species, items);
        let item_name = |i: i64| items.get(&i).cloned().unwrap_or_else(|| format!("Item {i}"));
        let gives = |found: &[Found]| -> Vec<Value> {
            found.iter().filter(|f| f.kind == "giveitem").map(|f| {
                let mut g = json!({"item": f.item, "name": item_name(f.item), "qty": f.qty});
                if let Some(c) = f.coins {
                    g["coins"] = json!(c);
                }
                if let Some(p) = f.price {
                    g["price"] = json!(p);
                }
                g
            }).collect()
        };
        let mut obstacle_gfx: Vec<(i64, (i64, Option<i64>))> = Vec::new();
        let mut candidates: Vec<(usize, usize, Vec<Found>)> = Vec::new();
        let mut per_map: Vec<MapPeople> = Vec::new();
        for m in rom.maps_in_order() {
            let raw = map_objects(rom, m);
            let mut mp = MapPeople { key: m.key(), people: vec![], obstacles: vec![], unscripted: vec![] };
            let pos = |o: usize| (rom.u16(o + 4) as i16 as i64, rom.u16(o + 6) as i16 as i64);
            let occupied: HashSet<(i64, i64)> = raw.iter().map(|&o| pos(o)).collect();
            let mut walk_ok: Option<Vec<bool>> = None;
            for &o in &raw {
                let gfx = rom.u8(o + 1) as i64;
                let script = rom.ptr(o + 16);
                let found = script.map(|s| walker.walk(rom, s, 3000)).unwrap_or_default();
                let starter_bag = starter_flag.is_some_and(|sf| found.iter().any(|f| f.kind == "setflag" && f.flag == sf));
                if found.iter().any(|f| SKIP_KINDS.contains(&f.kind)) || Some(gfx) == ball_gfx || starter_bag {
                    continue;
                }
                let (x, y) = pos(o);
                if !(0 <= x && x < m.width as i64 && 0 <= y && y < m.height as i64) {
                    continue;
                }
                let (movement, rng) = (rom.u8(o + 9), rom.u16(o + 10));
                let looks = facing(movement);
                let flag = rom.u16(o + 20);
                let mut npc = json!({"x": x, "y": y, "gfx": gfx, "facing": looks[0], "texts": texts_of(rom, &found, MAX_TEXTS, None), "hidden": flag != 0});
                if flag != 0 {
                    npc["flag"] = json!(flag);
                }
                let g = gives(&found);
                if !g.is_empty() {
                    npc["gives"] = json!(g);
                }
                if let Some(field) = found.iter().find(|f| f.kind == "fieldmove").map(|f| f.mv) {
                    let flag = found.iter().find(|f| f.kind == "checkflag").map(|f| f.flag);
                    if !obstacle_gfx.iter().any(|e| e.0 == gfx) {
                        obstacle_gfx.push((gfx, (field, flag)));
                    }
                    mp.obstacles.push(Self::obstacle(&npc, field, flag));
                    continue;
                }
                if script.is_none() {
                    mp.unscripted.push(npc);
                    continue;
                }
                if !trades.is_empty() && found.iter().any(|f| f.kind == "setvar" && f.value < trades.len() as i64) {
                    candidates.push((per_map.len(), mp.people.len(), found.clone()));
                }
                if let Some(steps) = wander(movement) {
                    let wk = walk_ok.get_or_insert_with(|| walkable(rom, m));
                    let mut occ = occupied.clone();
                    occ.remove(&(x, y));
                    let tiles = Self::wander_tiles(m, wk, &occ, x, y, (rng & 0xF) as i64, ((rng >> 4) & 0xF) as i64, steps);
                    if tiles.len() > 1 {
                        npc["move"] = json!("wander");
                        npc["tiles"] = json!(tiles);
                    }
                } else if movement == LOOK_AROUND || looks.len() > 1 {
                    npc["move"] = json!("look");
                    npc["looks"] = json!(looks);
                }
                mp.people.push(npc);
            }
            per_map.push(mp);
        }
        Self::link_trades(rom, &trades, candidates, &mut per_map);
        let checked: HashSet<i64> = obstacle_gfx.iter().filter_map(|e| e.1 .1).collect();
        let badges = Badges::new(rom, &mut walker, &checked);
        let hm_moves = find_hm_moves(rom, &obstacle_gfx.iter().map(|e| e.1 .0).collect());
        let field_order = field_moves(rom, &hm_moves);
        let mut npcs = Npcs { walker, badges, hm_moves, by_map: Map::new(), surf: None, dive: None };
        let hm = |npcs: &Npcs, mv: i64| -> Map<String, Value> {
            let mut out = Map::new();
            out.insert("moveName".into(), json!(move_name(rom, move_names_base, mv)));
            if let Some(i) = npcs.hm_moves.iter().position(|&m| m == mv) {
                out.insert("hm".into(), json!(i + 1));
                if let Some(item) = item_by_name.get(&format!("HM{:02}", i + 1)) {
                    out.insert("hmItem".into(), json!(item));
                }
            }
            out
        };
        for number in [SURF, DIVE] {
            // FireRed has the HM for Dive but no use for it: it isn't in the party menu's list
            let Some(k) = field_order.as_ref().and_then(|l| l.iter().position(|&x| x == number)) else { continue };
            let mut v = Value::Object(hm(&npcs, number));
            if let Some(&(badge, leader)) = npcs.badges.by_flag.values().find(|b| b.0 == k as i64 + 1) {
                v["badge"] = json!(badge);
                v["leader"] = json!(trainers.map(|t| t.trainer(rom, leader)["name"].as_str().unwrap_or("").to_string()).unwrap_or_default());
            }
            *(if number == SURF { &mut npcs.surf } else { &mut npcs.dive }) = Some(v);
        }
        for mp in per_map {
            let m = rom.map(&mp.key).unwrap();
            let (mut people, mut obstacles) = (mp.people, mp.obstacles);
            for n in mp.unscripted {
                match obstacle_gfx.iter().find(|e| json!(e.0) == n["gfx"]) {
                    Some(&(_, (mv, flag))) => obstacles.push(Self::obstacle(&n, mv, flag)),
                    None => people.push(n),
                }
            }
            let mut obstacles: Vec<Value> = obstacles.into_iter().map(|mut o| {
                let flag = o.as_object_mut().unwrap().remove("flag").and_then(|f| f.as_i64());
                let mv = o["move"].as_i64().unwrap();
                let extra = hm(&npcs, mv);
                for (k, v) in extra {
                    o[k.as_str()] = v;
                }
                let name = obstacle_name(mv).map(str::to_string).unwrap_or_else(|| o["moveName"].as_str().unwrap_or("").to_string());
                o["name"] = json!(name);
                if let Some(&(badge, leader)) = flag.and_then(|f| npcs.badges.by_flag.get(&f)) {
                    o["badge"] = json!(badge);
                    o["leader"] = json!(trainers.map(|t| t.trainer(rom, leader)["name"].as_str().unwrap_or("").to_string()).unwrap_or_default());
                }
                o
            }).collect();
            if npcs.hm_moves.len() >= WATERFALL_HM {
                let climb = field_order.as_ref().and_then(|l| l.iter().position(|&x| x == npcs.hm_moves[WATERFALL_HM - 1]));
                let badge = climb.and_then(|k| npcs.badges.by_flag.values().find(|b| b.0 == k as i64 + 1)).copied();
                let mv = npcs.hm_moves[WATERFALL_HM - 1];
                for (x, y) in waterfalls(&tile_behaviors(rom, m), m.width as usize, m.height as usize) {
                    let mut o = json!({"x": x, "y": y, "gfx": null, "hidden": false, "move": mv, "name": "Waterfall"});
                    for (k, v) in hm(&npcs, mv) {
                        o[k.as_str()] = v;
                    }
                    if let Some((badge, leader)) = badge {
                        o["badge"] = json!(badge);
                        o["leader"] = json!(trainers.map(|t| t.trainer(rom, leader)["name"].as_str().unwrap_or("").to_string()).unwrap_or_default());
                    }
                    obstacles.push(o);
                }
            }
            let signs = Self::signs(rom, &mut npcs.walker, m, &gives);
            if !people.is_empty() || !signs.is_empty() || !obstacles.is_empty() {
                npcs.by_map.insert(mp.key, json!({"npcs": people, "signs": signs, "obstacles": obstacles}));
            }
        }
        npcs
    }

    fn obstacle(n: &Value, mv: i64, flag: Option<i64>) -> Value {
        json!({"x": n["x"], "y": n["y"], "gfx": n["gfx"], "hidden": n["hidden"], "move": mv, "flag": flag})
    }

    fn has_strvar(rom: &Rom, ptr: usize) -> bool {
        let d = &rom.data;
        let lim = (ptr + 1000).min(d.len());
        let end = d.get(ptr..lim).and_then(|s| s.iter().position(|&b| b == 0xFF)).map(|p| ptr + p).unwrap_or(lim);
        let text = d.get(ptr..end).unwrap_or(&[]);
        text.windows(2).any(|w| w == [0xFD, 0x02] || w == [0xFD, 0x03])
    }

    /// The trade an NPC does is the value they put in one special variable: the variable whose
    /// values, over all people, are exactly the trade indexes.
    fn link_trades(rom: &Rom, trades: &[Map<String, Value>], candidates: Vec<(usize, usize, Vec<Found>)>, per_map: &mut [MapPeople]) {
        let n = trades.len() as i64;
        let mut by_var: Vec<(i64, Vec<(i64, usize)>)> = Vec::new();
        for (ci, (_, _, found)) in candidates.iter().enumerate() {
            if !found.iter().any(|f| f.kind == "text" && Self::has_strvar(rom, f.ptr)) {
                continue;
            }
            for f in found.iter().filter(|f| f.kind == "setvar" && f.value < n) {
                match by_var.iter_mut().find(|e| e.0 == f.var) {
                    Some(e) => e.1.push((f.value, ci)),
                    None => by_var.push((f.var, vec![(f.value, ci)])),
                }
            }
        }
        for (var, uses) in by_var {
            let copied: Vec<(i64, usize)> = uses.iter().copied().filter(|&(_, ci)| candidates[ci].2.iter().any(|f| f.kind == "copyvar" && f.from == var)).collect();
            let uses = if copied.is_empty() { uses } else { copied };
            let mut vals: Vec<i64> = uses.iter().map(|u| u.0).collect();
            vals.sort();
            if vals != (0..n).collect::<Vec<_>>() {
                continue;
            }
            for (idx, ci) in uses {
                let t = &trades[idx as usize];
                let (mi, pi, found) = &candidates[ci];
                let strvars = HashMap::from([(2u8, t["requestName"].as_str().unwrap().to_uppercase()), (3u8, t["name"].as_str().unwrap().to_uppercase())]);
                let npc = &mut per_map[*mi].people[*pi];
                npc["trade"] = Value::Object(t.clone());
                npc["texts"] = json!(texts_of(rom, found, MAX_TEXTS, Some(&strvars)));
            }
            break;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn wander_tiles(m: &MapInfo, walkable: &[bool], occupied: &HashSet<(i64, i64)>, x: i64, y: i64, rx: i64, ry: i64, steps: &[(i64, i64)]) -> Vec<[i64; 2]> {
        let (w, h) = (m.width as i64, m.height as i64);
        let mut seen: HashSet<(i64, i64)> = HashSet::from([(x, y)]);
        let mut todo = VecDeque::from([(x, y)]);
        while let Some((cx, cy)) = todo.pop_front() {
            for &(dx, dy) in steps {
                let (nx, ny) = (cx + dx, cy + dy);
                if seen.contains(&(nx, ny)) || (nx - x).abs() > rx || (ny - y).abs() > ry {
                    continue;
                }
                if !(0 <= nx && nx < w && 0 <= ny && ny < h) || !walkable[(ny * w + nx) as usize] || occupied.contains(&(nx, ny)) {
                    continue;
                }
                seen.insert((nx, ny));
                todo.push_back((nx, ny));
            }
        }
        let mut out: Vec<[i64; 2]> = seen.into_iter().map(|(a, b)| [a, b]).collect();
        out.sort();
        out
    }

    fn signs(rom: &Rom, walker: &mut ScriptWalker, m: &MapInfo, gives: &dyn Fn(&[Found]) -> Vec<Value>) -> Vec<Value> {
        let d = &rom.data;
        let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
        let Some(bgs) = rom.ptr(ev + 16).filter(|_| rom.u8(ev + 3) < 128) else { return vec![] };
        let mut out = Vec::new();
        for i in 0..d[ev + 3] as usize {
            let o = bgs + i * BG_SIZE;
            if rom.u8(o + 5) > 4 {
                continue; // 5-7 are hidden items and secret bases
            }
            let Some(script) = rom.ptr(o + 8) else { continue };
            let found = walker.walk(rom, script, 3000);
            let texts = texts_of(rom, &found, 2, None);
            if !texts.is_empty() {
                let mut sign = json!({"x": rom.u16(o) as i16, "y": rom.u16(o + 2) as i16, "texts": texts});
                let g = gives(&found);
                if !g.is_empty() {
                    sign["gives"] = json!(g);
                }
                out.push(sign);
            }
        }
        out
    }

    /// The gym badges, for the page: flag, badge number and the leader's name.
    pub fn badges_json(&self, rom: &Rom, trainers: Option<&Trainers>) -> Vec<Value> {
        self.badges.by_flag.iter().map(|(&flag, &(badge, leader))| {
            let name = trainers.map(|t| t.trainer(rom, leader)["name"].as_str().unwrap_or("").to_string()).unwrap_or_default();
            json!({"flag": flag, "badge": badge, "leader": name})
        }).collect()
    }
}
