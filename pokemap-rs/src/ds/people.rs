//! Trainers and items standing on the Gen 4 maps (Platinum, HeartGold, SoulSilver), with the
//! sprites, portraits and item icons to draw them: a port of backend/ds/people.py.
//!
//! A map's event file lists its people; the script number of each says what it is: 3000 and up is
//! an ordinary trainer, 7000 and up an item ball, and anything lower is a script of the map itself,
//! which is searched for the battles it starts (gym leaders, the rival, Rockets).

use std::collections::{BTreeMap, HashMap, HashSet};

use regex::bytes::Regex;
use serde_json::{json, Value};

use super::maps::{Maps, World, CHUNK, HEADER_SIZE};
use super::gen5;
use super::nds::{blz_decompress, Bytes, Narc};
use super::dex::{front, unpack};
use super::nsbmd::{load_texset, TexSet};
use super::script4::{Names, Scripts4};
use super::text::{decode_msgs, decode_msgs5, decode_names, dialogue5, py_strip};

struct Profile {
    text: &'static str,
    names: usize,
    classes: usize,
    items: usize,
    item_text: usize,
    moves: usize,
    talk: usize,
    trainers: &'static str,
    parties: &'static str,
    talk_table: &'static str,
    pics: &'static str,
    sprites: &'static str,
    scripts: &'static str,
    item_icons: &'static str,
    item_data: &'static str,
    ball_scripts: usize,
    /// Where a header has its script file, and where its texts.
    script_field: usize,
    text_field: usize,
    battle: u16,
    setvar: u16,
    /// The commands that start a one-time wild battle: species, level.
    wild: &'static [u16],
    /// The command that puts the game's version into a variable, for scripts that check it.
    get_version: Option<u16>,
    headers_at: usize,
    pics_forward: bool,
}

const HGSS: Profile = Profile {
    text: "a/0/2/7", names: 729, classes: 730, items: 222, item_text: 221, moves: 750, talk: 728, trainers: "a/0/5/5", parties: "a/0/5/6",
    talk_table: "a/0/5/7", pics: "a/0/5/8", sprites: "a/0/8/1", scripts: "a/0/1/2", item_icons: "a/0/1/8", item_data: "a/0/1/7", ball_scripts: 141,
    script_field: 6, text_field: 10, battle: 0xD5, setvar: 0x29, wild: &[0x24D], get_version: Some(0x1EF), headers_at: 0xF6BE0, pics_forward: false,
};
const PT: Profile = Profile {
    text: "msgdata/pl_msg.narc", names: 618, classes: 619, items: 392, item_text: 391, moves: 647, talk: 613,
    trainers: "poketool/trainer/trdata.narc", parties: "poketool/trainer/trpoke.narc", talk_table: "poketool/trmsg/trtbl.narc",
    pics: "poketool/trgra/trfgra.narc", sprites: "data/mmodel/mmodel.narc", scripts: "fielddata/script/scr_seq.narc",
    item_icons: "itemtool/itemdata/item_icon.narc", item_data: "itemtool/itemdata/pl_item_data.narc", ball_scripts: 404, script_field: 4, text_field: 8, battle: 0xE5, setvar: 0x28, wild: &[0x2BD, 0x124], get_version: None, headers_at: 0xE601C,
    pics_forward: true,
};

pub const TRAINER_SCRIPT: i64 = 3000;
const TRAINER_SCRIPT_2: i64 = 5000;
pub const BALL_SCRIPT: i64 = 7000;
const HIDDEN_SCRIPT: i64 = 8000;
pub const HIDDEN_ITEM: i64 = 2; // kind of a sign event
const FLAG_COMMANDS: [u16; 3] = [0x1E, 0x1F, 0x20]; // set, clear, check a flag: one number after them
// Compare a variable with a number; jump on the result; jump.
const COMPARE: u16 = 0x11;
const JUMP_IF: u16 = 0x1C;
const GOTO: u16 = 0x16;

/// What the scripts' version check gives.
fn version(code: &str) -> i64 {
    match code {
        "IPKE" => 7,
        "IPGE" => 8,
        _ => 12,
    }
}

fn condition(cond: u8, a: i64, b: i64) -> Option<bool> {
    Some(match cond {
        0 => a < b,
        1 => a == b,
        2 => a > b,
        3 => a <= b,
        4 => a >= b,
        5 => a != b,
        _ => return None,
    })
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}
const VAR_ITEM: u16 = 0x8008;
const VAR_COUNT: u16 = 0x8009;
const VAR_GIVE: u16 = 0x8004;
const VAR_GIVE_COUNT: u16 = 0x8005;
pub const DIRS: [&str; 4] = ["up", "down", "left", "right"];
/// The rival picks the starter strong against yours: a member of its family -> your choice.
const RIVAL_STARTERS: [(i64, &str); 6] = [(152, "Totodile"), (155, "Chikorita"), (158, "Cyndaquil"), (387, "Piplup"), (390, "Turtwig"), (393, "Chimchar")];

pub fn looks(movement: i64) -> Option<Vec<&'static str>> {
    let (u, d, l, r) = ("up", "down", "left", "right");
    Some(match movement {
        2 => vec![d, u, l, r],
        6 => vec![u, l],
        7 => vec![u, r],
        8 => vec![d, l],
        9 => vec![d, r],
        10 => vec![u, d, l],
        11 => vec![u, d, r],
        12 => vec![u, l, r],
        13 => vec![d, l, r],
        14 => vec![u],
        15 => vec![d],
        16 => vec![l],
        17 => vec![r],
        18 => vec![d, r, u, l],
        19 => vec![d, l, u, r],
        _ => return None,
    })
}

pub fn has_people(code: &str) -> bool {
    matches!(code, "IPKE" | "IPGE" | "CPUE") || gen5::files(code).is_some()
}

fn profile(code: &str) -> Option<&'static Profile> {
    match code {
        "IPKE" | "IPGE" => Some(&HGSS),
        "CPUE" => Some(&PT),
        _ => None,
    }
}

/// re.sub(r"\s+", " ", text).strip()
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 16 colours at 0x28 of an NCLR, as (c * 255 + 15) // 31.
fn palette16(d: &[u8]) -> Option<Vec<[u8; 3]>> {
    (0..16)
        .map(|k| {
            let v = d.u16_at(0x28 + k * 2)? as u32;
            Some([v & 31, (v >> 5) & 31, (v >> 10) & 31].map(|c| ((c * 255 + 15) / 31) as u8))
        })
        .collect()
}

fn rgba(pix: &[u8], pal: &[[u8; 3]]) -> Vec<u8> {
    pix.iter().flat_map(|&p| {
        let c = pal[p as usize];
        [c[0], c[1], c[2], if p == 0 { 0 } else { 255 }]
    }).collect()
}

fn nibbles(b: &[u8]) -> Vec<u8> {
    b.iter().flat_map(|&v| [v & 15, v >> 4]).collect()
}

