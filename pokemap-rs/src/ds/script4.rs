//! The scripts of Platinum, HeartGold and SoulSilver: what a person or a sign says, and what
//! they hand over.
//!
//! Like Black and White's (script5), a script is a row of commands: a 16-bit number, then its
//! arguments. How long those are is only known to the code that runs each command, so the
//! lengths are listed here, for Platinum and for the two others.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use super::nds::{Bytes, NdsRom, Narc};
use super::script5::{push, Found};
use super::shops::Stock;
use super::text::dialogue4;

// Each command's arguments, from command 0: h a 16-bit number (or a variable, from 0x4000 on),
// w a 32-bit one, b a byte, "." none.
const PLATINUM_ARGS: &str = "\
    . . . hh bb bw bw wb wb bb ww bb bb bw wb wb ww hh hh h h . w bw bw bw w . bw bw h h \
    h hh h h h h hh hh hh hh hh b b h h b . . . . . . bbhh bh b . bh h . bbbbbb h . \
    bbbbh bbbbh bb . bbbbh bbbbh hhh . b h h h hh . h . h h . h hh h bb h b h h . . . hw . \
    . . h h h h hh . . hh hhh hhh hb hh . w w hw hh . . hh . . h h h hhh hhh hhh hhh hh \
    hh . . hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hhh hh hh hh hhhh hh hhh hhh hh hh . . . . \
    . . . . h . hhh hh hh . . b . . . . . . hh h . . h hh h hh h hh hhhh . hhhhh h \
    h h hhh . . h . h b b h h . b b b bh bh bh bh bh bh bh bh bh b bhhb b b b h bh \
    bh bh bh hh h hh hh hhh hhh h h . h h h . . w hhhh hhhh h h . . h h hhhh h hh hh hh hh \
    . . h h h h h h h h hh hh h h h h hhhh h . . . h . . . h hh hhhhh h bbhh h h \
    h h . bh hh h . . h . . . h h hh hh h . h h hh h . h h h . . h . . hh \
    h h . hh h h hh h h h h . h h . . . . h . . hh h h . h . hh h h h . \
    h . . h . . h . hhhhb b b b b . h . . . . . . b b h b h hh bhh bh h h h \
    h h h h h . hhh hhhhh hh hh hhh hhh hh . . h h . . h hhhh hh h h hh hh h hh h h hh h \
    . bh bh h hh h . . . . hh hh . h hh hhh h h h . h h h hh hh hh hh hh hhhh h h h \
    hh hh h hhh hhh . h h hh hh hhh bhh . hhhhh . b b b hh hhh hhh h hh h h hh . hh . hhh hhhh h \
    h hhh hh hh h h hhh hhhb h h . . . h hh h h h . . hh hhh hh hh . h hh hh hhhh hhhh b bhhb \
    h h b hhhhh . . . h hh . h . . bh . hh hh b hh hh h . h hh h h h . b x . hh \
    . h . h hh h b h h h . . . bh hh h hhh hh bh hh h x h x hh h hhh h hh bbhhh x . \
    . . . hhh hhhh hh h h hhh hhhhh h b b b h hhhh . bh h h h . hh . . . h . . h . . \
    h bh hh h h . . h h hhhhh hhh h h h h . hb h b bh hw h hh h hh hh . . hh hh h h \
    bhbb hhh h hh h hh h h h hhhhhh h bh h . h h h hh bh h bb . . h h h hh hhhh hh hh hh h \
    hhh hhh h h h . hhh hh h hh hhhhh h . hh hh h . . . bh . hhh hb h h . h . h hh h . \
    h . . b b hh . h hhh . . hh hhh . . hh hh h hhh hhh hhh h . h b hhh hhh hhh h hh hhhhh h \
    hh hh . . hhh hhh hhh hh h hhh hh h bbhh . hhhh bh . hh . bh hhhh bwbb hhh h . h h . h bh hh hh \
    . hhh hhhhh hh hhhh hh hh h hh . h . . h h hh . h h h h h . hhh hh hh h h hh h hh . \
    . h . h bbbbhh h h h h hhhh h h hhhh . . hh . . . h hh hw h hh . . b b bh bh bh bh \
    bh bhhb b bh bh bh b bb \
";
const HGSS_ARGS: &str = "\
    . . . hh bb bw bw wb wb bb ww bb bb bw wb wb ww hh hh h h . w bw bw bw w . bw bw h h \
    h h h hh h h h hh hh hh hh hh b b h h b . . . . . . bbhh bh b . bh h . bbbbbb h \
    bbbbh bbbbh bb . bbbbh bbbbh hhh . b h h h hh . h . h h . h hh h bb h b h h . . . hw . \
    . . h h h h hh . . hh hhh hhh hb hh w w hw hh . . bhh . b h h h h h hh hhh hhh hhh \
    hhh hh hh h bb hh hh hhh hh hhhhhh hh hhh hhh hh hh h h b h hh bb b . . . h hhh hh . . b . \
    . . . h . hh h . h hh h hh h hh hhhh . hhhhh h h h hhh . h h h b b h h . b b \
    b bh bh bh bh bh bh bh bh b bhhb b b b h bh bh bh bh hh h hhbb hh hhh hhh h h . h hb h . \
    . w hhhh hhhh h h . . h h hhhh h h . h hh hhhhh h bbhh h h h h . bhh hh hh . . h h hh \
    h h . h h h . . h . . hh h h . hh h h hh h h h h . h h . . . h . . \
    hh h h . h . hh h h h . h . . h . . h . hhhhb b b b b . h . . . b . h \
    . bb bh . . . . b b . . . h b h hh bhh bh hhh hhhhh hh hh hhh hhh hh . . h h . . h \
    bhh bh hh hh h hh h h h hh bbh bhh h . . hh hh . b hh h h h h . h hh h hh hh hh hh \
    hh hhhh h h h hh hh h hhh hhh h h hh hh hhh bhh b b b hh hhh hhh h hh hh . hh . hhh hhhh h h \
    hhh hh hh h h hhh hhhb h h h hhb h h bhh hhh . . h hh hh . h hh hh hh hhhh hhhh b bhhb h h bb \
    hhhhh . . h hh . . . b hh hh . hh bhh h . b x hh h hh h b h h h . . . bh hh h \
    hhh hh bh hh h h . h hh x h h hhh hhh hh h h hhh hhhhh hhhhh b b b h hhhh . bh h h h . hh \
    . . h h bh hh h h . . h hhhhh hhh h h h h h hb bh hw hh h hh hh . hh h h bhbb hhh h \
    hh h bh h . h h h hh bh h h h hh hh hh hh hhhh hhhb hhh h h . hhh hh h hh hhhhh h . hh hh \
    h . . . bh . hhh hb h . h . h hhb h . h . . b h . h . . . h . h bb . . \
    . . h bbhhhhh h h h h h . h h b . hh h h hhh bh b hh . h hhh hh hhh hh hh h hhh hhh hhh \
    h . h hhh hhh hhh h hh . . . hhh hhh hhhh hhh hh hh hhhh bh hh bh bwbb hhh h . h h h bh hh hh . \
    hhh hhhhh hh hhhh hh hh hh . h h h h h hhh hh h hh h hh h bbbbhh h h h h h bhh . . hh . h \
    hh hw h hh h . . . b b b . . h bh hh h h bbhhh bbhhh hh bh . h bb h h . b bh b h \
    . h h . hh hhhh hhh h . bh . . h bbbbh bbbbh hhh . hhh h . . . h . . h h . . . . . \
    . . h . . h h hh . hh . hh bb h . b bb bh b hhh bh b hh bh . hh hw hh . . h h \
    h h . hh b . . hh h h . hh . h . h . b . . b hh . h h hh h hh hbh h h h \
    h h h h h h hh h hh b b bh bh bh bhhb b bh bh bh b bb \
";
const END: u16 = 0x02;
const RUN_SHARED: u16 = 0x14; // run one of the scripts every map shares
const SHARED_END: u16 = 0x15;
const GOTO: u16 = 0x16;
const CALL: u16 = 0x1A;
const RETURN: u16 = 0x1B;
const COMPARE: u16 = 0x11; // a variable with a number
const GOTO_IF: u16 = 0x1C;
/// Go or call on a comparison, or on where you are and face: a byte, then where to.
const BRANCHES: [u16; 5] = [0x17, 0x18, 0x19, GOTO_IF, 0x1D];
const EQUAL: u32 = 1;
const NOT_EQUAL: u32 = 5;
const VAR_ITEM: u16 = 0x8004;
const VAR_COUNT: u16 = 0x8005;
const FIRST_VAR: u16 = 0x4000;
/// The shared scripts are numbered from here on; below it's the map's own.
const FIRST_SHARED: u16 = 2000;
const TOGEPI: u16 = 175;
const LIST_END: u16 = 0xFD13; // after the last script in a file's list
/// A script longer than this isn't one.
const MAX_STEPS: usize = 6000;

