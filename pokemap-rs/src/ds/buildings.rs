//! What each DS room is: "Castelia City Gym" and "Jubilife City House 3" instead of twenty times
//! "Castelia City". The map header says it: a Pokémon Center, a Poké Mart and a Gym each play their
//! own music, and a flag tells streets from rooms.

use std::collections::{BTreeMap, HashMap};

use super::maps::{Maps, World};

/// The music of the rooms that have their own.
struct Themes {
    center: u16,
    mart: u16,
    gym: &'static [u16],
    /// Nothing but a Gym plays those.
    only_gyms: bool,
}

fn themes(code: &str) -> Themes {
    match code.get(..3).unwrap_or("") {
        "CPU" => Themes { center: 0x43D, mart: 0x442, gym: &[0x43F], only_gyms: false },
        "IPK" | "IPG" => Themes { center: 0x427, mart: 0x428, gym: &[0x429], only_gyms: false },
        // the Poké Mart is a counter in the Pokémon Center; in Black 2 and White 2 every Gym has a tune of its own
        "IRE" | "IRD" => Themes { center: 0x424, mart: 0, gym: &[0x426, 0x427, 0x448, 0x44A, 0x44C, 0x4C4, 0x4C5, 0x4C6], only_gyms: true },
        _ => Themes { center: 0x424, mart: 0, gym: &[0x426, 0x427], only_gyms: false },
    }
}

/// Places whose rooms are houses; the rooms of a cave, a tower or the League are only numbered.
fn lived_in(place: &str) -> bool {
    ["Town", "City", "Area", "Village Bridge"].iter().any(|e| place.ends_with(e)) || on_route(place)
}

/// "Route 5", and not "Route Gate".
fn on_route(place: &str) -> bool {
    place.strip_prefix("Route ").is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
}

/// The rooms of one building: joined by doors, in the same place and of the same kind.
fn building(maps: &Maps, rooms: &BTreeMap<i64, String>, kind: &HashMap<i64, &'static str>, first: i64) -> Vec<i64> {
    let (mut found, mut at) = (vec![first], 0);
    while at < found.len() {
        for w in maps.warps(found[at]).iter() {
            if rooms.get(&w.dest) == rooms.get(&first) && kind.get(&w.dest) == kind.get(&first) && !found.contains(&w.dest) {
                found.push(w.dest);
            }
        }
        at += 1;
    }
    found
}

/// A name for each world that is one room: (its place, its name).
pub fn names(maps: &Maps) -> HashMap<String, (String, String)> {
    let t = themes(&maps.rom.code);
    let alone = |w: &&World| w.kind == "interior" && w.placed.len() == 1;
    let rooms: BTreeMap<i64, String> = maps.worlds.iter().filter(alone).map(|w| (w.header, w.name.clone())).collect();
    let outside = |h: i64| maps.world_of_header(h) == Some(0) || maps.headers.get(h as usize).is_some_and(|hd| hd.open);
    let plays = |h: i64, themes: &[u16]| maps.headers.get(h as usize).is_some_and(|hd| themes.contains(&hd.music));
    // a flat in Jubilife City plays the Gym's music: a Gym's rooms lead outside or to each other
    let gym = |h: i64| plays(h, t.gym) && (t.only_gyms || maps.warps(h).is_empty() || maps.warps(h).iter().any(|w| outside(w.dest) || plays(w.dest, t.gym)));
    let mut kind: HashMap<i64, &'static str> = HashMap::new();
    for (&h, place) in &rooms {
        let hd = &maps.headers[h as usize];
        let ways_out: Vec<(i64, i64)> = maps.warps(h).iter().filter(|w| outside(w.dest)).filter_map(|w| maps.warps(w.dest).get(w.anchor).map(|t| (t.x, t.y))).collect();
        let apart = ways_out.iter().any(|a| ways_out.iter().any(|b| (a.0 - b.0).abs() + (a.1 - b.1).abs() > 4));
        kind.insert(h, match hd.music {
            _ if place.starts_with("Unnamed map") || (maps.warps(h).is_empty() && !maps.gen5) => "",
            m if m == t.center => "Pokémon Center",
            m if m == t.mart && m != 0 && !place.ends_with("Store") => "Poké Mart",
            _ if gym(h) => "Gym",
            _ if !lived_in(place) => "",
            _ if hd.open => "Street",
            _ if !hd.indoors => "",
            _ if apart && on_route(place) => "Gate",
            _ => "House",
        });
    }
    // the buildings of each place and kind, by header: the games number a town's rooms together
    let mut groups: BTreeMap<(String, &'static str), Vec<Vec<i64>>> = BTreeMap::new();
    let mut done: Vec<i64> = Vec::new();
    let mut order: Vec<i64> = rooms.keys().copied().collect();
    order.sort_by_key(|&h| (!maps.warps(h).iter().any(|w| outside(w.dest)), h)); // the room behind the front door first
    for h in order {
        if done.contains(&h) {
            continue;
        }
        let k = kind[&h];
        let b = if k.is_empty() || k == "Street" { vec![h] } else { building(maps, &rooms, &kind, h) };
        done.extend(&b);
        let k = if k == "House" && b.len() > 3 { "Building" } else { k };
        let there = groups.entry((rooms[&h].clone(), k)).or_default();
        match there.first_mut() {
            Some(one) if k == "Gym" => one.extend(b), // a town has one, even where a lift joins its rooms
            _ => there.push(b),
        }
    }
    let mut out = HashMap::new();
    for ((place, k), mut buildings) in groups {
        buildings.sort_by_key(|b| b[0]);
        let many = buildings.len() > 1;
        for (i, b) in buildings.iter().enumerate() {
            for (j, h) in b.iter().enumerate() {
                let mut name = place.clone();
                if k.is_empty() {
                    name += &if i > 0 { format!(" ({})", i + 1) } else { String::new() };
                } else {
                    name += &format!(" {k}");
                    name += &if many { format!(" {}", i + 1) } else { String::new() };
                    name += &if j > 0 { format!(", room {}", j + 1) } else { String::new() };
                }
                let w = &maps.worlds[maps.world_of_header(*h).unwrap()];
                out.insert(w.id.clone(), (place.clone(), name));
            }
        }
    }
    out
}
