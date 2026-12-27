//! Drawing wild Pokémon on the map: an area's species spread over its grass, water and shore
//! cells by their encounter odds, seeded by the map so a map always gets the same picture.
//! A port of backend/common/spawns.py, number for number (pyrandom.rs is CPython's random).

use serde_json::{json, Value};

use crate::pyrandom::{round1, PyRandom};

/// Split n spawns across species by chance (largest remainder), at least one each.
pub fn allocate(mons: &[Value], n: usize) -> Vec<Value> {
    let n = n.max(mons.len());
    let mut counts = vec![1usize; mons.len()];
    let rest = (n - mons.len()) as f64;
    let shares: Vec<f64> = mons.iter().map(|m| m["chance"].as_f64().unwrap() / 100.0 * rest).collect();
    for (i, sh) in shares.iter().enumerate() {
        counts[i] += *sh as usize; // int(sh): shares are never negative
    }
    let left = n - counts.iter().sum::<usize>();
    let mut idx: Vec<usize> = (0..mons.len()).collect();
    idx.sort_by(|&a, &b| (-(shares[a] % 1.0)).partial_cmp(&-(shares[b] % 1.0)).unwrap());
    for &i in idx.iter().take(left) {
        counts[i] += 1;
    }
    mons.iter().zip(&counts).flat_map(|(m, &c)| std::iter::repeat(m.clone()).take(c)).collect()
}

/// Up to n cells, spread out: cells at least `gap` steps from each other if possible.
pub fn pick(cells: &[(i64, i64)], n: usize, rng: &mut PyRandom) -> Vec<(i64, i64)> {
    let mut cells = cells.to_vec();
    rng.shuffle(&mut cells);
    for gap in [4, 3, 2, 1] {
        let mut chosen: Vec<(i64, i64)> = Vec::new();
        for &(x, y) in &cells {
            if chosen.iter().all(|&(cx, cy)| (x - cx).abs().max((y - cy).abs()) >= gap) {
                chosen.push((x, y));
                if chosen.len() == n {
                    return chosen;
                }
            }
        }
        if chosen.len() >= n.min(cells.len()) || gap == 1 {
            return chosen;
        }
    }
    vec![]
}

/// The spawns of one area: `e` is its {"methods": [...]}; cells are (x, y) steps in row order.
pub fn place_spawns(key: &str, e: &Value, land: &[(i64, i64)], water: &[(i64, i64)], shore: &[(i64, i64)]) -> Vec<Value> {
    place_spawns_dark(key, e, land, water, shore, &[])
}

/// place_spawns with Black/White's dark grass too.
pub fn place_spawns_dark(key: &str, e: &Value, land: &[(i64, i64)], water: &[(i64, i64)], shore: &[(i64, i64)], dark: &[(i64, i64)]) -> Vec<Value> {
    let methods_list = e["methods"].as_array().unwrap();
    let first = |kind: &str| methods_list.iter().find(|m| m["method"] == kind);
    let fishing: Vec<&Value> = ["old_rod", "good_rod", "super_rod"].iter().filter_map(|k| first(k)).collect();
    let mut plan: Vec<(&str, Vec<(i64, i64)>, Value, usize)> = Vec::new();
    if let Some(m) = first("land") {
        plan.push(("land", land.to_vec(), m.clone(), 18));
    }
    if let Some(m) = first("dark") {
        plan.push(("dark", dark.to_vec(), m.clone(), 18));
    }
    if let Some(m) = first("water") {
        plan.push(("water", water.to_vec(), m.clone(), 45));
    }
    if !fishing.is_empty() {
        // merge the rods to decide how many of each to draw, keeping every rod's own odds
        let mut order: Vec<i64> = Vec::new();
        let mut merged: std::collections::HashMap<i64, Value> = Default::default();
        for meth in &fishing {
            for mon in meth["mons"].as_array().unwrap() {
                let sp = mon["species"].as_i64().unwrap();
                let x = merged.entry(sp).or_insert_with(|| {
                    order.push(sp);
                    let mut x = mon.clone();
                    x["chance"] = json!(0);
                    x["rods"] = json!([]);
                    x
                });
                let c = x["chance"].as_f64().unwrap() + mon["chance"].as_f64().unwrap() / fishing.len() as f64;
                x["chance"] = json!(c);
                x["min"] = json!(x["min"].as_i64().unwrap().min(mon["min"].as_i64().unwrap()));
                x["max"] = json!(x["max"].as_i64().unwrap().max(mon["max"].as_i64().unwrap()));
                x["rods"].as_array_mut().unwrap().push(json!({"label": meth["label"], "chance": mon["chance"], "min": mon["min"], "max": mon["max"]}));
            }
        }
        let mut mons: Vec<Value> = order.iter().map(|sp| merged.remove(sp).unwrap()).collect();
        mons.sort_by(|a, b| b["chance"].as_f64().unwrap().partial_cmp(&a["chance"].as_f64().unwrap()).unwrap());
        let cells = if shore.is_empty() { water.to_vec() } else { shore.to_vec() };
        plan.push(("fishing", cells, json!({"label": "Fishing", "mons": mons}), 120));
    }
    let mut out = Vec::new();
    let mut taken: std::collections::HashSet<(i64, i64)> = Default::default();
    for (group, cells, meth, density) in plan {
        let cells: Vec<(i64, i64)> = cells.into_iter().filter(|c| !taken.contains(c)).collect();
        if cells.is_empty() {
            continue;
        }
        let mut rng = PyRandom::from_str(&format!("{key}/{group}"));
        let n = 1.max(24.min(cells.len() / density));
        let mut mons = allocate(meth["mons"].as_array().unwrap(), n);
        rng.shuffle(&mut mons);
        let spots = pick(&cells, mons.len(), &mut rng);
        for ((x, y), mon) in spots.into_iter().zip(mons) {
            taken.insert((x, y));
            let mut s = json!({"x": x, "y": y, "species": mon["species"], "name": mon["name"], "min": mon["min"], "max": mon["max"],
                               "chance": round1(mon["chance"].as_f64().unwrap()), "method": group, "label": meth["label"]});
            if let Some(r) = mon.get("rods") {
                s["rods"] = r.clone();
            }
            out.push(s);
        }
    }
    out
}
