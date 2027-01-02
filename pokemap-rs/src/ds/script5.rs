//! The Unova games' scripts: what a person or a sign says, and what they hand over.
//!
//! A map's script file starts with where each script begins, and a script is a row of commands:
//! a 16-bit number, then its arguments. How long those are is only known to the code that runs
//! each command, so the lengths are listed in commands5.rs.

use std::collections::{HashMap, HashSet, VecDeque};

use super::commands5::{ARGS, ARGS_2, FIRST_OWN, OWN_2};
use super::gen5;
use super::nds::{blz_decompress, Bytes, NdsRom, Narc};
use super::shops::Stock;
use super::text::dialogue5;

const END: u16 = 0x02;
const CALL: u16 = 0x04;
const RETURN: u16 = 0x05;
const SHARED: u16 = 0x1C; // run one of the scripts every map shares
const SHARED_END: u16 = 0x1D;
const GOTO: u16 = 0x1E;
const GOTO_IF: u16 = 0x1F;
const SET: u16 = 0x28;
const SET_2: u16 = 0x2A;
/// The shared scripts that hand you an item: which in VAR_ITEM, how many in VAR_COUNT.
const GIVES: std::ops::Range<u16> = 2800..2820;
/// The shop, whose number is in the first variable: 255 is the common one.
const SHOP: u16 = 10110;
const COMMON_SHOP: u16 = 255;
const VAR_ITEM: u16 = 0x8000;
const VAR_COUNT: u16 = 0x8001;
const FIRST_VAR: u16 = 0x4000;
const PUSH: u16 = 0x08;
const PUSH_VAR: u16 = 0x09;
const PUSH_FLAG: u16 = 0x10;
const COMPARE: u16 = 0x11;
const EQUAL: u32 = 1;
const IF_NOT: u32 = 0xFF; // GOTO_IF: when the comparison doesn't hold
const KNOWS: u16 = 0x116; // who in your party knows a move
const SPEAK: u16 = 0x3C;
const NAME_SPECIES: u16 = 0x57;
const BATTLE: u16 = 0x85;
const TAG_BATTLE: u16 = 0x86; // your partner, then the two against you
const GET_VERSION: u16 = 0xE0;
/// Black 2 and White 2: 0 Easy, 1 Normal or 2 Challenge Mode.
const GET_MODE: u16 = 0x2AF;
const CHALLENGE: u16 = 2;
const GIVE_MON: u16 = 0x10C;
const GIVE_MON_2: u16 = 0x10E;
const GIVE_EGG: u16 = 0x10F;
const WILD_BATTLE: u16 = 0x178;
const WILD_BATTLE_2: u16 = 0x174;
const FIRST_VERSION: u16 = 20; // White; then Black, White 2 and Black 2
/// Holds which starter you chose: 0 Snivy, 1 Tepig, 2 Oshawott.
const VAR_STARTER: u16 = 0x4030;
/// The scripts behind item balls and hidden items set the item and how many, in one of these pairs.
const ITEM_VARS: [(u16, u16); 2] = [(0x8000, 0x8001), (0x800C, 0x800D)];
/// A script longer than this isn't one.
const MAX_STEPS: usize = 6000;
/// The shared scripts are numbered from here on; below it's the map's own.
const FIRST_SHARED: u16 = 2000;
const HEADER_SIZE: usize = 48;
const LIST_END: u16 = 0xFD13; // after the last script in a file's list

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Text(String),
    Give(i64, i64), // item, how many
    Shop(Stock),
}

/// Scripts first..=last of the game are those of one file, with its own texts.
struct Shared {
    first: u16,
    last: u16,
    file: usize,
    texts: usize,
}

/// The arguments of each command; None for one that isn't used.
type Args = Vec<Option<&'static str>>;

fn listed(args: &'static str) -> Args {
    args.split_whitespace().map(|a| match a { "-" => None, "." => Some(""), a => Some(a) }).collect()
}

