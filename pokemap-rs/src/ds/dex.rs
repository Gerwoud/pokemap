//! The DS games' Pokédex: stats, moves, evolutions, texts and portraits.
//! Each kind of data is an archive with a file per Pokémon, per move or per item. This file reads
//! the Unova games'; dex4.rs has what Platinum, HeartGold and SoulSilver store in another way.

use serde_json::{json, Map, Value};

use crate::gba::encounters::title_name;

use super::dex4::Dex4;
use super::gen5;
use super::nds::{Bytes, Narc, NdsRom};
use super::people::one_line;
use super::text::{decode_msgs, decode_msgs5};

const LAST: usize = 649;
const TMS: usize = 95;
pub const LAST4: usize = 493;
pub const TMS4: usize = 92;
const PICTURES: usize = 20; // files per Pokémon: its portraits, their moving parts, two palettes
const PIC: usize = 96; // a portrait's width and height
const GROWTH: [&str; 6] = ["Medium Fast", "Erratic", "Fluctuating", "Medium Slow", "Fast", "Slow"];
const EGG_GROUPS: [&str; 16] = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
                                "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"];
const STATS: [&str; 6] = ["HP", "Atk", "Def", "Spe", "SpA", "SpD"];
const NOT_IN_REGION: u16 = 999;
const NO_ITEM: &str = "nothing";

/// What one Pokémon's record says, the same for both generations.
pub struct Mon {
    /// HP, Atk, Def, Spe, SpA, SpD.
    pub stats: [u8; 6],
    pub types: [u8; 2],
    pub catch_rate: u8,
    pub exp: u16,
    /// Two bits for each of the stats.
    pub evs: u16,
    /// What a wild one can hold, and how often.
    pub held: Vec<(usize, u8)>,
    pub gender: u8,
    pub cycles: u8,
    pub friendship: u8,
    pub growth: u8,
    pub groups: [u8; 2],
    /// Its abilities; Black and White's third is the hidden one.
    pub abilities: Vec<u8>,
    /// A bit per machine, in the order of `Dex::machines`.
    pub machines: Vec<u8>,
    /// In tenths of a metre and of a kilogram.
    pub height: u32,
    pub weight: u32,
}

/// What a move's record says.
pub struct Move {
    pub kind: u8,
    /// 0 status, 1 physical, 2 special.
    pub category: u8,
    pub power: u8,
    /// 0 when it can't miss.
    pub accuracy: u8,
    pub pp: u8,
    pub priority: i8,
    pub chance: Option<u8>,
}

pub struct Dex {
    /// Platinum's, HeartGold's or SoulSilver's own archives; None in Black and White.
    gen4: Option<Dex4>,
    last: usize,
    tms: usize,
    personal: Narc,
    learnsets: Narc,
    evolutions: Narc,
    moves: Narc,
    pictures: Narc,
    /// Black and White's egg moves, and what hatches from each one's egg.
    eggs: Option<(Narc, Narc)>,
    /// The moves of the TMs, then of the HMs.
    machines: Vec<u16>,
    pub names: Vec<String>,
    pub move_names: Vec<String>,
    pub item_names: Vec<String>,
    pub item_texts: Vec<String>,
    move_texts: Vec<String>,
    abilities: Vec<String>,
    types: Vec<String>,
    texts: Vec<String>,
    categories: Vec<String>,
    /// (from, to, how) of every evolution.
    evolves: Vec<(usize, usize, String)>,
}

