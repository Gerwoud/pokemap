//! "What opened up?": which places a field move (Cut, Surf, Strength...) lets you into. It walks every map
//! from the town you start in, through doors and over ledges, once without the move and once with it, and
//! the difference is what opened. Each game says what its ground is (`Atlas`); the walking is the same for all.
//! It knows the land and little of the story: only the few blocks that decide which way round you go (`gates`:
//! Saffron's guards, a sleeping Snorlax) and the rides you can't do without (`rides`).

use std::collections::{HashMap, HashSet, VecDeque};

use serde_json::{json, Value};

use crate::api::Reply;

/// A way to walk, as an index into STEPS; `1 << way` in a set of them.
pub type Way = usize;
pub const DOWN: Way = 0;
pub const UP: Way = 1;
pub const LEFT: Way = 2;
pub const RIGHT: Way = 3;
const STEPS: [(i32, i32); 4] = [(0, 1), (0, -1), (-1, 0), (1, 0)];
const fn back(way: Way) -> Way {
    way ^ 1
}

/// The moves that clear the way, in the order of `Atlas::moves`' bits.
pub const MOVES: [&str; 8] = ["cut", "rocksmash", "strength", "surf", "whirlpool", "dive", "waterfall", "rockclimb"];
pub fn bit(id: &str) -> u8 {
    MOVES.iter().position(|m| *m == id).map_or(0, |k| 1 << k)
}

/// A move's number, the same in every game, as one of MOVES.
pub fn id_of(number: i64) -> Option<&'static str> {
    Some(MOVES[[15, 249, 70, 57, 250, 291, 127, 431].iter().position(|n| *n == number)?])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ground {
    Void,           // another map's, inside this one's box
    Wall,
    Floor,
    Water,
    Waterfall,      // down it goes by itself, up needs the move
    Whirlpool,
    Climb,          // a rock face, for Rock Climb: `shut` says which way it goes
    Current(Way),   // water that only lets you go on one way
    Over(Way),      // a ledge: from the step before it you land on the step after it
    Edge(u8),       // you stand on it and jump over the next step, these ways
}

#[derive(Clone, Copy)]
pub struct Cell {
    pub ground: Ground,
    pub height: u8, // GBA, DS: the step's elevation (0 joins any two, 15 is a bridge); 0 elsewhere
    pub shut: u8,   // sides you can't cross
    pub tile: u8,   // for `Atlas::apart`
    pub wild: u8,   // 1 land encounters, 2 water, 0 none
}

impl Cell {
    pub fn new(ground: Ground) -> Self {
        Cell { ground, height: 0, shut: 0, tile: 0, wild: 0 }
    }
}

/// The DS games' surfaces you can stand on.
pub struct Floors {
    pub heights: Vec<[i16; 4]>, // by step, lowest first, in 16ths of a step: as many as there are, then NO_FLOOR
    pub moving: bool,           // lifts and the like: height doesn't stop you
    pub tilt: f32,              // how much of its height moves a step up in the picture
}
pub const NO_FLOOR: i16 = i16::MIN;
const TOO_HIGH: i16 = 20; // a step up or down you can't make
const HIGH_BANK: i16 = 32; // the same onto the water and off it; any higher is a bridge

pub struct Area {
    pub key: String,
    pub world: String,
    pub x: i32, // in its world
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub town: bool,
    pub cells: Vec<Cell>,
    pub floors: Option<Floors>, // the DS games; elsewhere a cell's height decides
    pub apart: Vec<(u8, u8)>, // tiles you can't step between (Red to Yellow: a cave's upper and lower floor)
}

/// A map, or one step of it, that stays closed until you've been to the map where you get the key.
pub struct Gate {
    pub map: String,
    pub step: Option<(i32, i32)>,
    pub key: String,
}

type Spot = (String, i32, i32); // world, x, y