pub struct Scripts {
    scripts: Narc,
    texts: Narc,
    shared: Vec<Shared>,
    /// Each map header's script file and text file.
    files: Vec<(usize, usize)>,
    args: Args,
    /// The commands some maps have of their own, by map header.
    own: HashMap<usize, Args>,
    /// What the scripts get when they ask which game this is.
    version: u16,
    /// Black 2 and White 2 have their strongest trainers in two strengths.
    pub modes: bool,
    black: bool,
    wild_battle: u16,
    items: Vec<String>,
    species: Vec<String>,
    moves: Vec<String>,
}

/// What a script starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Battle(Vec<i64>), // the trainers against you
    Wild(i64, i64),   // species, level
    Gift(Vec<i64>, i64), // one of these species, at this level
    Egg(i64),
}

/// What a battle can depend on: your starter, and whether you play in Challenge Mode.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Player {
    pub starter: u16,
    pub challenge: bool,
}

/// A battle or a gift, the last thing said before it, and who said it (their number on the map).
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub start: Start,
    pub said: Option<String>,
    pub who: Option<u16>,
}

/// What the script has set by the time it gets to a command.
#[derive(Clone, Default)]
struct State {
    vars: HashMap<u16, u16>,
    names: HashMap<u16, String>, // the blanks in the texts
    // What a comparison can be settled with: the version and your starter.
    known: HashMap<u16, u16>,
    stack: Vec<Option<u16>>,
    holds: Option<bool>,
    said: Option<String>,
    who: Option<u16>,
}

impl Scripts {
    pub fn new(rom: &NdsRom, headers: &[u8], items: Vec<String>, species: Vec<String>, moves: Vec<String>) -> Option<Self> {
        let files = (0..headers.len() / HEADER_SIZE).map(|h| Some((headers.u16_at(h * HEADER_SIZE + 6)? as usize, headers.u16_at(h * HEADER_SIZE + 10)? as usize))).collect::<Option<_>>()?;
        let own = gen5::files(&rom.code)?;
        Some(Scripts {
            scripts: rom.narc(own.scripts)?, texts: rom.narc(own.script_texts)?, shared: find_shared(rom)?, files,
            args: listed(if own.second { ARGS_2 } else { ARGS }),
            own: OWN_2.iter().filter(|_| own.second).flat_map(|(maps, args)| maps.iter().map(|&m| (m as usize, listed(args)))).collect(),
            modes: own.second, version: FIRST_VERSION + own.second as u16 * 2 + gen5::black(&rom.code) as u16,
            black: gen5::black(&rom.code), wild_battle: if own.second { WILD_BATTLE_2 } else { WILD_BATTLE }, items, species, moves,
        })
    }

    /// What script `number` of a map says and gives, in the order the script gets there.
    pub fn read(&self, rom: &NdsRom, header: usize, number: u16) -> Vec<Found> {
        self.find(rom, header, number).unwrap_or_default()
    }

    /// The battles and gift Pokémon script `number` of a map can start for this player.
    pub fn scenes(&self, rom: &NdsRom, header: usize, number: u16, player: Player) -> Vec<Scene> {
        self.start_of(rom, header, number).map(|(d, texts, at)| self.walk_scenes(header, d, texts, at, player)).unwrap_or_default()
    }

    /// How many scripts a map has of its own.
    pub fn count(&self, rom: &NdsRom, header: usize) -> u16 {
        let d = self.files.get(header).and_then(|f| rom.sub(&self.scripts, f.0)).unwrap_or(&[]);
        (0..FIRST_SHARED).take_while(|&k| d.u16_at(k as usize * 4).is_some_and(|v| v != LIST_END)).count() as u16
    }

    /// The item in a ball or hidden on the ground, and how many.
    pub fn item(&self, rom: &NdsRom, number: u16) -> Option<(i64, i64)> {
        let (d, _, mut at) = self.start_of(rom, 0, number)?;
        let mut vars = HashMap::new();
        while let Some((op, a, next)) = self.command(0, d, at).filter(|c| c.0 != END && c.0 != GOTO && c.0 != SHARED) {
            if op == SET || op == SET_2 {
                vars.insert(a[0] as u16, a[1] as i64);
            }
            at = next;
        }
        ITEM_VARS.iter().find_map(|(i, n)| Some((*vars.get(i)?, *vars.get(n)?))).filter(|g| 0 < g.0 && (g.0 as usize) < self.items.len())
    }

