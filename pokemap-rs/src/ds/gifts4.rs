//! The Pokémon people hand you in Platinum, HeartGold and SoulSilver: gifts, eggs, starters, prizes,
//! revived fossils and trades. The scripts say who gives what (script4); this adds what's stored
//! elsewhere: the starters, what each fossil turns into, and the trades with their names.

use serde_json::{json, Value};

use super::maps::Maps;
use super::nds::{blz_decompress, Bytes, NdsRom};
use super::people::DsPeople;
use super::script4::{Handed, Scripts4};
use super::text::decode_msgs;

/// The starters as the code lists them, 32 bits each.
const SINNOH: [u32; 3] = [387, 390, 393];
const JOHTO: [u32; 3] = [152, 155, 158];
const STARTER_LEVEL: u16 = 5;
/// Fossil, Pokémon: how the list begins (Old Amber, Helix Fossil), and how many there are.
const FOSSILS: [u16; 4] = [103, 142, 101, 138];
const N_FOSSILS: usize = 7;
const STATS: [&str; 6] = ["HP", "Atk", "Def", "Spe", "SpA", "SpD"];

pub struct Gifts {
    starters: Vec<u16>,
    fossils: Vec<(u16, u16)>,
    trades: Vec<Value>,
}

impl Gifts {
    pub fn new(rom: &NdsRom, p: &DsPeople) -> Self {
        let platinum = rom.code == "CPUE";
        let first: Vec<u8> = if platinum { SINNOH } else { JOHTO }.iter().flat_map(|v| v.to_le_bytes()).collect();
        let fossil: Vec<u8> = FOSSILS.iter().flat_map(|v| v.to_le_bytes()).collect();
        let (mut starters, mut fossils) = (Vec::new(), Vec::new());
        // in the main program or one of the pieces beside it
        for d in std::iter::once(rom.arm9_ref().to_vec()).chain(overlays(rom)) {
            if let (true, Some(at)) = (starters.is_empty(), memchr::memmem::find(&d, &first)) {
                starters = (0..3).filter_map(|k| d.u32_at(at + k * 4)).map(|v| v as u16).collect();
            }
            if let (true, Some(at)) = (fossils.is_empty(), memchr::memmem::find(&d, &fossil)) {
                fossils = (0..N_FOSSILS).filter_map(|k| Some((d.u16_at(at + k * 4)?, d.u16_at(at + k * 4 + 2)?))).collect();
            }
            if !starters.is_empty() && !fossils.is_empty() {
                break;
            }
        }
        Gifts { starters, fossils, trades: trades(rom, p, platinum).unwrap_or_default() }
    }

    /// What a script hands you: special Pokémon to mark ("kind", "mons", "when"), and the trade
    /// whoever runs it offers.
    pub fn of(&self, maps: &Maps, scripts: &Scripts4, p: &DsPeople, hid: i64, script: i64) -> (Vec<Value>, Option<Value>) {
        let (mut out, mut trade): (Vec<Value>, _) = (Vec::new(), None);
        let mut add = |kind: &str, mons: Vec<Value>, when: Option<&str>| {
            if mons.is_empty() {
                return;
            }
            // Several from the same hand are one marker.
            if let Some(e) = out.iter_mut().find(|e| e["kind"] == kind) {
                let all = e["mons"].as_array_mut().unwrap();
                all.extend(mons.into_iter().filter(|m| !all.contains(m)).collect::<Vec<_>>());
                return;
            }
            let mut e = json!({"kind": kind, "mons": mons});
            if let Some(w) = when {
                e["when"] = json!(w);
            }
            out.push(e);
        };
        let mon = |sp: u16, level: u16| p.trainers.species.get(&(sp as i64)).map(|n| json!({"species": sp, "name": n, "level": level}));
        for h in scripts.hands(&maps.rom, hid as usize, script as u16) {
            match h {
                Handed::Gift { one_of, level, prize } => add(if prize { "prize" } else { "gift" }, one_of.iter().filter_map(|&s| mon(s, level)).collect(), None),
                Handed::Egg(s) => add("egg", mon(s, 1).into_iter().collect(), None),
                Handed::Starter => add("gift", self.starters.iter().filter_map(|&s| mon(s, STARTER_LEVEL)).collect(), Some("Pick one of the three")),
                Handed::Revived(level) => {
                    let all = self.fossils.iter().filter_map(|&(item, s)| {
                        let mut m = mon(s, level)?;
                        m["needs"] = json!(p.items.name(item as i64));
                        Some(m)
                    });
                    add("gift", all.collect(), Some("Bring a fossil"));
                }
                Handed::Lent(n, level) => {
                    let sp = self.trades.get(n as usize).and_then(|t| t["species"].as_u64());
                    add("gift", sp.and_then(|s| mon(s as u16, level)).into_iter().collect(), Some("Lent to you"));
                }
                Handed::Trade(n) => trade = trade.or(self.trades.get(n as usize).cloned()),
            }
        }
        (out, trade)
    }
}

/// The trades: a file each, all numbers of 32 bits. The nicknames come first in their texts, then the owners.
fn trades(rom: &NdsRom, p: &DsPeople, platinum: bool) -> Option<Vec<Value>> {
    let (files, texts, names) = if platinum { ("fielddata/pokemon_trade/fld_trade.narc", "msgdata/pl_msg.narc", 370) } else { ("a/1/1/2", "a/0/2/7", 200) };
    let (files, names) = (rom.narc(files)?, rom.sub(&rom.narc(texts)?, names).and_then(decode_msgs)?);
    let name = |sp: u32| p.trainers.species.get(&(sp as i64)).cloned();
    (0..files.len()).map(|i| {
        let d = rom.sub(&files, i)?;
        let w: Vec<u32> = (0..20).map(|k| d.u32_at(k * 4)).collect::<Option<_>>()?;
        let ivs: serde_json::Map<String, Value> = STATS.iter().enumerate().map(|(k, n)| (n.to_string(), json!(w[1 + k]))).collect();
        Some(json!({"species": w[0], "name": name(w[0])?, "nickname": names.get(i)?, "request": w[19], "requestName": name(w[19])?,
                    "ot": names.get(files.len() + i)?, "otGender": if w[16] == 1 { "female" } else { "male" }, "otId": w[8] & 0xFFFF,
                    "item": w[15], "itemName": if w[15] != 0 { p.items.name(w[15] as i64) } else { String::new() }, "ivs": ivs}))
    }).collect()
}

/// The pieces of the games' code beside the main program, unpacked.
pub fn overlays(rom: &NdsRom) -> impl Iterator<Item = Vec<u8>> + '_ {
    let (at, size) = (rom.data.u32_at(0x50).unwrap_or(0) as usize, rom.data.u32_at(0x54).unwrap_or(0) as usize);
    (0..size / 32).filter_map(move |i| {
        let (file, packed) = (rom.data.u32_at(at + i * 32 + 24)?, rom.data.u32_at(at + i * 32 + 28)?);
        let d = rom.file_id(file as usize);
        Some(if packed >> 24 & 1 != 0 { blz_decompress(d, (packed & 0xFFFFFF) as usize) } else { d.to_vec() })
    })
}
