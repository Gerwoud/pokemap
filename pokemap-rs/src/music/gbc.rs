//! The sound engine of Gold, Silver and Crystal (pokecrystal's audio/engine.asm), playing one
//! song on the four music channels: each frame it reads the channels' commands, works out the
//! note, vibrato, pitch slide and drum, and writes the sound chip's registers as the game does
//! (_UpdateSound, UpdateChannels).

use std::collections::HashMap;

use super::apu::Apu;
use super::{Engine, Progress};

const FIRST_MUSIC_CMD: u8 = 0xD0;
const NR10: u16 = 0xFF10;
const NR50: u16 = 0xFF24;
const NR51: u16 = 0xFF25;
const HW_BASE: [u16; 4] = [0xFF10, 0xFF15, 0xFF1A, 0xFF1F];
const TRACKS: [u8; 4] = [0x11, 0x22, 0x44, 0x88]; // StereoTracks: each channel on both sides
const MAX_VOLUME: u8 = 0x77;

// CHANNEL_FLAGS1
const CHANNEL_ON: u8 = 1 << 0;
const SUBROUTINE: u8 = 1 << 1;
const LOOPING: u8 = 1 << 2;
const SFX: u8 = 1 << 3;
const NOISE: u8 = 1 << 4;
// CHANNEL_FLAGS2
const VIBRATO: u8 = 1 << 0;
const PITCH_SLIDE: u8 = 1 << 1;
const DUTY_LOOP: u8 = 1 << 2;
const PITCH_OFFSET: u8 = 1 << 4;
// CHANNEL_FLAGS3
const VIBRATO_DIR: u8 = 1 << 0;
const PITCH_SLIDE_DIR: u8 = 1 << 1;
// CHANNEL_NOTE_FLAGS
const DUTY_OVERRIDE: u8 = 1 << 0;
const FREQ_OVERRIDE: u8 = 1 << 1;
const PITCH_SWEEP: u8 = 1 << 3;
const NOISE_SAMPLING: u8 = 1 << 4;
const REST: u8 = 1 << 5;
const VIBRATO_OVERRIDE: u8 = 1 << 6;

#[derive(Default, Clone)]
struct Channel {
    flags1: u8,
    flags2: u8,
    flags3: u8,
    addr: u16,
    last_addr: u16,
    note_flags: u8,
    condition: u8,
    duty: u8,
    envelope: u8,
    freq: u16,
    pitch: u8,
    octave: u8,
    transposition: u8,
    duration: u8,
    loop_count: u8,
    tempo: u16,
    tracks: u8,
    duty_pattern: u8,
    vib_delay_count: u8,
    vib_delay: u8,
    vib_extent: u8,
    vib_rate: u8,
    slide_target: u16,
    slide_amount: u8,
    slide_fraction: u8,
    field25: u8,
    pitch_offset: u16,
    note_length: u8,
    duration_modifier: u8,
}

/// Where the engine's tables are, as file offsets.
pub struct Tables {
    pub frequencies: usize,
    pub waves: usize,
    pub drumkits: usize,
}

pub struct GbcMusic<'a> {
    rom: &'a [u8],
    bank: u8,
    t: Tables,
    ch: [Channel; 4],
    volume: u8,
    sound_output: u8,
    pitch_sweep: u8,
    noise_set: u8,
    noise_addr: u16,
    noise_delay: u8,
    // this frame's values for the current channel (wCurTrack...)
    cur_duty: u8,
    cur_env: u8,
    cur_freq: u16,
    cur_note_duration: u8,
    frame: u32,
    first_read: [HashMap<u16, u32>; 4],
    progress: [Progress; 4],
}

fn offset(bank: u8, addr: u16) -> usize {
    if addr < 0x4000 { addr as usize } else { bank as usize * 0x4000 + (addr as usize - 0x4000) }
}