impl Dex {
    /// Needs the main program unpacked (NdsRom::arm9) for the list of TMs.
    pub fn new(rom: &NdsRom) -> Option<Self> {
        let Some(files) = gen5::files(&rom.code) else { return Self::gen4(rom) };
        let texts = rom.narc(files.texts)?;
        let text = |i: usize| rom.sub(&texts, i).and_then(decode_msgs5);
        let move_names = text(files.move_names)?;
        // The list of machines starts with Hone Claws, Dragon Claw, Psyshock, Calm Mind.
        // It has TM01-92, the HMs, then the three TMs this generation added.
        let first: Vec<u8> = [468u16, 337, 473, 347].iter().flat_map(|v| v.to_le_bytes()).collect();
        let at = memchr::memmem::find(rom.arm9_ref(), &first)?;
        let listed: Vec<u16> = (0..TMS + 6).map(|k| rom.arm9_ref().u16_at(at + k * 2)).collect::<Option<_>>()?;
        let machines = [&listed[..92], &listed[98..], &listed[92..98]].concat();
        let mut dex = Dex {
            gen4: None, last: LAST, tms: TMS, personal: rom.narc(files.personal)?, learnsets: rom.narc(files.learnsets)?, evolutions: rom.narc(files.evolutions)?, eggs: Some((rom.narc(files.egg_moves)?, rom.narc(files.babies)?)),
            moves: rom.narc(files.moves)?, pictures: rom.narc(files.pictures)?, machines, move_names,
            names: text(files.species)?, item_names: text(files.item_names)?, item_texts: text(files.item_texts)?, move_texts: text(files.move_texts)?, abilities: text(files.abilities)?, types: text(files.types)?,
            // the entry you see in the Pokédex: each game of a pair has its own
            texts: text(files.entries[!gen5::black(&rom.code) as usize])?, categories: text(files.categories)?, evolves: Vec::new(),
        };
        dex.evolves = (1..=LAST).flat_map(|sp| dex.read_evolutions(rom, sp)).collect();
        Some(dex)
    }

    fn gen4(rom: &NdsRom) -> Option<Self> {
        let own = Dex4::new(rom)?;
        let (at, texts) = (own.places, rom.narc(own.places.text)?);
        let text = |i: usize| rom.sub(&texts, i).and_then(decode_msgs);
        let first: Vec<u8> = [264u16, 337, 352, 347].iter().flat_map(|v| v.to_le_bytes()).collect(); // Focus Punch, Dragon Claw...
        let listed = memchr::memmem::find(rom.arm9_ref(), &first)?;
        let mut dex = Dex {
            last: LAST4, tms: TMS4, personal: rom.narc(at.personal)?, learnsets: rom.narc(at.learnsets)?, evolutions: rom.narc(at.evolutions)?,
            moves: rom.narc(at.moves)?, pictures: rom.narc(at.pictures)?, eggs: None,
            machines: (0..TMS4 + 8).map(|k| rom.arm9_ref().u16_at(listed + k * 2)).collect::<Option<_>>()?,
            names: text(at.names)?.iter().map(|n| title_name(n)).collect(), move_names: text(at.move_names)?, item_names: text(at.items)?, item_texts: Vec::new(),
            move_texts: text(at.move_texts)?, abilities: text(at.abilities)?, types: text(at.types)?.iter().map(|t| title_name(t)).collect(),
            texts: text(at.texts)?, categories: text(at.categories)?, evolves: Vec::new(), gen4: Some(own),
        };
        dex.evolves = (1..=LAST4).flat_map(|sp| dex.read_evolutions(rom, sp)).collect();
        Some(dex)
    }

    /// The name of each machine and its move: ("TM01", "Hone Claws").
    pub fn machine_names(&self) -> Vec<(String, String)> {
        self.machines.iter().enumerate().map(|(k, &m)| (self.machine(k), self.move_name(m as usize))).collect()
    }

    fn move_name(&self, m: usize) -> String {
        self.move_names.get(m).cloned().unwrap_or_default()
    }

    fn type_name(&self, t: u8) -> String {
        self.types.get(t as usize).cloned().unwrap_or_default()
    }

    fn two<'a>(&self, a: &'a str, b: &'a str) -> Vec<&'a str> {
        if a == b { vec![a] } else { vec![a, b] }
    }

    fn machine(&self, k: usize) -> String {
        if k < self.tms { format!("TM{:02}", k + 1) } else { format!("HM{:02}", k - self.tms + 1) }
    }

    fn types_of(&self, d: &Mon) -> Value {
        json!(self.two(&self.type_name(d.types[0]), &self.type_name(d.types[1])))
    }

    fn ability(&self, a: u8) -> String {
        self.abilities.get(a as usize).cloned().unwrap_or_default()
    }

