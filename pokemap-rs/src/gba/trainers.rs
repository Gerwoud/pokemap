//! Trainers standing on maps: who they are, their party, where they look and how far. A trainer
//! is an object event whose script runs `trainerbattle`; the tables are found by structure. A
//! port of backend/gba/data/trainers.py.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::rom::{find, decode_text, encode_text, lz77, py_title, MapInfo, Rom, ROM_BASE};
use super::scripts::{Found, ScriptWalker};
use super::sprites::{bgr555, decode_sprite};
use super::text::{decode_dialogue, tidy, version_name};

const TRAINER_SIZE: usize = 40;
const CLASS_NAME_LEN: usize = 13;
const MOVE_NAME_LEN: usize = 13;
const CLASS_ANCHORS: [(&str, &str, usize); 3] = [("YOUNGSTER", "BUG CATCHER", 57), ("HIKER", "TEAM AQUA", 2), ("AROMA LADY", "RUIN MANIAC", 5)];
const REMATCH_SIZE: usize = 16;
const STARTER_COUNTERS: [([i64; 3], &str); 6] = [([4, 5, 6], "Bulbasaur"), ([7, 8, 9], "Charmander"), ([1, 2, 3], "Squirtle"),
                                                  ([277, 278, 279], "Mudkip"), ([280, 281, 282], "Treecko"), ([283, 284, 285], "Torchic")];
const RIVAL_PLACEHOLDER: &str = "TERRY";

/// Movement type -> the directions a trainer looks in.
pub fn facing(movement: u8) -> &'static [&'static str] {
    const ALL: &[&str] = &["down", "up", "left", "right"];
    match movement {
        1 | 2 | 23 | 24 => ALL,
        3 => &["up", "down"],
        4 | 13 => &["down", "up"],
        5 | 14 => &["left", "right"],
        6 => &["right", "left"],
        7 => &["up"],
        9 => &["left"],
        10 => &["right"],
        15 => &["up", "left"],
        16 => &["up", "right"],
        17 => &["down", "left"],
        18 => &["down", "right"],
        19 => &["down", "up", "left"],
        20 => &["down", "up", "right"],
        21 => &["up", "left", "right"],
        22 => &["down", "left", "right"],
        _ => &["down"],
    }
}

fn pretty(name: &str) -> String {
    py_title(name).replace("'S", "'s").replace("Pkmn", "PKMN").replace("Ii", "II")
}


pub struct Trainers {
    species: Vec<String>,
    items: BTreeMap<i64, String>,
    move_names_base: Option<usize>,
    pub table: usize,
    pub count: usize,
    pub class_names: BTreeMap<usize, String>,
    pic_table: Option<usize>,
    pic_pals: Option<usize>,
    rematches: HashMap<(String, i64), Vec<i64>>,
    pub by_map: Map<String, Value>,
}

impl Trainers {
    /// None where Python's reader finds no trainer table.
    pub fn new(rom: &Rom, walker: &mut ScriptWalker, species: Vec<String>, items: BTreeMap<i64, String>, move_names_base: Option<usize>) -> Option<Self> {
        let (table, count) = Self::find_trainers(rom)?;
        let mut t = Trainers {
            species, items, move_names_base, table, count, class_names: Self::find_class_names(rom),
            pic_table: None, pic_pals: None, rematches: HashMap::new(), by_map: Map::new(),
        };
        t.pic_table = Self::first_table(rom, 0x800, 0x10800, true);
        t.pic_pals = Self::first_table(rom, 0, 1, false);
        t.rematches = t.find_rematches(rom);
        for m in rom.maps_in_order() {
            let found = t.map_trainers(rom, walker, m);
            if !found.is_empty() {
                t.by_map.insert(m.key(), Value::Array(found));
            }
        }
        Some(t)
    }

    fn species_name(&self, s: i64) -> String {
        if s >= 1 && (s as usize) < self.species.len() { self.species[s as usize].clone() } else { format!("#{s}") }
    }

    fn item_name(&self, i: i64) -> String {
        self.items.get(&i).cloned().unwrap_or_else(|| format!("Item {i}"))
    }

