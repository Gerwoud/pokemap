//! The sound engine of Red, Blue and Yellow (pokered's audio/engine_1.asm), playing one song: each
//! frame it reads the channels' commands and writes the sound chip's registers as the game does.
//! Drums are sound effects on the noise channel (channel 8), started by the music's noise
//! channel, as in the game.

use std::collections::HashMap;

use super::apu::Apu;
use super::{Engine, Progress};

/// The notes' frequencies, C to B, in the top octave (audio/notes.asm).
const PITCHES: [u16; 12] = [0xF82C, 0xF89D, 0xF907, 0xF96B, 0xF9CA, 0xFA23, 0xFA77, 0xFAC7, 0xFB12, 0xFB58, 0xFB9B, 0xFBDA];
/// Each audio bank starts with its sound headers, 3 bytes per sound or song (SFX_Headers_1..3).
pub const HEADERS: u16 = 0x4000;

const CHAN3: usize = 2;
const CHAN4: usize = 3;
const CHAN5: usize = 4;
const CHAN7: usize = 6;
const CHAN8: usize = 7;
const HW_BASE: [u16; 4] = [0xFF10, 0xFF15, 0xFF1A, 0xFF1F];
const ENABLE: [u8; 4] = [0x11, 0x22, 0x44, 0x88]; // NR51 bits: left and right
const NR10: u16 = 0xFF10;
const NR30: u16 = 0xFF1A;
const NR50: u16 = 0xFF24;
const NR51: u16 = 0xFF25;
const WAVE_RAM: u16 = 0xFF30;

// wChannelFlags1
const PERFECT_PITCH: u8 = 1 << 0;
const SOUND_CALL: u8 = 1 << 1;
const NOISE_OR_SFX: u8 = 1 << 2;
const VIBRATO_DOWN: u8 = 1 << 3;
const PITCH_SLIDE_ON: u8 = 1 << 4;
const PITCH_SLIDE_DECREASING: u8 = 1 << 5;
const ROTATE_DUTY: u8 = 1 << 6;
// wChannelFlags2
const EXECUTE_MUSIC: u8 = 1 << 0;

const PITCH_SWEEP: u8 = 0x10;
const SFX_NOTE: u8 = 0x20;
const DRUM_NOTE: u8 = 0xB0;
const REST: u8 = 0xC0;
const NOTE_TYPE: u8 = 0xD0;
const OCTAVE: u8 = 0xE0;

#[derive(Default, Clone)]
struct Channel {
    sound: u8, // wChannelSoundIDs: 0 when the channel is silent
    ptr: u16,
    ret: u16,
    flags1: u8,
    flags2: u8,
    duty: u8,
    duty_pattern: u8,
    vib_delay: u8,
    vib_extent: u8,
    vib_rate: u8,
    freq_low: u8,
    vib_reload: u8,
    slide_len: u8,
    slide_steps: u8,
    slide_steps_frac: u8,
    slide_frac: u8,
    slide_hi: u8,
    slide_lo: u8,
    target_hi: u8,
    target_lo: u8,
    loops: u8,
    delay: u8,
    delay_frac: u8,
    speed: u8,
    octave: u8,
    volume: u8,
}

impl Channel {
    fn reset() -> Self {
        Channel { loops: 1, delay: 1, speed: 1, ..Default::default() }
    }
}

pub struct Gb1Music<'a> {
    rom: &'a [u8],
    bank: u8,
    waves: usize,
    ch: [Channel; 8],
    tempo: u16,
    music_wave: u8,
    sfx_wave: u8,
    panning: u8,
    frame: u32,
    first_read: [HashMap<u16, u32>; 4],
    progress: [Progress; 4],
}

fn offset(bank: u8, addr: u16) -> usize {
    if addr < 0x4000 { addr as usize } else { bank as usize * 0x4000 + (addr as usize - 0x4000) }
}

impl<'a> Gb1Music<'a> {
    /// Song `id` of audio bank `bank`; `waves` is the file offset of the wave channel's shapes.
    pub fn new(rom: &'a [u8], bank: u8, waves: usize, id: u8, apu: &mut Apu) -> Self {
        let mut m = Gb1Music {
            rom, bank, waves, ch: std::array::from_fn(|_| Channel::reset()), tempo: 0x100, music_wave: 0, sfx_wave: 0,
            panning: 0xFF, frame: 0, first_read: Default::default(), progress: [Progress::Ended; 4],
        };
        // Audio1_PlaySound .playMusic
        apu.write(NR50, 0);
        apu.write(NR10, 0x08);
        apu.write(NR51, 0);
        apu.write(NR30, 0);
        apu.write(NR30, 0x80);
        apu.write(NR50, 0x77);
        m.start(id);
        m
    }

