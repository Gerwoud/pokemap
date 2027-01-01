//! Special Pokémon and shops placed on maps: wild battles (Snorlax, the legendary birds), gifts,
//! eggs, Game Corner prizes and Poké Marts, plus battles started by stepping on a tile. A port of
//! backend/gba/data/events.py.

use std::collections::{BTreeMap, HashSet};

use serde_json::{json, Map, Value};

use super::items::ItemInfo;
use super::npcs::rse_pokemon_get;
use super::rom::{MapInfo, Rom};
use super::scripts::{Found, ScriptWalker};
use super::trainers::facing;

const OBJECT_SIZE: usize = 24;
const COORD_SIZE: usize = 16;
const BG_SIZE: usize = 12;
const BG_SCRIPT_KINDS: u8 = 5; // BG events 0-4 run a script; the rest are items and bases
const RSE_STARTERS: [i64; 3] = [277, 280, 283];
const RSE_STARTER_LEVEL: i64 = 5;

pub struct MapEvents {
    pub by_map: Map<String, Value>,
}

struct Ctx<'a> {
    species: &'a dyn Fn(i64) -> String,
    items: &'a BTreeMap<i64, ItemInfo>,
}

impl Ctx<'_> {
    fn mon(&self, species: i64, level: Option<i64>, item: i64, coins: Option<i64>) -> Value {
        let mut out = json!({"species": species, "name": (self.species)(species)});
        if let Some(l) = level {
            out["level"] = json!(l);
        }
        if item != 0 {
            out["item"] = json!(self.items.get(&item).map(|i| i.name.clone()).unwrap_or_else(|| format!("Item {item}")));
        }
        if let Some(c) = coins {
            out["coins"] = json!(c);
        }
        out
    }

    fn found_mon(&self, f: &Found) -> Value {
        self.mon(f.species, (f.kind != "egg").then_some(f.level), f.item, f.coins)
    }

    /// One script summed up: a shop, or the Pokémon it battles or gives.
    fn entry(&self, found: &[Found]) -> Option<Value> {
        let marts: Vec<&Found> = found.iter().filter(|f| f.kind == "mart").collect();
        if !marts.is_empty() {
            let mut ids: Vec<i64> = Vec::new();
            for i in marts.iter().flat_map(|f| f.items.iter()) {
                if !ids.contains(i) {
                    ids.push(*i);
                }
            }
            let items: Vec<Value> = ids.iter().map(|&i| {
                let it = self.items.get(&i);
                json!({"id": i, "name": it.map(|i| i.name.clone()).unwrap_or_else(|| format!("Item {i}")), "price": it.map(|i| i.price).unwrap_or(0)})
            }).collect();
            return Some(json!({"kind": "shop", "items": items}));
        }
        let mons: Vec<&Found> = found.iter().filter(|f| matches!(f.kind, "wild" | "gift" | "egg")).collect();
        if mons.is_empty() || found.iter().any(|f| f.kind == "trainer") {
            return None;
        }
        let mut kind = if mons.iter().any(|f| f.kind == "wild") { "wild" } else if mons.iter().all(|f| f.kind == "egg") { "egg" } else { "gift" };
        if kind == "gift" && mons.iter().all(|f| f.coins.is_some()) {
            kind = "prize";
        }
        let list: Vec<Value> = mons.iter().filter(|f| f.kind != "wild" || kind == "wild").map(|f| self.found_mon(f)).collect();
        Some(json!({"kind": kind, "mons": list}))
    }
}

impl MapEvents {
    pub fn new(rom: &Rom, walker: &mut ScriptWalker, species: &dyn Fn(i64) -> String, items: &BTreeMap<i64, ItemInfo>) -> Self {
        let table: Vec<u8> = RSE_STARTERS.iter().flat_map(|&s| (s as u16).to_le_bytes()).collect();
        let starter_flag = rse_pokemon_get(&rom.code).filter(|_| super::rom::find(&rom.data, &table, 0).is_some());
        let ctx = Ctx { species, items };
        let mut by_map = Map::new();
        for m in rom.maps_in_order() {
            let found = Self::map_events(rom, walker, &ctx, starter_flag, m);
            if !found.is_empty() {
                by_map.insert(m.key(), Value::Array(found));
            }
        }
        MapEvents { by_map }
    }

