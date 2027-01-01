//! What each building is: "Pewter City Gym" and "Silph Co. 3F" instead of "Pewter City (3)",
//! from the clues in the ROM (gym flag and floor in the map header, the nurse's greeting, a
//! Poké Mart's layout, the sign by the door, stairs). A port of backend/gba/maps/buildings.py.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::events::MapEvents;
use super::game::{World, WorldOfMap};
use super::npcs::Npcs;
use super::rom::{py_title, MapInfo, Rom};
use super::tables::{EMERALD_MAP_NAMES, FRLG_MAP_NAMES, RS_MAP_NAMES};
use super::trainers::Trainers;

const GYM_SCENE: u8 = 1;
const LINK_SCENE: u8 = 8;
const ROOFTOP: i64 = 127;

#[derive(Clone, Debug)]
pub struct Warp {
    pub x: i64,
    pub y: i64,
    pub warp_id: u8,
    pub dest: String,
}

/// Warp events (doors, stairs, cave entrances) of a map.
pub fn read_warps(rom: &Rom, m: &MapInfo) -> Vec<Warp> {
    let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
    let count = rom.u8(ev + 1) as usize;
    let Some(wp) = rom.ptr(ev + 8).filter(|_| count <= 64) else { return vec![] };
    (0..count).map(|i| {
        let o = wp + i * 8;
        Warp { x: rom.u16(o) as i16 as i64, y: rom.u16(o + 2) as i16 as i64, warp_id: rom.u8(o + 5),
               dest: format!("{}.{}", rom.u8(o + 7), rom.u8(o + 6)) }
    }).collect()
}

fn stairs(beh: u16) -> Option<i64> {
    match beh { 0x6C | 0x6D => Some(1), 0x6E | 0x6F => Some(-1), _ => None }
}

fn floor_name(n: i64) -> String {
    if n == ROOFTOP { "rooftop".into() } else if n > 0 { format!("{n}F") } else { format!("B{}F", -n) }
}