    /// Its abilities, the hidden one last.
    fn abilities_of(&self, d: &Mon) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for &a in &d.abilities {
            if a != 0 && !out.contains(&self.ability(a)) {
                out.push(self.ability(a));
            }
        }
        out
    }

    /// The third ability, if it isn't one of the other two: no wild Pokémon of the region has it.
    fn hidden_of(&self, d: &Mon) -> Option<String> {
        let a = *d.abilities.get(2)?;
        (a != 0 && !d.abilities[..2].contains(&a)).then(|| self.ability(a))
    }

    fn groups_of(&self, d: &Mon) -> Value {
        let g = |v: u8| EGG_GROUPS.get(v as usize).copied().unwrap_or("");
        json!(self.two(g(d.groups[0]), g(d.groups[1])))
    }

    fn mon(&self, rom: &NdsRom, sp: usize) -> Option<Mon> {
        let d = rom.sub(&self.personal, sp).filter(|_| (1..=self.last).contains(&sp))?;
        if let Some(own) = &self.gen4 {
            return own.mon(d, sp);
        }
        let d = d.get(..0x38)?;
        let item = |o: usize, chance: u8| (d.u16_at(o).unwrap_or(0) as usize, chance);
        Some(Mon {
            stats: d[..6].try_into().ok()?, types: [d[6], d[7]], catch_rate: d[8], exp: d.u16_at(0x22)?, evs: d.u16_at(0x0A)?,
            held: vec![item(0x0C, 50), item(0x0E, 5), item(0x10, 1)], // the third one only in dark grass
            gender: d[0x12], cycles: d[0x13], friendship: d[0x14], growth: d[0x15], groups: [d[0x16], d[0x17]], abilities: d[0x18..0x1B].to_vec(),
            machines: d[0x28..].to_vec(), height: d.u16_at(0x24)? as u32, weight: d.u16_at(0x26)? as u32,
        })
    }

    fn read_move(&self, rom: &NdsRom, m: usize) -> Option<Move> {
        let d = rom.sub(&self.moves, m).filter(|_| m > 0)?;
        if self.gen4.is_some() {
            return Dex4::read_move(d);
        }
        let d = d.get(..0x1E)?;
        // Its side effect: a status, flinching, or up to three stats that change. A status move's
        // effect is the move itself.
        let chance = [d[10], d[15], d[27], d[28], d[29]].into_iter().find(|&c| c != 0).filter(|&c| d[2] != 0 && c <= 100);
        // Over 100 means it can't miss.
        Some(Move { kind: d[0], category: d[2], power: d[3], accuracy: if d[4] > 100 { 0 } else { d[4] }, pp: d[5], priority: d[6] as i8, chance })
    }

    /// (move, level), as it learns them.
    fn learnset(&self, rom: &NdsRom, sp: usize) -> Option<Vec<(u16, u16)>> {
        let d = rom.sub(&self.learnsets, sp)?;
        if self.gen4.is_some() {
            return Some(Dex4::learnset(d));
        }
        Some(d.chunks_exact(4).map(|e| (e.u16_at(0).unwrap(), e.u16_at(2).unwrap())).take_while(|e| e.0 != 0xFFFF).collect())
    }

    /// Egg moves are listed with the one that hatches.
    fn egg_moves(&self, rom: &NdsRom, sp: usize) -> Vec<u16> {
        let (Some((moves, babies)), None) = (&self.eggs, &self.gen4) else {
            return self.gen4.as_ref().and_then(|own| [self.root(sp), sp].iter().find_map(|s| own.egg_moves.get(s).cloned())).unwrap_or_default();
        };
        let baby = rom.sub(babies, sp).and_then(|b| b.u16_at(0)).map_or(sp, |b| b as usize);
        let eggs = [baby, sp].iter().filter_map(|&s| rom.sub(moves, s)).find(|e| e.len() > 2).unwrap_or(&[]);
        eggs.chunks_exact(2).skip(1).filter_map(|e| e.u16_at(0)).collect()
    }

    /// The region's own number (Victini's is 0 in Unova); there the last file of the archive lists them.
    fn regional(&self, rom: &NdsRom, sp: usize) -> Option<u16> {
        if let Some(own) = &self.gen4 {
            return own.regional.get(sp).copied().filter(|&n| n != 0);
        }
        rom.sub(&self.personal, self.personal.len() - 1)?.u16_at(sp * 2).filter(|&n| n != NOT_IN_REGION)
    }

    pub fn index(&self, rom: &NdsRom) -> Value {
        let species: Vec<Value> = (1..=self.last).filter_map(|sp| {
            let d = &self.mon(rom, sp)?;
            Some(json!({"species": sp, "no": sp, "reg": self.regional(rom, sp), "name": self.names.get(sp)?, "types": self.types_of(d), "growth": d.growth,
                        "hp": d.stats[0], "catchRate": d.catch_rate, "abilities": self.abilities_of(d), "eggGroups": self.groups_of(d)}))
        }).collect();
        let items: Map<String, Value> = self.item_names.iter().enumerate().skip(1).filter(|(_, n)| !n.trim_matches('?').is_empty()).map(|(i, n)| (i.to_string(), json!(n))).collect();
        json!({"species": species, "moves": self.move_names, "items": items})
    }

    fn mv(&self, rom: &NdsRom, m: usize) -> Map<String, Value> {
        let d = self.read_move(rom, m).unwrap_or(Move { kind: 0, category: 0, power: 0, accuracy: 0, pp: 0, priority: 0, chance: None });
        let v = json!({"id": m, "name": self.move_name(m), "type": self.type_name(d.kind), "power": d.power, "accuracy": d.accuracy, "pp": d.pp});
        v.as_object().unwrap().clone()
    }

    fn with(&self, rom: &NdsRom, m: usize, key: &str, v: Value) -> Value {
        let mut e = self.mv(rom, m);
        e.insert(key.into(), v);
        Value::Object(e)
    }

    pub fn move_detail(&self, rom: &NdsRom, m: usize) -> Option<Value> {
        let d = self.read_move(rom, m)?;
        let mut out = self.mv(rom, m);
        out.insert("category".into(), json!(["Status", "Physical", "Special"].get(d.category as usize)?));
        if let Some(t) = self.move_texts.get(m).map(|t| one_line(t)).filter(|t| !t.is_empty()) {
            out.insert("description".into(), json!(t));
        }
        if let Some(c) = d.chance {
            out.insert("chance".into(), json!(c));
        }
        if d.priority != 0 {
            out.insert("priority".into(), json!(d.priority));
        }
        Some(Value::Object(out))
    }

    // ---------- evolutions ----------
    fn read_evolutions(&self, rom: &NdsRom, sp: usize) -> Vec<(usize, usize, String)> {
        let d = rom.sub(&self.evolutions, sp).unwrap_or(&[]);
        d.chunks_exact(6).filter_map(|e| {
            let (method, param, to) = (e.u16_at(0)?, e.u16_at(2)? as usize, e.u16_at(4)? as usize);
            (method != 0 && (1..=self.last).contains(&to)).then(|| (sp, to, self.how(method, param)))
        }).collect()
    }

    fn how(&self, method: u16, param: usize) -> String {
        let item = self.item_names.get(param).cloned().unwrap_or_default();
        // Black and White added the trade for Shelmet; what follows it moved up by one.
        let method = if self.gen4.is_some() && method > 6 { method + 1 } else { method };
        let place = |gen5: &str, platinum: &str| match &self.gen4 {
            None => gen5.to_string(),
            Some(own) if own.sinnoh() => platinum.to_string(),
            Some(_) => format!("{platinum} (not in this game: trade it to Platinum)"),
        };
        match method {
            1 => "High friendship".into(),
            2 => "High friendship (day)".into(),
            3 => "High friendship (night)".into(),
            4 | 13 => format!("Level {param}"),
            5 => "Trade".into(),
            6 => format!("Trade holding {item}"),
            7 => "Trade Karrablast for Shelmet".into(),
            8 => format!("Use {item}"),
            9 => format!("Level {param}, Atk > Def"),
            10 => format!("Level {param}, Atk = Def"),
            11 => format!("Level {param}, Atk < Def"),
            12 => format!("Level {param} (random)"),
            14 => format!("Level {param}"),
            15 => format!("Level {param}, empty party slot"),
            16 => format!("Beauty {param}"),
            17 => format!("Use {item} (male)"),
            18 => format!("Use {item} (female)"),
            19 => format!("Level up holding {item} (day)"),
            20 => format!("Level up holding {item} (night)"),
            21 => format!("Level up knowing {}", self.move_name(param)),
            22 => format!("Level up with {} in the party", self.names.get(param).cloned().unwrap_or_default()),
            23 => format!("Level {param} (male)"),
            24 => format!("Level {param} (female)"),
            25 => place("Level up in Chargestone Cave", "Level up in Mt. Coronet"),
            26 => place("Level up near the Moss Rock", "Level up near the Moss Rock in Eterna Forest"),
            27 => place("Level up near the Ice Rock", "Level up near the Ice Rock on Route 217"),
            _ => format!("Method {method} ({param})"),
        }
    }

    fn reference(&self, sp: usize, how: &str) -> Value {
        json!({"species": sp, "name": self.names.get(sp), "how": how})
    }

    fn from(&self, sp: usize) -> Option<&(usize, usize, String)> {
        self.evolves.iter().find(|e| e.1 == sp)
    }

    /// What it evolves into; Eevee can have two ways to the same one, which the page shows apart.
    fn into(&self, sp: usize) -> Vec<Value> {
        self.evolves.iter().filter(|e| e.0 == sp).map(|e| self.reference(e.1, &e.2)).collect()
    }

    /// The first of its family.
    fn root(&self, sp: usize) -> usize {
        let mut root = sp;
        let mut seen = std::collections::HashSet::from([root]); // a changed game can have Pokémon that evolve in a circle
        while let Some(e) = self.from(root).filter(|e| seen.insert(e.0)) {
            root = e.0;
        }
        root
    }

    fn chain(&self, sp: usize) -> Vec<Vec<Value>> {
        let root = self.root(sp);
        let mut stages = vec![vec![self.reference(root, "")]];
        while stages.len() < 4 {
            let next: Vec<Value> = stages.last().unwrap().iter().flat_map(|m| self.into(m["species"].as_u64().unwrap() as usize)).collect();
            if next.is_empty() {
                break;
            }
            stages.push(next);
        }
        stages
    }

    // ---------- one Pokémon ----------
    fn held(&self, d: &Mon) -> Vec<Value> {
        let name = |i: usize| self.item_names.get(i).cloned().unwrap_or_else(|| NO_ITEM.into());
        if d.held[0].0 != 0 && d.held[0].0 == d.held[1].0 {
            return vec![json!({"name": name(d.held[0].0), "chance": 100})];
        }
        d.held.iter().filter(|e| e.0 != 0).map(|&(i, c)| json!({"name": name(i), "chance": c})).collect()
    }

    pub fn detail(&self, rom: &NdsRom, sp: usize) -> Option<Value> {
        let d = &self.mon(rom, sp)?;
        let evs: Map<String, Value> = STATS.iter().enumerate().map(|(k, n)| (n.to_string(), json!(d.evs >> (k * 2) & 3))).filter(|e| e.1 != json!(0)).collect();
        let learnset: Vec<Value> = self.learnset(rom, sp)?.into_iter().map(|(m, lv)| self.with(rom, m as usize, "level", json!(lv))).collect();
        let learns = |k: usize| d.machines.get(k / 8).is_some_and(|b| b >> (k % 8) & 1 == 1);
        let tmhm: Vec<Value> = self.machines.iter().enumerate().filter(|(k, _)| learns(*k)).map(|(k, &m)| self.with(rom, m as usize, "tm", json!(self.machine(k)))).collect();
        let egg_moves: Vec<Value> = self.egg_moves(rom, sp).into_iter().map(|m| Value::Object(self.mv(rom, m as usize))).collect();
        let gender = match d.gender {
            255 => "Genderless".to_string(),
            0 => "Male only".into(),
            254 => "Female only".into(),
            g => format!("{}% female", (g as f64 + 1.0) * 100.0 / 256.0),
        };
        let mut out = json!({
            "species": sp, "no": sp, "name": self.names.get(sp)?, "gen": if self.gen4.is_some() { 4 } else { 5 }, "types": self.types_of(d),
            "stats": {"HP": d.stats[0], "Atk": d.stats[1], "Def": d.stats[2], "SpA": d.stats[4], "SpD": d.stats[5], "Spe": d.stats[3]},
            "abilities": self.abilities_of(d), "catchRate": d.catch_rate, "expYield": d.exp, "evYield": evs, "items": self.held(d), "gender": gender,
            "eggCycles": d.cycles, "friendship": d.friendship, "growth": GROWTH.get(d.growth as usize).copied().unwrap_or("?"), "eggGroups": self.groups_of(d),
            "evolutions": self.into(sp), "preEvolution": self.from(sp).map(|e| self.reference(e.0, &e.2)), "chain": self.chain(sp),
            "learnset": learnset, "tmhm": tmhm, "eggMoves": egg_moves,
            "category": self.categories.get(sp).map(|c| c.trim_end_matches(" Pokémon")).unwrap_or(""),
            "height": d.height as f64 / 10.0, "weight": d.weight as f64 / 10.0,
            "description": self.texts.get(sp).map(|t| one_line(t)).unwrap_or_default(),
        });
        if let Some(h) = self.hidden_of(d) {
            out["hiddenAbility"] = json!(h);
        }
        Some(out)
    }

    /// A Pokémon's portrait, 80×80 in Gen 4 and 96×96 in Black and White. It's stored as a square of 64, a strip beside it, one below and
    /// the corner, each in tiles of 8.
    pub fn picture(&self, rom: &NdsRom, sp: usize, shiny: bool) -> Option<(usize, usize, Vec<u8>)> {
        if !(1..=self.last).contains(&sp) {
            return None;
        }
        if self.gen4.is_some() {
            return Dex4::picture(rom, &self.pictures, sp, shiny);
        }
        // the male's; where only the female has one, hers
        let d = [0, 1].iter().find_map(|k| rom.sub(&self.pictures, sp * PICTURES + k).and_then(unpack))?;
        let pal = rom.sub(&self.pictures, sp * PICTURES + if shiny { 19 } else { 18 })?;
        front(&d, pal)
    }
}