    /// The move a tree, a boulder or the water asks for.
    pub fn asks_move(&self, rom: &NdsRom, number: u16) -> Option<u16> {
        let (d, _, start) = self.start_of(rom, 0, number)?;
        let (mut seen, mut todo) = (HashSet::new(), VecDeque::from([start]));
        while let Some(mut at) = todo.pop_front() {
            while seen.len() < MAX_STEPS && seen.insert(at) {
                let Some((op, a, next)) = self.command(0, d, at) else { break };
                let jump = |k: usize| next.wrapping_add_signed(a[k] as i32 as isize);
                at = next;
                match op {
                    KNOWS => return Some(a[1] as u16),
                    END | RETURN | SHARED_END => break,
                    GOTO => at = jump(0),
                    GOTO_IF => todo.push_back(jump(1)),
                    CALL => todo.push_back(jump(0)),
                    _ => {}
                }
            }
        }
        None
    }

    pub fn move_name(&self, mv: u16) -> Option<&String> {
        self.moves.get(mv as usize)
    }

    fn find(&self, rom: &NdsRom, header: usize, number: u16) -> Option<Vec<Found>> {
        let (d, texts, at) = self.start_of(rom, header, number)?;
        Some(self.walk(header, d, texts, at))
    }

    /// A script's file, its texts and where in the file it starts.
    fn start_of<'a>(&self, rom: &'a NdsRom, header: usize, number: u16) -> Option<(&'a [u8], &'a [u8], usize)> {
        let ((file, texts), index) = if number < FIRST_SHARED {
            (*self.files.get(header)?, number.checked_sub(1)?)
        } else {
            let s = self.shared.iter().find(|s| s.first <= number && number <= s.last)?;
            ((s.file, s.texts), number - s.first)
        };
        let d = rom.sub(&self.scripts, file)?;
        let at = index as usize * 4;
        if (0..=at / 4).any(|k| d.u16_at(k * 4).is_none_or(|v| v == LIST_END)) {
            return None;
        }
        Some((d, rom.sub(&self.texts, texts)?, at + 4 + d.u32_at(at)? as usize))
    }

    fn walk_scenes(&self, header: usize, d: &[u8], texts: &[u8], start: usize, player: Player) -> Vec<Scene> {
        let mut out: Vec<Scene> = Vec::new();
        let mut named: Vec<i64> = Vec::new(); // species the script names: the starters, where it gives you one
        let mut seen: HashSet<usize> = HashSet::new();
        let first = State { known: HashMap::from([(VAR_STARTER, player.starter)]), ..State::default() };
        let mut todo = VecDeque::from([(start, first)]);
        while let Some((mut at, mut st)) = todo.pop_front() {
            while seen.len() < MAX_STEPS && seen.insert(at) {
                let Some((op, a, next)) = self.command(header, d, at) else { break };
                at = next;
                let jump = |k: usize| next.wrapping_add_signed(a[k] as i32 as isize);
                let number = |k: usize| st.value(a[k] as u16).map(|v| v as i64);
                let start = match op {
                    END | RETURN | SHARED_END => break,
                    GOTO => { at = jump(0); None }
                    GOTO_IF => {
                        match st.holds.take().filter(|_| a[0] == IF_NOT) {
                            Some(true) => {}
                            Some(false) => at = jump(1),
                            None => todo.push_back((jump(1), st.clone())),
                        }
                        None
                    }
                    CALL => { todo.push_back((jump(0), st.clone())); None }
                    PUSH => { st.stack.push(Some(a[0] as u16)); None }
                    PUSH_VAR => { st.stack.push(st.known.get(&(a[0] as u16)).copied()); None }
                    PUSH_FLAG => { st.stack.push(None); None }
                    COMPARE => {
                        let two = (st.stack.pop().flatten(), st.stack.pop().flatten());
                        st.holds = if let ((Some(x), Some(y)), EQUAL) = (two, a[0]) { Some(x == y) } else { None };
                        None
                    }
                    GET_VERSION => { st.known.insert(a[0] as u16, self.version); None }
                    GET_MODE => { st.known.insert(a[0] as u16, if player.challenge { CHALLENGE } else { CHALLENGE - 1 }); None }
                    SET | SET_2 => {
                        if a[0] as u16 != VAR_STARTER {
                            st.known.remove(&(a[0] as u16)); // (the script that lets you choose sets that one)
                        }
                        match st.value(a[1] as u16) {
                            Some(v) => st.vars.insert(a[0] as u16, v),
                            None => st.vars.remove(&(a[0] as u16)),
                        };
                        None
                    }
                    BATTLE => number(0).map(|t| Start::Battle(vec![t])),
                    TAG_BATTLE => number(1).zip(number(2)).map(|(t, u)| Start::Battle(vec![t, u])),
                    _ if op == self.wild_battle => number(0).zip(number(1)).map(|(s, l)| Start::Wild(s, l)),
                    GIVE_MON | GIVE_MON_2 => number(3).map(|l| Start::Gift(number(1).filter(|_| (a[1] as u16) < FIRST_VAR).into_iter().collect(), l)),
                    GIVE_EGG => number(1).map(Start::Egg),
                    _ => {
                        if op == NAME_SPECIES {
                            if let Some(s) = number(1).filter(|s| !named.contains(s)) {
                                named.push(s);
                            }
                        }
                        self.name(op, &a, &mut st);
                        if let Some(t) = self.message(op, &a).and_then(|v| st.value(v)).and_then(|i| dialogue5(texts, i as usize, &st.names)) {
                            st.said = Some(t);
                            st.who = if op == SPEAK { Some(a[2] as u16) } else { st.who };
                        }
                        None
                    }
                };
                if let Some(start) = start.filter(|s| !out.iter().any(|o| o.start == *s)) {
                    out.push(Scene { start, said: st.said.clone(), who: st.who });
                }
            }
        }
        for s in &mut out {
            if let Start::Gift(one_of, _) = &mut s.start {
                if one_of.is_empty() {
                    *one_of = named.clone();
                    one_of.sort();
                }
            }
        }
        out
    }

    fn walk(&self, header: usize, d: &[u8], texts: &[u8], start: usize) -> Vec<Found> {
        let mut out: Vec<Found> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut todo = VecDeque::from([(start, State::default())]);
        while let Some((mut at, mut st)) = todo.pop_front() {
            while seen.len() < MAX_STEPS && seen.insert(at) {
                let Some((op, args, next)) = self.command(header, d, at) else { break };
                at = next;
                match op {
                    END | RETURN | SHARED_END => break,
                    // jumps count from the end of the command
                    GOTO => at = next.wrapping_add_signed(args[0] as i32 as isize),
                    GOTO_IF => todo.push_back((next.wrapping_add_signed(args[1] as i32 as isize), st.clone())),
                    CALL => todo.push_back((next.wrapping_add_signed(args[0] as i32 as isize), st.clone())),
                    SET | SET_2 => {
                        let v = st.value(args[1] as u16);
                        match v {
                            Some(v) => st.vars.insert(args[0] as u16, v),
                            None => st.vars.remove(&(args[0] as u16)),
                        };
                    }
                    SHARED if GIVES.contains(&(args[0] as u16)) => {
                        let (item, n) = (st.vars.get(&VAR_ITEM).copied().unwrap_or(0), st.vars.get(&VAR_COUNT).copied().unwrap_or(1));
                        if 0 < item && (item as usize) < self.items.len() {
                            push(&mut out, Found::Give(item as i64, n.max(1) as i64));
                        }
                    }
                    SHARED if args[0] as u16 == SHOP => {
                        if let Some(&n) = st.vars.get(&VAR_ITEM) {
                            push(&mut out, Found::Shop(if n == COMMON_SHOP { Stock::Common } else { Stock::Own(n) }));
                        }
                    }
                    _ => {
                        self.name(op, &args, &mut st);
                        if let Some(t) = self.message(op, &args).and_then(|v| st.value(v)).and_then(|i| dialogue5(texts, i as usize, &st.names)) {
                            push(&mut out, Found::Text(t));
                        }
                    }
                }
            }
        }
        out
    }

    /// The command at `at`, its arguments and where the next one is.
    fn command(&self, header: usize, d: &[u8], at: usize) -> Option<(u16, Vec<u32>, usize)> {
        let op = d.u16_at(at)?;
        let mut o = at + 2;
        let mut args = Vec::new();
        let kinds = match op.checked_sub(FIRST_OWN) {
            Some(k) => self.own.get(&header)?.get(k as usize),
            None => self.args.get(op as usize),
        };
        for kind in (*kinds?)?.bytes() {
            let (v, n) = match kind {
                b'b' => (d.u8_at(o)? as u32, 1),
                b'h' => (d.u16_at(o)? as u32, 2),
                _ => (d.u32_at(o)?, 4),
            };
            args.push(v);
            o += n;
        }
        Some((op, args, o))
    }

    /// Which text a command shows, if it shows one.
    fn message(&self, op: u16, a: &[u32]) -> Option<u16> {
        let at = match op {
            0x33..=0x35 | 0x38 | 0x3A | 0x4A => 0, // a box of its own, a sign, a speech bubble, a cry
            0x3C | 0x3D => 1, // someone speaking; the 0 is which file, always the map's
            0x48 => 1, // one for a boy, one for a girl: the same but for a word
            0x49 => if self.black { 2 } else { 1 }, // one for White, one for Black
            _ => return None,
        };
        a.get(at).map(|&v| v as u16)
    }

    /// The commands that fill a blank with a name.
    fn name(&self, op: u16, a: &[u32], st: &mut State) {
        let list = match op {
            0x4D | 0x4E => &self.items,
            0x57 => &self.species,
            0x51 => &self.moves,
            0x4C..=0x5E => &Vec::new(), // the player, a number, a place: dialogue5 writes those its own way
            _ => return,
        };
        let (Some(&blank), Some(&what)) = (a.first(), a.get(1).or(a.first())) else { return };
        match st.value(what as u16).and_then(|v| list.get(v as usize)) {
            Some(n) => st.names.insert(blank as u16, n.clone()),
            None => st.names.remove(&(blank as u16)),
        };
    }
}