struct Rx {
    townish: Regex,
    signs: Vec<(Regex, &'static str)>,
    whose: Regex,
    inside: Vec<(Regex, &'static str)>,
    space: Regex,
    lab: Regex,
    who_prefix: Regex,
    elite: Regex,
    ferry: Regex,
    area_suffix: Regex,
    area: Regex,
}

fn rx() -> &'static Rx {
    static RX: OnceLock<Rx> = OnceLock::new();
    RX.get_or_init(|| {
        let i = |p: &str| Regex::new(&format!("(?i){p}")).unwrap();
        let signs = [
            (r"DEPT\. STORE|DEPARTMENT STORE", "Dept. Store"), (r"GAME CORNER", "Game Corner"), (r"MUSEUM", "Museum"),
            (r"TRAINER FAN CLUB", "Trainer Fan Club"), (r"FAN CLUB", "Pokémon Fan Club"), (r"BIKE SHOP|RYDEL", "Bike Shop"),
            (r"FIGHTING DOJO", "Fighting Dojo"), (r"SAFARI GAME", "Safari Zone entrance"), (r"SEA COTTAGE", "Sea Cottage"),
            (r"VOLUNTEER POK.MON HOUSE", "Volunteer House"), (r"REST HOUSE", "rest house"), (r"\bMOTEL", "Motel"),
            (r"BATTLE TENT", "Battle Tent"), (r"SHIPYARD", "Shipyard"), (r"HERB SHOP", "Herb Shop"), (r"SCHOOL", "Trainers' School"),
            (r"DEWFORD HALL", "Hall"), (r"POK.MON (RESEARCH )?LAB", "Pokémon Lab"), (r"SPACE CENTER", "Space Center"),
            (r"CONTEST HALL", "Contest Hall"), (r"\w+ MANSION\b", "Mansion"), (r"HARBOR", "Harbor"),
        ];
        let inside = [(r"blackboard lists", "Trainers' School"), (r"\w+ MANSION\b", "Mansion"), (r"CONTEST STAGE", "Contest Hall")];
        Rx {
            townish: Regex::new(r"(Town|City|Island|Plateau)$|^Route ").unwrap(),
            signs: signs.iter().map(|(p, l)| (i(p), *l)).collect(),
            whose: i(r"((?:MR\. |PROF\. )?(?:\{\w+\}|[A-Z][A-Z. ]*?))[’']s (?:HOUSE|HOME)\b"),
            inside: inside.iter().map(|(p, l)| (i(p), *l)).collect(),
            space: Regex::new(r"\s+").unwrap(),
            lab: i(r"^([A-Z]+) POK.MON RESEARCH LAB"),
            who_prefix: Regex::new(r"^(SAFARI ZONE|THE) ").unwrap(),
            elite: i("elite"),
            ferry: Regex::new("SEAGALLOP|ferry").unwrap(),
            area_suffix: Regex::new(r" area( \(\d+\))?$").unwrap(),
            area: Regex::new(r"^(CENTER AREA|AREA \d)\b").unwrap(),
        }
    })
}

fn sign_label(text: &str) -> Option<String> {
    let r = rx();
    let text = r.space.replace_all(text, " ");
    if let Some(c) = r.whose.captures(&text) {
        let who = r.who_prefix.replace(c[1].trim(), "").to_string();
        return Some(match who.as_str() {
            "{PLAYER}" => "player's house".into(),
            "{RIVAL}" => "rival's house".into(),
            _ => format!("{}'s house", py_title(&who)),
        });
    }
    if let Some(c) = r.lab.captures(&text) {
        return Some(format!("{}'s Lab", py_title(&c[1])));
    }
    r.signs.iter().find(|(rx, _)| rx.is_match(&text)).map(|(_, l)| l.to_string())
}

fn texts(v: Option<&Value>, what: &str) -> Vec<String> {
    v.and_then(|e| e.get(what)).and_then(|l| l.as_array()).into_iter().flatten()
        .flat_map(|n| n["texts"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)))
        .collect()
}