    // ---------- tables ----------
    pub(crate) fn entry_ok(rom: &Rom, o: usize) -> bool {
        let d = &rom.data;
        if o + TRAINER_SIZE > rom.size() || rom.u8(o) > 3 {
            return false;
        }
        (1..=6).contains(&d[o + 32]) && rom.ptr(o + 36).is_some() && decode_text(d, o + 4, 12, true).is_some()
    }

    /// gTrainers: the longest run of valid 40-byte entries. Entry 0 is an empty dummy.
    fn find_trainers(rom: &Rom) -> Option<(usize, usize)> {
        let nw = rom.size() / 4;
        let mut best = (0usize, None::<usize>);
        let mut skip_to = 0;
        for i in 0..nw.saturating_sub(9) {
            let size = rom.word(i + 8) & 0xFF;
            if !(rom.is_ptr(rom.word(i + 9)) && (1..=6).contains(&size) && rom.word(i) & 0xFF <= 3) {
                continue;
            }
            let start = i * 4;
            if start < skip_to {
                continue;
            }
            let mut n = 0;
            while Self::entry_ok(rom, start + n * TRAINER_SIZE) {
                n += 1;
            }
            if n > best.0 {
                best = (n, Some(start));
            }
            if n >= 300 {
                break;
            }
            skip_to = start + n * TRAINER_SIZE;
        }
        let (n, start) = best;
        let start = start?;
        (n >= 100 && start >= TRAINER_SIZE).then(|| (start - TRAINER_SIZE, n + 1))
    }

    fn find_class_names(rom: &Rom) -> BTreeMap<usize, String> {
        let d = &rom.data;
        for (first, second, number) in CLASS_ANCHORS {
            let needle = encode_text(first);
            let mut p = find(d, &needle, 0);
            while let Some(at) = p {
                if decode_text(d, at + CLASS_NAME_LEN, CLASS_NAME_LEN, false).as_deref() == Some(second) {
                    let base = at - number * CLASS_NAME_LEN;
                    let mut out = BTreeMap::new();
                    for k in 0..120 {
                        let Some(n) = decode_text(d, base + k * CLASS_NAME_LEN, CLASS_NAME_LEN, true) else { break };
                        out.insert(k, pretty(n.trim()));
                    }
                    return out;
                }
                p = find(d, &needle, at + 1);
            }
        }
        BTreeMap::new()
    }

    /// Trainer front pics {ptr, u16 0x800, u16 index} and palettes {ptr, u16 index, pad}: the
    /// first table that counts 0, 1, 2... for 50 to 300 entries (Pokémon's have 400+).
    fn run_length(rom: &Rom, o: usize, pic: bool) -> usize {
        let d = &rom.data;
        let mut n = 0;
        while o + n * 8 + 8 <= rom.size() {
            let at = o + n * 8;
            let (ptr, size, tag) = (rom.u32(at), rom.u16(at + 4) as usize, rom.u16(at + 6) as usize);
            if !rom.is_ptr(ptr) || d[(ptr - ROM_BASE) as usize] != 0x10 {
                break;
            }
            if (pic && (!(size == 0x800 || size == 0x1000) || tag != n)) || (!pic && (size, tag) != (n, 0)) {
                break;
            }
            n += 1;
        }
        n
    }

    fn first_table(rom: &Rom, size0: u32, size1: u32, pic: bool) -> Option<usize> {
        let nw = rom.size() / 4;
        (0..nw.saturating_sub(3))
            .filter(|&i| rom.is_ptr(rom.word(i)) && rom.word(i + 1) == size0 && rom.word(i + 3) == size1)
            .map(|i| i * 4)
            .find(|&o| (50..300).contains(&Self::run_length(rom, o, pic)))
    }