/// 32×32 from 8×8 tiles in rows of four.
fn untile32(pix: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 1024];
    for y in 0..32 {
        for x in 0..32 {
            out[y * 32 + x] = pix[(((y / 8) * 4 + x / 8) * 8 + y % 8) * 8 + x % 8];
        }
    }
    out
}

/// The first pose of a Gen 4 battle picture (160×80, two poses). Each pixel word is XOR-ed with a
/// running key, which starts from the first word, or from the last one going backwards.
pub fn scrambled_picture(d: &[u8], pal: &[u8], forward: bool) -> Option<(usize, usize, Vec<u8>)> {
    let words: Vec<u32> = (0..3200).map(|i| d.u16_at(0x30 + i * 2).map(|v| v as u32)).collect::<Option<_>>()?;
    let order: Vec<usize> = if forward { (0..3200).collect() } else { (0..3200).rev().collect() };
    let mut key = words[order[0]];
    let mut stream = vec![0u32; 3200];
    for &i in &order {
        stream[i] = key & 0xFFFF;
        key = key.wrapping_mul(0x41C64E6D).wrapping_add(0x6073);
    }
    let bytes: Vec<u8> = words.iter().zip(&stream).flat_map(|(w, s)| ((w ^ s) as u16).to_le_bytes()).collect();
    let pix = nibbles(&bytes);
    let left: Vec<u8> = (0..80).flat_map(|y| pix[y * 160..y * 160 + 80].to_vec()).collect();
    Some((80, 80, rgba(&left, &palette16(pal)?)))
}

/// Overworld sprites: a table in the field code links sprite ids to texture files.
pub struct DsSprites {
    files: Narc,
    pub table: HashMap<i64, usize>,
    cache: HashMap<(i64, String), Option<(usize, usize, Vec<u8>)>>,
}

impl DsSprites {
    fn new(maps: &Maps, archive: &str) -> Option<Self> {
        let files = maps.rom.narc(archive)?;
        let table = Self::find_table(maps, files.len())?;
        Some(DsSprites { files, table, cache: HashMap::new() })
    }

    /// Rows of (id, file, flags), or (id, file) as longer numbers in Platinum: the longest run
    /// with different ids in the code overlays, up to id 0xFFFF. A single odd row doesn't end it.
    fn find_table(maps: &Maps, n_files: usize) -> Option<HashMap<i64, usize>> {
        let rom = &maps.rom;
        let ot = rom.data.u32_at(0x50)? as usize;
        let size = rom.data.u32_at(0x54)? as usize;
        let mut best: HashMap<i64, usize> = HashMap::new();
        for i in 0..(size / 32).min(12) {
            // the field code is among the first overlays
            let e: Vec<u32> = (0..8).map(|k| rom.data.u32_at(ot + i * 32 + k * 4)).collect::<Option<_>>()?;
            let mut d = rom.file_id(e[6] as usize).to_vec();
            if (e[7] >> 24) & 1 != 0 {
                d = blz_decompress(&d, (e[7] & 0xFFFFFF) as usize);
            }
            let d = &d[..d.len() / 4 * 4];
            for (wide, width) in [(false, 3usize), (true, 2usize)] {
                let w: Vec<i64> = if wide { (0..d.len() / 4).map(|k| d.u32_at(k * 4).unwrap() as i64).collect() } else { (0..d.len() / 2).map(|k| d.u16_at(k * 2).unwrap() as i64).collect() };
                for ph in 0..width {
                    if w.len() < ph {
                        continue;
                    }
                    let n_rows = (w.len() - ph) / width;
                    let row = |r: usize| &w[ph + r * width..ph + r * width + width];
                    let ok: Vec<bool> = (0..n_rows).map(|r| (row(r)[1] as usize) < n_files && row(r)[0] < 0x2000).collect();
                    let bad: Vec<usize> = (0..n_rows).filter(|&r| !ok[r]).collect();
                    let mut ends: Vec<usize> = Vec::new();
                    for (k, &b) in bad.iter().enumerate() {
                        let next = bad.get(k + 1).copied().unwrap_or(n_rows);
                        if row(b)[0] == 0xFFFF || next - b == 1 {
                            ends.push(b);
                        }
                    }
                    ends.push(n_rows);
                    let mut start = 0;
                    for end in ends {
                        let run: Vec<usize> = (start..end.min(n_rows)).filter(|&r| ok[r]).collect();
                        start = end + 1;
                        if run.len() > 200 {
                            let ids: HashSet<i64> = run.iter().map(|&r| row(r)[0]).collect();
                            let n = ids.len();
                            if n as f64 > 0.9 * run.len() as f64 && n > best.len() {
                                best = HashMap::new();
                                for &r in run.iter().rev() {
                                    best.insert(row(r)[0], row(r)[1] as usize);
                                }
                            }
                        }
                    }
                }
            }
        }
        Some(best)
    }

    pub fn render(&mut self, maps: &Maps, gfx: i64, facing: &str) -> Option<(usize, usize, Vec<u8>)> {
        let key = (gfx, facing.to_string());
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let v = self.draw(maps, gfx, facing);
        self.cache.insert(key, v.clone());
        v
    }

    /// A sprite's textures, and their names in the order of their numbers.
    fn open(&self, maps: &Maps, gfx: i64) -> Option<(TexSet, Vec<String>)> {
        let file = *self.table.get(&gfx)?;
        let ts = load_texset(maps.rom.sub(&self.files, file)?)?;
        if ts.textures.is_empty() || ts.palettes.is_empty() {
            return None;
        }
        let num_re = regex::Regex::new(r"\.(\d+)").unwrap();
        let num = |s: &str| num_re.captures(s).and_then(|c| c[1].parse::<u64>().ok()).unwrap_or(0);
        let mut names: Vec<String> = ts.textures.iter().map(|t| t.0.clone()).collect();
        names.sort_by_key(|s| num(s));
        Some((ts, names))
    }

    /// Every picture of a sprite, in order and uncut; None for an unseen one or a 3D model.
    pub fn pictures(&self, maps: &Maps, gfx: i64) -> Option<Vec<(usize, usize, Vec<u8>)>> {
        if maps.rom.sub(&self.files, *self.table.get(&gfx)?)?.get(..4) != Some(b"BTX0") {
            return None;
        }
        let (ts, names) = self.open(maps, gfx)?;
        let all: Vec<_> = names.iter().map(|n| ts.rgba(n, Some(&ts.palettes[0].0)).map(|i| (i.w, i.h, i.px.clone()))).collect::<Option<_>>()?;
        (all[0].2.chunks_exact(4).any(|c| c[3] != 0) && all.iter().all(|p| (p.0, p.1) == (all[0].0, all[0].1))).then_some(all)
    }

