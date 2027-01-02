//! What Platinum, HeartGold and SoulSilver store in another way than Black and White, for dex.rs:
//! shorter records, sizes and regional numbers in files of their own, egg moves in one long list
//! and scrambled portraits.

use std::collections::HashMap;

use super::dex::{Mon, Move, LAST4};
use super::gifts4::overlays;
use super::nds::{Bytes, Narc, NdsRom};
use super::people::scrambled_picture;

/// Where a game has its archives and, in `text`, which file has which texts.
pub struct Places {
    pub personal: &'static str,
    pub learnsets: &'static str,
    pub evolutions: &'static str,
    pub moves: &'static str,
    pub pictures: &'static str,
    /// Heights in its first file and weights in its second.
    sizes: &'static str,
    /// A number per Pokémon, 0 for the ones that aren't in the region's Pokédex.
    regional: &'static str,
    /// HeartGold and SoulSilver have the egg moves in an archive, Platinum in its code.
    egg_moves: Option<&'static str>,
    pub text: &'static str,
    pub names: usize,
    pub items: usize,
    pub move_names: usize,
    pub move_texts: usize,
    pub abilities: usize,
    pub types: usize,
    /// The entries you read in the Pokédex: HeartGold's and SoulSilver's differ.
    pub texts: usize,
    pub categories: usize,
}

const PLATINUM: Places = Places {
    personal: "poketool/personal/pl_personal.narc", learnsets: "poketool/personal/wotbl.narc", evolutions: "poketool/personal/evo.narc",
    moves: "poketool/waza/pl_waza_tbl.narc", pictures: "poketool/pokegra/pl_pokegra.narc",
    sizes: "application/zukanlist/zkn_data/zukan_data_gira.narc", // with Giratina as you meet it in Platinum's Pokédex
    regional: "poketool/pl_pokezukan.narc", egg_moves: None,
    text: "msgdata/pl_msg.narc", names: 412, items: 392, move_names: 647, move_texts: 646, abilities: 610, types: 624, texts: 706, categories: 711,
};
const HEARTGOLD: Places = Places {
    personal: "a/0/0/2", learnsets: "a/0/3/3", evolutions: "a/0/3/4", moves: "a/0/1/1", pictures: "a/0/0/4",
    sizes: "a/0/7/4", regional: "a/1/3/8", egg_moves: Some("a/2/2/9"),
    text: "a/0/2/7", names: 237, items: 222, move_names: 750, move_texts: 749, abilities: 720, types: 735, texts: 803, categories: 816,
};
const SOULSILVER: Places = Places { texts: 804, ..HEARTGOLD };

/// In the list of egg moves, a number over this is the Pokémon the moves after it belong to.
const EGG_SPECIES: u16 = 20000;
const PICTURES: usize = 6; // files per Pokémon: back and front, hers and his; two palettes

pub struct Dex4 {
    pub places: &'static Places,
    heights: Vec<u32>,
    weights: Vec<u32>,
    pub regional: Vec<u16>,
    pub egg_moves: HashMap<usize, Vec<u16>>,
}

impl Dex4 {
    pub fn new(rom: &NdsRom) -> Option<Self> {
        let places = match rom.code.as_str() {
            "CPUE" => &PLATINUM,
            "IPKE" => &HEARTGOLD,
            "IPGE" => &SOULSILVER,
            _ => return None,
        };
        let (sizes, regional) = (rom.narc(places.sizes)?, rom.narc(places.regional)?);
        let numbers = |k: usize| Some(rom.sub(&sizes, k)?.chunks_exact(4).filter_map(|v| v.u32_at(0)).collect::<Vec<u32>>());
        let eggs = match places.egg_moves {
            Some(path) => rom.sub(&rom.narc(path)?, 0).map(egg_moves),
            None => overlays(rom).find_map(|d| Some(egg_moves(&d[find_eggs(&d)?..]))),
        };
        Some(Dex4 {
            places, heights: numbers(0)?, weights: numbers(1)?,
            regional: rom.sub(&regional, 0)?.chunks_exact(2).filter_map(|v| v.u16_at(0)).collect(),
            egg_moves: eggs.unwrap_or_default(),
        })
    }

    /// Whether the region has Mt. Coronet and the Moss and Ice Rocks.
    pub fn sinnoh(&self) -> bool {
        self.places.egg_moves.is_none()
    }

    pub fn mon(&self, d: &[u8], sp: usize) -> Option<Mon> {
        let d = d.get(..44)?;
        let item = |o: usize, chance: u8| (d.u16_at(o).unwrap_or(0) as usize, chance);
        Some(Mon {
            stats: d[..6].try_into().ok()?, types: [d[6], d[7]], catch_rate: d[8], exp: d[9] as u16, evs: d.u16_at(0x0A)?,
            held: vec![item(0x0C, 50), item(0x0E, 5)], gender: d[0x10], cycles: d[0x11], friendship: d[0x12], growth: d[0x13],
            groups: [d[0x14], d[0x15]], abilities: d[0x16..0x18].to_vec(), machines: d[0x1C..].to_vec(),
            height: self.heights.get(sp).copied().unwrap_or(0), weight: self.weights.get(sp).copied().unwrap_or(0),
        })
    }

    pub fn read_move(d: &[u8]) -> Option<Move> {
        let d = d.get(..11)?;
        let category = *[1, 2, 0].get(d[2] as usize)?; // here physical comes first, and status last
        Some(Move { kind: d[4], category, power: d[3], accuracy: d[5], pp: d[6], priority: d[10] as i8, chance: Some(d[7]).filter(|&c| category != 0 && c != 0) })
    }

    /// Nine bits of move and seven of level.
    pub fn learnset(d: &[u8]) -> Vec<(u16, u16)> {
        d.chunks_exact(2).filter_map(|v| v.u16_at(0)).take_while(|&v| v != 0xFFFF).map(|v| (v & 0x1FF, v >> 9)).collect()
    }

    /// His portrait, or hers where there's only that; the first of its two poses.
    pub fn picture(rom: &NdsRom, pictures: &Narc, sp: usize, shiny: bool) -> Option<(usize, usize, Vec<u8>)> {
        let d = [3, 2].iter().find_map(|k| rom.sub(pictures, sp * PICTURES + k).filter(|d| !d.is_empty()))?;
        scrambled_picture(d, rom.sub(pictures, sp * PICTURES + if shiny { 5 } else { 4 })?, true)
    }
}

/// The list starts with Bulbasaur's moves, and Charmander's follow.
fn find_eggs(d: &[u8]) -> Option<usize> {
    (0..d.len() / 2).map(|k| k * 2).find(|&at| d.u16_at(at) == Some(EGG_SPECIES + 1) && (1..20).any(|k| d.u16_at(at + k * 2) == Some(EGG_SPECIES + 4)))
}

fn egg_moves(d: &[u8]) -> HashMap<usize, Vec<u16>> {
    let mut out: HashMap<usize, Vec<u16>> = HashMap::new();
    let mut sp = 0;
    for v in d.chunks_exact(2).filter_map(|v| v.u16_at(0)).take_while(|&v| v != 0xFFFF && v <= EGG_SPECIES + LAST4 as u16) {
        if v > EGG_SPECIES {
            sp = (v - EGG_SPECIES) as usize;
        } else {
            out.entry(sp).or_default().push(v);
        }
    }
    out
}