/// What a command writes into a blank of the texts; the blank's number comes first.
#[derive(Clone, Copy, PartialEq)]
enum Name {
    Player,
    Rival,
    Item,
    Move,
    Species,
    Number,
    Other, // found out as you play: a Pokémon of yours, the friend who isn't you
}

/// How a clerk's script opens the common shop and a town's own.
enum Opens {
    /// Commands, which say the shop's number.
    Commands(u16, u16),
    /// Shared scripts, which find it in VAR_ITEM.
    Shared(u16, u16),
}

/// What differs between Platinum and the two others.
struct Game {
    args: &'static str,
    set: u16,
    /// The commands that show a text, by its number in the map's texts (their first argument).
    texts: &'static [u16],
    names: &'static [(u16, Name)],
    /// The shared scripts that hand you the item in VAR_ITEM, VAR_COUNT of them.
    gives: [u16; 2],
    /// Who in your team knows a move: into a variable, the move.
    who_knows: u16,
    /// What opens the common shop, and one of a town's own.
    shops: Opens,
    /// Whether you have a badge (from 0): the badge, into a variable. Then: you get one.
    has_badge: u16,
    get_badge: u16,
    battle: u16,
    /// Puts the game's version into a variable.
    get_version: Option<u16>,
    /// You get a Pokémon: which, its level. Or an egg: of which.
    give_mon: u16,
    give_egg: u16,
    /// HeartGold's Professor Elm has an egg for you, and the code of this command says of what: a Togepi.
    elms_egg: Option<u16>,
    /// Which starter you chose, or the choosing itself.
    starter: u16,
    /// A trade with someone: its number. And a Pokémon someone lends you: its number among the trades, its level.
    trade: u16,
    lend: Option<u16>,
    /// Takes coins: then it's a prize.
    coins: Option<u16>,
    /// Commands with one more argument when the first is 2.
    longer: [u16; 3],
    /// Commands whose first argument says how many more there are: (command, its values, arguments).
    by_first: &'static [(u16, &'static [u16], &'static str)],
    /// Which files the shared scripts are in: the first number, the script file, the text file.
    shared: &'static [(u16, usize, usize)],
}