    fn byte(&self, addr: u16) -> u8 {
        *self.rom.get(offset(self.bank, addr)).unwrap_or(&0xFF)
    }

    fn next(&mut self, c: usize) -> u8 {
        let addr = self.ch[c].ptr;
        self.ch[c].ptr = addr.wrapping_add(1);
        if c < 4 {
            self.first_read[c].entry(addr).or_insert(self.frame);
        }
        self.byte(addr)
    }

    fn reg(c: usize, r: u16) -> u16 {
        HW_BASE[c % 4] + r
    }

    /// .playSoundCommon: point the header's channels at their data.
    fn start(&mut self, id: u8) {
        let mut h = HEADERS.wrapping_add(3 * id as u16);
        let count = (self.byte(h) >> 6) + 1;
        for _ in 0..count {
            let c = (self.byte(h) & 0xF) as usize;
            if c >= 8 {
                break;
            }
            self.ch[c].sound = id;
            if c >= CHAN4 {
                self.ch[c].flags1 |= NOISE_OR_SFX;
            }
            self.ch[c].ptr = u16::from_le_bytes([self.byte(h + 1), self.byte(h + 2)]);
            if c < 4 {
                self.progress[c] = Progress::Playing;
            }
            h += 3;
        }
    }

    /// A drum: sound effect `id` (a noise instrument) on channel 8, unless one is still playing.
    fn play_drum(&mut self, id: u8, apu: &mut Apu) {
        let h = HEADERS.wrapping_add(3 * id as u16);
        let c = (self.byte(h) & 0xF) as usize;
        if c >= 8 || (self.ch[c].sound != 0 && c == CHAN8) {
            return;
        }
        // .playChannel clears the channel but keeps its octave, volume and note fraction
        let old = &self.ch[c];
        self.ch[c] = Channel { octave: old.octave, volume: old.volume, delay_frac: old.delay_frac, ..Channel::reset() };
        if c == CHAN5 {
            apu.write(NR10, 0x08);
        }
        self.ch[c].sound = id;
        if c >= CHAN4 {
            self.ch[c].flags1 |= NOISE_OR_SFX;
        }
        self.ch[c].ptr = u16::from_le_bytes([self.byte(h + 1), self.byte(h + 2)]);
    }

    /// Audio1_ApplyMusicAffects
    fn update(&mut self, c: usize, apu: &mut Apu) {
        if self.ch[c].delay == 1 {
            return self.play_next_note(c, apu);
        }
        self.ch[c].delay = self.ch[c].delay.wrapping_sub(1);
        if c < CHAN5 && self.ch[c + 4].sound != 0 {
            return;
        }
        if self.ch[c].flags1 & ROTATE_DUTY != 0 {
            let p = self.ch[c].duty_pattern.rotate_left(2);
            self.ch[c].duty_pattern = p;
            let r = Self::reg(c, 1);
            apu.write(r, (apu.read(r) & 0x3F) | (p & 0xC0));
        }
        if self.ch[c].flags2 & EXECUTE_MUSIC == 0 && self.ch[c].flags1 & NOISE_OR_SFX != 0 {
            return;
        }
        if self.ch[c].flags1 & PITCH_SLIDE_ON != 0 {
            return self.apply_pitch_slide(c, apu);
        }
        if self.ch[c].vib_delay != 0 {
            self.ch[c].vib_delay -= 1;
            return;
        }
        let extent = self.ch[c].vib_extent;
        if extent == 0 {
            return;
        }
        if self.ch[c].vib_rate & 0xF != 0 {
            self.ch[c].vib_rate -= 1;
            return;
        }
        let r = self.ch[c].vib_rate;
        self.ch[c].vib_rate = r | r.rotate_left(4);
        let e = self.ch[c].freq_low;
        let f = if self.ch[c].flags1 & VIBRATO_DOWN != 0 {
            self.ch[c].flags1 &= !VIBRATO_DOWN;
            e.saturating_sub(extent & 0xF)
        } else {
            self.ch[c].flags1 |= VIBRATO_DOWN;
            e.saturating_add(extent >> 4)
        };
        apu.write(Self::reg(c, 3), f);
    }