/// Give every world its `base` (the place it belongs to) and a clearer `name`.
pub fn name_worlds(rom: &Rom, worlds: &mut [World], world_of_map: &WorldOfMap, npcs: &Npcs, events: &MapEvents, trainers: Option<&Trainers>) {
    let r = rx();
    let d = &rom.data;
    let says = |k: &str| texts(npcs.by_map.get(k), "npcs");
    let reads = |k: &str| texts(npcs.by_map.get(k), "signs");
    let signs_of = |k: &str| -> Vec<Value> { npcs.by_map.get(k).and_then(|e| e.get("signs")).and_then(|s| s.as_array()).cloned().unwrap_or_default() };
    let kinds = |k: &str| -> HashSet<String> {
        events.by_map.get(k).and_then(|l| l.as_array()).into_iter().flatten().filter_map(|e| e["kind"].as_str().map(str::to_string)).collect()
    };
    let scene = |m: &MapInfo| d[m.header_offset + 27];
    let mut layouts: HashMap<usize, usize> = HashMap::new();
    for m in rom.maps_in_order() {
        *layouts.entry(m.blocks_ptr).or_default() += 1;
    }
    let map = |k: &str| rom.map(k).unwrap();
    let world_kinds: HashMap<String, &'static str> = worlds.iter().map(|w| (w.id.clone(), w.kind)).collect();
    let kind_of = |wid: &str| world_kinds.get(wid).copied().unwrap_or("");
    let warps: HashMap<String, Vec<super::buildings::Warp>> = world_of_map.order.iter().map(|k| (k.clone(), read_warps(rom, map(k)))).collect();
    let rooms: Vec<String> = worlds.iter().filter(|w| w.kind == "interior").map(|w| w.id.clone()).collect();
    let room_set: HashSet<&String> = rooms.iter().collect();

    let mut ways_in: HashMap<String, Vec<(String, super::buildings::Warp)>> = HashMap::new();
    for k in &world_of_map.order {
        for wp in &warps[k] {
            if let Some(dest) = world_of_map.get(&wp.dest) {
                if dest.0 != world_of_map.get(k).unwrap().0 {
                    ways_in.entry(dest.0.clone()).or_default().push((k.clone(), wp.clone()));
                }
            }
        }
    }
    let outside_kind = |o: &str| kind_of(&world_of_map.get(o).unwrap().0) == "overworld";

    // The sign beside a door belongs to the nearest door only.
    let mut door_sign: HashMap<String, String> = HashMap::new();
    for k in &world_of_map.order {
        for s in signs_of(k) {
            let label = s["texts"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).find_map(sign_label);
            let (sx, sy) = (s["x"].as_i64().unwrap(), s["y"].as_i64().unwrap());
            let near = warps[k].iter().filter(|wp| (sx - wp.x).abs() <= 6 && (-1..=3).contains(&(sy - wp.y)))
                .map(|wp| ((sx - wp.x).abs() + (sy - wp.y).abs(), wp.dest.clone())).min();
            if let (Some(label), Some(near)) = (label, near) {
                if outside_kind(k) {
                    door_sign.entry(near.1).or_insert(label);
                }
            }
        }
    }

    let mut labels: HashMap<String, String> = HashMap::new();
    let mut bases: HashMap<String, String> = HashMap::new();
    for k in &rooms {
        let m = map(k);
        bases.insert(k.clone(), m.name.clone());
        if !r.townish.is_match(&m.name) {
            if door_sign.get(k).map(String::as_str) == Some("rest house") {
                labels.insert(k.clone(), "rest house".into());
            } else if m.name.starts_with("S.S.") && layouts[&m.blocks_ptr] >= 5 {
                labels.insert(k.clone(), "cabin".into());
            }
            let elite = trainers.and_then(|t| t.by_map.get(k)).and_then(|l| l.as_array()).into_iter().flatten()
                .find(|t| r.elite.is_match(t["class"].as_str().unwrap_or(""))).and_then(|t| t["name"].as_str().map(str::to_string));
            if let Some(e) = elite {
                labels.insert(k.clone(), format!("{e}'s room"));
            }
            continue;
        }
        let outside: Vec<(String, i64, i64)> = ways_in.get(k).into_iter().flatten().filter(|(o, _)| outside_kind(o)).map(|(o, wp)| {
            let (w, x, y) = world_of_map.get(o).unwrap();
            (w.clone(), *x as i64 + wp.x, *y as i64 + wp.y)
        }).collect();
        let apart = outside.iter().any(|a| outside.iter().any(|b| a.0 != b.0 || (a.1 - b.1).abs() + (a.2 - b.2).abs() > 4));
        let read = reads(k);
        let said = says(k);
        let inside = read.iter().find_map(|t| r.inside.iter().find(|(rx, _)| rx.is_match(t)).map(|(_, l)| *l));
        let ks = kinds(k);
        let many = layouts[&m.blocks_ptr] >= 5;
        let label = if scene(m) == GYM_SCENE && read.iter().any(|t| t.contains("GYM")) {
            Some("Gym".to_string())
        } else if said.iter().any(|t| t.contains("elcome") && t.contains("CENTER")) {
            Some("Pokémon Center".into())
        } else if ks.contains("shop") && many {
            Some("Poké Mart".into())
        } else if ks.contains("prize") {
            Some("Prize Corner".into())
        } else if let Some(s) = door_sign.get(k) {
            Some(s.clone())
        } else if let Some(i) = inside {
            Some(i.to_string())
        } else if said.iter().any(|t| r.ferry.is_match(t)) && !outside.is_empty() && many {
            Some("Harbor".into())
        } else if m.name.starts_with("Route ") && apart {
            Some("gate".into())
        } else if ks.contains("shop") {
            Some("shop".into())
        } else {
            None
        };
        if let Some(l) = label {
            labels.insert(k.clone(), l);
        }
    }

    // Rooms of one building: joined by warps and named after the same place.
    let mut floors: HashMap<String, i64> = HashMap::new();
    let mut done: HashSet<String> = HashSet::new();
    let room_index: HashMap<&String, usize> = rooms.iter().enumerate().map(|(i, k)| (k, i)).collect();
    for k in &rooms {
        if done.contains(k) {
            continue;
        }
        let mut group = vec![k.clone()];
        let mut todo = vec![k.clone()];
        done.insert(k.clone());
        while let Some(at) = todo.pop() {
            for wp in &warps[&at] {
                let n = &wp.dest;
                if room_set.contains(n) && !done.contains(n) && map(n).name == map(&at).name {
                    done.insert(n.clone());
                    group.push(n.clone());
                    todo.push(n.clone());
                }
            }
        }
        group.sort_by_key(|g| room_index[g]);
        let found: Vec<String> = group.iter().filter_map(|g| labels.get(g)).filter(|l| *l != "cabin").cloned().collect();
        let label: Option<String> = found.iter().find(|f| *f != "shop").cloned().or_else(|| found.first().cloned());
        if r.townish.is_match(&map(k).name) {
            let league = label.as_deref() == Some("Pokémon Center") && group.len() > 3;
            for g in &group {
                if labels.get(g).map(String::as_str) == Some("shop") {
                    if let Some(l) = label.as_ref().filter(|l| !l.is_empty()) {
                        labels.insert(g.clone(), l.clone());
                    }
                }
                let dflt = if league { String::new() } else { label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| "house".into()) };
                labels.entry(g.clone()).or_insert(dflt);
            }
        }
        if group.iter().any(|g| reads(g).iter().any(|t| t.contains("Which floor do you want"))) {
            for g in &group {
                if reads(g).iter().any(|t| t.contains("Which floor do you want")) {
                    labels.insert(g.clone(), match label.as_ref().filter(|l| !l.is_empty()) { Some(l) => format!("{l} elevator"), None => "elevator".into() });
                }
            }
        }
        if rom.frlg {
            add_floors(rom, &group, &warps, &ways_in, &outside_kind, &mut floors);
        }
        if label.as_deref() == Some("Pokémon Center") && group.len() == 2 {
            let upstairs: Vec<&String> = group.iter().filter(|g| !ways_in.get(*g).into_iter().flatten().any(|(o, _)| outside_kind(o))).collect();
            if upstairs.len() == 1 && !group.iter().any(|g| floors.contains_key(g)) {
                floors.insert(upstairs[0].clone(), 2);
            }
        }
    }

    let links: HashSet<String> = if rom.frlg {
        rom.maps_in_order().filter(|m| scene(m) == LINK_SCENE).map(|m| m.group.to_string()).collect()
    } else {
        HashSet::new()
    };
    for w in worlds.iter_mut() {
        let k = w.id.clone();
        if w.kind != "interior" {
            w.name = r.area_suffix.replace(&w.name, "").to_string();
            w.base = Some(w.name.clone());
            if w.placed.len() == 1 {
                if let Some(c) = reads(&k).iter().find_map(|t| r.area.captures(t).map(|c| c[1].to_lowercase())) {
                    w.name = format!("{} {}", w.name, c);
                }
            }
            continue;
        }
        if links.contains(k.split('.').next().unwrap()) {
            w.name = "Link room".into();
            w.base = Some("Link room".into());
            continue;
        }
        w.base = bases.get(&k).cloned();
        let label = labels.get(&k).cloned().unwrap_or_default();
        let floor = match floors.get(&k) { Some(&f) if !label.contains("elevator") => floor_name(f), _ => String::new() };
        let parts: Vec<String> = [w.base.clone().unwrap_or_default(), label, floor].into_iter().filter(|s| !s.is_empty()).collect();
        w.name = parts.join(" ");
    }

    // Rooms that still share a name take the disassembly's name for the map; what's left is numbered.
    let known: BTreeMap<&str, &str> = if rom.frlg { FRLG_MAP_NAMES.iter().copied().collect() } else if rom.emerald { EMERALD_MAP_NAMES.iter().copied().collect() } else { RS_MAP_NAMES.iter().copied().collect() };
    let count = |ws: &[World], outdoor_only: bool| -> HashMap<String, usize> {
        let mut c = HashMap::new();
        for w in ws.iter().filter(|w| !outdoor_only || w.kind != "interior") {
            *c.entry(w.name.clone()).or_default() += 1;
        }
        c
    };
    let counts = count(worlds, false);
    let outdoors = count(worlds, true);
    let outdoors_n = |n: &str| outdoors.get(n).copied().unwrap_or(0);
    for w in worlds.iter_mut() {
        if let Some(&kn) = known.get(w.id.as_str()) {
            if kn.ends_with("(unused)") || (counts[&w.name] > 1 && (w.kind == "interior" || outdoors_n(&w.name) > 1)) {
                w.name = kn.to_string();
            }
        }
    }
    let counts = count(worlds, false);
    let mut idx: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<usize> = (0..worlds.len()).collect();
    order.sort_by_key(|&i| worlds[i].kind == "interior");
    for i in order {
        let name = worlds[i].name.clone();
        if counts[&name] > 1 && (worlds[i].kind == "interior" || outdoors_n(&name) > 1) {
            let n = idx.entry(name.clone()).or_default();
            *n += 1;
            worlds[i].name = format!("{name} ({n})");
        }
    }
}