impl<'a> GbcMusic<'a> {
    /// The song whose header is at `bank`:`header`.
    pub fn new(rom: &'a [u8], bank: u8, header: u16, t: Tables, apu: &mut Apu) -> Self {
        let mut m = GbcMusic {
            rom, bank, t, ch: Default::default(), volume: MAX_VOLUME, sound_output: 0, pitch_sweep: 0, noise_set: 0,
            noise_addr: 0, noise_delay: 0, cur_duty: 0, cur_env: 0, cur_freq: 0, cur_note_duration: 0, frame: 0,
            first_read: Default::default(), progress: [Progress::Ended; 4],
        };
        // _InitSound: every channel cleared and silent
        apu.write(NR50, 0);
        apu.write(NR51, 0);
        for base in HW_BASE {
            Self::clear(apu, base);
        }
        // _PlayMusic
        let count = (m.byte(header) >> 6) + 1;
        let mut h = header;
        for _ in 0..count {
            let c = (m.byte(h) & 7) as usize;
            if c < 4 {
                m.ch[c] = Channel { tempo: 0x100, note_length: 1, ..Default::default() };
                m.ch[c].addr = u16::from_le_bytes([m.byte(h + 1), m.byte(h + 2)]);
                m.ch[c].tracks = TRACKS[c];
                m.ch[c].flags1 |= CHANNEL_ON;
                m.progress[c] = Progress::Playing;
            }
            h += 3;
        }
        m
    }

    fn byte(&self, addr: u16) -> u8 {
        *self.rom.get(offset(self.bank, addr)).unwrap_or(&0xFF)
    }

    fn at(&self, o: usize) -> u8 {
        *self.rom.get(o).unwrap_or(&0)
    }

    /// GetMusicByte
    fn next(&mut self, c: usize) -> u8 {
        let a = self.ch[c].addr;
        self.ch[c].addr = a.wrapping_add(1);
        self.first_read[c].entry(a).or_insert(self.frame);
        self.byte(a)
    }

    fn next_word(&mut self, c: usize) -> u16 {
        let lo = self.next(c);
        let hi = self.next(c);
        u16::from_le_bytes([lo, hi])
    }

    /// ClearChannel: 00 00 08 00 80 to the channel's five registers.
    fn clear(apu: &mut Apu, base: u16) {
        apu.write(base, 0);
        apu.write(base + 1, 0);
        apu.write(base + 2, 0x08);
        apu.write(base + 3, 0);
        apu.write(base + 4, 0x80);
    }

    /// ParseMusic: commands until a note or the end.
    fn parse(&mut self, c: usize) {
        for _ in 0..10000 {
            let b = self.next(c);
            if b == 0xFF && self.ch[c].flags1 & SUBROUTINE == 0 {
                // the end of the channel
                let ch = &mut self.ch[c];
                ch.flags1 &= !CHANNEL_ON;
                ch.note_flags |= REST;
                if self.progress[c] == Progress::Playing {
                    self.progress[c] = Progress::Ended;
                }
                return;
            }
            if b >= FIRST_MUSIC_CMD {
                self.command(c, b);
                continue;
            }
            let flags = self.ch[c].flags1;
            if flags & SFX != 0 {
                return self.sfx_note(c, b);
            }
            if flags & NOISE != 0 {
                return self.noise_note(c, b);
            }
            self.set_duration(c, b & 0xF);
            let pitch = b >> 4;
            if pitch == 0 {
                self.ch[c].note_flags |= REST;
                return;
            }
            self.ch[c].pitch = pitch;
            let f = self.frequency(c, self.ch[c].octave, pitch);
            self.ch[c].freq = f;
            self.ch[c].note_flags |= NOISE_SAMPLING;
            return self.load_note(c);
        }
    }

    /// ParseSFXOrCry: a note given as raw register values.
    fn sfx_note(&mut self, c: usize, b: u8) {
        self.ch[c].note_flags |= NOISE_SAMPLING;
        self.set_duration(c, b);
        self.ch[c].envelope = self.next(c);
        let lo = self.next(c);
        self.ch[c].freq = (self.ch[c].freq & 0xFF00) | lo as u16;
        if c != 3 {
            let hi = self.next(c);
            self.ch[c].freq = (self.ch[c].freq & 0xFF) | (hi as u16) << 8;
        }
    }