    /// Audio1_PlayNextNote: run commands until a note or rest.
    fn play_next_note(&mut self, c: usize, apu: &mut Apu) {
        self.ch[c].vib_delay = self.ch[c].vib_reload;
        self.ch[c].flags1 &= !(PITCH_SLIDE_ON | PITCH_SLIDE_DECREASING);
        for _ in 0..10000 {
            let d = self.next(c);
            match d {
                0xFF => {
                    // sound_ret
                    if self.ch[c].flags1 & SOUND_CALL != 0 {
                        self.ch[c].flags1 &= !SOUND_CALL;
                        self.ch[c].ptr = self.ch[c].ret;
                        continue;
                    }
                    if c < CHAN4 {
                        apu.write(NR51, apu.read(NR51) & !ENABLE[c % 4]);
                    } else {
                        self.ch[c].flags1 &= !NOISE_OR_SFX;
                        self.ch[c].flags2 &= !EXECUTE_MUSIC;
                        if c == CHAN7 {
                            apu.write(NR30, 0);
                            apu.write(NR30, 0x80);
                        }
                    }
                    self.ch[c].sound = 0;
                    if c < 4 && self.progress[c] == Progress::Playing {
                        self.progress[c] = Progress::Ended;
                    }
                    return;
                }
                0xFD => {
                    // sound_call
                    let lo = self.next(c);
                    let hi = self.next(c);
                    self.ch[c].ret = self.ch[c].ptr;
                    self.ch[c].ptr = u16::from_le_bytes([lo, hi]);
                    self.ch[c].flags1 |= SOUND_CALL;
                }
                0xFE => {
                    // sound_loop
                    let count = self.next(c);
                    if count != 0 {
                        if self.ch[c].loops == count {
                            self.ch[c].loops = 1;
                            self.next(c);
                            self.next(c);
                            continue;
                        }
                        self.ch[c].loops += 1;
                    }
                    let lo = self.next(c);
                    let hi = self.next(c);
                    let to = u16::from_le_bytes([lo, hi]);
                    if count == 0 && c < 4 && self.progress[c] == Progress::Playing {
                        if let Some(&start) = self.first_read[c].get(&to) {
                            self.progress[c] = Progress::Looped { start, len: self.frame - start };
                        }
                    }
                    self.ch[c].ptr = to;
                }
                _ if d & 0xF0 == NOTE_TYPE => {
                    self.ch[c].speed = d & 0xF;
                    if c != CHAN4 {
                        let mut v = self.next(c);
                        if c == CHAN3 || c == CHAN7 {
                            if c == CHAN3 { self.music_wave = v & 0xF } else { self.sfx_wave = v & 0xF }
                            v = (v & 0x30) << 1;
                        }
                        self.ch[c].volume = v;
                    }
                }
                0xE8 => self.ch[c].flags1 ^= PERFECT_PITCH,
                0xEA => {
                    let delay = self.next(c);
                    self.ch[c].vib_delay = delay;
                    self.ch[c].vib_reload = delay;
                    let v = self.next(c);
                    let n = v >> 4;
                    self.ch[c].vib_extent = (((n >> 1) + (n & 1)) << 4) | (n >> 1);
                    let rate = v & 0xF;
                    self.ch[c].vib_rate = (rate << 4) | rate;
                }
                0xEB => {
                    // pitch_slide, then the note it slides from
                    self.ch[c].slide_len = self.next(c);
                    let v = self.next(c);
                    let (hi, lo) = Self::frequency(v & 0xF, v >> 4);
                    self.ch[c].target_hi = hi;
                    self.ch[c].target_lo = lo;
                    self.ch[c].flags1 |= PITCH_SLIDE_ON;
                    let d = self.next(c);
                    return self.note_length(c, d, apu);
                }
                0xEC => self.ch[c].duty = self.next(c).rotate_right(2) & 0xC0,
                0xED => {
                    let hi = self.next(c);
                    let lo = self.next(c);
                    if c < CHAN5 {
                        self.tempo = u16::from_be_bytes([hi, lo]);
                        for k in 0..4 {
                            self.ch[k].delay_frac = 0;
                        }
                    }
                }
                0xEE => self.panning = self.next(c),
                0xEF => {
                    // unknownmusic0xef: plays a sound; unused by the music
                    self.next(c);
                }
                0xFC => {
                    let p = self.next(c);
                    self.ch[c].duty_pattern = p;
                    self.ch[c].duty = p & 0xC0;
                    self.ch[c].flags1 |= ROTATE_DUTY;
                }
                0xF0 => {
                    let v = self.next(c);
                    apu.write(NR50, v);
                }
                0xF8 => self.ch[c].flags2 |= EXECUTE_MUSIC,
                _ if d & 0xF0 == OCTAVE => self.ch[c].octave = d & 0xF,
                _ if d & 0xF0 == SFX_NOTE && c >= CHAN4 && self.ch[c].flags2 & EXECUTE_MUSIC == 0 => {
                    return self.sfx_note(c, d, apu);
                }
                PITCH_SWEEP if c >= CHAN5 && self.ch[c].flags2 & EXECUTE_MUSIC == 0 => {
                    let v = self.next(c);
                    apu.write(NR10, v);
                }
                _ => {
                    let mut d = d;
                    if c == CHAN4 && d & 0xF0 <= DRUM_NOTE {
                        let instrument = if d & 0xF0 == DRUM_NOTE { self.next(c) } else { d >> 4 };
                        d &= 0xF;
                        self.play_drum(instrument, apu);
                    }
                    return self.note_length(c, d, apu);
                }
            }
        }
    }

