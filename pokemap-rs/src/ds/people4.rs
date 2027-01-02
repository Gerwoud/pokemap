//! The ordinary people and the signs of Platinum, HeartGold and SoulSilver. The trainers, item
//! balls and one-time battles among them are in people.rs.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::encounters::{BLOCKED, WATER};
use super::gifts4::Gifts;
use super::maps::{Maps, Placed, World, CHUNK};
use super::people::{looks, DsPeople, DsSprites, BALL_SCRIPT, DIRS, HIDDEN_ITEM, TRAINER_SCRIPT};
use super::people5::{ground, put_sign, sheet_of, spot, walk_about, Picture, MAX_TEXTS};
use super::script4::Scripts4;
use super::script5::Found;
use super::shops::{Shops, Stock};

const SHARED_SCRIPT: i64 = 2000;
const FIRST_TALK_AGAIN: i64 = 8800; // after the scripts of trainers, item balls and hidden items

/// Trainers, item balls and hidden items are shown as what they are.
fn is_thing(script: i64) -> bool {
    (TRAINER_SCRIPT..FIRST_TALK_AGAIN).contains(&script)
}

/// Trees to cut, cracked rocks and boulders are people too, whose script every map shares.
const OBSTACLES: std::ops::RangeInclusive<i64> = 10000..=10002;

/// What a move gets out of the way.
fn obstacle_name(mv: u16) -> Option<&'static str> {
    Some(match mv {
        15 => "Small tree",
        249 => "Cracked rock",
        70 => "Boulder",
        _ => return None,
    })
}

/// What you need for the move one of the scripts every map shares is about: the HM, the badge, and who has it.
/// `badge` is for a move whose script doesn't ask for one.
pub fn needs(maps: &Maps, scripts: &Scripts4, p: &DsPeople, leaders: &HashMap<u16, u16>, script: u16, badge: Option<u16>) -> Option<(u16, Value)> {
    let (mv, asked) = scripts.obstacle(&maps.rom, script)?;
    let move_name = p.trainers.move_name(mv)?;
    let (item, hm) = p.items.items.iter().find(|(_, v)| v.0.starts_with("HM") && v.0.get(5..) == Some(move_name))?;
    let mut out = json!({"move": mv, "moveName": move_name, "hm": hm.0.get(2..4)?.parse::<i64>().ok()?, "hmItem": item});
    if let Some(badge) = asked.or(badge) {
        out["badge"] = json!(badge);
        if let Some(leader) = leaders.get(&badge).and_then(|&t| p.trainers.name(t)) {
            out["leader"] = json!(leader);
        }
    }
    Some((mv, out))
}

/// What it takes to get past each of them, by script: everything of its entry but where it is.
fn obstacles(maps: &Maps, scripts: &Scripts4, p: &DsPeople) -> HashMap<i64, Value> {
    let leaders = scripts.leaders(&maps.rom);
    OBSTACLES.filter_map(|s| {
        let (mv, mut out) = needs(maps, scripts, p, &leaders, s as u16, None)?;
        out["name"] = json!(obstacle_name(mv)?);
        out["hidden"] = json!(false);
        Some((s, out))
    }).collect()
}

/// Every map's people and signs, and the Pokémon they hand you, each by map key.
pub type People4 = (serde_json::Map<String, Value>, Vec<(String, Vec<Value>)>);