pub struct Atlas {
    pub start: String, // the town you start in
    pub areas: Vec<Area>,
    pub doors: Vec<(Spot, Spot, u8)>, // from, to, the moves it takes
    pub any_side: bool, // doors and waterfalls can face any way, not only towards you (Unova)
    pub moves: Vec<(&'static str, Value)>, // id, what the page shows (moveName, hm, hmItem, badge, leader)
    pub blocks: Vec<(String, i32, i32, u8)>, // map, x, y, the move that clears it
    pub gates: Vec<Gate>,
    pub rides: Vec<(String, String)>, // once you've been to the first map, you can get to the second
    pub things: HashMap<String, Vec<(i32, i32)>>, // map -> where something is: items, people, trainers
    ready: Option<Ready>,
}

struct Ready {
    by_world: HashMap<String, Vec<usize>>,
    doors: HashMap<(usize, usize), Vec<(usize, usize, u8)>>,
    blocks: HashMap<(usize, usize), u8>,
    gates: Vec<(usize, Option<usize>, usize)>, // area, step, the area with the key
    rides: Vec<(usize, (usize, usize))>,
    seeds: Vec<(usize, usize)>,
}

/// Where you can stand.
#[derive(Clone)]
struct Reached {
    at: Vec<Vec<u16>>, // per area and step: the heights (or on the DS, which of its floors) you stand there at, as bits
    order: Vec<usize>, // the areas, in the order you get to new ground there
}

impl Atlas {
    pub fn new(start: String) -> Self {
        Atlas { start, areas: vec![], doors: vec![], any_side: false, moves: vec![], blocks: vec![], gates: vec![], rides: vec![], things: HashMap::new(), ready: None }
    }

    /// A Pokémon standing in the way (one of /events' battles) until you've been to `key`.
    pub fn sleeper(&mut self, events: &Value, species: i64, key: &str) {
        for (map, list) in events.as_object().into_iter().flatten() {
            for e in list.as_array().into_iter().flatten().filter(|e| e["kind"] == "wild" && e["mons"][0]["species"] == species) {
                if let (Some(x), Some(y)) = (e["x"].as_i64(), e["y"].as_i64()) {
                    self.gates.push(Gate { map: map.clone(), step: Some((x as i32, y as i32)), key: key.to_string() });
                }
            }
        }
    }

    /// Notes where everything in one of the API's answers ({"maps": {map: [{x, y}]}}) is.
    pub fn note_things(&mut self, maps: &Value, lists: &[&str]) {
        for (key, v) in maps.as_object().into_iter().flatten() {
            let all: Vec<&Value> = if lists.is_empty() { v.as_array().into_iter().flatten().collect() } else { lists.iter().filter_map(|l| v[*l].as_array()).flatten().collect() };
            let spots = self.things.entry(key.clone()).or_default();
            for e in all {
                if let (Some(x), Some(y)) = (e["x"].as_i64(), e["y"].as_i64()) {
                    spots.push((x as i32, y as i32));
                }
            }
        }
    }

    /// Notes the trees, rocks, boulders in /npcs' answer, and what each move needs.
    pub fn note_obstacles(&mut self, maps: &Value) {
        for (key, v) in maps.as_object().into_iter().flatten() {
            for o in v["obstacles"].as_array().into_iter().flatten() {
                let Some(id) = o["move"].as_i64().and_then(id_of) else { continue };
                self.add_move(id, o);
                // whirlpools and waterfalls are ground: every step of them, not only the one with the sign
                if !matches!(id, "whirlpool" | "waterfall") {
                    self.blocks.push((key.clone(), o["x"].as_i64().unwrap_or(-1) as i32, o["y"].as_i64().unwrap_or(-1) as i32, bit(id)));
                }
            }
        }
    }

    pub fn add_move(&mut self, id: &'static str, from: &Value) {
        if self.moves.iter().any(|m| m.0 == id) {
            return;
        }
        let mut out = json!({"id": id});
        for k in ["moveName", "hm", "hmItem", "badge", "leader"] {
            if let Some(v) = from.get(k) {
                out[k] = v.clone();
            }
        }
        self.moves.push((id, out));
    }

