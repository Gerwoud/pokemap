//! pokesim: Better Town Map's Gen 3 battle engine in Rust, for long simulation runs. The JavaScript engine in
//! frontend/js/sim stays the reference; this one must give the same battle for the same seed
//! (research/validation/rust.js checks it).
//!
//! From Node:  const sim = require("engine-rs/pokesim.node");
//!             const h = sim.load(JSON.stringify(battleData));
//!             JSON.parse(sim.winRate(h, JSON.stringify(team), JSON.stringify(trainer), n, seed, badges))

pub mod ai;
pub mod battle;
pub mod data;

use std::sync::{Mutex, OnceLock};

#[macro_use]
extern crate napi_derive;

static GAMES: OnceLock<Mutex<Vec<&'static data::Data>>> = OnceLock::new();

fn games() -> &'static Mutex<Vec<&'static data::Data>> {
    GAMES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Loads a game's battle data; returns a handle for winRate.
#[napi]
pub fn load(json: String) -> napi::Result<u32> {
    let d = data::Data::from_json(&json).map_err(napi::Error::from_reason)?;
    let mut g = games().lock().unwrap();
    g.push(Box::leak(Box::new(d)));
    Ok((g.len() - 1) as u32)
}

/// The same as BT.winRate(data, mine, theirs, {n, seed, badges}), as JSON.
#[napi(js_name = "winRate")]
pub fn win_rate(handle: u32, mine: String, theirs: String, n: i64, seed: f64, badges: i64) -> napi::Result<String> {
    let d: &'static data::Data = *games().lock().unwrap().get(handle as usize).ok_or_else(|| napi::Error::from_reason("no such game"))?;
    let mine: Vec<battle::MonSpec> = serde_json::from_str(&mine).map_err(|e| napi::Error::from_reason(e.to_string()))?;
    let theirs: battle::TrainerSpec = serde_json::from_str(&theirs).map_err(|e| napi::Error::from_reason(e.to_string()))?;
    let seed = (seed as i64).rem_euclid(1 << 32) as u32;
    let r = battle::win_rate(d, &mine, &theirs, n, seed, badges);
    serde_json::to_string(&r).map_err(|e| napi::Error::from_reason(e.to_string()))
}

/// One battle, for checking against the JavaScript engine: win, turns, and every Pokémon's HP at the end.
#[napi(js_name = "battle")]
pub fn one_battle(handle: u32, mine: String, theirs: String, seed: f64, badges: i64) -> napi::Result<String> {
    let d: &'static data::Data = *games().lock().unwrap().get(handle as usize).ok_or_else(|| napi::Error::from_reason("no such game"))?;
    let mine: Vec<battle::MonSpec> = serde_json::from_str(&mine).map_err(|e| napi::Error::from_reason(e.to_string()))?;
    let theirs: battle::TrainerSpec = serde_json::from_str(&theirs).map_err(|e| napi::Error::from_reason(e.to_string()))?;
    let my: Vec<battle::Mon> = mine.iter().map(|m| battle::make_mon(d, m)).collect();
    let th: Vec<battle::Mon> = theirs.mons.iter().map(|m| battle::make_mon(d, m)).collect();
    let items = theirs.items.clone().unwrap_or_default();
    let mut b = battle::Battle::new(d, &my, &th, (seed as i64).rem_euclid(1 << 32) as u32, badges, theirs.ai.unwrap_or(7), &items);
    let r = b.run(300);
    let hp: Vec<Vec<i64>> = b.sides.iter().map(|s| s.mons.iter().map(|m| m.hp).collect()).collect();
    Ok(serde_json::json!({ "win": r.win as i32, "turns": r.turns, "hp": hp }).to_string())
}