    fn draw(&self, maps: &Maps, gfx: i64, facing: &str) -> Option<(usize, usize, Vec<u8>)> {
        let (ts, names) = self.open(maps, gfx)?;
        let per = names.len() / 4; // frames per direction; sprites that never turn have fewer than four
        let dir = DIRS.iter().position(|d| *d == facing)?;
        let img = ts.rgba(&names[if per > 0 { dir * per } else { 0 }], Some(&ts.palettes[0].0))?;
        let rows: Vec<usize> = (0..img.h).filter(|&y| (0..img.w).any(|x| img.px[(y * img.w + x) * 4 + 3] != 0)).collect();
        let (&first, &last) = (rows.first()?, rows.last()?);
        // the marker stands on the sprite's bottom edge
        Some((img.w, last + 1 - first, img.px[first * img.w * 4..(last + 1) * img.w * 4].to_vec()))
    }
}

/// How many numbers a row of the icon table has in Platinum, HeartGold and SoulSilver.
const ROW_WITH_DATA: usize = 4;

pub struct DsItems {
    pub items: BTreeMap<i64, (String, String)>, // name, description
    icons: Narc,
    /// A file per item that starts with its price.
    data: Option<Narc>,
    /// Where the icon table is, and how many 16-bit numbers a row has.
    icon_table: Option<(usize, usize)>,
    pub ball_gfx_id: Option<i64>,
    pub by_map: Vec<(String, Vec<Value>)>,
}

impl DsItems {
    fn new(maps: &mut Maps, pf: &Profile, texts: &Narc) -> Option<Self> {
        let text = |i: usize| maps.rom.sub(texts, i).and_then(decode_msgs);
        let (names, descs, moves) = (text(pf.items)?, text(pf.item_text)?, text(pf.moves)?);
        let mut items = BTreeMap::new();
        for (i, name) in names.iter().enumerate() {
            if i > 0 && !name.trim_matches(|c| c == '?' || c == ' ').is_empty() {
                let desc = descs.get(i).map(|d| one_line(d)).unwrap_or_default();
                items.insert(i as i64, (name.clone(), desc));
            }
        }
        let icons = maps.rom.narc(pf.item_icons)?;
        let a9 = maps.rom.arm9().to_vec();
        // TM51 -> "TM51 Roost": the table of machine moves starts with Focus Punch, Dragon Claw.
        let first = items.iter().find(|(_, v)| v.0 == "TM01").map(|(&k, _)| k);
        let pat: Vec<u8> = [264u16, 337, 352, 347].iter().flat_map(|v| v.to_le_bytes()).collect();
        if let (Some(first), Some(at)) = (first, memchr::memmem::find(&a9, &pat)) {
            let tm = regex::Regex::new(r"^[TH]M\d\d$").unwrap();
            for k in 0..100 {
                let mv = a9.u16_at(at + k * 2)? as usize;
                if let Some(it) = items.get_mut(&(first + k as i64)) {
                    if mv < moves.len() && tm.is_match(&it.0) {
                        it.0 = format!("{} {}", it.0, moves[mv]);
                    }
                }
            }
        }
        let icon_table = Self::find_icons(maps, &icons, &a9, names.len(), ROW_WITH_DATA);
        Some(DsItems { items, icons, data: maps.rom.narc(pf.item_data), icon_table, ball_gfx_id: None, by_map: Vec::new() })
    }

    pub fn name(&self, item: i64) -> String {
        self.items.get(&item).map(|v| v.0.clone()).unwrap_or_else(|| format!("Item {item}"))
    }

    /// Black and White's items: TM83 -> "TM83 Work Up", from the moves the Pokédex found for them.
    pub fn gen5(maps: &Maps, names: &[String], descs: &[String], machines: &[(String, String)]) -> Option<Self> {
        let files = gen5::files(&maps.rom.code)?;
        let icons = maps.rom.narc(files.item_icons)?;
        let icon_table = Self::find_icons(maps, &icons, maps.rom.arm9_ref(), names.len(), 2);
        let items = names.iter().enumerate().skip(1).filter(|(_, n)| !n.trim_matches(|c| c == '?' || c == ' ').is_empty()).map(|(i, n)| {
            let name = machines.iter().find(|m| &m.0 == n).map_or(n.clone(), |m| format!("{n} {}", m.1));
            (i as i64, (name, descs.get(i).map(|d| one_line(d)).unwrap_or_default()))
        }).collect();
        Some(DsItems { items, icons, data: maps.rom.narc(files.items), icon_table, ball_gfx_id: None, by_map: Vec::new() })
    }

    /// What a shop asks for an item.
    pub fn price(&self, maps: &Maps, item: i64) -> Option<i64> {
        let (table, width) = self.icon_table?;
        let price = |file: usize| maps.rom.sub(self.data.as_ref()?, file)?.u16_at(0).map(|v| v as i64);
        if width == ROW_WITH_DATA {
            // the row's first number is the item's file, before those of its picture
            price(maps.rom.arm9_ref().u16_at((table + item as usize * width * 2).checked_sub(2)?)? as usize)
        } else {
            price(item as usize).map(|v| v * 10) // Black and White leave out the last 0
        }
    }

    /// One row per item, holding its picture and palette file numbers.
    fn find_icons(maps: &Maps, icons: &Narc, a9: &[u8], count: usize, width: usize) -> Option<(usize, usize)> {
        let mut kinds: Vec<u8> = (0..icons.len())
            .map(|i| match maps.rom.sub(icons, i).and_then(|d| d.get(..4)) {
                Some(b"RGCN") => 1,
                Some(b"RLCN") => 2,
                _ => 0,
            })
            .collect();
        kinds.push(0);
        let w: Vec<usize> = (0..a9.len() / 2).map(|k| a9.u16_at(k * 2).unwrap() as usize).collect();
        let k: Vec<u8> = w.iter().map(|&v| kinds[v.min(icons.len())]).collect();
        let ok: Vec<bool> = (0..k.len().saturating_sub(1)).map(|i| k[i] == 1 && k[i + 1] == 2).collect();
        for ph in 0..width {
            let col: Vec<bool> = ok.iter().skip(ph).step_by(width).cloned().collect();
            let mut start = 0;
            let ends: Vec<usize> = (0..col.len()).filter(|&i| !col[i]).chain(std::iter::once(col.len())).collect();
            for end in ends {
                if end >= start && end - start >= count {
                    return Some(((ph + start * width) * 2, width));
                }
                start = end + 1;
            }
        }
        None
    }

    pub fn icon_rgba(&self, maps: &Maps, item: i64) -> Option<(usize, usize, Vec<u8>)> {
        let (table, width) = self.icon_table?;
        if !self.items.contains_key(&item) {
            return None;
        }
        let a9 = maps.rom.arm9_ref();
        let row = table + item as usize * width * 2;
        let (pic, pal) = (a9.u16_at(row)? as usize, a9.u16_at(row + 2)? as usize);
        let raw = maps.rom.sub(&self.icons, pic)?.get(0x30..0x30 + 512)?;
        let pal = palette16(maps.rom.sub(&self.icons, pal)?)?;
        Some((32, 32, rgba(&untile32(&nibbles(raw)), &pal)))
    }
}