    /// GetNoiseSample: a drum from the drum kit, on the noise channel.
    fn noise_note(&mut self, c: usize, b: u8) {
        if c != 3 {
            return;
        }
        self.set_duration(c, b & 0xF);
        let kit = self.t.drumkits + 2 * self.noise_set as usize;
        let kit = offset(self.engine_bank(), u16::from_le_bytes([self.at(kit), self.at(kit + 1)]));
        let pitch = (b >> 4) as usize;
        if pitch == 0 {
            return;
        }
        self.noise_addr = u16::from_le_bytes([self.at(kit + 2 * pitch), self.at(kit + 2 * pitch + 1)]);
        self.noise_delay = 0;
    }

    fn engine_bank(&self) -> u8 {
        (self.t.drumkits / 0x4000) as u8
    }

    fn command(&mut self, c: usize, b: u8) {
        match b {
            0xD0..=0xD7 => self.ch[c].octave = b & 7,
            0xD8 => {
                self.ch[c].note_length = self.next(c);
                if c != 3 {
                    self.ch[c].envelope = self.next(c);
                }
            }
            0xD9 => self.ch[c].transposition = self.next(c),
            0xDA => {
                let hi = self.next(c);
                let lo = self.next(c);
                self.set_tempo(u16::from_be_bytes([hi, lo]));
            }
            0xDB => self.ch[c].duty = self.next(c).rotate_right(2) & 0xC0,
            0xDC => self.ch[c].envelope = self.next(c),
            0xDD => {
                self.pitch_sweep = self.next(c);
                self.ch[c].note_flags |= PITCH_SWEEP;
            }
            0xDE => {
                let p = self.next(c).rotate_right(2);
                self.ch[c].flags2 |= DUTY_LOOP;
                self.ch[c].duty_pattern = p;
                self.ch[c].duty = p & 0xC0;
            }
            0xDF => self.ch[c].flags1 ^= SFX,
            0xE0 => {
                self.cur_note_duration = self.next(c);
                let v = self.next(c);
                let f = self.frequency(c, v >> 4, v & 0xF);
                self.ch[c].slide_target = f;
                self.ch[c].flags2 |= PITCH_SLIDE;
            }
            0xE1 => {
                let delay = self.next(c);
                let v = self.next(c);
                let ch = &mut self.ch[c];
                ch.flags2 |= VIBRATO;
                ch.flags3 &= !VIBRATO_DIR;
                ch.vib_delay = delay;
                ch.vib_delay_count = delay;
                let n = v >> 4;
                ch.vib_extent = (((n >> 1) + (n & 1)) << 4) | (n >> 1);
                let rate = v & 0xF;
                ch.vib_rate = (rate << 4) | rate;
            }
            0xE2 | 0xE7 | 0xE8 => {
                self.next(c);
            }
            0xE3 => {
                // toggle_noise: the drum kit
                if self.ch[c].flags1 & NOISE != 0 {
                    self.ch[c].flags1 &= !NOISE;
                } else {
                    self.ch[c].flags1 |= NOISE;
                    self.noise_set = self.next(c);
                }
            }
            0xE4 | 0xEF => {
                // stereo panning (as with the stereo option on)
                let v = self.next(c);
                self.ch[c].tracks = TRACKS[c] & v;
            }
            0xE5 => self.volume = self.next(c),
            0xE6 => {
                let hi = self.next(c);
                let lo = self.next(c);
                self.ch[c].flags2 |= PITCH_OFFSET;
                self.ch[c].pitch_offset = u16::from_be_bytes([hi, lo]);
            }
            0xE9 => {
                let d = self.next(c) as i8 as i16 as u16;
                self.set_tempo(self.ch[c].tempo.wrapping_add(d));
            }
            0xEA => {
                // restart_channel: from another channel header in the same bank
                let h = self.next_word(c);
                let ptr = u16::from_le_bytes([self.byte(h + 1), self.byte(h + 2)]);
                let k = (self.byte(h) & 7) as usize;
                if k < 4 {
                    self.ch[k] = Channel { tempo: 0x100, note_length: 1, addr: ptr, tracks: TRACKS[k], flags1: CHANNEL_ON, ..Default::default() };
                }
            }
            0xF0 => {
                // sfx_toggle_noise: the sound effects' drum kit, which the music doesn't use
                if self.ch[c].flags1 & NOISE != 0 {
                    self.ch[c].flags1 &= !NOISE;
                } else {
                    self.ch[c].flags1 |= NOISE;
                    self.next(c);
                }
            }
            0xEB | 0xEE => {
                self.next_word(c);
            }
            0xFA => self.ch[c].condition = self.next(c),
            0xFB => {
                let cond = self.next(c);
                let to = self.next_word(c);
                if cond == self.ch[c].condition {
                    self.ch[c].addr = to;
                }
            }
            0xFC => {
                let to = self.next_word(c);
                self.looped(c, to);
                self.ch[c].addr = to;
            }
            0xFD => {
                // sound_loop: count - 1 more times, or for good when the count is 0
                let count = self.next(c);
                if self.ch[c].flags1 & LOOPING == 0 {
                    if count == 0 {
                        let to = self.next_word(c);
                        self.looped(c, to);
                        self.ch[c].addr = to;
                        return;
                    }
                    self.ch[c].flags1 |= LOOPING;
                    self.ch[c].loop_count = count - 1;
                }
                if self.ch[c].loop_count == 0 {
                    self.ch[c].flags1 &= !LOOPING;
                    self.ch[c].addr = self.ch[c].addr.wrapping_add(2);
                } else {
                    self.ch[c].loop_count -= 1;
                    self.ch[c].addr = self.next_word(c);
                }
            }
            0xFE => {
                let to = self.next_word(c);
                self.ch[c].last_addr = self.ch[c].addr;
                self.ch[c].addr = to;
                self.ch[c].flags1 |= SUBROUTINE;
            }
            0xFF => {
                self.ch[c].flags1 &= !SUBROUTINE;
                self.ch[c].addr = self.ch[c].last_addr;
            }
            _ => {} // ec, ed (sound effect priority), f1-f9: nothing for the music
        }
    }

