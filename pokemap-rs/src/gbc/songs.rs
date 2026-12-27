//! Each map's song and the song itself (api/{rom}/music...), played by the Gold, Silver and
//! Crystal sound engine in crate::music.

use serde_json::{json, Map, Value};

use super::maps::Maps;
use super::rom::GbcRom;
use crate::api::Reply;
use crate::music::{self, apu::Apu, gbc::{GbcMusic, Tables}};

/// GetMapMusic's special values (constants/music_constants.asm): Mahogany Town's mart plays the
/// Rocket Hideout's song until the Rockets are gone, then Cherrygrove City's; a map with the
/// RADIO_TOWER_MUSIC bit plays the Rocket overture while they hold the tower, then the song in the
/// other bits. The map shows the music after the Rockets.
const MUSIC_MAHOGANY_MART: u8 = 100;
const MUSIC_CHERRYGROVE_CITY: u8 = 0x26;
const RADIO_TOWER_MUSIC: u8 = 0x80;

fn map_song(music: u8) -> u8 {
    if music == MUSIC_MAHOGANY_MART {
        MUSIC_CHERRYGROVE_CITY
    } else {
        music & !RADIO_TOWER_MUSIC
    }
}

/// Each map's song number (0, no music, left out).
pub fn map_songs(rom: &GbcRom, maps: &Maps) -> Map<String, Value> {
    if !rom.has("Music") {
        return Map::new();
    }
    maps.order.iter().filter_map(|k| {
        let s = map_song(maps[k.as_str()].music);
        (s != 0).then(|| (k.clone(), json!(s.to_string())))
    }).collect()
}

/// A map's song as a looping WAV file; only the songs the maps play.
pub fn song(rom: &GbcRom, maps: &Maps, name: &str) -> Reply {
    let name = name.trim_end_matches(".wav");
    let Some(id) = name.parse::<u8>().ok().filter(|_| map_songs(rom, maps).values().any(|v| v == name)) else {
        return Reply::NotFound("no such song".into());
    };
    let h = rom.at("Music") + 3 * id as usize;
    let (bank, header) = (rom.data[h], rom.u16(h + 1));
    let t = Tables { frequencies: rom.at("FrequencyTable"), waves: rom.at("WaveSamples"), drumkits: rom.at("Drumkits") };
    let mut apu = Apu::default();
    let mut engine = GbcMusic::new(&rom.data, bank, header, t, &mut apu);
    Reply::Wav(music::wav(&music::render(&mut engine, &mut apu)))
}