/// The pieces of a battle picture in tiles of 8×8: x, y, width, height, as they follow each other.
type Piece = (usize, usize, usize, usize);
const POKEMON: [Piece; 4] = [(0, 0, 8, 8), (8, 0, 4, 8), (0, 8, 8, 4), (8, 8, 4, 4)]; // 96×96
const TRAINER: [Piece; 6] = [(0, 0, 8, 8), (8, 0, 2, 4), (8, 4, 2, 4), (0, 8, 4, 2), (4, 8, 4, 2), (8, 8, 2, 2)]; // 80×80

/// A Pokémon's or trainer's battle picture: which, by how much there is of it.
pub fn front(d: &[u8], pal: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let px = d.get(0x30..)?;
    let (side, pieces): (usize, &[Piece]) = if px.len() >= PIC * PIC / 2 { (PIC, &POKEMON) } else { (80, &TRAINER) };
    let colours: Vec<u16> = (0..16).map(|c| pal.u16_at(0x28 + c * 2)).collect::<Option<_>>()?;
    let mut out = vec![0u8; side * side * 4];
    let mut pixels = px.iter().flat_map(|b| [b & 15, b >> 4]);
    for &(px0, py0, w, h) in pieces {
        for tile in 0..w * h {
            for k in 0..64 {
                let c = pixels.next()? as usize;
                if c != 0 {
                    let (x, y) = ((px0 + tile % w) * 8 + k % 8, (py0 + tile / w) * 8 + k / 8);
                    let o = (y * side + x) * 4;
                    for j in 0..3 {
                        out[o + j] = ((colours[c] >> (j * 5) & 31) as u32 * 255 / 31) as u8;
                    }
                    out[o + 3] = 255;
                }
            }
        }
    }
    Some((side, side, out))
}

