//! Where an Escape Rope brings you from a world: the end of the shortest way out through its
//! exits; failing that, the shortest way in from outside, then the town it's named after, then the
//! whole main map. A port of escape() and _find_escapes() in backend/web/game.py.

use std::collections::{HashMap, HashSet, VecDeque};

use serde_json::{json, Value};

pub struct WorldView {
    pub id: String,
    pub name: String,
    pub outside: bool,
    pub placed: Vec<(String, i32, i32, i32, i32)>, // map name, x, y, width, height
}

type Link = (String, i32, i32, String, i32, i32); // from world, x, y, to world, x, y
type Spot = (String, i32, i32);

pub fn find(links: &[Link], worlds: &[WorldView]) -> HashMap<String, Spot> {
    let mut outside: Vec<String> = worlds.iter().filter(|w| w.outside).map(|w| w.id.clone()).collect();
    outside.sort();
    let mut out_of: Vec<(String, Vec<(String, Spot)>)> = Vec::new();
    let mut into: Vec<(String, Vec<(String, Spot)>)> = Vec::new();
    fn push(d: &mut Vec<(String, Vec<(String, Spot)>)>, k: &str, v: (String, Spot)) {
        match d.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1.push(v),
            None => d.push((k.to_string(), vec![v])),
        }
    }
    for (a, ax, ay, b, bx, by) in links {
        push(&mut out_of, b, (a.clone(), (b.clone(), *bx, *by)));
        push(&mut into, a, (b.clone(), (a.clone(), *ax, *ay)));
    }
    let mut found: HashMap<String, Spot> = HashMap::new();
    for step in [&out_of, &into] {
        let mut queue: VecDeque<(String, Option<Spot>)> = outside.iter().map(|n| (n.clone(), None)).collect();
        let mut seen: HashSet<String> = outside.iter().cloned().collect();
        while let Some((node, spot)) = queue.pop_front() {
            let Some(next) = step.iter().find(|e| e.0 == node) else { continue };
            for (nxt, here) in &next.1 {
                if seen.insert(nxt.clone()) {
                    let s = spot.clone().unwrap_or_else(|| here.clone());
                    found.entry(nxt.clone()).or_insert_with(|| s.clone());
                    queue.push_back((nxt.clone(), Some(s)));
                }
            }
        }
    }
    found
}

pub fn escape(found: &HashMap<String, Spot>, worlds: &[WorldView], wi: usize) -> Value {
    let w = &worlds[wi];
    if w.outside {
        return Value::Null;
    }
    let Some((node, x, y)) = found.get(&w.id).cloned() else {
        let first = &w.placed[0].0;
        for o in worlds.iter().filter(|o| o.outside) {
            if let Some(p) = o.placed.iter().find(|p| &p.0 == first) {
                return json!({"world": o.id, "name": p.0, "x": p.1 + p.3 / 2, "y": p.2 + p.4 / 2});
            }
        }
        return json!({"world": worlds[0].id, "name": worlds[0].name});
    };
    let there = worlds.iter().find(|o| o.id == node).unwrap();
    let place = there.placed.iter().find(|p| p.1 <= x && x < p.1 + p.3 && p.2 <= y && y < p.2 + p.4).map(|p| p.0.clone()).unwrap_or_else(|| there.name.clone());
    json!({"world": there.id, "name": place, "x": x, "y": y})
}