    /// A jump back to where the channel has been: the song loops from there.
    fn looped(&mut self, c: usize, to: u16) {
        if self.progress[c] == Progress::Playing {
            if let Some(&start) = self.first_read[c].get(&to) {
                self.progress[c] = Progress::Looped { start, len: self.frame - start };
            }
        }
    }

    /// SetGlobalTempo: every music channel.
    fn set_tempo(&mut self, t: u16) {
        for ch in self.ch.iter_mut() {
            ch.tempo = t;
            ch.duration_modifier = 0;
        }
    }

    /// SetNoteDuration
    fn set_duration(&mut self, c: usize, a: u8) {
        let ch = &mut self.ch[c];
        let units = (a as u16 + 1).wrapping_mul(ch.note_length as u16) as u8;
        let v = (ch.duration_modifier as u16).wrapping_add((units as u16).wrapping_mul(ch.tempo));
        ch.duration_modifier = v as u8;
        ch.duration = (v >> 8) as u8;
    }

    /// GetFrequency
    fn frequency(&self, c: usize, octave: u8, pitch: u8) -> u16 {
        let tr = self.ch[c].transposition;
        let mut a = (tr >> 4).wrapping_add(octave);
        let i = (tr & 0xF) as usize + pitch as usize;
        let o = self.t.frequencies + 2 * i;
        let mut f = u16::from_le_bytes([self.at(o), self.at(o + 1)]) as i16;
        while a < 7 {
            f >>= 1;
            a += 1;
        }
        (f as u16) & 0x7FF
    }

