//! Each map's song and the song itself (api/{rom}/music...), played by the FireRed, LeafGreen and
//! Emerald sound engine in crate::music::gba.

use serde_json::{json, Map, Value};

use super::rom::{Rom, ROM_BASE};
use crate::api::Reply;
use crate::music::{self, apu::Apu, gba::GbaMusic};

/// A song header: its track count (none for the dummy song), a zero, then a pointer to its
/// instruments and one to each track.
fn header_ok(rom: &Rom, p: usize) -> bool {
    if p + 8 > rom.size() {
        return false;
    }
    let n = rom.data[p] as usize;
    n <= 16 && rom.data[p + 1] == 0 && p + 8 + 4 * n <= rom.size() && rom.is_ptr(rom.u32(p + 4)) && (0..n).all(|i| rom.is_ptr(rom.u32(p + 8 + 4 * i)))
}

/// gSongTable: a song header pointer and two music-player numbers for every song, found as the
/// longest run of such entries.
pub fn find_song_table(rom: &Rom) -> Option<usize> {
    let words = rom.size() / 4;
    let entry_ok = |w: usize| -> bool {
        let v = rom.word(w);
        if !rom.is_ptr(v) || w + 1 >= words {
            return false;
        }
        let players = rom.word(w + 1);
        (players & 0xFFFF) < 16 && (players >> 16) < 16 && header_ok(rom, (v - ROM_BASE) as usize)
    };
    let mut best: Option<(usize, usize)> = None;
    for parity in 0..2 {
        let (mut start, mut run) = (0usize, 0usize);
        let mut w = parity;
        while w + 1 < words {
            if entry_ok(w) {
                if run == 0 {
                    start = w;
                }
                run += 1;
                if best.is_none_or(|b| run > b.1) {
                    best = Some((start, run));
                }
            } else {
                run = 0;
            }
            w += 2;
        }
    }
    best.filter(|b| b.1 >= 100).map(|b| b.0 * 4)
}

/// The header of song `id`, when it's a song with tracks.
fn song_header(rom: &Rom, table: usize, id: usize) -> Option<usize> {
    let h = rom.ptr(table + 8 * id)?;
    (header_ok(rom, h) && rom.data[h] > 0).then_some(h)
}

/// Each map's song (the map header's music), as its number in the song table.
pub fn map_songs(rom: &Rom, table: Option<usize>) -> Map<String, Value> {
    let Some(table) = table else { return Map::new() };
    rom.maps_in_order().filter_map(|m| {
        let id = rom.u16(m.header_offset + 16) as usize;
        song_header(rom, table, id)?;
        Some((m.key(), json!(id.to_string())))
    }).collect()
}

/// A map's song as a looping WAV file; only the songs the maps play.
pub fn song(rom: &Rom, table: Option<usize>, name: &str) -> Reply {
    let name = name.trim_end_matches(".wav");
    let header = table.and_then(|t| {
        let id = name.parse::<usize>().ok().filter(|_| map_songs(rom, table).values().any(|v| v == name))?;
        song_header(rom, t, id)
    });
    let Some(header) = header else { return Reply::NotFound("no such song".into()) };
    let mut apu = Apu::default();
    let mut engine = GbaMusic::new(&rom.data, header, &mut apu);
    Reply::Wav(music::wav(&music::render(&mut engine, &mut apu)))
}