pub struct DsTrainers {
    data: Narc,
    parties: Narc,
    pics: Narc,
    pics_forward: bool,
    /// Black and White: a picture number per class, and 8 bytes per Pokémon.
    gen5: Option<Vec<u8>>,
    names: Vec<String>,
    classes: Vec<String>,
    moves: Vec<String>,
    talk: HashMap<(u16, u16), String>,
    pub species: BTreeMap<i64, String>,
    pub by_map: Vec<(String, Vec<Value>)>,
}

impl DsTrainers {
    fn new(maps: &Maps, pf: &Profile, texts: &Narc, species: BTreeMap<i64, String>) -> Option<Self> {
        let rom = &maps.rom;
        let text = |i: usize| rom.sub(texts, i).and_then(decode_msgs);
        let names = decode_names(rom.sub(texts, pf.names)?)?;
        let (classes, moves) = (text(pf.classes)?, text(pf.moves)?);
        // What they say: message k belongs to (trainer, moment); 0 is before the fight, 1 when beaten.
        let tt = rom.narc(pf.talk_table)?;
        let table = rom.sub(&tt, 0)?;
        let mut talk = HashMap::new();
        for (k, t) in text(pf.talk)?.iter().enumerate() {
            if k * 4 + 4 <= table.len() && !py_strip(t).is_empty() {
                talk.entry((table.u16_at(k * 4).unwrap(), table.u16_at(k * 4 + 2).unwrap())).or_insert_with(|| one_line(t));
            }
        }
        Some(DsTrainers {
            data: rom.narc(pf.trainers)?, parties: rom.narc(pf.parties)?, pics: rom.narc(pf.pics)?, pics_forward: pf.pics_forward,
            names, classes, moves, talk, species, by_map: Vec::new(), gen5: None,
        })
    }

    pub fn gen5(maps: &Maps, moves: Vec<String>, species: &[String]) -> Option<Self> {
        let rom = &maps.rom;
        let files = gen5::files(&rom.code)?;
        let texts = rom.narc(files.texts)?;
        // the font's own letters: the small PK and MN, and two for which of a pair it is
        let plain = |t: String| t.replace('⒆', "PK").replace('⒇', "MN").replace('⑭', "♂").replace('⑮', "♀");
        let text = |i: usize| rom.sub(&texts, i).and_then(decode_msgs5).map(|all| all.into_iter().map(plain).collect::<Vec<_>>());
        let (narc, said) = (rom.narc(files.talk_table)?, rom.sub(&texts, files.trainer_talk)?);
        let table = rom.sub(&narc, 0)?;
        let talk = (0..table.len() / 4)
            .filter_map(|k| Some(((table.u16_at(k * 4)?, table.u16_at(k * 4 + 2)?), dialogue5(said, k, &HashMap::new())?)))
            .collect();
        // One picture per class up to 46; then N's class shares his own, and the rest move up one.
        let a9 = rom.arm9_ref();
        // Black 2 and White 2 have three more bytes after each.
        let row = if files.second { 4 } else { 1 };
        let is = |at: usize, class: usize, picture: u8| a9.get(at + class * row) == Some(&picture);
        let classes = text(files.trainer_classes)?;
        let at = (0..a9.len()).step_by(row).find(|&at| (0..=46).all(|k| is(at, k, k as u8)) && (48..=50).all(|k| is(at, k, k as u8 - 1)))?;
        let pictures = (0..classes.len()).map(|k| a9.get(at + k * row).copied()).collect::<Option<_>>()?;
        Some(DsTrainers {
            data: rom.narc(files.trainers)?, parties: rom.narc(files.parties)?, pics: rom.narc(files.trainer_pics)?, pics_forward: false,
            gen5: Some(pictures), names: text(files.trainer_names)?, classes, moves, talk,
            species: species.iter().enumerate().map(|(i, n)| (i as i64, n.clone())).collect(), by_map: Vec::new(),
        })
    }

    pub fn name(&self, tid: u16) -> Option<&String> {
        self.names.get(tid as usize).filter(|n| !n.is_empty())
    }

    pub fn move_name(&self, mv: u16) -> Option<&String> {
        self.moves.get(mv as usize)
    }

    pub fn count(&self) -> i64 {
        self.data.len() as i64
    }

