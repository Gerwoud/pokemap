//! What you fight and pick up in Black and White: trainers, items, and special Pokémon.
//!
//! Most trainers stand on the map with their number in their script number. The rest (gym leaders,
//! rivals, Team Plasma) fight from a script: one you start by talking to someone, by stepping on a
//! tile, or that a scene of the map runs.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Value};

use super::encounters::BW_BLOCKED;
use super::maps::{Maps, Placed, World, CHUNK};
use super::nds::Bytes;
use super::people::DsTrainers;
use super::people5::{ground, spot, People5, FACING, PERSON_SIZE, SIGN_SIZE};
use super::script5::{Found, Player, Scene, Scripts, Start};
use super::shops::Shops;

const WARP_SIZE: usize = 20;
const TRIGGER_SIZE: usize = 22;
/// Trainer 1 has script 3001 (in Platinum it's 3000); the second of two who fight together counts from 5000.
const TRAINERS: [u16; 2] = [3000, 5000];
const BALLS: std::ops::Range<u16> = 7000..8000;
const HIDDEN: std::ops::Range<u16> = 8000..9000;
/// Numbers from here on belong to scripts every map shares.
const FIRST_SHARED: u16 = 2000;
/// By the value the scripts keep your choice as.
const STARTERS: [&str; 3] = ["Snivy", "Tepig", "Oshawott"];

pub struct Things5 {
    pub trainers: BTreeMap<String, Vec<Value>>,
    pub items: BTreeMap<String, Vec<Value>>,
    pub events: BTreeMap<String, Vec<Value>>,
    /// The sprite most item balls have.
    pub ball: Option<u16>,
}

struct Person {
    id: u16,
    gfx: u16,
    movement: u16,
    fights: bool,
    script: u16,
    facing: &'static str,
    sight: i64,
    range: (u16, u16),
    at: (i64, i64),
}

/// Where a script is started from.
struct From<'a> {
    at: (i64, i64),
    person: Option<&'a Person>,
    trigger: bool,
}

/// The ways someone looks by turns. 45 and 46 are told by who has them: they stand facing one of the two.
fn looks(p: &Person) -> Vec<&'static str> {
    match p.movement {
        2..=5 | 18 | 19 | 32..=44 | 63 | 64 => vec!["down", "up", "left", "right"], // turning, or walking about
        6 => vec!["up", "left"],
        7 => vec!["up", "right"],
        8 => vec!["down", "left"],
        9 => vec!["down", "right"],
        10 => vec!["up", "down", "left"],
        11 => vec!["up", "down", "right"],
        12 => vec!["up", "left", "right"],
        13 => vec!["down", "left", "right"],
        14 => vec!["up"],
        15 => vec!["down"],
        16 => vec!["left"],
        17 => vec!["right"],
        20 if p.range.0 != 0 => vec!["left", "right"], // to and fro
        20 => vec!["up", "down"],
        45 => vec!["up", "down"],
        46 => vec!["left", "right"],
        _ => vec![p.facing],
    }
}

/// What to call each of someone's teams, by the players who meet it.
fn labels(teams: &[&HashSet<Player>]) -> Vec<String> {
    let starter = |t: &HashSet<Player>| t.iter().next().filter(|a| t.iter().all(|b| b.starter == a.starter)).map(|a| a.starter as usize);
    let mode = |t: &HashSet<Player>| t.iter().next().filter(|a| t.iter().all(|b| b.challenge == a.challenge)).map(|a| a.challenge);
    let of: Vec<Option<bool>> = teams.iter().map(|t| mode(t)).collect();
    let by_starter = teams.len() == STARTERS.len() && teams.iter().all(|t| starter(t).is_some());
    let by_mode = of.contains(&Some(true)) && of.contains(&Some(false)) && !of.contains(&None);
    teams.iter().enumerate().map(|(k, t)| {
        if let Some(s) = starter(t).filter(|_| by_starter) {
            return format!("If you chose {}", STARTERS[s]);
        }
        if !by_mode {
            return format!("Battle {}", k + 1);
        }
        let name = if of[k] == Some(true) { "Challenge Mode" } else { "Normal Mode" };
        let (before, all) = (of[..k].iter().filter(|m| **m == of[k]).count(), of.iter().filter(|m| **m == of[k]).count());
        if all > 1 { format!("{name}, battle {}", before + 1) } else { name.into() }
    }).collect()
}

struct Reader<'a> {
    maps: &'a Maps,
    scripts: &'a Scripts,
    people: &'a People5,
    teams: &'a DsTrainers,
    shops: Option<Shops>,
}