/// Floors of a building: from the map header, else by following stairs from the front door.
fn add_floors(rom: &Rom, group: &[String], warps: &HashMap<String, Vec<Warp>>, ways_in: &HashMap<String, Vec<(String, Warp)>>,
              outside_kind: &dyn Fn(&str) -> bool, floors: &mut HashMap<String, i64>) {
    if group.len() < 2 {
        return;
    }
    for g in group {
        let n = rom.data[rom.map(g).unwrap().header_offset + 26] as i64;
        if n != 0 {
            floors.insert(g.clone(), if n > 127 { n - 256 } else { n });
        }
    }
    if group.iter().any(|g| floors.contains_key(g)) {
        return;
    }
    let mut steps: HashMap<&String, Vec<(String, i64)>> = HashMap::new();
    for g in group {
        let m = rom.map(g).unwrap();
        let beh = rom.metatile_behaviors(m);
        let (w, h) = (m.width as i64, m.height as i64);
        for wp in &warps[g] {
            if group.contains(&wp.dest) && 0 <= wp.x && wp.x < w && 0 <= wp.y && wp.y < h {
                let block = rom.u16(m.blocks_ptr + ((wp.y * w + wp.x) * 2) as usize) & 0x3FF;
                if let Some(up) = beh.get(block as usize).and_then(|&b| stairs(b)) {
                    steps.entry(g).or_default().push((wp.dest.clone(), up));
                }
            }
        }
    }
    let front: Vec<&String> = group.iter().filter(|g| ways_in.get(*g).into_iter().flatten().any(|(o, _)| outside_kind(o))).collect();
    if steps.is_empty() || front.is_empty() {
        return;
    }
    let mut found: Vec<(String, i64)> = vec![(front[0].clone(), 1)];
    let mut todo = VecDeque::from([front[0].clone()]);
    while let Some(g) = todo.pop_front() {
        let fg = found.iter().find(|f| f.0 == g).unwrap().1;
        for (n, up) in steps.get(&g).into_iter().flatten() {
            if !found.iter().any(|f| &f.0 == n) {
                let v = if fg + up == 0 { *up } else { fg + up };
                found.push((n.clone(), v));
                todo.push_back(n.clone());
            }
        }
    }
    if found.len() * 2 >= group.len() {
        floors.extend(found);
    }
}