    // ---------- rematches ----------
    fn rematch_entry(&self, rom: &Rom, o: usize) -> Option<(String, [i64; 6])> {
        if o + REMATCH_SIZE > rom.size() {
            return None;
        }
        let v: [i64; 8] = std::array::from_fn(|k| rom.u16(o + k * 2) as i64);
        let count = self.count as i64;
        if !(0 < v[0] && v[0] < count) || !rom.maps.contains_key(&(v[6] as usize, v[7] as usize)) {
            return None;
        }
        if !v[..6].iter().all(|&i| i == 0 || i == 0xFFFF || (0 < i && i < count)) {
            return None;
        }
        Some((format!("{}.{}", v[6], v[7]), v[..6].try_into().unwrap()))
    }

    /// The VS Seeker table: {u16 trainer ids[6], u16 map group, u16 map num}, the longest run.
    fn find_rematches(&self, rom: &Rom) -> HashMap<(String, i64), Vec<i64>> {
        let count = self.count as u16;
        let hl = (rom.size() - REMATCH_SIZE) / 2;
        let mut best = (0usize, 0usize);
        let mut skip_to = 0;
        let mut j = 0;
        while 2 * j + 8 < hl {
            let o = j * 4;
            j += 1;
            let (first, group, num) = (rom.u16(o), rom.u16(o + 12), rom.u16(o + 14));
            if !(first > 0 && first < count && group < 64 && num < 256) || o < skip_to || self.rematch_entry(rom, o).is_none() {
                continue;
            }
            let mut n = 0;
            while self.rematch_entry(rom, o + n * REMATCH_SIZE).is_some() {
                n += 1;
            }
            if n > best.1 {
                best = (o, n);
            }
            skip_to = o + n * REMATCH_SIZE;
        }
        let mut out = HashMap::new();
        if best.1 < 50 {
            return out;
        }
        for k in 0..best.1 {
            let (key, ids) = self.rematch_entry(rom, best.0 + k * REMATCH_SIZE).unwrap();
            let mut later: Vec<i64> = Vec::new();
            for &i in &ids[1..] {
                if i == 0 {
                    break;
                }
                if i != 0xFFFF && i != ids[0] && !later.contains(&i) {
                    later.push(i);
                }
            }
            if !later.is_empty() {
                out.insert((key, ids[0]), later);
            }
        }
        out
    }

    // ---------- trainer data ----------
    pub fn move_name(&self, rom: &Rom, mv: i64) -> String {
        let Some(base) = self.move_names_base else { return String::new() };
        if mv == 0 {
            return String::new();
        }
        match decode_text(&rom.data, base + mv as usize * MOVE_NAME_LEN, MOVE_NAME_LEN, false) {
            Some(n) if !n.is_empty() => crate::names::unjoin(&py_title(&n)),
            _ => format!("Move {mv}"),
        }
    }

    pub fn trainer(&self, rom: &Rom, tid: i64) -> Value {
        let d = &rom.data;
        let o = self.table + tid as usize * TRAINER_SIZE;
        let (flags, cls, pic) = (rom.u8(o), rom.u8(o + 1) as usize, rom.u8(o + 3));
        let mut name = decode_text(d, o + 4, 12, true).unwrap_or_default().trim().to_string();
        let (size, party_ptr) = (rom.u8(o + 32) as usize, rom.ptr(o + 36).unwrap_or(0));
        let (custom_moves, held_item) = (flags & 1 != 0, flags & 2 != 0);
        let stride = if custom_moves { 16 } else { 8 };
        let mut party = Vec::new();
        for k in 0..size {
            let p = party_ptr + k * stride;
            let (level, species) = (rom.u16(p + 2) as i64, rom.u16(p + 4) as i64);
            let mut mon = Map::new();
            mon.insert("species".into(), json!(species));
            mon.insert("name".into(), json!(self.species_name(species)));
            mon.insert("level".into(), json!(level & 0xFF));
            if held_item {
                let item = rom.u16(p + 6) as i64;
                if item != 0 {
                    mon.insert("item".into(), json!(self.item_name(item)));
                }
            }
            if custom_moves {
                let at = p + if held_item { 8 } else { 6 };
                let moves: Vec<String> = (0..4).map(|k| rom.u16(at + k * 2) as i64).filter(|&m| m != 0).map(|m| self.move_name(rom, m)).collect();
                mon.insert("moves".into(), json!(moves));
            }
            party.push(Value::Object(mon));
        }
        let items: Vec<String> = (0..4).map(|k| rom.u16(o + 16 + k * 2) as i64).filter(|&i| i != 0).map(|i| self.item_name(i)).collect();
        let cls_name = self.class_names.get(&cls).cloned().unwrap_or_default();
        if name.to_uppercase() == RIVAL_PLACEHOLDER && rom.frlg {
            name.clear();
        }
        json!({"trainerId": tid, "class": cls_name, "name": if name.is_empty() { cls_name.clone() } else { pretty(&name) },
               "pic": pic, "double": rom.u8(o + 24) != 0, "items": items, "party": party})
    }