/// The DS's LZ11 packing: copies of what came before, their lengths in 4, 8 or 16 bits.
pub fn unpack(d: &[u8]) -> Option<Vec<u8>> {
    if d.first() != Some(&0x11) {
        return None;
    }
    let size = d.u32_at(0)? as usize >> 8;
    let mut out = Vec::with_capacity(size);
    let mut i = 4;
    while out.len() < size {
        let flags = d.u8_at(i)?;
        i += 1;
        for b in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (0x80 >> b) == 0 {
                out.push(d.u8_at(i)?);
                i += 1;
                continue;
            }
            let v = |k: usize| d.u8_at(i + k).map(|v| v as usize);
            let (len, back, used) = match v(0)? >> 4 {
                0 => (((v(0)? & 15) << 4 | v(1)? >> 4) + 0x11, (v(1)? & 15) << 8 | v(2)?, 3),
                1 => (((v(0)? & 15) << 12 | v(1)? << 4 | v(2)? >> 4) + 0x111, (v(2)? & 15) << 8 | v(3)?, 4),
                n => (n + 1, (v(0)? & 15) << 8 | v(1)?, 2),
            };
            i += used;
            for _ in 0..len {
                out.push(*out.get(out.len().checked_sub(back + 1)?)?);
            }
        }
    }
    Some(out)
}