    /// Audio1_sfx_note: square_note or noise_note on a sound effect's channel.
    fn sfx_note(&mut self, c: usize, d: u8, apu: &mut Apu) {
        self.set_delay(c, d);
        let delay = self.ch[c].delay;
        apu.write(Self::reg(c, 1), self.ch[c].duty | delay);
        let env = self.next(c);
        apu.write(Self::reg(c, 2), env);
        let e = self.next(c);
        let hi = if c == CHAN8 { 0 } else { self.next(c) };
        self.duty_and_length(c, apu);
        self.enable_output(c, apu);
        self.wave_and_frequency(c, hi, e, apu);
    }

    /// The note's length in frames, carrying the fraction to the next note.
    fn set_delay(&mut self, c: usize, d: u8) {
        let len = (d & 0xF) as u16 + 1;
        let units = (len * self.ch[c].speed as u16) as u8;
        let tempo = if c < CHAN5 { self.tempo } else { 0x100 };
        let v = (self.ch[c].delay_frac as u16).wrapping_add((units as u16).wrapping_mul(tempo));
        self.ch[c].delay_frac = v as u8;
        self.ch[c].delay = (v >> 8) as u8;
    }

    /// Audio1_note_length and Audio1_note_pitch
    fn note_length(&mut self, c: usize, d: u8, apu: &mut Apu) {
        self.set_delay(c, d);
        if self.ch[c].flags2 & EXECUTE_MUSIC == 0 && self.ch[c].flags1 & NOISE_OR_SFX != 0 {
            return;
        }
        let sfx_over = c < CHAN5 && self.ch[c + 4].sound != 0;
        if d & 0xF0 == REST {
            if sfx_over {
                return;
            }
            if c == CHAN3 || c == CHAN7 {
                apu.write(NR51, apu.read(NR51) & !ENABLE[c % 4]);
            } else {
                apu.write(Self::reg(c, 2), 0x08);
                apu.write(Self::reg(c, 4), 0x80);
            }
            return;
        }
        let (hi, lo) = Self::frequency(d >> 4, self.ch[c].octave);
        if self.ch[c].flags1 & PITCH_SLIDE_ON != 0 {
            self.init_pitch_slide(c, hi, lo);
        }
        if sfx_over {
            return;
        }
        apu.write(Self::reg(c, 2), self.ch[c].volume);
        self.duty_and_length(c, apu);
        self.enable_output(c, apu);
        let mut lo = lo;
        if self.ch[c].flags1 & PERFECT_PITCH != 0 {
            lo = lo.wrapping_add(1); // the game never carries into the high byte
        }
        self.ch[c].freq_low = lo;
        self.wave_and_frequency(c, hi, lo, apu);
    }

    fn enable_output(&mut self, c: usize, apu: &mut Apu) {
        let mask = ENABLE[c % 4];
        let term = apu.read(NR51);
        let v = if c == CHAN8 || (c < CHAN5 && self.ch[c + 4].sound == 0) {
            (term & !mask) | (self.panning & mask)
        } else {
            term | mask
        };
        apu.write(NR51, v);
    }

    fn duty_and_length(&mut self, c: usize, apu: &mut Apu) {
        let mut d = self.ch[c].delay;
        if c != CHAN3 && c != CHAN7 {
            d = (d & 0x3F) | self.ch[c].duty;
        }
        apu.write(Self::reg(c, 1), d);
    }

