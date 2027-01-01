//! Black and White's Pokédex: stats, moves, evolutions, texts and portraits.
//! Each kind of data is an archive with a file per Pokémon, per move or per item.

use serde_json::{json, Map, Value};

use super::nds::{Bytes, Narc, NdsRom};
use super::people::one_line;
use super::text::decode_msgs5;

const LAST: usize = 649;
const TMS: usize = 95;
const PICTURES: usize = 20; // files per Pokémon: its portraits, their moving parts, two palettes
const PIC: usize = 96; // a portrait's width and height
const GROWTH: [&str; 6] = ["Medium Fast", "Erratic", "Fluctuating", "Medium Slow", "Fast", "Slow"];
const EGG_GROUPS: [&str; 16] = ["", "Monster", "Water 1", "Bug", "Flying", "Field", "Fairy", "Grass", "Human-Like",
                                "Water 3", "Mineral", "Amorphous", "Water 2", "Ditto", "Dragon", "Undiscovered"];
const STATS: [&str; 6] = ["HP", "Atk", "Def", "Spe", "SpA", "SpD"];
const NOT_IN_REGION: u16 = 999;
const NO_ITEM: &str = "nothing";

pub struct Dex5 {
    personal: Narc,
    learnsets: Narc,
    evolutions: Narc,
    egg_moves: Narc,
    babies: Narc,
    moves: Narc,
    pictures: Narc,
    /// The moves of TM01 to TM95, then HM01 to HM06.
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

impl Dex5 {
    /// Needs the main program unpacked (NdsRom::arm9) for the list of TMs.
    pub fn new(rom: &NdsRom) -> Option<Self> {
        if !matches!(rom.code.as_str(), "IRBO" | "IRAO") {
            return None;
        }
        let texts = rom.narc("a/0/0/2")?;
        let text = |i: usize| rom.sub(&texts, i).and_then(decode_msgs5);
        let move_names = text(203)?;
        // The list of machines starts with Hone Claws, Dragon Claw, Psyshock, Calm Mind.
        // It has TM01-92, the HMs, then the three TMs this generation added.
        let first: Vec<u8> = [468u16, 337, 473, 347].iter().flat_map(|v| v.to_le_bytes()).collect();
        let at = memchr::memmem::find(rom.arm9_ref(), &first)?;
        let listed: Vec<u16> = (0..TMS + 6).map(|k| rom.arm9_ref().u16_at(at + k * 2)).collect::<Option<_>>()?;
        let machines = [&listed[..92], &listed[98..], &listed[92..98]].concat();
        let mut dex = Dex5 {
            personal: rom.narc("a/0/1/6")?, learnsets: rom.narc("a/0/1/8")?, evolutions: rom.narc("a/0/1/9")?, egg_moves: rom.narc("a/1/2/3")?,
            babies: rom.narc("a/0/2/0")?, moves: rom.narc("a/0/2/1")?, pictures: rom.narc("a/0/0/4")?, machines, move_names,
            names: text(70)?, item_names: text(54)?, item_texts: text(53)?, move_texts: text(202)?, abilities: text(182)?, types: text(199)?,
            // the entry you see in the Pokédex: Black's and White's have their own
            texts: text(if rom.code.starts_with("IRB") { 236 } else { 235 })?, categories: text(260)?, evolves: Vec::new(),
        };
        dex.evolves = (1..=LAST).flat_map(|sp| dex.read_evolutions(rom, sp)).collect();
        Some(dex)
    }

    /// The name of each machine and its move: ("TM01", "Hone Claws").
    pub fn machine_names(&self) -> Vec<(String, String)> {
        self.machines.iter().enumerate().map(|(k, &m)| (machine(k), self.move_name(m as usize))).collect()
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

    fn types_of(&self, d: &[u8]) -> Value {
        json!(self.two(&self.type_name(d[6]), &self.type_name(d[7])))
    }

    fn ability(&self, a: u8) -> String {
        self.abilities.get(a as usize).cloned().unwrap_or_default()
    }

    /// Its abilities, the hidden one last.
    fn abilities_of(&self, d: &[u8]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for &a in &d[0x18..0x1B] {
            if a != 0 && !out.contains(&self.ability(a)) {
                out.push(self.ability(a));
            }
        }
        out
    }

    /// The third ability, if it isn't one of the other two: no wild Pokémon of the region has it.
    fn hidden_of(&self, d: &[u8]) -> Option<String> {
        (d[0x1A] != 0 && d[0x1A] != d[0x18] && d[0x1A] != d[0x19]).then(|| self.ability(d[0x1A]))
    }

    fn groups_of(&self, d: &[u8]) -> Value {
        let g = |v: u8| EGG_GROUPS.get(v as usize).copied().unwrap_or("");
        json!(self.two(g(d[0x16]), g(d[0x17])))
    }

    fn record<'a>(&self, rom: &'a NdsRom, sp: usize) -> Option<&'a [u8]> {
        rom.sub(&self.personal, sp).filter(|d| (1..=LAST).contains(&sp) && d.len() >= 0x38)
    }