    fn prepare(&mut self) {
        if self.ready.is_some() {
            return;
        }
        let mut by_world: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, a) in self.areas.iter().enumerate() {
            by_world.entry(a.world.clone()).or_default().push(i);
        }
        let mut r = Ready { by_world, doors: HashMap::new(), blocks: HashMap::new(), gates: vec![], rides: vec![], seeds: vec![] };
        for (from, to, needs) in &self.doors {
            if let (Some(f), Some(t)) = (self.at(&r, &from.0, from.1, from.2), self.at(&r, &to.0, to.1, to.2)) {
                r.doors.entry(f).or_default().push((t.0, t.1, *needs));
            }
        }
        let index: HashMap<&str, usize> = self.areas.iter().enumerate().map(|(i, a)| (a.key.as_str(), i)).collect();
        let step = |a: usize, x: i32, y: i32| {
            let area = &self.areas[a];
            ((0..area.w).contains(&x) && (0..area.h).contains(&y)).then(|| (y * area.w + x) as usize)
        };
        for (key, x, y, needs) in &self.blocks {
            if let Some((a, c)) = index.get(key.as_str()).and_then(|&a| Some((a, step(a, *x, *y)?))) {
                r.blocks.insert((a, c), *needs);
            }
        }
        for g in &self.gates {
            let (Some(&a), Some(&key)) = (index.get(g.map.as_str()), index.get(g.key.as_str())) else { continue };
            r.gates.push((a, g.step.and_then(|(x, y)| step(a, x, y)), key));
        }
        // Where you start: a door of the first town. A town no land or sea leads to (an island with its own
        // ferry) is a place to start from too.
        let door_of = |r: &Ready, a: usize| r.doors.keys().filter(|k| k.0 == a).min().copied();
        r.seeds.extend(index.get(self.start.as_str()).and_then(|&a| door_of(&r, a)));
        for (from, to) in &self.rides {
            let (Some(&from), Some(&to)) = (index.get(from.as_str()), index.get(to.as_str())) else { continue };
            if let Some(d) = door_of(&r, to) {
                r.rides.push((from, d));
            }
        }
        let mut reached = self.walk(&r, u8::MAX, None);
        for a in (0..self.areas.len()).filter(|&a| self.areas[a].town) {
            if reached.at[a].iter().all(|h| *h == 0) {
                if let Some(d) = door_of(&r, a) {
                    r.seeds.push(d);
                    reached = self.walk(&r, u8::MAX, None);
                }
            }
        }
        // A tree is a wall until you cut it: what's under it is floor.
        for &(a, c) in r.blocks.keys() {
            if self.areas[a].cells[c].ground == Ground::Wall {
                self.areas[a].cells[c].ground = Ground::Floor;
            }
        }
        self.ready = Some(r);
    }

    fn at(&self, r: &Ready, world: &str, x: i32, y: i32) -> Option<(usize, usize)> {
        r.by_world.get(world)?.iter().copied().find_map(|i| {
            let a = &self.areas[i];
            let (lx, ly) = (x - a.x, y - a.y);
            (lx >= 0 && ly >= 0 && lx < a.w && ly < a.h).then(|| (i, (ly * a.w + lx) as usize)).filter(|&(_, c)| a.cells[c].ground != Ground::Void)
        })
    }

    /// The heights of a step's floors, on the DS.
    fn floors(&self, a: usize, c: usize) -> Option<&[i16; 4]> {
        self.areas[a].floors.as_ref().map(|f| &f.heights[c])
    }

    /// The heights you can be at when a door, a jump or a boat puts you on a step.
    fn landing(&self, (a, c): (usize, usize)) -> Vec<u8> {
        match self.floors(a, c) {
            Some(f) => (0..4).filter(|&k| k == 0 || f[k as usize] != NO_FLOOR).collect(),
            None => vec![self.areas[a].cells[c].height],
        }
    }

    /// The floor of the next step that's nearest to where you are (`from`), unless that's too far up or down.
    /// Rock faces and waterfalls take you up any height.
    fn floor_beside(&self, (a, c, h): (usize, usize, u8), from: i16, next: (usize, usize), there: &[i16; 4]) -> Option<u8> {
        let steep = |a: usize, c: usize| matches!(self.areas[a].cells[c].ground, Ground::Climb | Ground::Waterfall);
        if from == NO_FLOOR || there[0] == NO_FLOOR {
            return Some(0);
        }
        let far = |k: usize| there[k].saturating_sub(from).saturating_abs();
        let k = (0..4).filter(|&k| there[k] != NO_FLOOR).min_by_key(|&k| far(k))?;
        let limit = if self.afloat((a, c, h)) != self.afloat((next.0, next.1, k as u8)) { HIGH_BANK } else { TOO_HIGH };
        let moving = self.areas[a].floors.as_ref().is_some_and(|f| f.moving);
        (far(k) < limit || moving || steep(a, c) || steep(next.0, next.1)).then_some(k as u8)
    }