    pub fn trainer(&self, maps: &Maps, items: &DsItems, tid: i64) -> Option<Value> {
        let d = maps.rom.sub(&self.data, tid as usize)?;
        let p = maps.rom.sub(&self.parties, tid as usize)?;
        let (flags, cls, size) = (*d.first()?, *d.get(1)? as usize, *d.get(3)?);
        let mut party = Vec::new();
        let mut o = 0;
        for _ in 0..size {
            let level = p.u16_at(o + 2)?;
            let sp = p.u16_at(o + 4)? as i64 & 0x3FF;
            p.u16_at(o)?;
            o += if self.gen5.is_some() { 8 } else { 6 };
            let mut mon = json!({"species": sp, "name": self.species.get(&sp).cloned().unwrap_or_else(|| format!("#{sp}")), "level": level});
            if flags & 2 != 0 {
                let item = p.u16_at(o)? as i64;
                if item != 0 {
                    mon["item"] = json!(items.name(item));
                }
                o += 2;
            }
            if flags & 1 != 0 {
                let mut mv = Vec::new();
                for k in 0..4 {
                    let m = p.u16_at(o + k * 2)? as usize;
                    if 0 < m && m < self.moves.len() {
                        mv.push(self.moves[m].clone());
                    }
                }
                mon["moves"] = json!(mv);
                o += 8;
            }
            if self.gen5.is_none() {
                o += 2; // ball seals
            }
            party.push(mon);
        }
        let cls_name = py_strip(self.classes.get(cls)?).to_string();
        let name = self.names.get(tid as usize)?;
        let mut its = Vec::new();
        for k in 0..4 {
            let i = d.u16_at(4 + k * 2)? as i64;
            if i != 0 {
                its.push(items.name(i));
            }
        }
        let style = if self.gen5.is_some() { *d.get(2)? as u32 } else { d.u32_at(16)? };
        let mut out = json!({"trainerId": tid, "class": cls_name, "name": if name.is_empty() { &cls_name } else { name }, "pic": cls,
                    "double": style != 0, "items": its, "party": party,
                    "intro": self.talk.get(&(tid as u16, 0)).cloned().unwrap_or_default(),
                    "defeat": self.talk.get(&(tid as u16, 1)).cloned().unwrap_or_default()});
        if self.gen5.is_some() {
            if let Some(kind) = [(2, "triple"), (3, "rotation")].iter().find(|k| k.0 == style) {
                out["style"] = json!(kind.1);
            }
            // Two who fight together each have their own lines.
            let lines = |which: [u16; 3]| which.iter().filter_map(|&w| self.talk.get(&(tid as u16, w)).cloned()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
            out["intro"] = json!(lines([0, 3, 7]));
            let after = lines([2, 5, 9]);
            if !after.is_empty() {
                out["after"] = json!(after);
            }
        }
        Some(out)
    }

    /// One marker for the battles a script can start: the rival's team per starter, or a first
    /// battle and later ones.
    fn entry(&self, maps: &Maps, items: &DsItems, tids: &[i64]) -> Option<Value> {
        let mut sorted = tids.to_vec();
        sorted.sort();
        let teams: Vec<Value> = sorted.iter().map(|&t| self.trainer(maps, items, t)).collect::<Option<_>>()?;
        let mut out = teams[0].clone();
        if teams.len() > 1 {
            let labels: Vec<Option<&str>> = teams
                .iter()
                .map(|t| t["party"].as_array().unwrap().iter().find_map(|m| {
                    let sp = m["species"].as_i64().unwrap();
                    RIVAL_STARTERS.iter().find(|(s, _)| *s <= sp && sp < s + 3).map(|(_, n)| *n)
                }))
                .collect();
            let distinct: HashSet<&Option<&str>> = labels.iter().collect();
            let labels: Vec<String> = if labels.iter().all(|l| l.is_some()) && distinct.len() == labels.len() {
                labels.iter().map(|l| format!("If you chose {}", l.unwrap())).collect()
            } else if teams.iter().map(|t| (t["class"].to_string(), t["name"].to_string())).collect::<HashSet<_>>().len() > 1 {
                teams.iter().map(|t| format!("{} {}", t["class"].as_str().unwrap(), t["name"].as_str().unwrap())).collect()
            } else {
                (0..teams.len()).map(|k| format!("Battle {}", k + 1)).collect()
            };
            out["variants"] = json!(teams.iter().zip(&labels).map(|(t, l)| {
                let mut t = t.clone();
                t["label"] = json!(l);
                t
            }).collect::<Vec<_>>());
        }
        Some(out)
    }

    /// A class's portrait: five files each, the last an encrypted 160×80 picture (two poses).
    pub fn pic_rgba(&self, maps: &Maps, cls: i64) -> Option<(usize, usize, Vec<u8>)> {
        if let Some(pictures) = &self.gen5 {
            // eight files each: the picture first, its colours last
            let k = *pictures.get(usize::try_from(cls).ok()?)? as usize * 8;
            return front(&unpack(maps.rom.sub(&self.pics, k)?)?, maps.rom.sub(&self.pics, k + 7)?);
        }
        if cls < 0 || (cls * 5 + 4) as usize >= self.pics.len() {
            return None;
        }
        let f = maps.rom.sub(&self.pics, cls as usize * 5 + 4)?;
        // the key is the first pixel word in Platinum and the last in HeartGold/SoulSilver
        scrambled_picture(f, maps.rom.sub(&self.pics, cls as usize * 5 + 1)?, self.pics_forward)
    }
}

type Sign = (i64, i64, i64, i64);
type Person = [i64; 16];
type Trigger = [i64; 8];

/// Every map's people, sorted into trainers and items.
pub struct DsPeople {
    pub sprites: DsSprites,
    pub items: DsItems,
    pub trainers: DsTrainers,
    scripts: Narc,
    battle: Regex,
    wild: Regex,
    setvar: u16,
    version: (Option<u16>, i64),
    /// The one-time wild battles (legendaries, Snorlax, Sudowoodo...) by map.
    pub events: Vec<(String, Vec<Value>)>,
    ball: Regex,
    give: Regex,
    script_file: Vec<usize>,
    regions: HashMap<usize, Vec<(usize, usize)>>,
    balls: Vec<Option<(i64, i64)>>,
    hidden: HashMap<i64, (i64, i64)>,
}

fn bytes_re(prefix: &[u8], groups: usize) -> String {
    let mut s = String::from("(?s-u)");
    for b in prefix {
        s.push_str(&format!("\\x{b:02x}"));
    }
    for _ in 0..groups {
        s.push_str("(..)");
    }
    s
}

fn word(m: &regex::bytes::Match) -> i64 {
    let b = m.as_bytes();
    (b[0] as i64) | (b[1] as i64) << 8
}

impl DsPeople {
    pub fn new(maps: &mut Maps, species: BTreeMap<i64, String>) -> Option<Self> {
        let pf = profile(&maps.rom.code)?;
        let texts = maps.rom.narc(pf.text)?;
        let sprites = DsSprites::new(maps, pf.sprites)?;
        let items = DsItems::new(maps, pf, &texts)?;
        let trainers = DsTrainers::new(maps, pf, &texts, species)?;
        let scripts = maps.rom.narc(pf.scripts)?;
        let battle = Regex::new(&bytes_re(&pf.battle.to_le_bytes(), 2)).unwrap();
        // A one-time wild battle: species, level (each a value, or a variable the script set before).
        let alts: Vec<String> = pf.wild.iter().map(|c| bytes_re(&c.to_le_bytes(), 0).trim_start_matches("(?s-u)").to_string()).collect();
        let wild = Regex::new(&format!("(?s-u)(?:{})(..)(..)", alts.join("|"))).unwrap();
        let version = (pf.get_version, version(&maps.rom.code));
        let var = |v: u16| {
            let mut b = pf.setvar.to_le_bytes().to_vec();
            b.extend_from_slice(&v.to_le_bytes());
            bytes_re(&b, 1).trim_start_matches("(?s-u)").to_string()
        };
        let ball = Regex::new(&format!("(?s-u){}{}", var(VAR_ITEM), var(VAR_COUNT))).unwrap();
        let give = Regex::new(&format!("(?s-u){}{}", var(VAR_GIVE), var(VAR_GIVE_COUNT))).unwrap();
        let a9 = maps.rom.arm9().to_vec();
        let at = pf.headers_at + pf.script_field;
        let script_file: Vec<usize> = (0..maps.headers.len()).map(|h| a9.u16_at(at + h * HEADER_SIZE).map(|v| v as usize)).collect::<Option<_>>()?;
        let mut people = DsPeople { sprites, items, trainers, scripts, battle, wild, setvar: pf.setvar, version, events: Vec::new(), ball, give, script_file, regions: HashMap::new(), balls: Vec::new(), hidden: HashMap::new() };
        people.balls = people.ball_items(maps, pf.ball_scripts);
        people.hidden = people.find_hidden(&a9);
        people.load(maps)?;
        Some(people)
    }

    /// What everyone says: the reader for the map's scripts.
    pub fn talk_scripts(&self, maps: &Maps) -> Option<Scripts4> {
        let pf = profile(&maps.rom.code)?;
        let at = pf.headers_at + pf.text_field;
        let files = self.script_file.iter().enumerate().map(|(h, &f)| Some((f, maps.rom.arm9_ref().u16_at(at + h * HEADER_SIZE)? as usize))).collect::<Option<_>>()?;
        let names = Names {
            items: self.items.items.iter().map(|(&k, v)| (k as u16, v.0.clone())).collect(),
            species: self.trainers.species.iter().map(|(&k, v)| (k as u16, v.clone())).collect(),
            moves: self.trainers.moves.clone(),
        };
        Some(Scripts4::new(maps.rom.code == "CPUE", self.version.1 as u16, maps.rom.narc(pf.scripts)?, maps.rom.narc(pf.text)?, files, names))
    }