    /// LoadNote: start a pitch slide from this note.
    fn load_note(&mut self, c: usize) {
        if self.ch[c].flags2 & PITCH_SLIDE == 0 {
            return;
        }
        let ch = &mut self.ch[c];
        let (d, borrow) = ch.duration.overflowing_sub(self.cur_note_duration);
        self.cur_note_duration = if borrow { 1 } else { d };
        let [flo, fhi] = ch.freq.to_le_bytes();
        let [tlo, thi] = ch.slide_target.to_le_bytes();
        let (e, b1) = flo.overflowing_sub(tlo);
        let (dd, b2) = fhi.wrapping_sub(b1 as u8).overflowing_sub(thi);
        let (mut d, mut e) = (dd, e);
        if b2 {
            ch.flags3 |= PITCH_SLIDE_DIR;
            let (e2, b) = tlo.overflowing_sub(flo);
            e = e2;
            d = thi.wrapping_sub(fhi.wrapping_sub(b as u8));
        } else {
            ch.flags3 &= !PITCH_SLIDE_DIR;
        }
        let div = self.cur_note_duration;
        let mut q = 0u8;
        loop {
            q = q.wrapping_add(1);
            let (v, carry) = e.overflowing_sub(div);
            e = v;
            if !carry {
                continue;
            }
            if d == 0 {
                break;
            }
            d -= 1;
        }
        ch.slide_amount = q;
        ch.slide_fraction = e.wrapping_add(div);
        ch.field25 = 0;
    }

    /// ApplyPitchSlide
    fn apply_pitch_slide(&mut self, c: usize) {
        let ch = &mut self.ch[c];
        if ch.flags2 & PITCH_SLIDE == 0 {
            return;
        }
        let [tlo, thi] = ch.slide_target.to_le_bytes();
        let (d, e);
        let done;
        if ch.flags3 & PITCH_SLIDE_DIR != 0 {
            let de = ch.freq.wrapping_add(ch.slide_amount as u16);
            let (f, carry) = ch.slide_fraction.overflowing_add(ch.field25);
            ch.field25 = f;
            [e, d] = de.wrapping_add(carry as u16).to_le_bytes();
            done = thi < d || (thi == d && tlo < e);
        } else {
            let [flo, fhi] = ch.freq.to_le_bytes();
            let (e1, b1) = flo.overflowing_sub(ch.slide_amount);
            let d1 = fhi.wrapping_sub(b1 as u8);
            let (frac, b2) = ch.slide_fraction.overflowing_add(ch.slide_fraction);
            ch.slide_fraction = frac;
            let (e2, b3) = e1.overflowing_sub(b2 as u8);
            d = d1.wrapping_sub(b3 as u8);
            e = e2;
            done = d < thi || (d == thi && e < tlo);
        }
        if done {
            ch.flags2 &= !PITCH_SLIDE;
            ch.flags3 &= !PITCH_SLIDE_DIR;
            return;
        }
        ch.freq = u16::from_le_bytes([e, d]);
        ch.note_flags |= FREQ_OVERRIDE | DUTY_OVERRIDE;
    }

    /// HandleTrackVibrato: the duty cycle pattern, the pitch offset and vibrato.
    fn vibrato(&mut self, c: usize) {
        let ch = &mut self.ch[c];
        if ch.flags2 & DUTY_LOOP != 0 {
            ch.duty_pattern = ch.duty_pattern.rotate_left(2);
            self.cur_duty = ch.duty_pattern & 0xC0;
            ch.note_flags |= DUTY_OVERRIDE;
        }
        if ch.flags2 & PITCH_OFFSET != 0 {
            self.cur_freq = self.cur_freq.wrapping_add(ch.pitch_offset);
        }
        if ch.flags2 & VIBRATO == 0 {
            return;
        }
        if ch.vib_delay_count != 0 {
            ch.vib_delay_count -= 1;
            return;
        }
        let extent = ch.vib_extent;
        if extent == 0 {
            return;
        }
        if ch.vib_rate & 0xF != 0 {
            ch.vib_rate -= 1;
            return;
        }
        let r = ch.vib_rate;
        ch.vib_rate = r | r.rotate_left(4);
        let e = self.cur_freq as u8;
        let f = if ch.flags3 & VIBRATO_DIR != 0 {
            ch.flags3 &= !VIBRATO_DIR;
            e.saturating_sub(extent & 0xF)
        } else {
            ch.flags3 |= VIBRATO_DIR;
            e.saturating_add(extent >> 4)
        };
        self.cur_freq = (self.cur_freq & 0xFF00) | f as u16;
        ch.note_flags |= VIBRATO_OVERRIDE;
    }