    fn battle_text(rom: &Rom, ptr: Option<usize>) -> String {
        ptr.and_then(|p| decode_dialogue(&rom.data, p, 1200, version_name(&rom.code), None))
            .filter(|t| !t.is_empty())
            .map(|t| tidy(&t))
            .unwrap_or_default()
    }

    /// One trainer entry from everything a script can battle: the first team, plus the
    /// alternatives (the rival's team per starter, rematch teams).
    fn battles(&self, rom: &Rom, walker: &mut ScriptWalker, found: &[Found], map_key: &str) -> Option<Value> {
        let mut battles: Vec<&Found> = found.iter().filter(|f| f.kind == "trainer" && 0 < f.trainer && f.trainer < self.count as i64).collect();
        if battles.is_empty() {
            return None;
        }
        battles.sort_by_key(|f| f.trainer);
        let mut teams = Vec::new();
        for f in &battles {
            let mut t = self.trainer(rom, f.trainer);
            t["intro"] = json!(Self::battle_text(rom, f.intro));
            t["defeat"] = json!(Self::battle_text(rom, f.defeat));
            if let Some(later) = self.rematches.get(&(map_key.to_string(), f.trainer)) {
                if !later.is_empty() {
                    t["rematches"] = Value::Array(later.iter().map(|&i| self.trainer(rom, i)).collect());
                }
            }
            teams.push(t);
        }
        let mut entry = teams[0].clone();
        let mut all: Vec<Found> = found.to_vec();
        for f in &battles {
            if let Some(a) = f.after.filter(|&a| a != 0) {
                all.extend(walker.walk(rom, a, 3000));
            }
        }
        let gives = self.gives(&all);
        if !gives.is_empty() {
            entry["gives"] = Value::Array(gives);
        }
        if teams.len() > 1 {
            let mut names: Vec<String> = Vec::new();
            for t in &teams {
                let n = t["name"].as_str().unwrap_or("").to_string();
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            if names.len() > 1 {
                entry["name"] = json!(names.join(" or "));
            }
            let labels = Self::variant_labels(&teams);
            entry["variants"] = Value::Array(teams.into_iter().zip(labels).map(|(mut t, l)| {
                t["label"] = json!(l);
                t
            }).collect());
        }
        Some(entry)
    }

    fn gives(&self, found: &[Found]) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for f in found {
            if f.kind == "giveitem" && !out.iter().any(|g| g["item"] == json!(f.item)) {
                out.push(json!({"item": f.item, "name": self.item_name(f.item), "qty": f.qty}));
            }
        }
        out
    }

