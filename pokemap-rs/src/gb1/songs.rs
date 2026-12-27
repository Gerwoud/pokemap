//! Each map's song and the song itself (api/{rom}/music...), played by the Red, Blue and Yellow
//! sound engine in crate::music.

use serde_json::{json, Map, Value};

use super::maps::Maps;
use super::rom::Gb1Rom;
use crate::api::Reply;
use crate::music::{self, apu::Apu, gb1::Gb1Music};

/// Each map's song from MapSongBanks (the song and the audio bank it's in), as "bank-song".
pub fn map_songs(rom: &Gb1Rom, maps: &Maps) -> Map<String, Value> {
    if !rom.has("MapSongBanks") {
        return Map::new();
    }
    let t = rom.at("MapSongBanks");
    maps.keys().filter_map(|&id| {
        let (song, bank) = (*rom.data.get(t + 2 * id as usize)?, *rom.data.get(t + 2 * id as usize + 1)?);
        Some((id.to_string(), json!(format!("{bank}-{song}"))))
    }).collect()
}

/// A map's song as a looping WAV file; only the songs the maps play.
pub fn song(rom: &Gb1Rom, maps: &Maps, name: &str) -> Reply {
    let name = name.trim_end_matches(".wav");
    let parsed = name.split_once('-').and_then(|(b, s)| Some((b.parse::<u8>().ok()?, s.parse::<u8>().ok()?)));
    let Some((bank, id)) = parsed.filter(|_| map_songs(rom, maps).values().any(|v| v == name)) else {
        return Reply::NotFound("no such song".into());
    };
    // the wave shapes of the sound engine in the song's bank (Red, Blue), else of the first (Yellow)
    let waves = rom.layout.addrs.iter().find(|(k, b, _)| k.ends_with("_WavePointers") && *b == bank)
        .or_else(|| rom.layout.addrs.iter().find(|(k, _, _)| *k == "Audio1_WavePointers"))
        .map(|&(_, b, a)| Gb1Rom::offset(b, a));
    let Some(waves) = waves else { return Reply::NotFound("no music in this game".into()) };
    let mut apu = Apu::default();
    let mut engine = Gb1Music::new(&rom.data, bank, waves, id, &mut apu);
    Reply::Wav(music::wav(&music::render(&mut engine, &mut apu)))
}