    /// HandleNoise and ReadNoiseSample: the drum's next step.
    fn noise(&mut self, c: usize) {
        if self.ch[c].flags1 & NOISE == 0 {
            return;
        }
        if self.noise_delay != 0 {
            self.noise_delay -= 1;
            return;
        }
        if self.noise_addr == 0 {
            return;
        }
        let bank = self.engine_bank();
        let o = offset(bank, self.noise_addr);
        let b = self.at(o);
        if b == 0xFF {
            return;
        }
        self.noise_delay = (b & 0xF) + 1;
        self.cur_env = self.at(o + 1);
        self.cur_freq = self.at(o + 2) as u16;
        self.noise_addr = self.noise_addr.wrapping_add(3);
        self.ch[c].note_flags |= NOISE_SAMPLING;
    }

    /// UpdateChannels: this frame's register writes for channel `c`.
    fn write(&mut self, c: usize, apu: &mut Apu) {
        let flags = self.ch[c].note_flags;
        let base = HW_BASE[c];
        let [lo, hi] = self.cur_freq.to_le_bytes();
        let duty = |apu: &mut Apu, d: u8| apu.write(base + 1, (apu.read(base + 1) & 0x3F) | d);
        if c == 0 && flags & PITCH_SWEEP != 0 {
            apu.write(NR10, self.pitch_sweep);
        }
        if flags & REST != 0 {
            return Self::clear(apu, base);
        }
        match c {
            0 | 1 => {
                if flags & NOISE_SAMPLING != 0 {
                    apu.write(base + 1, 0x3F | self.cur_duty);
                    apu.write(base + 2, self.cur_env);
                    apu.write(base + 3, lo);
                    apu.write(base + 4, hi | 0x80);
                } else if c == 0 && flags & FREQ_OVERRIDE != 0 {
                    apu.write(base + 3, lo);
                    apu.write(base + 4, hi);
                    if flags & DUTY_OVERRIDE != 0 {
                        duty(apu, self.cur_duty);
                    }
                } else if flags & VIBRATO_OVERRIDE != 0 {
                    duty(apu, self.cur_duty);
                    apu.write(base + 3, lo);
                } else if flags & DUTY_OVERRIDE != 0 {
                    duty(apu, self.cur_duty);
                }
            }
            2 => {
                if flags & NOISE_SAMPLING != 0 {
                    apu.write(base + 1, 0x3F);
                    apu.write(base, 0);
                    let w = self.t.waves + 16 * (self.cur_env & 0xF) as usize;
                    for i in 0..16 {
                        apu.write(0xFF30 + i as u16, self.at(w + i));
                    }
                    apu.write(base + 2, (self.cur_env & 0xF0) << 1);
                    apu.write(base, 0x80);
                    apu.write(base + 3, lo);
                    apu.write(base + 4, hi | 0x80);
                } else if flags & VIBRATO_OVERRIDE != 0 {
                    apu.write(base + 3, lo);
                }
            }
            _ => {
                if flags & NOISE_SAMPLING != 0 {
                    apu.write(base + 1, 0x3F);
                    apu.write(base + 2, self.cur_env);
                    apu.write(base + 3, lo);
                    apu.write(base + 4, 0x80);
                }
            }
        }
    }
}

impl Engine for GbcMusic<'_> {
    /// _UpdateSound
    fn frame(&mut self, apu: &mut Apu, frame: u32) {
        self.frame = frame;
        self.sound_output = 0;
        for c in 0..4 {
            if self.ch[c].flags1 & CHANNEL_ON == 0 {
                continue;
            }
            if self.ch[c].duration < 2 {
                self.ch[c].vib_delay_count = self.ch[c].vib_delay;
                self.ch[c].flags2 &= !PITCH_SLIDE;
                self.parse(c);
            } else {
                self.ch[c].duration -= 1;
            }
            self.apply_pitch_slide(c);
            self.cur_duty = self.ch[c].duty;
            self.cur_env = self.ch[c].envelope;
            self.cur_freq = self.ch[c].freq;
            self.vibrato(c);
            self.noise(c);
            self.write(c, apu);
            self.sound_output |= self.ch[c].tracks;
            self.ch[c].note_flags = 0;
        }
        apu.write(NR50, self.volume);
        apu.write(NR51, self.sound_output);
    }
    fn progress(&self) -> &[Progress] {
        &self.progress
    }
}