const PLATINUM: Game = Game {
    args: PLATINUM_ARGS,
    set: 0x28,
    texts: &[0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x36, 0x3A, 0x26D],
    names: &[(0xCD, Name::Player), (0xCE, Name::Rival), (0xCF, Name::Other), (0xD0, Name::Other), (0xD1, Name::Item), (0xD2, Name::Other),
             (0xD3, Name::Other), (0xD4, Name::Move), (0xD5, Name::Number), (0xD6, Name::Other), (0xDA, Name::Species)],
    gives: [2016, 2044],
    who_knows: 0x9A,
    shops: Opens::Commands(0x147, 0x148),
    has_badge: 0x15B,
    get_badge: 0x15C,
    battle: 0xE5,
    get_version: None,
    give_mon: 0x96,
    give_egg: 0x97,
    elms_egg: None,
    starter: 0xDE,
    trade: 0x226,
    lend: None,
    coins: None,
    longer: [0x1CF, 0x1D0, 0x1D1],
    by_first: &[(0x21D, &[0, 1, 2, 3], "hhh"), (0x21D, &[4, 5, 7], "hh"), (0x23E, &[1, 3], "hh"), (0x23E, &[5, 6], "hhh"),
                (0x235, &[0, 6], "hh"), (0x235, &[1, 3], "hhhh"), (0x235, &[4], "hhh"), (0x237, &[0, 1], "hhhh")],
    shared: &[(2000, 211, 213), (2500, 1, 17), (2800, 413, 397), (3000, 1114, 213), (7000, 404, 369), (8000, 408, 380), (8800, 497, 538),
              (8900, 424, 431), (8950, 498, 539), (8970, 425, 7), (9000, 213, 221), (9100, 0, 11), (9200, 423, 430), (9300, 406, 374),
              (9400, 426, 432), (9500, 501, 547), (9600, 412, 213), (9700, 422, 429), (9800, 212, 217), (9900, 397, 213), (9950, 411, 383),
              (10000, 409, 381), (10100, 1115, 622), (10150, 1116, 621), (10200, 407, 379), (10300, 1051, 552), (10400, 400, 203),
              (10450, 500, 16), (10490, 499, 541)],
};