    /// Whether a step onto a waterfall goes up it.
    fn climbs(&self, (a, c, h): (usize, usize, u8), next: (usize, usize), way: Way) -> bool {
        match (self.floors(a, c), self.floors(next.0, next.1)) {
            (Some(from), Some(to)) if self.any_side => to[0].saturating_sub(from[h as usize]) >= TOO_HIGH,
            _ => way == UP,
        }
    }

    /// On the water, or under a bridge over it.
    fn afloat(&self, (a, c, h): (usize, usize, u8)) -> bool {
        let cell = self.areas[a].cells[c];
        let under = match self.floors(a, c) {
            Some(f) => h == 0 && f[1] != NO_FLOOR,
            None => h == 1,
        };
        matches!(cell.ground, Ground::Water | Ground::Waterfall | Ground::Whirlpool | Ground::Current(_)) || (cell.height == 15 && under)
    }

    fn beside(&self, r: &Ready, (a, c): (usize, usize), way: Way) -> Option<(usize, usize)> {
        let area = &self.areas[a];
        let (x, y) = (c as i32 % area.w + STEPS[way].0, c as i32 / area.w + STEPS[way].1);
        if x >= 0 && y >= 0 && x < area.w && y < area.h {
            let c = (y * area.w + x) as usize;
            if area.cells[c].ground != Ground::Void {
                return Some((a, c));
            }
        }
        self.at(r, &area.world, area.x + x, area.y + y)
    }

    /// Every step you can stand on with these moves, going on from where you could already get (`from`).
    fn walk(&self, r: &Ready, have: u8, from: Option<&Reached>) -> Reached {
        let mut seen = from.cloned().unwrap_or_else(|| Reached { at: self.areas.iter().map(|a| vec![0; a.cells.len()]).collect(), order: vec![] });
        seen.order.clear();
        let been = |seen: &Reached, a: usize| seen.at[a].iter().any(|h| *h != 0);
        let mut keys: HashSet<usize> = HashSet::new();
        loop {
            keys.extend(r.gates.iter().map(|g| g.2).filter(|&k| been(&seen, k)));
            let mut todo: VecDeque<(usize, usize, u8)> = VecDeque::new();
            for (a, cells) in seen.at.iter().enumerate() {
                todo.extend(cells.iter().enumerate().filter(|(_, h)| **h != 0).flat_map(|(c, h)| (0..16).filter(move |k| h & (1 << k) != 0).map(move |k| (a, c, k))));
            }
            let rides = r.rides.iter().filter(|(from, _)| been(&seen, *from)).map(|(_, to)| to);
            let starts: Vec<(usize, usize)> = r.seeds.iter().chain(rides).copied().collect();
            let size = todo.len();
            let closed: HashSet<(usize, Option<usize>)> = r.gates.iter().filter(|g| !keys.contains(&g.2)).map(|g| (g.0, g.1)).collect();
            self.spread(r, have, &closed, &starts, &mut seen, &mut todo);
            let found = seen.at.iter().flatten().map(|h| h.count_ones() as usize).sum::<usize>();
            // Again, while new ground brought a key or a ride
            if found == size {
                return seen;
            }
        }
    }

