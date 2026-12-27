//! The games' music, played from the ROM: each generation's sound engine (gb1.rs for Red, Blue and
//! Yellow, gbc.rs for Gold, Silver and Crystal) drives an emulated Game Boy sound chip (apu.rs).
//! A song is rendered until it starts over and handed out as a WAV file whose `smpl` chunk says
//! where the loop starts and ends, so the page can play it on and on without a gap.

pub mod apu;
pub mod gb1;
pub mod gba;
pub mod gbc;

use apu::Apu;

/// The Game Boy's frame: the sound engine runs once per frame (59.7 a second).
const FRAME_CYCLES: u64 = 70224;
/// The longest a song may take before it starts over: anything longer is cut.
const MAX_FRAMES: u32 = 60 * 60 * 6;

/// Where a music channel is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Progress {
    Playing,
    /// It jumped back to a place it first reached at frame `start`, `len` frames before.
    Looped { start: u32, len: u32 },
    Ended,
}

pub trait Engine {
    /// One frame of the sound engine.
    fn frame(&mut self, apu: &mut Apu, frame: u32);
    fn progress(&self) -> &[Progress];
    /// Add what the engine makes besides the sound chip (the GBA's sampled sound) to this
    /// frame's samples, which start at output sample `first`.
    fn add(&mut self, _out: &mut [i16], _first: usize) {}
}

pub struct Song {
    /// Stereo 16-bit samples at apu::RATE, left first.
    pub pcm: Vec<i16>,
    /// The loop, in sample frames: (start, end); None for a song that just ends.
    pub looping: Option<(usize, usize)>,
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Play the song until it has started over (or ended), and find its loop.
pub fn render(engine: &mut dyn Engine, apu: &mut Apu) -> Song {
    let mut pcm = Vec::new();
    let mut frame_start = vec![0usize]; // sample frame where each frame starts
    let mut end: Option<u32> = None;
    let mut looping = None;
    let mut frame = 0u32;
    while frame < MAX_FRAMES {
        engine.frame(apu, frame);
        frame += 1;
        let upto = (frame as u64 * FRAME_CYCLES / (apu::CPU_HZ / apu::RATE) as u64) as usize;
        let first = pcm.len() / 2;
        apu.render(upto - first, &mut pcm);
        engine.add(&mut pcm[first * 2..], first);
        frame_start.push(pcm.len() / 2);
        if end.is_none() && !engine.progress().contains(&Progress::Playing) {
            let loops: Vec<(u32, u32)> = engine.progress().iter().filter_map(|p| match *p {
                Progress::Looped { start, len } if len > 0 => Some((start, len)),
                _ => None,
            }).collect();
            if loops.is_empty() {
                end = Some(frame + 60); // a second for the last notes to fade
            } else {
                // the channels usually loop together; when they don't, until they meet again
                let start = loops.iter().map(|l| l.0).max().unwrap();
                let longest = loops.iter().map(|l| l.1).max().unwrap();
                let mut len = loops.iter().fold(1u32, |a, l| a / gcd(a, l.1) * l.1);
                if len > MAX_FRAMES || len > longest * 4 {
                    len = longest;
                }
                end = Some(start + len);
                looping = Some((start, start + len));
            }
        }
        if end.is_some_and(|e| frame >= e) {
            break;
        }
    }
    let looping = looping.filter(|&(_, e)| (e as usize) < frame_start.len()).map(|(s, e)| (frame_start[s as usize], frame_start[e as usize]));
    if let Some((_, e)) = looping {
        pcm.truncate(e * 2);
    }
    Song { pcm, looping }
}

/// The song as a WAV file: 16-bit stereo PCM, with a `smpl` chunk holding the loop.
pub fn wav(song: &Song) -> Vec<u8> {
    let data_len = song.pcm.len() * 2;
    let smpl_len = if song.looping.is_some() { 36 + 24 } else { 0 };
    let mut out = Vec::with_capacity(44 + 8 + smpl_len + data_len);
    let u32le = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    out.extend_from_slice(b"RIFF");
    u32le(&mut out, (4 + 24 + if smpl_len > 0 { 8 + smpl_len } else { 0 } + 8 + data_len) as u32);
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    u32le(&mut out, 16);
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    u32le(&mut out, apu::RATE);
    u32le(&mut out, apu::RATE * 4);
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    if let Some((start, end)) = song.looping {
        out.extend_from_slice(b"smpl");
        u32le(&mut out, smpl_len as u32);
        for v in [0, 0, 1_000_000_000 / apu::RATE, 60, 0, 0, 0, 1, 0] {
            u32le(&mut out, v); // manufacturer, product, sample period (ns), MIDI note, ..., one loop
        }
        for v in [0, 0, start as u32, end as u32 - 1, 0, 0] {
            u32le(&mut out, v); // id, type (forward), first and last sample frame of the loop
        }
    }
    out.extend_from_slice(b"data");
    u32le(&mut out, data_len as u32);
    for s in &song.pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}