const HGSS: Game = Game {
    args: HGSS_ARGS,
    set: 0x29,
    // 0x84 has one text for a boy and one for a girl; they differ in a name
    texts: &[0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x37, 0x3B, 0x84, 0x20F, 0x25A],
    names: &[(0xBE, Name::Player), (0xBF, Name::Rival), (0xC0, Name::Other), (0xC1, Name::Other), (0xC2, Name::Item), (0xC3, Name::Other),
             (0xC4, Name::Other), (0xC5, Name::Move), (0xC6, Name::Number), (0xC7, Name::Other), (0xCA, Name::Species)],
    gives: [2008, 2033],
    who_knows: 0x8D,
    shops: Opens::Shared(2048, 2052),
    has_badge: 0x126,
    get_badge: 0x127,
    battle: 0xD5,
    get_version: Some(0x1EF),
    give_mon: 0x89,
    give_egg: 0x8A,
    elms_egg: Some(0x308),
    starter: 0xA7,
    trade: 0x1D6,
    lend: Some(0x16A),
    coins: Some(0x77),
    longer: [0x190, 0x191, 0x192],
    by_first: &[(0x1D1, &[0, 1, 2, 3], "hhh"), (0x1D1, &[4, 5, 7], "hh"), (0x1E9, &[1, 3], "hh"), (0x1E9, &[5, 6], "hhh")],
    shared: &[(2000, 3, 40), (2500, 1, 20), (2800, 150, 23), (3000, 953, 40), (7000, 141, 199), (8000, 145, 210), (8800, 262, 427),
              (8900, 165, 268), (9000, 4, 46), (9100, 0, 14), (9200, 164, 267), (9300, 143, 204), (9500, 265, 439), (9600, 149, 40),
              (9700, 163, 266), (9800, 166, 43), (9850, 167, 312), (9900, 136, 40), (9950, 148, 666), (10000, 146, 211), (10100, 954, 733),
              (10150, 955, 732), (10200, 144, 209), (10300, 734, 444), (10350, 952, 726), (10400, 151, 246), (10440, 2, 748),
              (10450, 264, 19), (10490, 263, 433)],
};

/// A Pokémon a script hands you.
#[derive(Debug, Clone, PartialEq)]
pub enum Handed {
    /// One of these, at a level; a prize when it costs coins.
    Gift { one_of: Vec<u16>, level: u16, prize: bool },
    Egg(u16),
    Starter,
    /// What a fossil you bring turns into, at a level.
    Revived(u16),
    Trade(u16),
    Lent(u16, u16),
}

pub struct Scripts4 {
    game: &'static Game,
    args: Vec<&'static str>,
    scripts: Narc,
    texts: Narc,
    /// Each map header's script file and text file.
    files: Vec<(usize, usize)>,
    version: u16,
    items: HashMap<u16, String>,
    species: HashMap<u16, String>,
    moves: Vec<String>,
}

/// What the script has set by the time it gets to a command.
#[derive(Clone, Default)]
struct State {
    vars: HashMap<u16, u16>,
    names: HashMap<u16, String>, // the blanks in the texts
    version_in: Option<u16>,     // the variable that holds the game's version
    is_version: Option<bool>,    // the last comparison, if it was with that one
}