    fn spread(&self, r: &Ready, have: u8, closed: &HashSet<(usize, Option<usize>)>, starts: &[(usize, usize)], seen: &mut Reached, todo: &mut VecDeque<(usize, usize, u8)>) {
        let open = |(a, c): (usize, usize)| !closed.contains(&(a, None)) && !closed.contains(&(a, Some(c)));
        let go = |seen: &mut Reached, todo: &mut VecDeque<_>, (a, c): (usize, usize), h: u8| {
            if seen.at[a][c] & (1 << h) == 0 && open((a, c)) {
                if seen.at[a][c] == 0 && !seen.order.contains(&a) {
                    seen.order.push(a);
                }
                seen.at[a][c] |= 1 << h;
                todo.push_back((a, c, h));
            }
        };
        let can = |needs: u8| needs & !have == 0;
        let doors = |seen: &mut Reached, todo: &mut VecDeque<_>, at: (usize, usize)| {
            for &(a, c, needs) in r.doors.get(&at).into_iter().flatten() {
                if can(needs) {
                    self.landing((a, c)).into_iter().for_each(|h| go(seen, todo, (a, c), h));
                }
            }
        };
        for &s in starts {
            self.landing(s).into_iter().for_each(|h| go(seen, todo, s, h));
        }
        let surf = bit("surf");
        while let Some((a, c, h)) = todo.pop_front() {
            let here = self.areas[a].cells[c];
            doors(seen, todo, (a, c));
            let afloat = self.afloat((a, c, h));
            for way in 0..4 {
                if matches!(here.ground, Ground::Current(w) if w != way) || here.shut & (1 << way) != 0 {
                    continue;
                }
                let Some(next) = self.beside(r, (a, c), way) else { continue };
                let there = self.areas[next.0].cells[next.1];
                let hop = match (here.ground, there.ground) {
                    (Ground::Edge(ways), _) => ways & (1 << way) != 0,
                    (_, Ground::Over(w)) => w == way,
                    _ => false,
                };
                if hop {
                    if let Some(land) = self.beside(r, next, way).filter(|l| self.areas[l.0].cells[l.1].ground != Ground::Wall) {
                        self.landing(land).into_iter().for_each(|h| go(seen, todo, land, h));
                    }
                    continue;
                }
                if there.ground == Ground::Wall && (way == UP || self.any_side) {
                    doors(seen, todo, next); // a door in a wall opens as you walk into it
                }
                if there.shut & (1 << back(way)) != 0 || !can(r.blocks.get(&next).copied().unwrap_or(0)) {
                    continue;
                }
                let wet = match there.ground {
                    Ground::Void | Ground::Wall | Ground::Over(_) => continue,
                    Ground::Floor | Ground::Edge(_) => 0,
                    Ground::Water | Ground::Current(_) => surf,
                    Ground::Climb => bit("rockclimb"),
                    Ground::Whirlpool => surf | bit("whirlpool"),
                    Ground::Waterfall if self.climbs((a, c, h), next, way) => surf | bit("waterfall"),
                    Ground::Waterfall => surf,
                };
                if !can(wet) {
                    continue;
                }
                let area = &self.areas[a];
                if next.0 == a && area.apart.iter().any(|&(p, q)| (p, q) == (here.tile, there.tile) || (q, p) == (here.tile, there.tile)) {
                    continue;
                }
                if let (Some(from), Some(to)) = (self.floors(a, c), self.floors(next.0, next.1)) {
                    let Some(k) = self.floor_beside((a, c, h), from[h as usize], next, to) else { continue };
                    if can(surf) || afloat || wet != 0 || !self.afloat((next.0, next.1, k)) {
                        go(seen, todo, next, k);
                    }
                    continue;
                }
                // The GBA games' floors: you stay on yours, but get on and off the water at the shore (3).
                let level = h == 0 || there.height == 0 || there.height == 15 || there.height == h;
                let shore = if wet != 0 { !afloat && h == 3 } else { afloat && there.height == 3 };
                if !level && !shore {
                    continue;
                }
                let height = if level && (there.height == 15 || here.height == 15) { h } else { there.height };
                go(seen, todo, next, height);
            }
        }
    }