    /// Unova's own number (Victini's is 0); the last file of the archive lists them.
    fn regional(&self, rom: &NdsRom, sp: usize) -> Option<u16> {
        rom.sub(&self.personal, self.personal.len() - 1)?.u16_at(sp * 2).filter(|&n| n != NOT_IN_REGION)
    }

    pub fn index(&self, rom: &NdsRom) -> Value {
        let species: Vec<Value> = (1..=LAST).filter_map(|sp| {
            let d = self.record(rom, sp)?;
            Some(json!({"species": sp, "no": sp, "reg": self.regional(rom, sp), "name": self.names[sp], "types": self.types_of(d), "growth": d[0x15],
                        "hp": d[0], "catchRate": d[8], "abilities": self.abilities_of(d), "eggGroups": self.groups_of(d)}))
        }).collect();
        let items: Map<String, Value> = self.item_names.iter().enumerate().skip(1).filter(|(_, n)| !n.trim_matches('?').is_empty()).map(|(i, n)| (i.to_string(), json!(n))).collect();
        json!({"species": species, "moves": self.move_names, "items": items})
    }

    fn mv(&self, rom: &NdsRom, m: usize) -> Map<String, Value> {
        let d = rom.sub(&self.moves, m).unwrap_or(&[]);
        let at = |i: usize| d.get(i).copied().unwrap_or(0);
        // Over 100 means it can't miss.
        let accuracy = if at(4) > 100 { 0 } else { at(4) };
        let v = json!({"id": m, "name": self.move_name(m), "type": self.type_name(at(0)), "power": at(3), "accuracy": accuracy, "pp": at(5)});
        v.as_object().unwrap().clone()
    }

    fn with(&self, rom: &NdsRom, m: usize, key: &str, v: Value) -> Value {
        let mut e = self.mv(rom, m);
        e.insert(key.into(), v);
        Value::Object(e)
    }

    pub fn move_detail(&self, rom: &NdsRom, m: usize) -> Option<Value> {
        let d = rom.sub(&self.moves, m).filter(|d| m > 0 && d.len() >= 0x1E)?;
        let mut out = self.mv(rom, m);
        out.insert("category".into(), json!(["Status", "Physical", "Special"].get(d[2] as usize)?));
        if let Some(t) = self.move_texts.get(m).map(|t| one_line(t)).filter(|t| !t.is_empty()) {
            out.insert("description".into(), json!(t));
        }
        // Its side effect: a status, flinching, or up to three stats that change. A status move's
        // effect is the move itself.
        let chance = [d[10], d[15], d[27], d[28], d[29]].into_iter().find(|&c| c != 0).filter(|&c| d[2] != 0 && c <= 100);
        if let Some(c) = chance {
            out.insert("chance".into(), json!(c));
        }
        if d[6] != 0 {
            out.insert("priority".into(), json!(d[6] as i8));
        }
        Some(Value::Object(out))
    }

    // ---------- evolutions ----------
    fn read_evolutions(&self, rom: &NdsRom, sp: usize) -> Vec<(usize, usize, String)> {
        let d = rom.sub(&self.evolutions, sp).unwrap_or(&[]);
        d.chunks_exact(6).filter_map(|e| {
            let (method, param, to) = (e.u16_at(0)?, e.u16_at(2)? as usize, e.u16_at(4)? as usize);
            (method != 0 && (1..=LAST).contains(&to)).then(|| (sp, to, self.how(method, param)))
        }).collect()
    }