impl State {
    /// A number, or what the variable with that number holds if the script set it.
    fn value(&self, v: u16) -> Option<u16> {
        if v < FIRST_VAR { Some(v) } else { self.vars.get(&v).copied() }
    }
}

/// Whether a branch is taken, when that's up to the game's version: what only the other version's
/// players see is left out. None for any other branch.
fn goes(op: u16, comparison: u32, st: &mut State) -> Option<bool> {
    let same = st.is_version.take()?;
    match (op, comparison) {
        (GOTO_IF, EQUAL) => Some(same),
        (GOTO_IF, NOT_EQUAL) => Some(!same),
        _ => None,
    }
}

/// The shop `opens` leads to, if it's what opens one.
fn shop(out: &mut Vec<Found>, opens: u16, common: u16, own: u16, number: Option<u16>) {
    if opens == common {
        push(out, Found::Shop(Stock::Common));
    } else if let Some(n) = number.filter(|_| opens == own) {
        push(out, Found::Shop(Stock::Own(n)));
    }
}

/// The names a script can fill in.
pub struct Names {
    pub items: HashMap<u16, String>,
    pub species: HashMap<u16, String>,
    pub moves: Vec<String>,
}

impl Scripts4 {
    pub fn new(platinum: bool, version: u16, scripts: Narc, texts: Narc, files: Vec<(usize, usize)>, names: Names) -> Self {
        let game = if platinum { &PLATINUM } else { &HGSS };
        let args = game.args.split_whitespace().map(|a| if a == "." { "" } else { a }).collect();
        Scripts4 { game, args, scripts, texts, files, version, items: names.items, species: names.species, moves: names.moves }
    }

    /// What script `number` of a map says and gives, in the order the script gets there.
    pub fn read(&self, rom: &NdsRom, header: usize, number: u16) -> Vec<Found> {
        self.start_of(rom, header, number).map(|(d, texts, at)| self.walk(d, texts, at)).unwrap_or_default()
    }