    fn variant_labels(teams: &[Value]) -> Vec<String> {
        let mut labels: Vec<Option<String>> = teams.iter().map(|t| {
            let mut mine = None;
            for mon in t["party"].as_array().into_iter().flatten() {
                let sp = mon["species"].as_i64().unwrap_or(0);
                for (fam, choice) in STARTER_COUNTERS {
                    if fam.contains(&sp) {
                        mine = Some(choice);
                    }
                }
            }
            mine.map(|m| format!("If you chose {m}"))
        }).collect();
        let names: HashSet<&str> = teams.iter().map(|t| t["name"].as_str().unwrap_or("")).collect();
        if names.len() > 1 {
            labels = teams.iter().zip(labels).map(|(t, l)| l.map(|l| {
                let mut c = l.chars();
                let first = c.next().map(|f| f.to_lowercase().collect::<String>()).unwrap_or_default();
                format!("{}, {}{}", t["name"].as_str().unwrap_or(""), first, c.as_str())
            })).collect();
        }
        let distinct: HashSet<&Option<String>> = labels.iter().collect();
        if labels.iter().all(|l| l.as_ref().is_some_and(|l| !l.is_empty())) && distinct.len() == labels.len() {
            return labels.into_iter().map(Option::unwrap).collect();
        }
        let mut order: Vec<usize> = (0..teams.len()).collect();
        order.sort_by_key(|&i| teams[i]["trainerId"].as_i64());
        let mut names = vec![String::new(); teams.len()];
        for (k, &i) in order.iter().enumerate() {
            names[i] = if k == 0 { "First battle".into() } else if teams.len() == 2 { "Rematch".into() } else { format!("Rematch {k}") };
        }
        names
    }

    fn merge(first: &mut Value, later: &Value) {
        fn teams(e: &Value) -> Vec<Value> {
            if let Some(v) = e.get("variants").and_then(|v| v.as_array()).filter(|v| !v.is_empty()) {
                return v.clone();
            }
            let mut t = e.as_object().cloned().unwrap_or_default();
            t.remove("variants");
            t.insert("label".into(), json!(""));
            vec![Value::Object(t)]
        }
        let label = |t: &Value, what: &str| {
            let l = t["label"].as_str().unwrap_or("");
            let mut t = t.clone();
            t["label"] = json!(if l.is_empty() { what.to_string() } else { format!("{what} · {l}") });
            t
        };
        let had = first.get("battles").is_some();
        let n = first.get("battles").and_then(|b| b.as_i64()).unwrap_or(1) + 1;
        let mut all: Vec<Value> = if had { teams(first) } else { teams(first).iter().map(|t| label(t, "1st battle")).collect() };
        let nth = match n { 2 => "2nd battle".to_string(), 3 => "3rd battle".to_string(), _ => format!("{n}th battle") };
        all.extend(teams(later).iter().map(|t| label(t, &nth)));
        first["variants"] = Value::Array(all);
        first["battles"] = json!(n);
    }

    fn sig(e: &Value) -> Vec<i64> {
        let mut s: Vec<i64> = std::iter::once(e["trainerId"].as_i64().unwrap_or(0))
            .chain(e.get("variants").and_then(|v| v.as_array()).into_iter().flatten().map(|v| v["trainerId"].as_i64().unwrap_or(0)))
            .collect();
        s.sort();
        s.dedup();
        s
    }