    fn map_events(rom: &Rom, walker: &mut ScriptWalker, ctx: &Ctx, starter_flag: Option<i64>, m: &MapInfo) -> Vec<Value> {
        let d = &rom.data;
        let Some(ev) = rom.ptr(m.header_offset + 4) else { return vec![] };
        let mut out = Vec::new();
        if let Some(objs) = rom.ptr(ev + 4).filter(|_| rom.u8(ev) < 128) {
            for i in 0..d[ev] as usize {
                let o = objs + i * OBJECT_SIZE;
                let Some(script) = rom.ptr(o + 16) else { continue };
                let walked = walker.walk(rom, script, 3000);
                let mut entry = ctx.entry(&walked);
                if entry.is_none() && starter_flag.is_some_and(|sf| walked.iter().any(|f| f.kind == "setflag" && f.flag == sf)) {
                    let mons: Vec<Value> = RSE_STARTERS.iter().map(|&sp| ctx.mon(sp, Some(RSE_STARTER_LEVEL), 0, None)).collect();
                    entry = Some(json!({"kind": "gift", "mons": mons}));
                }
                let (x, y) = (rom.u16(o + 4) as i16 as i64, rom.u16(o + 6) as i16 as i64);
                if let Some(mut e) = entry.filter(|_| 0 <= x && x < m.width as i64 && 0 <= y && y < m.height as i64) {
                    e["x"] = json!(x);
                    e["y"] = json!(y);
                    e["gfx"] = json!(rom.u8(o + 1));
                    e["facing"] = json!(facing(rom.u8(o + 9))[0]);
                    let flag = rom.u16(o + 20);
                    if flag != 0 {
                        e["flag"] = json!(flag);
                    }
                    out.push(e);
                }
            }
        }
        let mut seen: HashSet<Vec<i64>> = HashSet::new();
        if let Some(coords) = rom.ptr(ev + 12).filter(|_| rom.u8(ev + 2) < 128) {
            for i in 0..d[ev + 2] as usize {
                let o = coords + i * COORD_SIZE;
                let Some(script) = rom.ptr(o + 12) else { continue };
                let Some(mut e) = ctx.entry(&walker.walk(rom, script, 3000)) else { continue };
                if e["kind"] == "shop" {
                    continue;
                }
                let sig: Vec<i64> = e["mons"].as_array().unwrap().iter().map(|m| m["species"].as_i64().unwrap()).collect();
                if !seen.insert(sig) {
                    continue;
                }
                e["x"] = json!(rom.u16(o) as i16);
                e["y"] = json!(rom.u16(o + 2) as i16);
                e["gfx"] = Value::Null;
                e["facing"] = json!("down");
                e["trigger"] = json!(true);
                out.push(e);
            }
        }
        // signs that start a battle (Southern Island's Latias or Latios)
        if let Some(bgs) = rom.ptr(ev + 16).filter(|_| rom.u8(ev + 3) < 128) {
            for i in 0..d[ev + 3] as usize {
                let o = bgs + i * BG_SIZE;
                let Some(script) = rom.ptr(o + 8).filter(|_| rom.u8(o + 5) < BG_SCRIPT_KINDS) else { continue };
                let Some(mut e) = ctx.entry(&walker.walk(rom, script, 3000)) else { continue };
                if e["kind"] != "wild" {
                    continue;
                }
                let sig: Vec<i64> = e["mons"].as_array().unwrap().iter().map(|m| m["species"].as_i64().unwrap()).collect();
                if !seen.insert(sig) {
                    continue;
                }
                e["x"] = json!(rom.u16(o) as i16);
                e["y"] = json!(rom.u16(o + 2) as i16);
                e["gfx"] = Value::Null;
                e["facing"] = json!("down");
                e["trigger"] = json!(true);
                out.push(e);
            }
        }
        out
    }
}