pub fn people4(maps: &Maps, scripts: &Scripts4, p: &mut DsPeople) -> People4 {
    let (mut by_map, mut handed) = (serde_json::Map::new(), Vec::new());
    let gifts = Gifts::new(&maps.rom, p);
    let shops = Shops::gen4(&maps.rom, maps.rom.code.starts_with("CPU"));
    let mut drawn: HashMap<i64, bool> = HashMap::new();
    let needs = obstacles(maps, scripts, p);
    for w in &maps.worlds {
        for placed in &w.placed {
            let (npcs, signs, obstacles, events) = on_map(maps, scripts, &gifts, shops.as_ref(), p, &mut drawn, &needs, w, placed);
            if !events.is_empty() {
                handed.push((placed.map.key.clone(), events));
            }
            if !npcs.is_empty() || !signs.is_empty() || !obstacles.is_empty() {
                by_map.insert(placed.map.key.clone(), json!({"npcs": npcs, "signs": signs, "obstacles": obstacles}));
            }
        }
    }
    (by_map, handed)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn on_map(maps: &Maps, scripts: &Scripts4, gifts: &Gifts, shops: Option<&Shops>, dp: &mut DsPeople, drawn: &mut HashMap<i64, bool>, needs: &HashMap<i64, Value>, w: &World, p: &Placed) -> (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>) {
    let hid = p.map.header;
    let (sign_list, people, triggers) = DsPeople::events(maps, hid);
    let (mut npcs, mut signs, mut found) = (Vec::new(), Vec::new(), Vec::new());
    // What someone hands you is marked where they stand, or at the spot that starts it; the same
    // from two spots once.
    let mut events: Vec<Value> = Vec::new();
    let mut hand = |script: i64, x: i64, y: i64, person: Option<(Value, &str)>| -> Option<Value> {
        let (mut given, trade) = if script < SHARED_SCRIPT { gifts.of(maps, scripts, dp, hid, script) } else { return None };
        given.extend(shops_of(maps, scripts, shops, dp, hid, script));
        let (mx, my) = spot(w, p, x, y)?;
        for mut e in given {
            if e["kind"] != "shop" && events.iter().any(|o| o["mons"] == e["mons"]) {
                continue;
            }
            e["x"] = json!(mx);
            e["y"] = json!(my);
            e["lift"] = json!(ground(maps, w, x, y));
            e["gfx"] = person.as_ref().map_or(Value::Null, |one| one.0.clone());
            e["facing"] = json!(person.as_ref().map_or("down", |one| one.1));
            if person.is_none() {
                e["trigger"] = json!(true);
            }
            events.push(e);
        }
        trade
    };
    let mut trades: HashMap<(i64, i64), Value> = HashMap::new();
    for r in &people {
        let gfx = if dp.sprites.table.contains_key(&r[1]) { json!(r[1]) } else { Value::Null };
        if let (Some(t), Some(at)) = (hand(r[5], r[12], r[13], Some((gfx, DIRS[(r[6] & 3) as usize]))), spot(w, p, r[12], r[13])) {
            trades.insert(at, t);
        }
    }
    for (script, kind, x, y) in &sign_list {
        if *kind != HIDDEN_ITEM {
            hand(*script, *x, *y, None);
        }
    }
    for t in &triggers {
        hand(t[0], t[1], t[2], None);
    }
    for (script, kind, x, y) in sign_list {
        if kind != HIDDEN_ITEM && !is_thing(script) {
            let (said, given) = talk(maps, scripts, dp, hid, script);
            if let Some((mx, my)) = spot(w, p, x, y) {
                put_sign(&mut signs, mx, my, ground(maps, w, x, y), &said, &given);
            }
        }
    }
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    let mut walkers = Vec::new();
    for r in &people {
        let (gfx, movement, flag, script, facing, x, y) = (r[1], r[2], r[4], r[5], r[6], r[12], r[13]);
        let Some((mx, my)) = spot(w, p, x, y) else { continue };
        taken.insert((mx, my));
        if is_thing(script) || (script < BALL_SCRIPT && dp.starts_battle(maps, hid, script)) {
            continue;
        }
        let lift = ground(maps, w, x, y);
        if let Some(what) = needs.get(&script) {
            let mut ob = what.clone();
            ob["x"] = json!(mx);
            ob["y"] = json!(my);
            ob["gfx"] = if dp.sprites.table.contains_key(&gfx) { json!(gfx) } else { Value::Null };
            if lift != 0.0 {
                ob["lift"] = json!(lift);
            }
            found.push(ob);
            continue;
        }
        let (said, given) = talk(maps, scripts, dp, hid, script);
        if !*drawn.entry(gfx).or_insert_with(|| dp.sprites.pictures(maps, gfx).is_some()) {
            // nothing to see, or a 3D model that's part of the scenery
            if flag == 0 {
                put_sign(&mut signs, mx, my, lift, &said, &given);
            }
            continue;
        }
        let looks = looks(movement).unwrap_or_default();
        let facing = if looks.len() == 1 { looks[0] } else { DIRS[(facing & 3) as usize] };
        let mut npc = json!({"x": mx, "y": my, "gfx": gfx, "facing": facing, "texts": said, "hidden": flag != 0});
        if lift != 0.0 {
            npc["lift"] = json!(lift);
        }
        if !given.is_empty() {
            npc["gives"] = json!(given);
        }
        if let Some(t) = trades.remove(&(mx, my)) {
            npc["trade"] = t;
        }
        if looks.len() > 1 {
            npc["move"] = json!("look");
            npc["looks"] = json!(looks);
        }
        let (across, along) = match movement {
            3 => (r[10], r[11]),
            4 => (0, r[11]),
            5 => (r[10], 0),
            _ => (0, 0),
        };
        // 0xFFFF: as far as they like
        let range = |n: i64| if n < CHUNK { n } else { 0 };
        if (3..=5).contains(&movement) {
            walkers.push((npcs.len(), (mx, my), (range(across), range(along))));
        }
        npcs.push(npc);
    }
    if !walkers.is_empty() {
        walk_about(maps, w, p, &mut npcs, walkers, &walkable(maps, w, p), &taken);
    }
    (npcs, signs, found, events)
}

/// The shops a script opens, as events without their spot.
fn shops_of(maps: &Maps, scripts: &Scripts4, shops: Option<&Shops>, dp: &DsPeople, hid: i64, script: i64) -> Vec<Value> {
    let Some(shops) = shops else { return vec![] };
    let opened: Vec<Stock> = scripts.read(&maps.rom, hid as usize, script as u16).into_iter().filter_map(|f| if let Found::Shop(s) = f { Some(s) } else { None }).collect();
    opened.into_iter().filter_map(|s| Some(json!({"kind": "shop", "items": shops.stock(maps, &dp.items, s)?}))).collect()
}

fn talk(maps: &Maps, scripts: &Scripts4, dp: &DsPeople, hid: i64, script: i64) -> (Vec<String>, Vec<Value>) {
    let (mut said, mut given) = (Vec::new(), Vec::new());
    for f in scripts.read(&maps.rom, hid as usize, script as u16) {
        match f {
            Found::Text(t) if said.len() < MAX_TEXTS => said.push(t),
            Found::Text(_) | Found::Shop(_) => {}
            Found::Give(item, n) => given.push(json!({"item": item, "name": dp.items.name(item), "qty": n})),
        }
    }
    // What every map shares (a berry patch, an Apricorn tree) has lines full of names that are only
    // known as you play; the rest says enough.
    if script >= SHARED_SCRIPT && said.iter().any(|t| !t.contains('…')) {
        said.retain(|t| !t.contains('…'));
    }
    (said, given)
}

/// The tiles of a placed map you can walk on.
fn walkable(maps: &Maps, w: &World, p: &Placed) -> HashSet<(i64, i64)> {
    let mut out = HashSet::new();
    for (cx, cy, cid) in maps.map_cells(w, p) {
        for (t, v) in maps.perm(cid).into_iter().enumerate() {
            if v & BLOCKED == 0 && !WATER.contains(&(v & 0xFF)) {
                let t = t as i64;
                out.insert((cx * CHUNK - p.x + t % CHUNK, cy * CHUNK - p.y + t / CHUNK));
            }
        }
    }
    out
}

/// Every pose of a person in one picture: down, up, left, right; standing and two steps.
pub fn sheet(sprites: &DsSprites, maps: &Maps, gfx: i64) -> Option<Picture> {
    let all = sprites.pictures(maps, gfx)?;
    // Up, down, left, right, with a quarter of the pictures each: standing, a step, standing, the
    // other step. Heroes have running ones after the sixteen; a Pokémon has two a side.
    let side = match all.len() {
        8 => [0, 1, 1],
        n if n >= 16 => [0, 1, 3],
        4..=7 => [0, 0, 0],
        12..=15 => [0, 1, 2],
        _ => return sheet_of(&(0..4).map(|_| [all[0].clone(), all[0].clone(), all[0].clone()]).collect::<Vec<_>>()),
    };
    let per = all.len().min(16) / 4;
    sheet_of(&[1, 0, 2, 3].map(|d| side.map(|k| all[d * per + k].clone())))
}