    fn wave_and_frequency(&mut self, c: usize, hi: u8, lo: u8, apu: &mut Apu) {
        if c == CHAN3 || c == CHAN7 {
            let w = if c == CHAN3 { self.music_wave } else { self.sfx_wave } as usize;
            let p = self.waves + 2 * w;
            let at = |i: usize| *self.rom.get(i).unwrap_or(&0);
            let src = offset(self.bank_of_waves(), u16::from_le_bytes([at(p), at(p + 1)]));
            apu.write(NR30, 0);
            for i in 0..16 {
                apu.write(WAVE_RAM + i as u16, at(src + i));
            }
            apu.write(NR30, 0x80);
        }
        apu.write(Self::reg(c, 3), lo);
        apu.write(Self::reg(c, 4), (hi | 0x80) & 0xC7);
    }

    fn bank_of_waves(&self) -> u8 {
        (self.waves / 0x4000) as u8
    }

    /// Audio1_CalculateFrequency: note `n` in octave `o` as (high, low) register bytes.
    fn frequency(n: u8, o: u8) -> (u8, u8) {
        let mut f = PITCHES.get(n as usize).copied().unwrap_or(0) as i16;
        let shifts = 7u8.wrapping_sub(o).min(16);
        for _ in 0..shifts {
            f >>= 1;
        }
        let [lo, hi] = f.to_le_bytes();
        (hi.wrapping_add(8), lo)
    }

    /// Audio1_InitPitchSlideVars
    fn init_pitch_slide(&mut self, c: usize, d: u8, e: u8) {
        let ch = &mut self.ch[c];
        ch.slide_hi = d;
        ch.slide_lo = e;
        let (len, borrow) = ch.delay.overflowing_sub(ch.slide_len);
        ch.slide_len = if borrow { 1 } else { len };
        let (e1, b1) = e.overflowing_sub(ch.target_lo);
        let a = d.wrapping_sub(b1 as u8);
        let (d1, b2) = a.overflowing_sub(ch.target_hi);
        let (mut d, mut e) = (d1, e1);
        if !b2 {
            ch.flags1 |= PITCH_SLIDE_DECREASING;
        } else {
            // the target is higher: its distance, with the game's borrow from the wrong byte
            let (e2, b) = ch.target_lo.overflowing_sub(ch.slide_lo);
            e = e2;
            d = ch.target_hi.wrapping_sub(ch.slide_hi.wrapping_sub(b as u8));
            ch.flags1 &= !PITCH_SLIDE_DECREASING;
        }
        let mut b = 0u8;
        loop {
            b = b.wrapping_add(1);
            let (v, carry) = e.overflowing_sub(ch.slide_len);
            e = v;
            if !carry {
                continue;
            }
            if d == 0 {
                break;
            }
            d -= 1;
        }
        let a = e.wrapping_add(ch.slide_len);
        ch.slide_steps = b;
        ch.slide_steps_frac = a;
        ch.slide_frac = a;
    }

    /// Audio1_ApplyPitchSlide
    fn apply_pitch_slide(&mut self, c: usize, apu: &mut Apu) {
        let ch = &mut self.ch[c];
        let (d, e);
        let reached;
        if ch.flags1 & PITCH_SLIDE_DECREASING == 0 {
            let de = u16::from_be_bytes([ch.slide_hi, ch.slide_lo]).wrapping_add(ch.slide_steps as u16);
            let (frac, carry) = ch.slide_steps_frac.overflowing_add(ch.slide_frac);
            ch.slide_frac = frac;
            let de = de.wrapping_add(carry as u16);
            [d, e] = de.to_be_bytes();
            reached = ch.target_hi < d || (ch.target_hi == d && ch.target_lo < e);
        } else {
            let (e1, b1) = ch.slide_lo.overflowing_sub(ch.slide_steps);
            let d1 = ch.slide_hi.wrapping_sub(b1 as u8);
            let (frac, b2) = ch.slide_steps_frac.overflowing_add(ch.slide_steps_frac);
            ch.slide_steps_frac = frac;
            let (e2, b3) = e1.overflowing_sub(b2 as u8);
            d = d1.wrapping_sub(b3 as u8);
            e = e2;
            reached = d < ch.target_hi || (d == ch.target_hi && e < ch.target_lo);
        }
        if reached {
            ch.flags1 &= !(PITCH_SLIDE_ON | PITCH_SLIDE_DECREASING);
            return;
        }
        ch.slide_lo = e;
        ch.slide_hi = d;
        apu.write(Self::reg(c, 3), e);
        apu.write(Self::reg(c, 4), d);
    }
}

impl Engine for Gb1Music<'_> {
    fn frame(&mut self, apu: &mut Apu, frame: u32) {
        self.frame = frame;
        for c in 0..8 {
            if self.ch[c].sound != 0 {
                self.update(c, apu);
            }
        }
    }
    fn progress(&self) -> &[Progress] {
        &self.progress
    }
}