    /// Who battles you is a trainer, and a Pokémon to battle a special one: those have their own marker.
    pub fn starts_battle(&mut self, maps: &Maps, hid: i64, script: i64) -> bool {
        let Some(&file) = self.script_file.get(hid as usize) else { return false };
        let code = self.script(maps, file, if script < 1000 { script } else { 0 });
        !self.battles(code).is_empty() || !self.wild(code).is_empty()
    }

    // ---------- scripts ----------
    /// The code of a map script (from 1): up to where the next script starts.
    fn script<'a>(&mut self, maps: &'a Maps, file: usize, number: i64) -> &'a [u8] {
        let d = maps.rom.sub(&self.scripts, file).unwrap_or(&[]);
        let regions = self.regions.entry(file).or_insert_with(|| {
            let mut starts = Vec::new();
            let mut o = 0;
            while o + 4 <= d.len() && d.u16_at(o).unwrap() != 0xFD13 {
                starts.push(d.u32_at(o).unwrap() as usize + o + 4);
                o += 4;
            }
            let mut uniq = starts.clone();
            uniq.sort();
            uniq.dedup();
            let ends: HashMap<usize, usize> = uniq.iter().enumerate().map(|(k, &s)| (s, uniq.get(k + 1).copied().unwrap_or(d.len()))).collect();
            starts.iter().map(|s| (*s, ends[s])).collect()
        });
        if 0 < number && number as usize <= regions.len() {
            let (s, e) = regions[number as usize - 1];
            d.cut(s, e)
        } else {
            &[]
        }
    }

    fn battles(&self, code: &[u8]) -> Vec<i64> {
        let mut out: Vec<i64> = Vec::new();
        let n = self.trainers.count();
        for c in self.battle.captures_iter(code) {
            let (a, b) = (word(&c.get(1).unwrap()), word(&c.get(2).unwrap()));
            if 0 < a && a < n && b < n {
                let add: Vec<i64> = [a, b].into_iter().filter(|&t| t != 0 && !out.contains(&t)).collect();
                out.extend(add);
            }
        }
        out
    }

    /// The script with its version checks taken as this game takes them: "get the version into
    /// a variable, compare, jump if" drops the branch this version skips (HeartGold and
    /// SoulSilver set Lugia's and Ho-Oh's levels this way).
    fn this_version(&self, code: &[u8]) -> Vec<u8> {
        let mut code = code.to_vec();
        let (Some(cmd), version) = self.version else { return code };
        let pat = cmd.to_le_bytes();
        let mut o = 0;
        while let Some(at) = find(&code, &pat, o) {
            o = at;
            if o + 24 > code.len() {
                break;
            }
            let u16_at = |c: &[u8], i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
            let (c, value, j, cond) = (u16_at(&code, o + 4), u16_at(&code, o + 8) as i64, u16_at(&code, o + 10), code[o + 12]);
            let off = i32::from_le_bytes(code[o + 13..o + 17].try_into().unwrap()) as i64;
            let after = o + 17; // past the compare (6 bytes) and the jump (7)
            let target = after as i64 + off;
            let ok = c == COMPARE && code[o + 6..o + 8] == code[o + 2..o + 4] && j == JUMP_IF && (after as i64) < target && target <= code.len() as i64;
            let taken = if ok { condition(cond, version, value) } else { None };
            let Some(taken) = taken else {
                o += 2;
                continue;
            };
            let target = target as usize;
            if taken {
                code = [&code[..o], &code[target..]].concat(); // the jump is taken
            } else if u16_at(&code, target - 6) == GOTO {
                // the other branch ends in a jump past it
                let end = target as i64 + i32::from_le_bytes(code[target - 4..target].try_into().unwrap()) as i64;
                if target as i64 <= end && end <= code.len() as i64 {
                    let mid = if target - 6 > after { &code[after..target - 6] } else { &[][..] };
                    code = [&code[..o], mid, &code[end as usize..]].concat();
                }
            }
            o += 2;
        }
        code
    }

    /// (species, level) of the one-time wild battles a script starts. A variable (0x4000 on)
    /// stands for the value the script last set it to (Lugia, Ho-Oh).
    fn wild(&self, code: &[u8]) -> Vec<(i64, i64)> {
        let code = self.this_version(code);
        let mut out = Vec::new();
        for c in self.wild.captures_iter(&code) {
            let start = c.get(0).unwrap().start();
            if start >= 2 && FLAG_COMMANDS.contains(&u16::from_le_bytes([code[start - 2], code[start - 1]])) {
                continue; // the number of a flag (set, clear, check), not a battle
            }
            let vals: Vec<i64> = [c.get(1).unwrap(), c.get(2).unwrap()]
                .iter()
                .map(|m| {
                    let v = word(m) as u16;
                    if v < 0x4000 {
                        return v as i64;
                    }
                    let mut pat = self.setvar.to_le_bytes().to_vec();
                    pat.extend_from_slice(&v.to_le_bytes());
                    let last = code[..start].windows(4).rposition(|w| w == pat.as_slice());
                    last.map(|at| u16::from_le_bytes([code[at + 4], code[at + 5]]) as i64).unwrap_or(0)
                })
                .collect();
            let (sp, lv) = (vals[0], vals[1]);
            if self.trainers.species.contains_key(&sp) && 0 < lv && lv <= 100 && !out.contains(&(sp, lv)) {
                out.push((sp, lv));
            }
        }
        out
    }

    fn ball_items(&mut self, maps: &Maps, file: usize) -> Vec<Option<(i64, i64)>> {
        let mut out = Vec::new();
        let mut k = 1;
        loop {
            let code = self.script(maps, file, k);
            if code.is_empty() {
                break;
            }
            out.push(self.ball.captures(code).map(|c| (word(&c.get(1).unwrap()), word(&c.get(2).unwrap()))));
            k += 1;
        }
        out
    }

    /// Hidden items: 8-byte rows (item, u8 count, ..., number). The numbers are all different.
    fn find_hidden(&self, a9: &[u8]) -> HashMap<i64, (i64, i64)> {
        let w: Vec<i64> = (0..a9.len() / 2).map(|k| a9.u16_at(k * 2).unwrap() as i64).collect();
        let top = *self.items.items.keys().max().unwrap_or(&0);
        let mut best = (0usize, 0usize);
        for ph in 0..4 {
            if w.len() < ph {
                continue;
            }
            let n_rows = (w.len() - ph) / 4;
            let mut last: HashMap<i64, usize> = HashMap::new();
            let mut start = 0;
            for i in 0..n_rows {
                let r = &w[ph + i * 4..ph + i * 4 + 4];
                let good = r[0] > 0 && r[0] <= top && r[1] & 0xFF > 0 && r[3] < 400;
                if !good {
                    last.clear();
                    start = i + 1;
                    continue;
                }
                if let Some(&l) = last.get(&r[3]) {
                    start = start.max(l + 1);
                }
                last.insert(r[3], i);
                if i + 1 - start > best.0 {
                    best = (i + 1 - start, (ph + start * 4) * 2);
                }
            }
        }
        let (n, at) = best;
        if n < 100 {
            return HashMap::new();
        }
        (0..n).map(|k| {
            let o = at + k * 8;
            (a9.u16_at(o + 6).unwrap() as i64, (a9.u16_at(o).unwrap() as i64, a9[o + 2] as i64))
        }).collect()
    }

    // ---------- maps ----------
    /// (signs, people, triggers) of a map header.
    pub fn events(maps: &Maps, hid: i64) -> (Vec<Sign>, Vec<Person>, Vec<Trigger>) {
        let d = maps.event_data(hid).unwrap_or(&[]);
        let mut lists: Vec<Vec<Vec<i64>>> = Vec::new();
        let mut o = 0;
        for (size, signed) in [(20usize, true), (32, false), (12, false), (16, false)] {
            let Some(n) = d.u32_at(o).map(|n| n as usize) else { break };
            let mut list = Vec::new();
            let mut ok = true;
            for k in 0..n {
                let e = o + 4 + k * size;
                let rec: Option<Vec<i64>> = if signed {
                    // <HHiiiHH
                    (|| Some(vec![d.u16_at(e)? as i64, d.u16_at(e + 2)? as i64, d.i32_at(e + 4)? as i64, d.i32_at(e + 8)? as i64, d.i32_at(e + 12)? as i64, d.u16_at(e + 16)? as i64, d.u16_at(e + 18)? as i64]))()
                } else {
                    (0..size / 2).map(|j| d.u16_at(e + j * 2).map(|v| v as i64)).collect()
                };
                match rec {
                    Some(r) => list.push(r),
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                break; // a cut-off event file
            }
            lists.push(list);
            o += 4 + n * size;
        }
        while lists.len() < 4 {
            lists.push(vec![]);
        }
        let signs = lists[0].iter().map(|r| (r[0], r[1], r[2], r[3])).collect();
        let people = lists[1].iter().map(|r| r.as_slice().try_into().unwrap()).collect();
        let triggers = lists[3].iter().map(|r| r.as_slice().try_into().unwrap()).collect();
        (signs, people, triggers)
    }

    fn load(&mut self, maps: &Maps) -> Option<()> {
        let mut used: HashSet<i64> = HashSet::new();
        let mut balls: Vec<(i64, usize)> = Vec::new(); // a Counter, in the order first seen
        for w in &maps.worlds {
            for (pi, p) in w.placed.iter().enumerate() {
                let mut hids = vec![p.map.header];
                if w.placed.len() == 1 {
                    // with what unused copies of the room hold (Maps::rooms)
                    hids = maps.headers_of(w);
                }
                let (mut items, mut trainers, mut events, mut seen, mut once) = (Vec::new(), Vec::new(), Vec::new(), HashSet::new(), HashSet::new());
                for hid in hids {
                    self.map(maps, w, pi, hid, &mut items, &mut trainers, &mut events, &mut seen, &mut once, &mut balls)?;
                }
                if !events.is_empty() {
                    self.events.push((p.map.key.clone(), events));
                }
                if !items.is_empty() {
                    self.items.by_map.push((p.map.key.clone(), items));
                }
                if !trainers.is_empty() {
                    for tr in &trainers {
                        used.insert(tr["trainerId"].as_i64().unwrap());
                        for v in tr.get("variants").and_then(|v| v.as_array()).into_iter().flatten() {
                            used.insert(v["trainerId"].as_i64().unwrap());
                        }
                    }
                    self.trainers.by_map.push((p.map.key.clone(), trainers));
                }
            }
        }
        if !balls.is_empty() {
            let most = balls.iter().map(|b| b.1).max().unwrap();
            self.items.ball_gfx_id = balls.iter().find(|b| b.1 == most).map(|b| b.0);
        }
        self.rematches(maps, &used)
    }

    #[allow(clippy::too_many_arguments)]
    fn map(&mut self, maps: &Maps, w: &World, pi: usize, hid: i64, items: &mut Vec<Value>, trainers: &mut Vec<Value>, events: &mut Vec<Value>, seen: &mut HashSet<(String, i64, i64)>, once: &mut HashSet<(i64, i64)>, balls: &mut Vec<(i64, usize)>) -> Option<()> {
        let p = &w.placed[pi];
        let mx = &w.matrix;
        let (signs, people, triggers) = Self::events(maps, hid);
        let top = maps.top(w);
        // Marker position on the placed map, or None for a neighbour's copy across the border.
        let place = |x: i64, y: i64| -> Option<(i64, i64, f64)> {
            if !(p.x <= x && x < p.x + p.map.width && p.y <= y && y < p.y + p.map.height) {
                return None;
            }
            if w.placed.len() > 1 && mx.header_at(x.div_euclid(CHUNK), y.div_euclid(CHUNK)).is_some_and(|h| h != hid) {
                return None;
            }
            let lift = maps.lift(w, x, y, false);
            // A platform so high that the picture doesn't reach it: stay on the floor.
            Some((x - p.x, y - p.y, if y as f64 - lift >= -(top as f64) / 16.0 { lift } else { 0.0 }))
        };
        let mut add = |out: &mut Vec<Value>, what: String, x: i64, y: i64, mut entry: Value| {
            if let Some((ax, ay, lift)) = place(x, y) {
                if seen.insert((what, x, y)) {
                    entry["x"] = json!(ax);
                    entry["y"] = json!(ay);
                    entry["lift"] = json!(lift);
                    out.push(entry);
                }
            }
        };
        let item_entry = |items_r: &DsItems, num: (i64, i64), hidden: bool| -> Value {
            let desc = items_r.items.get(&num.0).map(|v| v.1.clone()).unwrap_or_default();
            json!({"item": num.0, "name": items_r.name(num.0), "desc": desc, "qty": num.1, "hidden": hidden, "flag": 0})
        };
        let file = *self.script_file.get(hid as usize)?;
        // One marker per one-time battle on a map: a battle can have several spots or story steps.
        macro_rules! wild {
            ($code:expr, $x:expr, $y:expr, $gfx:expr, $facing:expr, $trigger:expr) => {
                for (sp, lv) in self.wild($code) {
                    if once.insert((sp, lv)) {
                        let mut entry = json!({"gfx": $gfx, "facing": $facing, "kind": "wild",
                                               "mons": [{"species": sp, "name": self.trainers.species[&sp], "level": lv}]});
                        if $trigger {
                            entry["trigger"] = json!(true);
                        }
                        add(events, format!("w{sp}"), $x, $y, entry);
                    }
                }
            };
        }
        let mut battles: HashSet<Vec<i64>> = HashSet::new();
        let n_trainers = self.trainers.count();
        for ob in &people {
            let (gfx, movement, kind, script, facing, sight, x, y) = (ob[1], ob[2], ob[3], ob[5], ob[6], ob[7], ob[12], ob[13]);
            if BALL_SCRIPT <= script && script < BALL_SCRIPT + self.balls.len() as i64 {
                if let Some(got) = self.balls[(script - BALL_SCRIPT) as usize] {
                    match balls.iter_mut().find(|b| b.0 == gfx) {
                        Some(b) => b.1 += 1,
                        None => balls.push((gfx, 1)),
                    }
                    let e = item_entry(&self.items, got, false);
                    add(items, "item".into(), x, y, e);
                }
                continue;
            }
            let tid = [TRAINER_SCRIPT, TRAINER_SCRIPT_2].iter().find(|&&base| 0 <= script - base && script - base < n_trainers - 1).map(|&base| script - base + 1);
            let code: &[u8] = if tid.is_some() { &[] } else if script < 1000 { self.script(maps, file, script) } else { &[] };
            let tids = match tid {
                Some(t) => vec![t],
                None => self.battles(code),
            };
            if tids.is_empty() {
                let gfx_v = if self.sprites.table.contains_key(&gfx) { json!(gfx) } else { Value::Null };
                wild!(code, x, y, gfx_v, if (0..4).contains(&facing) { DIRS[facing as usize] } else { "down" }, false);
                continue;
            }
            let mut key = tids.clone();
            key.sort();
            battles.insert(key);
            let lk = looks(movement).unwrap_or_else(|| vec![if (0..4).contains(&facing) { DIRS[facing as usize] } else { "down" }]);
            let face = if (0..4).contains(&facing) && lk.contains(&DIRS[facing as usize]) { DIRS[facing as usize] } else { lk[0] };
            let mut entry = self.trainers.entry(maps, &self.items, &tids)?;
            entry["gfx"] = if self.sprites.table.contains_key(&gfx) { json!(gfx) } else { Value::Null };
            entry["facing"] = json!(face);
            entry["looks"] = json!(lk);
            let sight_v = if kind != 0 { sight } else { 0 };
            entry["sight"] = json!(sight_v);
            if sight_v != 0 {
                let mut reach = serde_json::Map::new();
                for d in &lk {
                    reach.insert(d.to_string(), json!(Self::reach(maps, w, x, y, d, sight)));
                }
                entry["reach"] = Value::Object(reach);
            }
            let mut gives: Vec<Value> = Vec::new();
            for c in self.give.captures_iter(code) {
                let (i, n) = (word(&c.get(1).unwrap()), word(&c.get(2).unwrap()));
                if self.items.items.contains_key(&i) && 0 < n && n < 100 {
                    let g = json!({"item": i, "name": self.items.name(i), "qty": n});
                    if !gives.contains(&g) {
                        gives.push(g);
                    }
                }
            }
            if !gives.is_empty() {
                entry["gives"] = json!(gives);
            }
            add(trainers, format!("t{}", tids[0]), x, y, entry);
        }
        // Battles that start when you step on a tile, once each, on the middle of the trigger.
        for t in &triggers {
            let (script, x, y, width, height) = (t[0], t[1], t[2], t[3], t[4]);
            let code: &[u8] = if script < 1000 { self.script(maps, file, script) } else { &[] };
            wild!(code, x + (width - 1).max(0) / 2, y + (height - 1).max(0) / 2, Value::Null, "down", true);
            let tids = self.battles(code);
            let mut key = tids.clone();
            key.sort();
            if !tids.is_empty() && !battles.contains(&key) {
                battles.insert(key);
                let (x, y) = (x + (width - 1).max(0) / 2, y + (height - 1).max(0) / 2);
                let mut entry = self.trainers.entry(maps, &self.items, &tids)?;
                entry["gfx"] = Value::Null;
                entry["facing"] = json!("down");
                entry["looks"] = json!(["down"]);
                entry["sight"] = json!(0);
                entry["trigger"] = json!([x - p.x, y - p.y]);
                add(trainers, format!("t{}", tids[0]), x, y, entry);
            }
        }
        for &(script, kind, x, y) in &signs {
            if kind != HIDDEN_ITEM && script < 1000 {
                // a sign you read can start one too (Rotom's TV)
                let code = self.script(maps, file, script);
                wild!(code, x, y, Value::Null, "down", true);
            }
            if kind == HIDDEN_ITEM {
                if let Some(&got) = self.hidden.get(&(script - HIDDEN_SCRIPT)) {
                    let e = item_entry(&self.items, got, true);
                    add(items, "item".into(), x, y, e);
                }
            }
        }
        Some(())
    }

    /// How many tiles a trainer really sees before something is in the way.
    fn reach(maps: &Maps, w: &World, x: i64, y: i64, look: &str, sight: i64) -> i64 {
        let (dx, dy) = match look {
            "down" => (0, 1),
            "up" => (0, -1),
            "left" => (-1, 0),
            _ => (1, 0),
        };
        for k in 1..=sight {
            let (tx, ty) = (x + dx * k, y + dy * k);
            let cid = w.matrix.chunk(tx.div_euclid(CHUNK), ty.div_euclid(CHUNK));
            if cid < 0 {
                return k - 1;
            }
            if maps.perm(cid as usize)[(ty.rem_euclid(CHUNK) * CHUNK + tx.rem_euclid(CHUNK)) as usize] & 0x8000 != 0 {
                return k - 1;
            }
        }
        sight
    }

    /// Stronger teams of the same person that no map script starts: phone or VS Seeker rematches.
    fn rematches(&mut self, maps: &Maps, used: &HashSet<i64>) -> Option<()> {
        let t = &self.trainers;
        let mut spare: HashMap<(i64, String), Vec<i64>> = HashMap::new();
        for i in 1..t.count() {
            let d = maps.rom.sub(&t.data, i as usize)?;
            let name = t.names.get(i as usize)?;
            if !used.contains(&i) && *d.get(3)? != 0 && !name.is_empty() && name != "Grunt" {
                spare.entry((*d.get(1)? as i64, name.clone())).or_default().push(i);
            }
        }
        let top = |team: &Value| team["party"].as_array().unwrap().iter().map(|m| m["level"].as_i64().unwrap()).max();
        let mut by_map = std::mem::take(&mut self.trainers.by_map);
        for (_k, entries) in by_map.iter_mut() {
            for entry in entries.iter_mut() {
                let later = spare.get(&(entry["pic"].as_i64().unwrap(), entry["name"].as_str().unwrap().to_string())).cloned().unwrap_or_default();
                let mine = top(entry)?; // max() of no Pokémon: Python stops here too
                let mut teams = Vec::new();
                for &l in &later {
                    let team = self.trainers.trainer(maps, &self.items, l)?;
                    if top(&team)? >= mine {
                        teams.push(team);
                    }
                }
                if !teams.is_empty() && entry.get("variants").is_none() {
                    teams.sort_by_key(|x| top(x).unwrap());
                    entry["rematches"] = json!(teams);
                }
            }
        }
        self.trainers.by_map = by_map;
        Some(())
    }
}