    /// /reach: the moves there are. /reach/{have}/{new}: what `new` opens for someone with `have` (joined by commas).
    pub fn answer(&mut self, have: &str, new: &str) -> Option<Value> {
        let new = bit(new);
        if new == 0 {
            return None;
        }
        self.prepare();
        let r = self.ready.as_ref().unwrap();
        let have = have.split(',').fold(0, |m, id| m | bit(id)) & !new;
        let before = self.walk(r, have, None);
        let after = self.walk(r, have | new, Some(&before));
        let mut opened = Vec::new();
        for &i in &after.order {
            let a = &self.areas[i];
            let (before, after) = (&before.at[i], &after.at[i]);
            let fresh = |c: usize| after[c] != 0 && before[c] == 0;
            // On the DS, how many pixels up the picture its highest new floor is drawn.
            let lift = |c: usize| a.floors.as_ref().map_or(0, |f| {
                let top = f.heights[c][15 - after[c].leading_zeros() as usize];
                if top == NO_FLOOR { 0 } else { (top as f32 * f.tilt).round() as i32 }
            });
            let mut rows: Vec<[i32; 4]> = Vec::new(); // y, first x, last x, lift
            for c in (0..a.cells.len()).filter(|&c| fresh(c)) {
                let (x, y) = (c as i32 % a.w, c as i32 / a.w);
                match rows.last_mut() {
                    Some(l) if l[0] == y && l[2] == x - 1 && l[3] == lift(c) => l[2] = x,
                    _ => rows.push([y, x, x, lift(c)]),
                }
            }
            let rows: Vec<&[i32]> = rows.iter().map(|r| if r[3] == 0 { &r[..3] } else { &r[..] }).collect();
            // A thing is yours if you can stand on it or, when it's set in a wall or on a counter, beside it.
            let touches = |seen: &[u16], x: i32, y: i32| {
                let at = |x: i32, y: i32| x >= 0 && y >= 0 && x < a.w && y < a.h && seen[(y * a.w + x) as usize] != 0;
                let solid = x < 0 || y < 0 || x >= a.w || y >= a.h || a.cells[(y * a.w + x) as usize].ground == Ground::Wall;
                at(x, y) || (solid && STEPS.iter().any(|(dx, dy)| at(x + dx, y + dy)))
            };
            let mut things: Vec<(i32, i32)> = self.things.get(&a.key).into_iter().flatten().copied().filter(|&(x, y)| touches(after, x, y) && !touches(before, x, y)).collect();
            things.sort();
            things.dedup();
            let wild = |seen: &[u16], kind: u8| (0..a.cells.len()).any(|c| seen[c] != 0 && a.cells[c].wild == kind);
            let now = |kind: u8| wild(after, kind) && !wild(before, kind);
            opened.push(json!({"map": a.key, "new": before.iter().all(|h| *h == 0), "rows": rows, "things": things, "land": now(1), "water": now(2)}));
        }
        // What the move clears without opening anything: there was another way round.
        let round: Vec<Value> = self.blocks.iter().filter(|b| b.3 == new).filter_map(|(key, x, y, _)| {
            let i = self.areas.iter().position(|a| &a.key == key)?;
            let a = &self.areas[i];
            let beside = STEPS.iter().filter_map(|(dx, dy)| {
                let (x, y) = (x + dx, y + dy);
                (x >= 0 && y >= 0 && x < a.w && y < a.h).then(|| (y * a.w + x) as usize)
            });
            let (mut old, mut fresh) = (false, false);
            for c in beside {
                old |= before.at[i][c] != 0;
                fresh |= after.at[i][c] != 0 && before.at[i][c] == 0;
            }
            (old && !fresh).then(|| json!({"map": key, "x": x, "y": y}))
        }).collect();
        Some(json!({"opened": opened, "round": round}))
    }

    pub fn moves_json(&self) -> Value {
        let mut list: Vec<&(&str, Value)> = self.moves.iter().collect();
        // Without badges (Unova), the game has listed them in the order you get them.
        if list.iter().any(|m| m.1["badge"].is_i64()) {
            list.sort_by_key(|m| (m.1["badge"].as_i64().unwrap_or(99), MOVES.iter().position(|x| *x == m.0)));
        }
        json!({"moves": list.iter().map(|m| &m.1).collect::<Vec<_>>()})
    }

    /// For the tests: the maps nothing leads to even with every move.
    pub fn unreached(&mut self) -> Vec<String> {
        self.prepare();
        let all = self.walk(self.ready.as_ref().unwrap(), u8::MAX, None).at;
        self.areas.iter().zip(all).filter(|(_, s)| s.iter().all(|h| *h == 0)).map(|(a, _)| a.key.clone()).collect()
    }
}

/// Answers /reach and /reach/{have}/{new}; `have` is "none" for nothing yet.
pub fn reply(atlas: &mut Atlas, rest: &[&str]) -> Reply {
    match rest {
        [] => Reply::Json(atlas.moves_json()),
        ["unreached"] => Reply::Json(json!(atlas.unreached())),
        [have, new] => atlas.answer(have, new).map_or_else(|| Reply::NotFound("no such move".into()), Reply::Json),
        _ => Reply::NotFound("unknown".into()),
    }
}