    fn map_trainers(&self, rom: &Rom, walker: &mut ScriptWalker, m: &MapInfo) -> Vec<Value> {
        let d = &rom.data;
        let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
        let objs = rom.ptr(ev + 4);
        let n_objs = if objs.is_some() && rom.u8(ev) < 128 { rom.u8(ev) as usize } else { 0 };
        let objs = objs.unwrap_or(0);
        let mut local_ids: HashMap<i64, usize> = HashMap::new();
        for i in 0..n_objs {
            local_ids.insert(rom.u8(objs + i * 24) as i64, objs + i * 24);
        }
        let (w, h) = (m.width as i64, m.height as i64);
        let mut walkable: Option<Vec<bool>> = None;
        let mut out: Vec<Value> = Vec::new();
        for i in 0..n_objs {
            let o = objs + i * 24;
            let Some(script) = rom.ptr(o + 16) else { continue };
            let found = walker.walk(rom, script, 3000);
            let Some(entry) = self.battles(rom, walker, &found, &m.key()) else { continue };
            let (x, y) = (rom.u16(o + 4) as i16 as i64, rom.u16(o + 6) as i16 as i64);
            if !(0 <= x && x < w && 0 <= y && y < h) {
                continue; // a neighbouring map's trainer, copied across the border
            }
            let (movement, trainer_type, sight) = (rom.u8(o + 9), rom.u16(o + 12), rom.u16(o + 14) as i64);
            let looks = facing(movement);
            let sight = if trainer_type != 0 { sight } else { 0 };
            let mut t = entry;
            t["x"] = json!(x);
            t["y"] = json!(y);
            t["gfx"] = json!(rom.u8(o + 1));
            t["facing"] = json!(looks[0]);
            t["looks"] = json!(looks);
            t["sight"] = json!(sight);
            if sight != 0 {
                let wk = walkable.get_or_insert_with(|| (0..(w * h) as usize).map(|k| (rom.u16(m.blocks_ptr + k * 2) >> 10) & 3 == 0).collect());
                let mut reach = Map::new();
                for look in looks {
                    reach.insert(look.to_string(), json!(Self::reach(wk, w, h, x, y, look, sight)));
                }
                t["reach"] = Value::Object(reach);
            }
            out.push(t);
        }
        // Battles that start when you step on a tile: one marker per battle, on the person the
        // script brings in, or else on the first trigger tile.
        let coords = rom.ptr(ev + 12);
        let mut seen: HashSet<Vec<i64>> = out.iter().map(Self::sig).collect();
        let n_coords = if coords.is_some() && rom.u8(ev + 2) < 128 { rom.u8(ev + 2) as usize } else { 0 };
        for i in 0..n_coords {
            let o = coords.unwrap() + i * 16;
            let Some(script) = rom.ptr(o + 12) else { continue };
            let found = walker.walk(rom, script, 3000);
            let Some(entry) = self.battles(rom, walker, &found, &m.key()) else { continue };
            if !seen.insert(Self::sig(&entry)) {
                continue;
            }
            let actor = found.iter().find(|f| (f.kind == "addobject" || f.kind == "move") && local_ids.contains_key(&f.id)).map(|f| local_ids[&f.id]);
            let (tx, ty) = (rom.u16(o) as i16 as i64, rom.u16(o + 2) as i16 as i64);
            let (x, y, gfx, look) = match actor {
                Some(a) => (rom.u16(a + 4) as i16 as i64, rom.u16(a + 6) as i16 as i64, json!(d[a + 1]), facing(d[a + 9])[0]),
                None => (tx, ty, Value::Null, "down"),
            };
            if let Some(same) = out.iter_mut().find(|t| t.get("trigger").is_some() && t["x"] == json!(x) && t["y"] == json!(y)) {
                Self::merge(same, &entry);
                continue;
            }
            let mut t = entry;
            t["x"] = json!(x);
            t["y"] = json!(y);
            t["gfx"] = gfx;
            t["facing"] = json!(look);
            t["looks"] = json!([look]);
            t["sight"] = json!(0);
            t["trigger"] = json!([tx, ty]);
            out.push(t);
        }
        out
    }

    /// How many tiles a trainer really sees one way: a wall, tree or ledge cuts the line short.
    fn reach(walkable: &[bool], w: i64, h: i64, x: i64, y: i64, look: &str, sight: i64) -> i64 {
        let (dx, dy) = match look { "down" => (0, 1), "up" => (0, -1), "left" => (-1, 0), _ => (1, 0) };
        for k in 1..=sight {
            let (nx, ny) = (x + dx * k, y + dy * k);
            if !(0 <= nx && nx < w && 0 <= ny && ny < h) {
                return sight;
            }
            if !walkable[(ny * w + nx) as usize] {
                return k - 1;
            }
        }
        sight
    }

    /// A trainer's front picture, 64×64 RGBA.
    pub fn pic_rgba(&self, rom: &Rom, pic: i64) -> Option<Vec<u8>> {
        let (table, pals) = (self.pic_table?, self.pic_pals?);
        if !(0..256).contains(&pic) {
            return None;
        }
        let (gp, pp) = (rom.ptr(table + pic as usize * 8)?, rom.ptr(pals + pic as usize * 8)?);
        decode_sprite(&lz77(&rom.data, gp)?, &bgr555(&lz77(&rom.data, pp)?), 64, 64)
    }
}