    fn how(&self, method: u16, param: usize) -> String {
        let item = self.item_names.get(param).cloned().unwrap_or_default();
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
            25 => "Level up in Chargestone Cave".into(),
            26 => "Level up near the Moss Rock".into(),
            27 => "Level up near the Ice Rock".into(),
            _ => format!("Method {method} ({param})"),
        }
    }

    fn reference(&self, sp: usize, how: &str) -> Value {
        json!({"species": sp, "name": self.names[sp], "how": how})
    }

    fn from(&self, sp: usize) -> Option<&(usize, usize, String)> {
        self.evolves.iter().find(|e| e.1 == sp)
    }

    /// What it evolves into; Eevee can have two ways to the same one, which the page shows apart.
    fn into(&self, sp: usize) -> Vec<Value> {
        self.evolves.iter().filter(|e| e.0 == sp).map(|e| self.reference(e.1, &e.2)).collect()
    }

    fn chain(&self, sp: usize) -> Vec<Vec<Value>> {
        let mut root = sp;
        let mut seen = std::collections::HashSet::from([root]); // a changed game can have Pokémon that evolve in a circle
        while let Some(e) = self.from(root).filter(|e| seen.insert(e.0)) {
            root = e.0;
        }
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
    fn held(&self, d: &[u8]) -> Vec<Value> {
        let item = |o: usize| d.u16_at(o).unwrap_or(0) as usize;
        let name = |i: usize| self.item_names.get(i).cloned().unwrap_or_else(|| NO_ITEM.into());
        let (common, rare, dark) = (item(0x0C), item(0x0E), item(0x10));
        if common != 0 && common == rare {
            return vec![json!({"name": name(common), "chance": 100})];
        }
        // the third one only in dark grass
        [(common, 50), (rare, 5), (dark, 1)].into_iter().filter(|e| e.0 != 0).map(|(i, c)| json!({"name": name(i), "chance": c})).collect()
    }

    pub fn detail(&self, rom: &NdsRom, sp: usize) -> Option<Value> {
        let d = self.record(rom, sp)?;
        let ev = d.u16_at(0x0A)?;
        let evs: Map<String, Value> = STATS.iter().enumerate().map(|(k, n)| (n.to_string(), json!(ev >> (k * 2) & 3))).filter(|e| e.1 != json!(0)).collect();
        let learnset: Vec<Value> = rom.sub(&self.learnsets, sp)?.chunks_exact(4).map(|e| (e.u16_at(0).unwrap(), e.u16_at(2).unwrap())).take_while(|e| e.0 != 0xFFFF)
            .map(|(m, lv)| self.with(rom, m as usize, "level", json!(lv))).collect();
        // A bit per machine, in the order of the list: TM01 to TM95, then the HMs.
        let tmhm: Vec<Value> = self.machines.iter().enumerate().filter(|(k, _)| d[0x28 + k / 8] >> (k % 8) & 1 == 1).map(|(k, &m)| self.with(rom, m as usize, "tm", json!(machine(k)))).collect();
        // Egg moves are listed with the one that hatches.
        let baby = rom.sub(&self.babies, sp).and_then(|b| b.u16_at(0)).map_or(sp, |b| b as usize);
        let eggs = [baby, sp].iter().filter_map(|&s| rom.sub(&self.egg_moves, s)).find(|e| e.len() > 2).unwrap_or(&[]);
        let egg_moves: Vec<Value> = eggs.chunks_exact(2).skip(1).map(|e| Value::Object(self.mv(rom, e.u16_at(0).unwrap() as usize))).collect();
        let gender = match d[0x12] {
            255 => "Genderless".to_string(),
            0 => "Male only".into(),
            254 => "Female only".into(),
            g => format!("{}% female", (g as f64 + 1.0) * 100.0 / 256.0),
        };
        let mut out = json!({
            "species": sp, "no": sp, "name": self.names[sp], "gen": 5, "types": self.types_of(d),
            "stats": {"HP": d[0], "Atk": d[1], "Def": d[2], "SpA": d[4], "SpD": d[5], "Spe": d[3]},
            "abilities": self.abilities_of(d), "catchRate": d[8], "expYield": d.u16_at(0x22)?, "evYield": evs, "items": self.held(d), "gender": gender,
            "eggCycles": d[0x13], "friendship": d[0x14], "growth": GROWTH.get(d[0x15] as usize).copied().unwrap_or("?"), "eggGroups": self.groups_of(d),
            "evolutions": self.into(sp), "preEvolution": self.from(sp).map(|e| self.reference(e.0, &e.2)), "chain": self.chain(sp),
            "learnset": learnset, "tmhm": tmhm, "eggMoves": egg_moves,
            "category": self.categories.get(sp).map(|c| c.trim_end_matches(" Pokémon")).unwrap_or(""),
            "height": d.u16_at(0x24)? as f64 / 10.0, "weight": d.u16_at(0x26)? as f64 / 10.0,
            "description": self.texts.get(sp).map(|t| one_line(t)).unwrap_or_default(),
        });
        if let Some(h) = self.hidden_of(d) {
            out["hiddenAbility"] = json!(h);
        }
        Some(out)
    }

    /// A Pokémon's portrait, 96×96. It's stored as a square of 64, a strip beside it, one below and
    /// the corner, each in tiles of 8.
    pub fn picture(&self, rom: &NdsRom, sp: usize, shiny: bool) -> Option<(usize, usize, Vec<u8>)> {
        if !(1..=LAST).contains(&sp) {
            return None;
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

fn machine(k: usize) -> String {
    if k < TMS { format!("TM{:02}", k + 1) } else { format!("HM{:02}", k - TMS + 1) }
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