impl State {
    /// A number, or what the variable with that number holds if the script set it.
    fn value(&self, v: u16) -> Option<u16> {
        if v < FIRST_VAR { Some(v) } else { self.vars.get(&v).copied() }
    }
}

pub fn push(out: &mut Vec<Found>, f: Found) {
    if !out.contains(&f) {
        out.push(f);
    }
}

/// The list of shared script files in the field's code: rows of (first, last, script file, 3,
/// text file) from the highest numbers down, found by its rows for the trainers.
fn find_shared(rom: &NdsRom) -> Option<Vec<Shared>> {
    let (table, size) = (rom.data.u32_at(0x50)? as usize, rom.data.u32_at(0x54)? as usize);
    for i in 0..size / 32 {
        let (file, packed) = (rom.data.u32_at(table + i * 32 + 24)?, rom.data.u32_at(table + i * 32 + 28)?);
        let raw = rom.file_id(file as usize);
        let d = if packed >> 24 & 1 != 0 { blz_decompress(raw, (packed & 0xFFFFFF) as usize) } else { raw.to_vec() };
        let row = |at: usize| -> Option<[u16; 5]> { Some([d.u16_at(at)?, d.u16_at(at + 2)?, d.u16_at(at + 4)?, d.u16_at(at + 6)?, d.u16_at(at + 8)?]) };
        let pattern: Vec<u8> = [5000u16, 6999].iter().flat_map(|v| v.to_le_bytes()).collect();
        let Some(at) = memchr::memmem::find(&d, &pattern).filter(|&at| row(at + 10).is_some_and(|r| r[0] == 3000 && r[1] == 4999)) else { continue };
        let good = |r: &[u16; 5]| r[0] >= FIRST_SHARED && r[0] <= r[1] && r[3] == 3;
        let mut first = at;
        while first >= 10 && row(first - 10).is_some_and(|r| good(&r)) {
            first -= 10;
        }
        return Some((0..).map_while(|k| row(first + k * 10).filter(good)).map(|r| Shared { first: r[0], last: r[1], file: r[2] as usize, texts: r[4] as usize }).collect());
    }
    None
}