impl Things5 {
    pub fn new(maps: &Maps, scripts: &Scripts, people: &People5, teams: &DsTrainers) -> Self {
        let r = Reader { maps, scripts, people, teams, shops: Shops::gen5(&maps.rom) };
        let mut out = Things5 { trainers: BTreeMap::new(), items: BTreeMap::new(), events: BTreeMap::new(), ball: None };
        let mut balls: BTreeMap<u16, usize> = BTreeMap::new();
        for w in &maps.worlds {
            for p in &w.placed {
                let (trainers, items, events) = r.map(w, p, &mut balls).unwrap_or_default();
                for (all, found) in [(&mut out.trainers, trainers), (&mut out.items, items), (&mut out.events, events)] {
                    if !found.is_empty() {
                        all.insert(p.map.key.clone(), found);
                    }
                }
            }
        }
        out.ball = balls.into_iter().max_by_key(|b| b.1).map(|b| b.0);
        out
    }
}

impl Reader<'_> {
    fn map(&self, w: &World, p: &Placed, balls: &mut BTreeMap<u16, usize>) -> Option<(Vec<Value>, Vec<Value>, Vec<Value>)> {
        let hid = p.map.header;
        let d = self.maps.event_data(hid)?;
        let count = |k: usize| d.u8_at(4 + k).map(|n| n as usize);
        let (n_signs, n_people, n_warps, n_triggers) = (count(0)?, count(1)?, count(2)?, count(3)?);
        let (mut trainers, mut items, mut events) = (Vec::new(), Vec::new(), Vec::new());

        let mut item = |script: u16, x: i64, y: i64, hidden: bool| {
            let (Some((mx, my)), Some((id, n))) = (spot(w, p, x, y), self.scripts.item(&self.maps.rom, script)) else { return };
            let desc = self.people.items.items.get(&id).map(|i| i.1.clone()).unwrap_or_default();
            let found = self.lifted(w, x, y, json!({"x": mx, "y": my, "item": id, "name": self.people.items.name(id), "desc": desc, "qty": n, "hidden": hidden, "flag": null}));
            if !items.contains(&found) { // some spots are in the list twice
                items.push(found);
            }
        };
        for k in 0..n_signs {
            let e = 8 + k * SIGN_SIZE;
            let script = d.u16_at(e)?;
            if HIDDEN.contains(&script) {
                item(script, d.i32_at(e + 8)? as i64, d.i32_at(e + 12)? as i64, true);
            }
        }
        let mut people = Vec::new();
        for k in 0..n_people {
            let at = 8 + n_signs * SIGN_SIZE + k * PERSON_SIZE;
            let r: Vec<u16> = (0..PERSON_SIZE / 2).map(|j| d.u16_at(at + j * 2)).collect::<Option<_>>()?;
            let one = Person { id: r[0], gfx: r[1], movement: r[2], fights: r[3] != 0, script: r[5], facing: FACING[(r[6] & 3) as usize], sight: r[7] as i64,
                               range: (r[10], r[11]), at: (r[14] as i64, r[15] as i64) };
            if BALLS.contains(&one.script) {
                *balls.entry(one.gfx).or_default() += 1;
                item(one.script, one.at.0, one.at.1, false);
            } else {
                people.push(one);
            }
        }

        // The same battle can hang from several people and tiles: one marker, a person's first.
        let mut fought: HashSet<i64> = HashSet::new();
        for one in &people {
            let from = From { at: one.at, person: Some(one), trigger: false };
            let standing = TRAINERS.iter().rev().find(|&&b| b <= one.script && one.script < b + 2000).map(|b| (one.script - b) as i64);
            if let Some(t) = standing {
                // the domes' visitors change by the day: a spot without a picture is one of them
                if 0 < t && t < self.teams.count() && self.people.sprite_file(self.maps, one.gfx).is_some() {
                    fought.insert(t);
                    trainers.extend(self.trainer(w, p, &from, 0, self.teams.trainer(self.maps, &self.people.items, t)));
                }
            } else {
                self.started(w, p, &from, one.script, &mut fought, &mut trainers, &mut events);
                self.sells(w, p, one, &mut events);
            }
        }
        let mut told: HashSet<u16> = people.iter().map(|one| one.script).collect();
        for k in 0..n_triggers {
            let e = 8 + n_signs * SIGN_SIZE + n_people * PERSON_SIZE + n_warps * WARP_SIZE + k * TRIGGER_SIZE;
            let Some(t) = (0..TRIGGER_SIZE / 2).map(|j| d.u16_at(e + j * 2).map(|v| v as i64)).collect::<Option<Vec<_>>>() else { break };
            if told.insert(t[0] as u16) {
                let middle = (t[5] + (t[7] - 1).max(0) / 2, t[6] + (t[8] - 1).max(0) / 2);
                self.started(w, p, &From { at: middle, person: None, trigger: true }, t[0] as u16, &mut fought, &mut trainers, &mut events);
            }
        }
        // What a scene of the map starts: at whoever speaks last before it.
        for script in (1..=self.scripts.count(&self.maps.rom, hid as usize)).filter(|s| !told.contains(s)) {
            let who = self.scripts.scenes(&self.maps.rom, hid as usize, script, Player::default()).iter().find_map(|s| s.who);
            if let Some(one) = people.iter().find(|one| Some(one.id) == who) {
                self.started(w, p, &From { at: one.at, person: Some(one), trigger: false }, script, &mut fought, &mut trainers, &mut events);
            }
        }
        Some((trainers, items, events))
    }

    /// The shop someone keeps.
    fn sells(&self, w: &World, p: &Placed, one: &Person, events: &mut Vec<Value>) {
        let (Some(shops), Some((mx, my))) = (&self.shops, spot(w, p, one.at.0, one.at.1)) else { return };
        if one.script >= FIRST_SHARED {
            return;
        }
        let gfx = self.people.sprite_file(self.maps, one.gfx).map(|_| one.gfx);
        for f in self.scripts.read(&self.maps.rom, p.map.header as usize, one.script) {
            let Found::Shop(which) = f else { continue };
            let Some(items) = shops.stock(self.maps, &self.people.items, which) else { continue };
            events.push(self.lifted(w, one.at.0, one.at.1, json!({"x": mx, "y": my, "gfx": gfx, "facing": one.facing, "kind": "shop", "items": items})));
        }
    }

    fn lifted(&self, w: &World, x: i64, y: i64, mut v: Value) -> Value {
        let l = ground(self.maps, w, x, y);
        if l != 0.0 {
            v["lift"] = json!(l);
        }
        v
    }

    /// Everything a script of the map starts, whichever starter you have and however hard you play.
    #[allow(clippy::too_many_arguments)]
    fn started(&self, w: &World, p: &Placed, from: &From, script: u16, fought: &mut HashSet<i64>, trainers: &mut Vec<Value>, events: &mut Vec<Value>) {
        if script >= FIRST_SHARED {
            return;
        }
        let hid = p.map.header as usize;
        let modes = if self.scripts.modes { 2 } else { 1 };
        let players = (0..modes).flat_map(|m| (0..STARTERS.len()).map(move |s| Player { starter: s as u16, challenge: m == 1 }));
        let by_player: Vec<(Player, Vec<Scene>)> = players.map(|who| (who, self.scripts.scenes(&self.maps.rom, hid, script, who))).collect();
        // The battles, one group per opponent: their team for each player.
        let mut groups: Vec<((String, String), Vec<(Value, HashSet<Player>)>)> = Vec::new();
        for (player, scenes) in &by_player {
            for scene in scenes {
                let Start::Battle(ids) = &scene.start else { continue };
                for &t in ids.iter().filter(|&&t| 0 < t && t < self.teams.count()) {
                    let Some(mut team) = self.teams.trainer(self.maps, &self.people.items, t) else { continue };
                    if team["intro"] == "" && ids.len() == 1 {
                        team["intro"] = json!(scene.said.clone().unwrap_or_default());
                    }
                    let who = (team["class"].to_string(), if ids.len() > 1 { t.to_string() } else { team["name"].to_string() });
                    let k = groups.iter().position(|g| g.0 == who).unwrap_or_else(|| {
                        groups.push((who, Vec::new()));
                        groups.len() - 1
                    });
                    match groups[k].1.iter_mut().find(|x| x.0["trainerId"] == team["trainerId"]) {
                        Some(x) => { x.1.insert(*player); }
                        None => groups[k].1.push((team, HashSet::from([*player]))),
                    }
                }
            }
        }
        let mut beside = 0;
        for (_, teams) in groups {
            let ids: Vec<i64> = teams.iter().filter_map(|t| t.0["trainerId"].as_i64()).collect();
            if ids.iter().all(|t| fought.contains(t)) {
                continue;
            }
            fought.extend(&ids);
            let mut entry = teams[0].0.clone();
            if teams.len() > 1 {
                let labels = labels(&teams.iter().map(|t| &t.1).collect::<Vec<_>>());
                entry["variants"] = teams.iter().zip(labels).map(|((team, _), label)| {
                    let mut team = team.clone();
                    team["label"] = json!(label);
                    team
                }).collect();
            }
            let placed = self.trainer(w, p, from, beside, Some(entry));
            if let Some(mut t) = placed {
                let given = self.people.talk(self.maps, self.scripts, p.map.header, script).1;
                if beside == 0 && !given.is_empty() {
                    t["gives"] = json!(given);
                }
                trainers.push(t);
                beside += 1;
            }
        }
        let Some((mx, my)) = spot(w, p, from.at.0, from.at.1) else { return };
        let mut found: Vec<(&str, Vec<i64>, i64)> = Vec::new();
        for scene in by_player.iter().flat_map(|p| &p.1) {
            let (kind, species, level) = match &scene.start {
                Start::Wild(s, l) => ("wild", vec![*s], *l),
                Start::Gift(s, l) => ("gift", s.clone(), *l),
                Start::Egg(s) => ("egg", vec![*s], 1),
                Start::Battle(_) => continue,
            };
            if !found.contains(&(kind, species.clone(), level)) {
                found.push((kind, species, level));
            }
        }
        for (kind, species, level) in found {
            let mons: Vec<Value> = species.iter().filter_map(|s| Some(json!({"species": s, "name": self.teams.species.get(s)?, "level": level}))).collect();
            if mons.is_empty() {
                continue;
            }
            let gfx = from.person.filter(|one| self.people.sprite_file(self.maps, one.gfx).is_some()).map(|one| one.gfx);
            let mut e = json!({"x": mx, "y": my, "gfx": gfx, "facing": from.person.map_or("down", |one| one.facing), "kind": kind, "mons": mons});
            if from.trigger {
                e["trigger"] = json!(true);
            }
            let e = self.lifted(w, from.at.0, from.at.1, e);
            if !events.iter().any(|o| ["x", "y", "mons"].iter().all(|k| o[k] == e[k])) {
                events.push(e);
            }
        }
    }

    /// A trainer's marker: where they stand, which ways they look and how far they see.
    fn trainer(&self, w: &World, p: &Placed, from: &From, beside: i64, team: Option<Value>) -> Option<Value> {
        let mut t = team?;
        let (x, y) = (from.at.0 + beside, from.at.1);
        let (mx, my) = spot(w, p, x, y)?;
        t["x"] = json!(mx);
        t["y"] = json!(my);
        let one = from.person.filter(|_| beside == 0);
        t["gfx"] = json!(one.filter(|one| self.people.sprite_file(self.maps, one.gfx).is_some()).map(|one| one.gfx));
        let ways = one.map_or(vec!["down"], looks);
        t["facing"] = json!(one.map(|one| one.facing).filter(|f| ways.contains(f)).unwrap_or(ways[0]));
        let sight = one.filter(|one| one.fights).map_or(0, |one| one.sight);
        t["sight"] = json!(sight);
        if sight != 0 {
            // Hemmed in on every side by the walls' data: a gym's moving floor, which it leaves out.
            let reach: HashMap<_, _> = ways.iter().map(|&way| (way, self.reach(w, x, y, way, sight))).collect();
            if reach.values().any(|&n| n > 0) {
                t["reach"] = json!(reach);
            }
        }
        t["looks"] = json!(ways);
        if from.trigger {
            t["trigger"] = json!([mx, my]);
        }
        Some(self.lifted(w, x, y, t))
    }

    /// How many tiles a trainer really sees before something is in the way.
    fn reach(&self, w: &World, x: i64, y: i64, way: &str, sight: i64) -> i64 {
        let (dx, dy) = match way {
            "down" => (0, 1),
            "up" => (0, -1),
            "left" => (-1, 0),
            _ => (1, 0),
        };
        (1..=sight).take_while(|k| {
            let (tx, ty) = (x + dx * k, y + dy * k);
            let cid = w.matrix.chunk(tx.div_euclid(CHUNK), ty.div_euclid(CHUNK));
            let t = (ty.rem_euclid(CHUNK) * CHUNK + tx.rem_euclid(CHUNK)) as usize;
            cid >= 0 && self.maps.collision(cid as usize).iter().any(|layer| layer[t * 4 + 3] & BW_BLOCKED == 0)
        }).count() as i64
    }
}