    /// A script's file, its texts and where in the file it starts.
    fn start_of<'a>(&self, rom: &'a NdsRom, header: usize, number: u16) -> Option<(&'a [u8], &'a [u8], usize)> {
        let ((file, texts), index) = if number < FIRST_SHARED {
            (*self.files.get(header)?, number.checked_sub(1)?)
        } else {
            let s = self.game.shared.iter().rev().find(|s| s.0 <= number)?;
            ((s.1, s.2), number - s.0)
        };
        let d = rom.sub(&self.scripts, file)?;
        let at = index as usize * 4;
        if (0..=at / 4).any(|k| d.u16_at(k * 4).is_none_or(|v| v == LIST_END)) {
            return None;
        }
        Some((d, rom.sub(&self.texts, texts)?, at + 4 + d.u32_at(at)? as usize))
    }

    /// The move that gets you past what runs this script, and the badge (from 1) you need to use it.
    pub fn obstacle(&self, rom: &NdsRom, number: u16) -> Option<(u16, Option<u16>)> {
        let (d, _, at) = self.start_of(rom, 0, number)?;
        let (mut mv, mut badge) = (None, None);
        for (op, a) in self.commands(d, at) {
            if op == self.game.who_knows && mv.is_none() {
                mv = Some(a[1] as u16);
            } else if op == self.game.has_badge && badge.is_none() {
                badge = Some(a[0] as u16 + 1);
            }
        }
        Some((mv?, badge))
    }

    /// The Pokémon that script `number` of a map can hand you.
    pub fn hands(&self, rom: &NdsRom, header: usize, number: u16) -> Vec<Handed> {
        let Some((d, _, at)) = self.start_of(rom, header, number) else { return vec![] };
        let (g, all) = (self.game, self.commands(d, at));
        let prize = g.coins.is_some_and(|op| all.iter().any(|c| c.0 == op));
        let mut out: Vec<Handed> = Vec::new();
        for (op, a) in &all {
            let first = a.first().map_or(0, |&v| v as u16);
            let found = if *op == g.give_mon {
                let level = a[1] as u16;
                if first < FIRST_VAR {
                    Handed::Gift { one_of: vec![first], level, prize }
                } else if all.iter().any(|c| c.0 == g.starter && c.1.first() == Some(&a[0])) {
                    Handed::Starter
                } else {
                    // Chosen from a list: whatever the script puts in that variable. The three
                    // commands that do so follow each other.
                    let mut one_of: Vec<u16> = Vec::new();
                    for c in all.iter().filter(|c| (g.set..=g.set + 2).contains(&c.0) && c.1[0] == a[0]) {
                        let sp = c.1[1] as u16;
                        if self.species.contains_key(&sp) && !one_of.contains(&sp) {
                            one_of.push(sp);
                        }
                    }
                    if one_of.is_empty() { Handed::Revived(level) } else { Handed::Gift { one_of, level, prize } }
                }
            } else if *op == g.give_egg && self.species.contains_key(&first) {
                Handed::Egg(first)
            } else if Some(*op) == g.elms_egg {
                Handed::Egg(TOGEPI)
            } else if *op == g.trade {
                Handed::Trade(first)
            } else if Some(*op) == g.lend {
                Handed::Lent(first, a[1] as u16)
            } else if *op == g.starter && a.is_empty() {
                Handed::Starter
            } else {
                continue;
            };
            if !out.contains(&found) {
                out.push(found);
            }
        }
        out
    }

    /// How many scripts a map has of its own.
    pub fn count(&self, rom: &NdsRom, header: usize) -> u16 {
        let d = self.files.get(header).and_then(|f| rom.sub(&self.scripts, f.0)).unwrap_or(&[]);
        (0..FIRST_SHARED).take_while(|&k| d.u16_at(k as usize * 4).is_some_and(|v| v != LIST_END)).count() as u16
    }

    /// Who you beat for each badge (from 1): the trainer's number.
    pub fn leaders(&self, rom: &NdsRom) -> HashMap<u16, u16> {
        let mut out = HashMap::new();
        for file in self.files.iter().map(|f| f.0).collect::<BTreeSet<_>>() {
            let d = rom.sub(&self.scripts, file).unwrap_or(&[]);
            for k in (0..FIRST_SHARED as usize).take_while(|&k| d.u16_at(k * 4).is_some_and(|v| v != LIST_END)) {
                let Some(at) = d.u32_at(k * 4) else { break };
                let all = self.commands(d, k * 4 + 4 + at as usize);
                let badge = all.iter().find(|c| c.0 == self.game.get_badge).map(|c| c.1[0] as u16 + 1);
                let fight = all.iter().find(|c| c.0 == self.game.battle).map(|c| c.1[0] as u16);
                if let (Some(badge), Some(who)) = (badge, fight) {
                    out.entry(badge).or_insert(who);
                }
            }
        }
        out
    }

    /// Every command a script can get to in this version of the game.
    fn commands(&self, d: &[u8], start: usize) -> Vec<(u16, Vec<u32>)> {
        let mut out = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut todo = VecDeque::from([(start, State::default())]);
        while let Some((mut at, mut st)) = todo.pop_front() {
            while seen.len() < MAX_STEPS && seen.insert(at) {
                let Some((op, a, next)) = self.command(d, at) else { break };
                let jump = |k: usize| next.wrapping_add_signed(a[k] as i32 as isize);
                at = next;
                match op {
                    END | RETURN | SHARED_END => break,
                    GOTO => at = jump(0),
                    CALL => todo.push_back((jump(0), st.clone())),
                    COMPARE => self.compare(&a, &mut st),
                    _ if BRANCHES.contains(&op) => match goes(op, a[0], &mut st) {
                        Some(true) => at = jump(1),
                        Some(false) => {}
                        None => todo.push_back((jump(1), st.clone())),
                    },
                    _ => {
                        if Some(op) == self.game.get_version {
                            st.version_in = Some(a[0] as u16);
                        }
                        out.push((op, a));
                    }
                }
            }
        }
        out
    }

    fn compare(&self, a: &[u32], st: &mut State) {
        st.is_version = st.version_in.filter(|&v| a[0] == v as u32).map(|_| a[1] == self.version as u32);
    }

    fn walk(&self, d: &[u8], texts: &[u8], start: usize) -> Vec<Found> {
        let g = self.game;
        let mut out: Vec<Found> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut todo = VecDeque::from([(start, State::default())]);
        while let Some((mut at, mut st)) = todo.pop_front() {
            while seen.len() < MAX_STEPS && seen.insert(at) {
                let Some((op, a, next)) = self.command(d, at) else { break };
                at = next;
                // jumps count from the end of the command
                let jump = |k: usize| next.wrapping_add_signed(a[k] as i32 as isize);
                match op {
                    END | RETURN | SHARED_END => break,
                    GOTO => at = jump(0),
                    CALL => todo.push_back((jump(0), st.clone())),
                    COMPARE => self.compare(&a, &mut st),
                    _ if BRANCHES.contains(&op) => match goes(op, a[0], &mut st) {
                        Some(true) => at = jump(1),
                        Some(false) => {}
                        None => todo.push_back((jump(1), st.clone())),
                    },
                    RUN_SHARED => {
                        if let Opens::Shared(common, own) = g.shops {
                            shop(&mut out, a[0] as u16, common, own, st.vars.get(&VAR_ITEM).copied());
                        }
                        if g.gives.contains(&(a[0] as u16)) {
                            let (item, n) = (st.vars.get(&VAR_ITEM).copied().unwrap_or(0), st.vars.get(&VAR_COUNT).copied().unwrap_or(1));
                            if self.items.contains_key(&item) {
                                push(&mut out, Found::Give(item as i64, n.max(1) as i64));
                            }
                        }
                    }
                    _ if op == g.set => {
                        match st.value(a[1] as u16) {
                            Some(v) => st.vars.insert(a[0] as u16, v),
                            None => st.vars.remove(&(a[0] as u16)),
                        };
                    }
                    _ if Some(op) == g.get_version => st.version_in = Some(a[0] as u16),
                    _ if g.texts.contains(&op) => {
                        if let Some(t) = st.value(a[0] as u16).and_then(|i| dialogue4(texts, i as usize, &st.names)) {
                            push(&mut out, Found::Text(t));
                        }
                    }
                    _ => {
                        if let Opens::Commands(common, own) = g.shops {
                            shop(&mut out, op, common, own, a.first().and_then(|&v| st.value(v as u16)));
                        }
                        if let Some((_, kind)) = g.names.iter().find(|n| n.0 == op) {
                            self.name(*kind, &a, &mut st);
                        }
                    }
                }
            }
        }
        out
    }

    /// The command at `at`, its arguments and where the next one is.
    fn command(&self, d: &[u8], at: usize) -> Option<(u16, Vec<u32>, usize)> {
        let op = d.u16_at(at)?;
        let mut o = at + 2;
        let mut args = Vec::new();
        let kinds = if self.game.longer.contains(&op) {
            if d.u8_at(o)? == 2 { "bh" } else { "b" }
        } else if self.game.by_first.iter().any(|f| f.0 == op) {
            let first = d.u16_at(o)?;
            self.game.by_first.iter().find(|f| f.0 == op && f.1.contains(&first)).map_or("h", |f| f.2)
        } else {
            self.args.get(op as usize)?
        };
        for kind in kinds.bytes() {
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

    /// Fill a blank with a name; one that's only known as you play stays "…".
    fn name(&self, kind: Name, a: &[u32], st: &mut State) {
        let value = a.get(1).and_then(|&v| st.value(v as u16));
        let name = match kind {
            Name::Player => Some("{PLAYER}".to_string()),
            Name::Rival => Some("{RIVAL}".to_string()),
            Name::Item => value.and_then(|v| self.items.get(&v).cloned()),
            Name::Species => value.and_then(|v| self.species.get(&v).cloned()),
            Name::Move => value.and_then(|v| self.moves.get(v as usize).cloned()),
            Name::Number => value.map(|v| v.to_string()),
            Name::Other => None,
        };
        st.names.insert(a[0] as u16, name.unwrap_or_else(|| "…".into()));
    }
}
