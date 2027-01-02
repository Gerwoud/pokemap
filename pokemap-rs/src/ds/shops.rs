//! What the shops of the DS games sell, and from how many badges.
//!
//! A clerk's script says which shop it is: the one every town has, whose shelves fill up with your
//! badges, or one of a town's own. The stock itself is a few tables in the code. They're found by
//! their shape (how long each list is, how the badges are laid out), which stays the same in every
//! edition and when a randomizer has changed what's for sale.

use serde_json::{json, Value};

use super::gen5::files;
use super::maps::Maps;
use super::nds::{blz_decompress, Bytes, NdsRom};
use super::people::DsItems;

/// Which shop a script opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stock {
    Common,
    Own(u16), // by its number among the towns' own
}

pub struct Shops {
    common: Vec<(u16, u8)>, // item, the badges you need before it's sold
    own: Vec<Vec<u16>>,
}

const LIST_END: u16 = 0xFFFF;
/// Platinum, HeartGold and SoulSilver: from which step each item of the common shop is sold...
const STEPS: [u16; 19] = [1, 3, 4, 1, 2, 4, 5, 6, 3, 1, 1, 2, 2, 2, 4, 2, 2, 3, 4];
/// ...and the badges that take you to steps 1 to 6.
const STEP_BADGES: [u8; 6] = [0, 1, 3, 5, 7, 8];
/// How many items each of the towns' own shops has.
const PLATINUM_SIZES: [usize; 20] = [2, 3, 3, 4, 4, 4, 4, 4, 11, 12, 8, 6, 7, 6, 4, 4, 4, 2, 8, 5];
const HGSS_SIZES: [usize; 30] = [2, 3, 3, 11, 12, 8, 6, 12, 4, 3, 3, 5, 3, 7, 4, 3, 3, 2, 11, 12, 12, 3, 8, 6, 3, 3, 3, 6, 3, 8];

/// Black and White count the items of every shop in one table: the common one's at each step, then
/// the towns' own.
const SIZES5: [u8; 26] = [2, 11, 14, 17, 18, 19, 7, 8, 9, 11, 7, 11, 4, 3, 11, 8, 8, 9, 8, 8, 4, 9, 16, 2, 16, 6];
const STEPS5: usize = 6;
/// Black 2 and White 2's step for 0 to 8 badges.
const STEPS_2: [u8; 9] = [0, 1, 1, 2, 2, 3, 3, 4, 5];
/// Where the code that looks a shop up names the tables, counted back from the one above.
const BADGES_BEFORE: usize = 12;
const LISTS_BEFORE: usize = 8;

impl Shops {
    /// Platinum, HeartGold and SoulSilver.
    pub fn gen4(rom: &NdsRom, platinum: bool) -> Option<Self> {
        let (a9, ram) = (rom.arm9_ref(), rom.data.u32_at(0x28)? as usize);
        let at = (0..a9.len()).step_by(2).find(|&at| STEPS.iter().enumerate().all(|(k, &s)| a9.u16_at(at + k * 4 + 2) == Some(s)))?;
        let common = STEPS.iter().enumerate().map(|(k, &s)| Some((a9.u16_at(at + k * 4)?, STEP_BADGES[s as usize - 1]))).collect::<Option<_>>()?;
        let sizes: &[usize] = if platinum { &PLATINUM_SIZES } else { &HGSS_SIZES };
        let list = |at: usize, k: usize| -> Option<Vec<u16>> {
            let first = (a9.u32_at(at + k * 4)? as usize).checked_sub(ram)?;
            let items = (0..sizes[k]).map(|j| a9.u16_at(first + j * 2).filter(|&v| v != LIST_END)).collect::<Option<_>>()?;
            (a9.u16_at(first + sizes[k] * 2)? == LIST_END).then_some(items)
        };
        let own = (0..a9.len()).step_by(4).find_map(|at| (0..sizes.len()).map(|k| list(at, k)).collect::<Option<_>>())?;
        Some(Shops { common, own })
    }

    /// Black and White: the tables are in one of the pieces of code the games load when needed.
    /// Black 2 and White 2 have a file for each instead, in the same order.
    pub fn gen5(rom: &NdsRom) -> Option<Self> {
        let at = files(&rom.code)?.shops;
        if !at.is_empty() {
            let shops = rom.narc(at)?;
            let list = |k: usize| rom.sub(&shops, k).map(|d| d.chunks_exact(2).filter_map(|i| i.u16_at(0)).collect::<Vec<_>>());
            return Self::of_lists(&STEPS_2, shops.len(), list);
        }
        let (table, size) = (rom.data.u32_at(0x50)? as usize, rom.data.u32_at(0x54)? as usize);
        (0..size / 32).find_map(|i| {
            let row = |k: usize| rom.data.u32_at(table + i * 32 + k).map(|v| v as usize);
            let (ram, file, packed) = (row(4)?, row(24)?, row(28)?);
            let raw = rom.file_id(file);
            let d = if packed >> 24 & 1 != 0 { blz_decompress(raw, packed & 0xFFFFFF) } else { raw.to_vec() };
            Self::in_code5(&d, ram)
        })
    }

    fn in_code5(d: &[u8], ram: usize) -> Option<Self> {
        let sizes = memchr::memmem::find(d, &SIZES5)?;
        let named = memchr::memmem::find(d, &((ram + sizes) as u32).to_le_bytes())?;
        let table = |before: usize| (d.u32_at(named.checked_sub(before)?)? as usize).checked_sub(ram);
        let (badges, lists) = (table(BADGES_BEFORE)?, table(LISTS_BEFORE)?);
        let list = |k: usize| -> Option<Vec<u16>> {
            let at = (d.u32_at(lists + k * 4)? as usize).checked_sub(ram)?;
            (0..SIZES5[k] as usize).map(|j| d.u16_at(at + j * 2)).collect()
        };
        Self::of_lists(d.get(badges..badges + 9)?, SIZES5.len(), list)
    }

    /// From the list of each shop: the common one's at each step, then the towns' own. `steps` has the
    /// common shop's step for 0 to 8 badges.
    fn of_lists(steps: &[u8], count: usize, list: impl Fn(usize) -> Option<Vec<u16>>) -> Option<Self> {
        let mut common: Vec<(u16, u8)> = Vec::new();
        for (n, &step) in steps.iter().enumerate() {
            for item in list((step as usize).min(STEPS5 - 1))? {
                if !common.iter().any(|c| c.0 == item) {
                    common.push((item, n as u8));
                }
            }
        }
        // in the order the full shop has them
        let full = list(STEPS5 - 1)?;
        common.sort_by_key(|c| full.iter().position(|&i| i == c.0).unwrap_or(full.len()));
        Some(Shops { common, own: (STEPS5..count).map(list).collect::<Option<_>>()? })
    }

    /// What a shop sells, for the page. None for one that isn't in the tables.
    pub fn stock(&self, maps: &Maps, items: &DsItems, which: Stock) -> Option<Vec<Value>> {
        let all = match which {
            Stock::Common => self.common.clone(),
            Stock::Own(n) => self.own.get(n as usize)?.iter().map(|&i| (i, 0)).collect(),
        };
        let sold: Vec<Value> = all.into_iter().filter_map(|(item, badges)| {
            let id = item as i64;
            let mut one = json!({"id": id, "name": items.items.get(&id)?.0, "price": items.price(maps, id)?});
            if badges > 0 {
                one["badges"] = json!(badges);
            }
            Some(one)
        }).collect();
        (!sold.is_empty()).then_some(sold)
    }
}
