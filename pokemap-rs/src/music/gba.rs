//! The sound engine of FireRed, LeafGreen and Emerald (Nintendo's "m4a", as pokeemerald's
//! src/m4a.c and src/m4a_1.s rebuild it), playing one song: each frame the sequencer reads the
//! tracks' commands (MPlayMain), the Game Boy channels get their registers (CgbSound, on apu.rs),
//! and the sampled instruments are mixed at 13379 Hz with the game's reverb (SoundMainRAM).

use std::collections::HashMap;

use super::apu::{self, Apu};
use super::{Engine, Progress};

const ROM_BASE: u32 = 0x0800_0000;

// m4aSoundInit: 13379 Hz, 5 sampled channels, master volume 12
const SAMPLES_PER_FRAME: usize = 224; // gPcmSamplesPerVBlankTable at 13379 Hz
const DMA_PERIOD: usize = 7; // frames in the PCM ring buffer (PCM_DMA_BUF_SIZE / 224)
const DIV_FREQ: u32 = 627; // (16777216 / 13379 + 1) >> 1
const MAX_CHANS: usize = 5;
const MASTER_VOLUME: u32 = 12;
/// The sampled sound at full scale, as 16-bit output; the Game Boy channels are set beside it.
const DMA_GAIN: f32 = 32767.0 / 128.0;
/// One Game Boy channel at full volume against the sampled sound's full scale (the GBA mixes a
/// PSG channel to 0..240 and a FIFO sample to ±512 at the volumes m4a sets).
pub const PSG_GAIN: f32 = 0.234;

const SCALE: [u8; 180] = {
    let mut t = [0u8; 180];
    let mut i = 0;
    while i < 180 {
        t[i] = (((14 - i / 12) as u8) << 4) | (i % 12) as u8;
        i += 1;
    }
    t
};
const FREQ: [u32; 12] = [2147483648, 2275179671, 2410468894, 2553802834, 2705659852, 2866546760, 3037000500, 3217589947,
    3408917802, 3611622603, 3826380858, 4053909305];
const CGB_SCALE: [u8; 132] = {
    let mut t = [0u8; 132];
    let mut i = 0;
    while i < 132 {
        t[i] = (((i / 12) as u8) << 4) | (i % 12) as u8;
        i += 1;
    }
    t
};
const CGB_FREQ: [i32; 12] = [-2004, -1891, -1785, -1685, -1591, -1501, -1417, -1337, -1262, -1192, -1125, -1062];
const NOISE: [u8; 60] = [0xD7, 0xD6, 0xD5, 0xD4, 0xC7, 0xC6, 0xC5, 0xC4, 0xB7, 0xB6, 0xB5, 0xB4, 0xA7, 0xA6, 0xA5, 0xA4,
    0x97, 0x96, 0x95, 0x94, 0x87, 0x86, 0x85, 0x84, 0x77, 0x76, 0x75, 0x74, 0x67, 0x66, 0x65, 0x64, 0x57, 0x56, 0x55, 0x54,
    0x47, 0x46, 0x45, 0x44, 0x37, 0x36, 0x35, 0x34, 0x27, 0x26, 0x25, 0x24, 0x17, 0x16, 0x15, 0x14, 0x07, 0x06, 0x05, 0x04,
    0x03, 0x02, 0x01, 0x00];
const CGB3_VOL: [u8; 16] = [0x00, 0x00, 0x60, 0x60, 0x60, 0x60, 0x40, 0x40, 0x40, 0x40, 0x80, 0x80, 0x80, 0x80, 0x20, 0x20];
const CLOCK: [u8; 49] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 28, 30, 32,
    36, 40, 42, 44, 48, 52, 54, 56, 60, 64, 66, 68, 72, 76, 78, 80, 84, 88, 90, 92, 96];

// ToneData types
const TYPE_CGB: u8 = 0x07;
const TYPE_FIX: u8 = 0x08;
const TYPE_CMP: u8 = 0x20;
const TYPE_SPL: u8 = 0x40;
const TYPE_RHY: u8 = 0x80;
// channel status flags
const SF_START: u8 = 0x80;
const SF_STOP: u8 = 0x40;
const SF_LOOP: u8 = 0x10;
const SF_IEC: u8 = 0x04;
const SF_ENV: u8 = 0x03;
const SF_ON: u8 = SF_START | SF_STOP | SF_IEC | SF_ENV;
const ENV_ATTACK: u8 = 3;
const ENV_DECAY: u8 = 2;
const ENV_SUSTAIN: u8 = 1;
const ENV_RELEASE: u8 = 0;
// CGB channel "modify"
const MO_PIT: u8 = 2;
const MO_VOL: u8 = 1;
// track flags
const FLG_VOLSET: u8 = 0x01;
const FLG_VOLCHG: u8 = 0x03;
const FLG_PITSET: u8 = 0x04;
const FLG_PITCHG: u8 = 0x0C;
const FLG_START: u8 = 0x40;
const FLG_EXIST: u8 = 0x80;

#[derive(Clone, Copy, Default)]
struct Tone {
    kind: u8,
    key: u8,
    length: u8,
    pan_sweep: u8,
    wav: u32,
    adsr: [u8; 4], // attack, decay, sustain, release; a key split's table pointer
}

#[derive(Clone, Default)]
struct Track {
    flags: u8,
    wait: u8,
    pattern_level: u8,
    rep_n: u8,
    gate: u8,
    key: u8,
    velocity: u8,
    running: u8,
    key_m: i8,
    pit_m: u8,
    key_shift: i8,
    tune: i8,
    bend: i8,
    bend_range: u8,
    vol_mr: u8,
    vol_ml: u8,
    vol: u8,
    vol_x: u8,
    pan: i8,
    mod_m: i8,
    modulation: u8,
    mod_t: u8,
    lfo_speed: u8,
    lfo_speed_c: u8,
    lfo_delay: u8,
    lfo_delay_c: u8,
    priority: u8,
    echo_vol: u8,
    echo_len: u8,
    tone: Tone,
    timer: u16,
    start_offset: u32,
    cmd: usize,
    stack: [usize; 3],
}

#[derive(Clone, Copy, Default)]
struct Chan {
    flags: u8,
    kind: u8,
    right: u8,
    left: u8,
    adsr: [u8; 4],
    key: u8,
    env: u8,
    echo_vol: u8,
    echo_len: u8,
    gate: u8,
    midi_key: u8,
    velocity: u8,
    priority: u8,
    rhythm_pan: i8,
    track: Option<usize>,
    seq: u64,
    // sampled channels
    count: i64,
    pos: usize,
    fw: u32,
    freq: u32,
    wav: u32,
    // Game Boy channels
    env_goal: u8,
    env_counter: u8,
    sustain_goal: u8,
    n4: u8,
    pan: u8,
    pan_mask: u8,
    modify: u8,
    length: u8,
    sweep: u8,
    current_wave: u32,
}

pub struct GbaMusic<'a> {
    rom: &'a [u8],
    tracks: Vec<Track>,
    chans: [Chan; MAX_CHANS],
    cgb: [Chan; 4],
    priority: u8,
    tone_table: u32,
    tempo_i: u32,
    tempo_c: u32,
    reverb: u32,
    mem: [u8; 16],
    c15: u8,
    seq: u64,
    ring: Vec<[i8; 2]>, // the PCM buffer: right, left
    frame: u32,
    frame_mix: Vec<[i32; 2]>, // this frame's 224 samples
    last: [i32; 2],           // the sample before them
    first_read: Vec<HashMap<usize, u32>>,
    progress: Vec<Progress>,
}

fn umul_hi(a: u32, b: u32) -> u32 {
    ((a as u64 * b as u64) >> 32) as u32
}

impl<'a> GbaMusic<'a> {
    /// The song whose header is at file offset `header`.
    pub fn new(rom: &'a [u8], header: usize, apu: &mut Apu) -> Self {
        let at = |o: usize| *rom.get(o).unwrap_or(&0);
        let word = |o: usize| u32::from_le_bytes([at(o), at(o + 1), at(o + 2), at(o + 3)]);
        let count = (at(header) as usize).min(16);
        let reverb = at(header + 3);
        let mut tracks = vec![Track::default(); count];
        for (i, t) in tracks.iter_mut().enumerate() {
            t.flags = FLG_EXIST | FLG_START;
            t.cmd = word(header + 8 + 4 * i).wrapping_sub(ROM_BASE) as usize;
        }
        let mut cgb = [Chan::default(); 4];
        for (i, c) in cgb.iter_mut().enumerate() {
            c.kind = i as u8 + 1;
            c.pan_mask = [0x11, 0x22, 0x44, 0x88][i];
            c.current_wave = u32::MAX;
        }
        // MPlayExtender: the Game Boy channels silent, full master volume
        apu.gain = PSG_GAIN;
        for (a, v) in [(0xFF12, 8), (0xFF17, 8), (0xFF21, 8), (0xFF14, 0x80), (0xFF19, 0x80), (0xFF23, 0x80), (0xFF1A, 0), (0xFF24, 0x77)] {
            apu.write(a, v);
        }
        GbaMusic {
            rom, priority: at(header + 2), tone_table: word(header + 4), tempo_i: 150, tempo_c: 0,
            reverb: if reverb & 0x80 != 0 { (reverb & 0x7F) as u32 } else { 0 }, mem: [0; 16], c15: 0, seq: 0,
            ring: vec![[0; 2]; SAMPLES_PER_FRAME * DMA_PERIOD], frame: 0, frame_mix: vec![[0; 2]; SAMPLES_PER_FRAME], last: [0; 2],
            first_read: vec![HashMap::new(); count], progress: vec![Progress::Playing; count], tracks,
            chans: [Chan::default(); MAX_CHANS], cgb,
        }
    }

    fn at(&self, o: usize) -> u8 {
        *self.rom.get(o).unwrap_or(&0)
    }

    fn word(&self, o: usize) -> u32 {
        u32::from_le_bytes([self.at(o), self.at(o + 1), self.at(o + 2), self.at(o + 3)])
    }

    fn off(p: u32) -> usize {
        p.wrapping_sub(ROM_BASE) as usize
    }

    fn tone(&self, p: u32) -> Tone {
        let o = Self::off(p);
        Tone { kind: self.at(o), key: self.at(o + 1), length: self.at(o + 2), pan_sweep: self.at(o + 3), wav: self.word(o + 4),
               adsr: [self.at(o + 8), self.at(o + 9), self.at(o + 10), self.at(o + 11)] }
    }

    fn next(&mut self, t: usize) -> u8 {
        let p = self.tracks[t].cmd;
        self.tracks[t].cmd = p + 1;
        self.first_read[t].entry(p).or_insert(self.frame);
        self.at(p)
    }

    fn jump(&mut self, t: usize, loop_back: bool) {
        let p = self.tracks[t].cmd;
        let to = Self::off(self.word(p));
        if loop_back && self.progress[t] == Progress::Playing {
            if let Some(&start) = self.first_read[t].get(&to) {
                self.progress[t] = Progress::Looped { start, len: self.frame - start };
            }
        }
        self.tracks[t].cmd = to;
    }

    // ---------- the sequencer (MPlayMain) ----------

    fn mplay_main(&mut self, apu: &mut Apu) {
        self.tempo_c += self.tempo_i;
        while self.tempo_c >= 150 {
            let mut any = false;
            for t in 0..self.tracks.len() {
                if self.tracks[t].flags & FLG_EXIST == 0 {
                    continue;
                }
                any = true;
                self.gate_tick(t);
                if self.tracks[t].flags & FLG_START != 0 {
                    let tr = &mut self.tracks[t];
                    *tr = Track { cmd: tr.cmd, stack: tr.stack, flags: FLG_EXIST, bend_range: 2, vol_x: 64, lfo_speed: 22,
                                  tone: Tone { kind: 1, ..Default::default() }, ..Default::default() };
                }
                let mut alive = true;
                for _ in 0..1000 {
                    if self.tracks[t].wait != 0 {
                        break;
                    }
                    self.command(t, apu);
                    if self.tracks[t].flags == 0 {
                        alive = false;
                        break;
                    }
                }
                if alive && self.tracks[t].wait > 0 {
                    self.tracks[t].wait -= 1;
                    self.lfo(t);
                }
            }
            if !any {
                break;
            }
            self.tempo_c -= 150;
        }
        for t in 0..self.tracks.len() {
            let f = self.tracks[t].flags;
            if f & FLG_EXIST == 0 || f & (FLG_VOLCHG | FLG_PITCHG) == 0 {
                continue;
            }
            self.vol_pit_set(t);
            let f = self.tracks[t].flags;
            for (cgb, i) in self.chans_of(t) {
                let on = self.chan(cgb, i).flags & SF_ON != 0;
                if !on {
                    self.chan_mut(cgb, i).track = None;
                    continue;
                }
                if f & FLG_VOLCHG != 0 {
                    self.chn_vol_set(cgb, i, t);
                    if cgb {
                        self.cgb[i].modify |= MO_VOL;
                    }
                }
                if f & FLG_PITCHG != 0 {
                    let key = (self.chan(cgb, i).key as i32 + self.tracks[t].key_m as i32).max(0) as u8;
                    let pit = self.tracks[t].pit_m;
                    if cgb {
                        self.cgb[i].freq = cgb_freq(self.cgb[i].kind & TYPE_CGB, key, pit);
                        self.cgb[i].modify |= MO_PIT;
                    } else {
                        self.chans[i].freq = self.key_to_freq(self.chans[i].wav, key, pit);
                    }
                }
            }
            self.tracks[t].flags &= 0xF0;
        }
    }

    fn chan(&self, cgb: bool, i: usize) -> &Chan {
        if cgb { &self.cgb[i] } else { &self.chans[i] }
    }

    fn chan_mut(&mut self, cgb: bool, i: usize) -> &mut Chan {
        if cgb { &mut self.cgb[i] } else { &mut self.chans[i] }
    }

    /// The track's channels, the newest first (its chain).
    fn chans_of(&self, t: usize) -> Vec<(bool, usize)> {
        let mut v: Vec<(u64, bool, usize)> = self.chans.iter().enumerate().filter(|(_, c)| c.track == Some(t)).map(|(i, c)| (c.seq, false, i))
            .chain(self.cgb.iter().enumerate().filter(|(_, c)| c.track == Some(t)).map(|(i, c)| (c.seq, true, i))).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|(_, c, i)| (c, i)).collect()
    }

    /// Each tick a note's gate time runs down; at 0 the note is let go.
    fn gate_tick(&mut self, t: usize) {
        for (cgb, i) in self.chans_of(t) {
            let c = self.chan_mut(cgb, i);
            if c.flags & SF_ON == 0 {
                c.track = None;
            } else if c.gate != 0 {
                c.gate -= 1;
                if c.gate == 0 {
                    c.flags |= SF_STOP;
                }
            }
        }
    }

    fn lfo(&mut self, t: usize) {
        let tr = &mut self.tracks[t];
        if tr.lfo_speed == 0 || tr.modulation == 0 {
            return;
        }
        if tr.lfo_delay_c != 0 {
            tr.lfo_delay_c -= 1;
            return;
        }
        tr.lfo_speed_c = tr.lfo_speed_c.wrapping_add(tr.lfo_speed);
        let c = tr.lfo_speed_c;
        let r = if c.wrapping_sub(0x40) < 0x80 { 128 - c as i32 } else { c as i8 as i32 };
        let m = ((tr.modulation as i32 * r) >> 6) as i8;
        if m != tr.mod_m {
            tr.mod_m = m;
            tr.flags |= if tr.mod_t == 0 { FLG_PITCHG } else { FLG_VOLCHG };
        }
    }

    fn clear_mod_m(&mut self, t: usize) {
        let tr = &mut self.tracks[t];
        tr.mod_m = 0;
        tr.lfo_speed_c = 0;
        tr.flags |= if tr.mod_t == 0 { FLG_PITCHG } else { FLG_VOLCHG };
    }

    /// One command, wait or note of a track.
    fn command(&mut self, t: usize, apu: &mut Apu) {
        let p = self.tracks[t].cmd;
        let b = self.at(p);
        let c = if b >= 0x80 {
            self.next(t);
            if b >= 0xBD {
                self.tracks[t].running = b;
            }
            b
        } else {
            self.tracks[t].running
        };
        if c < 0x80 {
            self.fine(t); // no command to repeat: the data is broken
        } else if c >= 0xCF {
            self.note(t, (c - 0xCF) as usize);
        } else if c > 0xB0 {
            self.ply(t, c, apu);
        } else {
            self.tracks[t].wait = CLOCK[(c - 0x80) as usize];
        }
    }

    fn arg(&mut self, t: usize) -> u8 {
        self.next(t)
    }

    fn ply(&mut self, t: usize, c: u8, apu: &mut Apu) {
        match c {
            0xB2 => self.jump(t, true), // GOTO
            0xB3 => {
                // PATT: call a pattern
                let level = self.tracks[t].pattern_level as usize;
                if level < 3 {
                    self.tracks[t].stack[level] = self.tracks[t].cmd + 4;
                    self.tracks[t].pattern_level += 1;
                    self.jump(t, false);
                } else {
                    self.fine(t);
                }
            }
            0xB4 => {
                // PEND
                let tr = &mut self.tracks[t];
                if tr.pattern_level > 0 {
                    tr.pattern_level -= 1;
                    tr.cmd = tr.stack[tr.pattern_level as usize];
                }
            }
            0xB5 => {
                // REPT: count, then where
                let n = self.at(self.tracks[t].cmd);
                if n == 0 {
                    self.tracks[t].cmd += 1;
                    self.jump(t, true);
                } else {
                    self.tracks[t].rep_n += 1;
                    self.next(t);
                    if self.tracks[t].rep_n < n {
                        self.jump(t, false);
                    } else {
                        self.tracks[t].rep_n = 0;
                        self.tracks[t].cmd += 4;
                    }
                }
            }
            0xB9 => self.memacc(t),
            0xBA => self.tracks[t].priority = self.arg(t),
            0xBB => {
                let v = self.arg(t) as u32 * 2;
                self.tempo_i = v; // tempoD * tempoU (0x100) >> 8
            }
            0xBC => {
                self.tracks[t].key_shift = self.arg(t) as i8;
                self.tracks[t].flags |= FLG_PITCHG;
            }
            0xBD => {
                let v = self.arg(t) as u32;
                self.tracks[t].tone = self.tone(self.tone_table.wrapping_add(v * 12));
            }
            0xBE => {
                self.tracks[t].vol = self.arg(t);
                self.tracks[t].flags |= FLG_VOLCHG;
            }
            0xBF => {
                self.tracks[t].pan = self.arg(t).wrapping_sub(0x40) as i8;
                self.tracks[t].flags |= FLG_VOLCHG;
            }
            0xC0 => {
                self.tracks[t].bend = self.arg(t).wrapping_sub(0x40) as i8;
                self.tracks[t].flags |= FLG_PITCHG;
            }
            0xC1 => {
                self.tracks[t].bend_range = self.arg(t);
                self.tracks[t].flags |= FLG_PITCHG;
            }
            0xC2 => {
                self.tracks[t].lfo_speed = self.arg(t);
                if self.tracks[t].lfo_speed == 0 {
                    self.clear_mod_m(t);
                }
            }
            0xC3 => self.tracks[t].lfo_delay = self.arg(t),
            0xC4 => {
                self.tracks[t].modulation = self.arg(t);
                if self.tracks[t].modulation == 0 {
                    self.clear_mod_m(t);
                }
            }
            0xC5 => {
                let v = self.arg(t);
                if self.tracks[t].mod_t != v {
                    self.tracks[t].mod_t = v;
                    self.tracks[t].flags |= FLG_VOLCHG | FLG_PITCHG;
                }
            }
            0xC8 => {
                self.tracks[t].tune = self.arg(t).wrapping_sub(0x40) as i8;
                self.tracks[t].flags |= FLG_PITCHG;
            }
            0xCC => {
                // PORT: a sound register, set directly
                let r = self.arg(t);
                let v = self.arg(t);
                if let Some(a) = gb_register(r) {
                    apu.write(a, v);
                }
            }
            0xCD => self.xcmd(t),
            0xCE => self.end_tie(t),
            _ => self.fine(t), // FINE, and the commands this engine leaves as FINE
        }
    }

    /// FINE: the track ends, its notes let go.
    fn fine(&mut self, t: usize) {
        for (cgb, i) in self.chans_of(t) {
            let c = self.chan_mut(cgb, i);
            if c.flags & SF_ON != 0 {
                c.flags |= SF_STOP;
            }
            c.track = None;
        }
        self.tracks[t].flags = 0;
        if self.progress[t] == Progress::Playing {
            self.progress[t] = Progress::Ended;
        }
    }

    fn memacc(&mut self, t: usize) {
        let op = self.arg(t);
        let a = self.arg(t) as usize & 15;
        let data = self.arg(t);
        let m = self.mem[data as usize & 15];
        let x = self.mem[a];
        let cond = match op {
            0 => { self.mem[a] = data; return; }
            1 => { self.mem[a] = x.wrapping_add(data); return; }
            2 => { self.mem[a] = x.wrapping_sub(data); return; }
            3 => { self.mem[a] = m; return; }
            4 => { self.mem[a] = x.wrapping_add(m); return; }
            5 => { self.mem[a] = x.wrapping_sub(m); return; }
            6 => x == data, 7 => x != data, 8 => x > data, 9 => x >= data, 10 => x <= data, 11 => x < data,
            12 => x == m, 13 => x != m, 14 => x > m, 15 => x >= m, 16 => x <= m, 17 => x < m,
            _ => return,
        };
        if cond { self.jump(t, false) } else { self.tracks[t].cmd += 4 }
    }

    fn xcmd(&mut self, t: usize) {
        let n = self.arg(t);
        if !matches!(n, 1 | 2 | 4..=13) {
            return self.fine(t);
        }
        let p = self.tracks[t].cmd;
        let rom = self.rom;
        let tr = &mut self.tracks[t];
        let b = |k: usize| *rom.get(p + k).unwrap_or(&0);
        match n {
            1 => { tr.tone.wav = u32::from_le_bytes([b(0), b(1), b(2), b(3)]); tr.cmd += 4; }
            2 => { tr.tone.kind = b(0); tr.cmd += 1; }
            4..=7 => { tr.tone.adsr[n as usize - 4] = b(0); tr.cmd += 1; }
            8 => { tr.echo_vol = b(0); tr.cmd += 1; }
            9 => { tr.echo_len = b(0); tr.cmd += 1; }
            10 => { tr.tone.length = b(0); tr.cmd += 1; }
            11 => { tr.tone.pan_sweep = b(0); tr.cmd += 1; }
            12 => {
                let len = u16::from_le_bytes([b(0), b(1)]);
                if tr.timer < len {
                    tr.timer += 1;
                    tr.cmd -= 2; // back to the XCMD command itself, to wait another tick
                    tr.wait = 1;
                } else {
                    tr.timer = 0;
                    tr.cmd += 2;
                }
            }
            13 => { tr.start_offset = u32::from_le_bytes([b(0), b(1), b(2), b(3)]); tr.cmd += 4; }
            _ => {}
        }
    }

    /// EOT: let go of the note held with TIE (of this key, or the track's last).
    fn end_tie(&mut self, t: usize) {
        let p = self.tracks[t].cmd;
        let key = if self.at(p) < 0x80 {
            self.tracks[t].key = self.at(p);
            self.tracks[t].cmd += 1;
            self.tracks[t].key
        } else {
            self.tracks[t].key
        };
        for (cgb, i) in self.chans_of(t) {
            let c = self.chan_mut(cgb, i);
            if c.flags & (SF_START | SF_ENV) != 0 && c.flags & SF_STOP == 0 && c.midi_key == key {
                c.flags |= SF_STOP;
                return;
            }
        }
    }

    /// TrkVolPitSet
    fn vol_pit_set(&mut self, t: usize) {
        let tr = &mut self.tracks[t];
        if tr.flags & FLG_VOLSET != 0 {
            let mut x = (tr.vol as u32 * tr.vol_x as u32) >> 5;
            if tr.mod_t == 1 {
                x = (x * (tr.mod_m as i32 + 128) as u32) >> 7;
            }
            let mut y = 2 * tr.pan as i32;
            if tr.mod_t == 2 {
                y += tr.mod_m as i32;
            }
            let y = y.clamp(-128, 127);
            tr.vol_mr = (((y + 128) as u32 * x) >> 8) as u8;
            tr.vol_ml = (((127 - y) as u32 * x) >> 8) as u8;
        }
        if tr.flags & FLG_PITSET != 0 {
            let bend = tr.bend as i32 * tr.bend_range as i32;
            let mut x = (tr.tune as i32 + bend) * 4 + ((tr.key_shift as i32) << 8);
            if tr.mod_t == 0 {
                x += 16 * tr.mod_m as i32;
            }
            tr.key_m = (x >> 8) as i8;
            tr.pit_m = x as u8;
        }
        tr.flags &= !(FLG_PITSET | FLG_VOLSET);
    }

    /// ChnVolSetAsm: a channel's left and right volume from the note and the track.
    fn chn_vol_set(&mut self, cgb: bool, i: usize, t: usize) {
        let (mr, ml) = (self.tracks[t].vol_mr as i32, self.tracks[t].vol_ml as i32);
        let c = self.chan_mut(cgb, i);
        let (v, p) = (c.velocity as i32, c.rhythm_pan as i32);
        c.right = (((128 + p) * v * mr) >> 14).min(255) as u8;
        c.left = (((127 - p) * v * ml) >> 14).min(255) as u8;
    }

    /// MidiKeyToFreq: a sample's playback rate for a key and fine tune.
    fn key_to_freq(&self, wav: u32, key: u8, fine: u8) -> u32 {
        let (key, fine) = if key > 178 { (178usize, 255u32) } else { (key as usize, fine as u32) };
        let f = |k: usize| FREQ[(SCALE[k] & 0xF) as usize] >> (SCALE[k] >> 4);
        let (v1, v2) = (f(key), f(key + 1));
        umul_hi(self.word(Self::off(wav) + 4), v1.wrapping_add(umul_hi(v2.wrapping_sub(v1), fine << 24)))
    }

    /// ply_note: start a note on a free (or the least important) channel.
    fn note(&mut self, t: usize, idx: usize) {
        let mut gate = CLOCK[idx];
        let mut p = self.tracks[t].cmd;
        if self.at(p) < 0x80 {
            self.tracks[t].key = self.at(p);
            p += 1;
            if self.at(p) < 0x80 {
                self.tracks[t].velocity = self.at(p);
                p += 1;
                if self.at(p) < 0x80 {
                    gate = gate.wrapping_add(self.at(p));
                    p += 1;
                }
            }
            for q in self.tracks[t].cmd..p {
                self.first_read[t].entry(q).or_insert(self.frame);
            }
            self.tracks[t].cmd = p;
        }
        self.tracks[t].gate = gate;
        let mut tone = self.tracks[t].tone;
        let mut key = self.tracks[t].key;
        let mut rhythm_pan = 0i8;
        if tone.kind & (TYPE_RHY | TYPE_SPL) != 0 {
            let k = self.tracks[t].key as usize;
            let n = if tone.kind & TYPE_SPL != 0 { self.at(Self::off(u32::from_le_bytes(tone.adsr)) + k) as u32 } else { k as u32 };
            let sub = self.tone(tone.wav.wrapping_add(n * 12));
            if sub.kind & (TYPE_SPL | TYPE_RHY) != 0 {
                return;
            }
            if tone.kind & TYPE_RHY != 0 {
                if sub.pan_sweep & 0x80 != 0 {
                    rhythm_pan = (sub.pan_sweep.wrapping_sub(0xC0) as i8).wrapping_mul(2);
                }
                key = sub.key;
            }
            tone = sub;
        }
        let prio = (self.priority as u32 + self.tracks[t].priority as u32).min(255) as u8;
        let cgb_type = tone.kind & TYPE_CGB;
        let (cgb, i) = if cgb_type != 0 {
            let i = cgb_type as usize - 1;
            if i >= 4 {
                return;
            }
            let c = &self.cgb[i];
            if c.flags & SF_ON != 0 && c.flags & SF_STOP == 0 {
                if c.priority > prio {
                    return;
                }
                if c.priority == prio && c.track.is_none_or(|ct| ct < t) {
                    return;
                }
            }
            (true, i)
        } else {
            match self.pick_channel(prio, t) {
                Some(i) => (false, i),
                None => return,
            }
        };
        self.seq += 1;
        let seq = self.seq;
        self.tracks[t].lfo_delay_c = self.tracks[t].lfo_delay;
        if self.tracks[t].lfo_delay != 0 {
            self.clear_mod_m(t);
        }
        self.vol_pit_set(t);
        let tr = self.tracks[t].clone();
        {
            let c = self.chan_mut(cgb, i);
            c.track = Some(t);
            c.seq = seq;
            c.gate = tr.gate;
            c.midi_key = tr.key;
            c.velocity = tr.velocity;
            c.priority = prio;
            c.key = key;
            c.rhythm_pan = rhythm_pan;
            c.kind = tone.kind;
            c.wav = tone.wav;
            c.adsr = tone.adsr;
            c.echo_vol = tr.echo_vol;
            c.echo_len = tr.echo_len;
        }
        self.chn_vol_set(cgb, i, t);
        let k = (key as i32 + tr.key_m as i32).max(0) as u8;
        if cgb {
            let c = &mut self.cgb[i];
            c.length = tone.length;
            c.sweep = if tone.pan_sweep & 0x80 != 0 || tone.pan_sweep & 0x70 == 0 { 8 } else { tone.pan_sweep };
            c.freq = cgb_freq(cgb_type, k, tr.pit_m);
            c.flags = SF_START;
        } else {
            let freq = self.key_to_freq(tone.wav, k, tr.pit_m);
            let c = &mut self.chans[i];
            c.count = tr.start_offset as i64;
            c.freq = freq;
            c.flags = SF_START;
        }
        self.tracks[t].flags &= 0xF0;
    }

    /// The channel a new sampled note gets: a free one, else the least important one letting go,
    /// else the least important playing one below its priority (later tracks give way first).
    fn pick_channel(&self, prio: u8, t: usize) -> Option<usize> {
        // an unowned channel (its track ended) counts as the first track, as its null pointer does
        let (mut best_prio, mut best_track) = (prio, t as i64);
        let mut stopping = false;
        let mut pick = None;
        for (i, c) in self.chans.iter().enumerate() {
            if c.flags & SF_ON == 0 {
                return Some(i);
            }
            let ct = c.track.map_or(-1, |x| x as i64);
            if c.flags & SF_STOP != 0 {
                if !stopping {
                    stopping = true;
                    best_prio = c.priority;
                    best_track = ct;
                    pick = Some(i);
                    continue;
                }
            } else if stopping {
                continue;
            }
            if c.priority < best_prio {
                best_prio = c.priority;
                best_track = ct;
                pick = Some(i);
            } else if c.priority == best_prio {
                if ct > best_track {
                    best_track = ct;
                    pick = Some(i);
                } else if ct == best_track {
                    pick = Some(i);
                }
            }
        }
        pick
    }

    // ---------- the Game Boy channels (CgbSound) ----------

    fn cgb_sound(&mut self, apu: &mut Apu) {
        self.c15 = if self.c15 != 0 { self.c15 - 1 } else { 14 };
        for ch in 1..=4usize {
            let i = ch - 1;
            if self.cgb[i].flags & SF_ON == 0 {
                continue;
            }
            let base = [0xFF10u16, 0xFF15, 0xFF1A, 0xFF1F][i];
            let (r0, r1, r2, r3, r4) = (base, base + 1, base + 2, base + 3, base + 4);
            let mut prev_c15 = self.c15 as i32;
            let mut step = apu.read(r2);
            #[derive(PartialEq)]
            enum Go { Repeat, StepDone, Done, Decay, Sustain, Echo, Off, End }
            let mut go;
            let rom = self.rom;
            let c = &mut self.cgb[i];
            if c.flags & SF_START != 0 {
                if c.flags & SF_STOP == 0 {
                    c.flags = ENV_ATTACK;
                    c.modify = MO_PIT | MO_VOL;
                    mod_vol(c);
                    let attack = c.adsr[0];
                    match ch {
                        1 | 2 => {
                            if ch == 1 {
                                apu.write(r0, c.sweep);
                            }
                            apu.write(r1, ((c.wav << 6) as u8).wrapping_add(c.length));
                            step = attack.wrapping_add(8);
                            c.n4 = if c.length != 0 { 0x40 } else { 0 };
                        }
                        3 => {
                            if c.wav != c.current_wave {
                                apu.write(r0, 0x40);
                                let w = c.wav.wrapping_sub(ROM_BASE) as usize;
                                for k in 0..16 {
                                    apu.write(0xFF30 + k as u16, *rom.get(w + k).unwrap_or(&0));
                                }
                                c.current_wave = c.wav;
                            }
                            apu.write(r0, 0);
                            apu.write(r1, c.length);
                            c.n4 = if c.length != 0 { 0xC0 } else { 0x80 };
                        }
                        _ => {
                            apu.write(r1, c.length);
                            apu.write(r3, (c.wav << 3) as u8);
                            step = attack.wrapping_add(8);
                            c.n4 = if c.length != 0 { 0x40 } else { 0 };
                        }
                    }
                    c.env_counter = attack;
                    if attack != 0 {
                        c.env = 0;
                        go = Go::StepDone;
                    } else {
                        go = Go::Decay;
                    }
                } else {
                    go = Go::Off;
                }
            } else if c.flags & SF_IEC != 0 {
                c.echo_len = c.echo_len.wrapping_sub(1);
                go = if (c.echo_len as i8) <= 0 { Go::Off } else { Go::Done };
            } else if c.flags & SF_STOP != 0 && c.flags & SF_ENV != 0 {
                c.flags &= !SF_ENV;
                c.env_counter = c.adsr[3];
                if c.adsr[3] != 0 {
                    c.modify |= MO_VOL;
                    if ch != 3 {
                        step = c.adsr[3];
                    }
                    go = Go::StepDone;
                } else {
                    go = Go::Echo;
                }
            } else {
                go = Go::Repeat;
            }
            loop {
                match go {
                    Go::Repeat => {
                        go = Go::StepDone;
                        if c.env_counter == 0 {
                            if ch == 3 {
                                c.modify |= MO_VOL;
                            }
                            mod_vol(c);
                            match c.flags & SF_ENV {
                                ENV_RELEASE => {
                                    c.env = c.env.wrapping_sub(1);
                                    if (c.env as i8) <= 0 {
                                        go = Go::Echo;
                                    } else {
                                        c.env_counter = c.adsr[3];
                                    }
                                }
                                ENV_SUSTAIN => {
                                    c.env = c.sustain_goal;
                                    c.env_counter = 7;
                                }
                                ENV_DECAY => {
                                    c.env = c.env.wrapping_sub(1);
                                    if (c.env as i8) <= (c.sustain_goal as i8) {
                                        go = Go::Sustain;
                                    } else {
                                        c.env_counter = c.adsr[1];
                                    }
                                }
                                _ => {
                                    c.env = c.env.wrapping_add(1);
                                    if c.env >= c.env_goal {
                                        go = Go::Decay;
                                    } else {
                                        c.env_counter = c.adsr[0];
                                    }
                                }
                            }
                        }
                    }
                    Go::StepDone => {
                        // every 15 frames the envelope steps twice, to keep up with the hardware's 1/64 s
                        c.env_counter = c.env_counter.wrapping_sub(1);
                        if prev_c15 == 0 {
                            prev_c15 -= 1;
                            go = Go::Repeat;
                        } else {
                            go = Go::Done;
                        }
                    }
                    Go::Decay => {
                        c.flags = c.flags.wrapping_sub(1);
                        c.env_counter = c.adsr[1];
                        if c.env_counter != 0 {
                            c.modify |= MO_VOL;
                            c.env = c.env_goal;
                            if ch != 3 {
                                step = c.adsr[1];
                            }
                            go = Go::StepDone;
                        } else {
                            go = Go::Sustain;
                        }
                    }
                    Go::Sustain => {
                        if c.adsr[2] == 0 {
                            c.flags &= !SF_ENV;
                            go = Go::Echo;
                        } else {
                            c.flags = c.flags.wrapping_sub(1);
                            c.modify |= MO_VOL;
                            if ch != 3 {
                                step = 8;
                            }
                            c.env = c.sustain_goal;
                            c.env_counter = 7;
                            go = Go::StepDone;
                        }
                    }
                    Go::Echo => {
                        c.env = ((c.env_goal as u32 * c.echo_vol as u32 + 0xFF) >> 8) as u8;
                        if c.env != 0 {
                            c.flags |= SF_IEC;
                            c.modify |= MO_VOL;
                            if ch != 3 {
                                step = 8;
                            }
                            go = Go::Done;
                        } else {
                            go = Go::Off;
                        }
                    }
                    Go::Off => {
                        osc_off(apu, ch);
                        c.flags = 0;
                        go = Go::End;
                    }
                    Go::Done => {
                        if c.modify & MO_PIT != 0 {
                            if ch < 4 && c.kind & TYPE_FIX != 0 {
                                c.freq = (c.freq + 1) & 0x7FE; // the 65536 Hz PWM rate m4a sets
                            }
                            if ch != 4 {
                                apu.write(r3, c.freq as u8);
                            } else {
                                apu.write(r3, (apu.read(r3) & 0x08) | c.freq as u8);
                            }
                            c.n4 = (c.n4 & 0xC0).wrapping_add((c.freq >> 8) as u8);
                            apu.write(r4, c.n4);
                        }
                        if c.modify & MO_VOL != 0 {
                            let nr51 = apu.read(0xFF25);
                            apu.write(0xFF25, (nr51 & !c.pan_mask) | c.pan);
                            if ch == 3 {
                                apu.write(r2, CGB3_VOL[(c.env & 15) as usize]);
                                if c.n4 & 0x80 != 0 {
                                    apu.write(r0, 0x80);
                                    apu.write(r4, c.n4);
                                    c.n4 &= 0x7F;
                                }
                            } else {
                                apu.write(r2, (step & 0xF).wrapping_add(c.env << 4));
                                apu.write(r4, c.n4 | 0x80);
                            }
                        }
                        go = Go::End;
                    }
                    Go::End => {
                        c.modify = 0;
                        break;
                    }
                }
            }
        }
    }

    // ---------- the sampled channels (SoundMainRAM) ----------

    fn sound_main(&mut self) {
        let seg = (self.frame as usize % DMA_PERIOD) * SAMPLES_PER_FRAME;
        let next = ((self.frame as usize + 1) % DMA_PERIOD) * SAMPLES_PER_FRAME;
        for k in 0..SAMPLES_PER_FRAME {
            let v = if self.reverb != 0 {
                let (a, b) = (self.ring[seg + k], self.ring[next + k]);
                let mut r = ((a[0] as i32 + a[1] as i32 + b[0] as i32 + b[1] as i32) * self.reverb as i32) >> 9;
                if r & 0x80 != 0 {
                    r += 1;
                }
                r as i8 as i32
            } else {
                0
            };
            self.frame_mix[k] = [v, v];
        }
        for i in 0..MAX_CHANS {
            self.mix_channel(i);
        }
        for k in 0..SAMPLES_PER_FRAME {
            let [r, l] = self.frame_mix[k];
            let (r, l) = (r.clamp(-128, 127), l.clamp(-128, 127));
            self.frame_mix[k] = [r, l];
            self.ring[seg + k] = [r as i8, l as i8];
        }
    }

    fn mix_channel(&mut self, i: usize) {
        let rom = self.rom;
        let c = &mut self.chans[i];
        let mut flags = c.flags;
        if flags & SF_ON == 0 {
            return;
        }
        let w = c.wav.wrapping_sub(ROM_BASE) as usize;
        let word = |o: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| *rom.get(o + k).unwrap_or(&0)));
        let size = word(w + 12) as i64;
        let mut env = c.env as u32;
        if flags & SF_START != 0 {
            if flags & SF_STOP != 0 || c.kind & TYPE_CMP != 0 {
                c.flags = 0; // a compressed sample: not in these games' music
                return;
            }
            flags = ENV_ATTACK;
            c.pos = c.count.max(0) as usize;
            c.fw = 0;
            if *rom.get(w + 3).unwrap_or(&0) & 0xC0 != 0 {
                flags |= SF_LOOP;
            }
            env = c.adsr[0] as u32;
            if env >= 0xFF {
                env = 0xFF;
                flags -= 1;
            }
        } else if flags & SF_IEC != 0 {
            c.echo_len = c.echo_len.wrapping_sub(1);
            if c.echo_len.wrapping_add(1) <= 1 {
                c.flags = 0;
                return;
            }
        } else if flags & SF_STOP != 0 {
            env = (env * c.adsr[3] as u32) >> 8;
            if env <= c.echo_vol as u32 {
                env = c.echo_vol as u32;
                if env == 0 {
                    c.flags = 0;
                    return;
                }
                flags |= SF_IEC;
            }
        } else if flags & SF_ENV == ENV_DECAY {
            env = (env * c.adsr[1] as u32) >> 8;
            if env <= c.adsr[2] as u32 {
                env = c.adsr[2] as u32;
                if env == 0 {
                    env = c.echo_vol as u32;
                    if env == 0 {
                        c.flags = 0;
                        return;
                    }
                    flags |= SF_IEC;
                } else {
                    flags -= 1;
                }
            }
        } else if flags & SF_ENV == ENV_ATTACK {
            env += c.adsr[0] as u32;
            if env >= 0xFF {
                env = 0xFF;
                flags -= 1;
            }
        }
        c.env = env as u8;
        c.flags = flags;
        let e = (env * (MASTER_VOLUME + 1)) >> 4;
        let (er, el) = ((c.right as i32 * e as i32) >> 8, (c.left as i32 * e as i32) >> 8);
        let looping = flags & SF_LOOP != 0;
        let loop_start = word(w + 8) as i64;
        let data = w + 16;
        let sample = |p: i64| *rom.get(data + p.max(0) as usize).unwrap_or(&0) as i8 as i32;
        let mut p = c.pos as i64;
        let mut stopped = false;
        if c.kind & TYPE_FIX != 0 {
            // a fixed-rate sample: one sample per output sample
            for k in 0..SAMPLES_PER_FRAME {
                if p >= size {
                    if looping && size > loop_start {
                        p = loop_start + (p - size) % (size - loop_start);
                    } else {
                        stopped = true;
                        break;
                    }
                }
                let v = sample(p);
                self.frame_mix[k][0] += (v * er) >> 8;
                self.frame_mix[k][1] += (v * el) >> 8;
                p += 1;
            }
        } else {
            let step = c.freq.wrapping_mul(DIV_FREQ);
            let mut fw = c.fw;
            let (mut s0, mut d) = (sample(p), sample(p + 1) - sample(p));
            for k in 0..SAMPLES_PER_FRAME {
                let v = s0 + ((fw as i32).wrapping_mul(d) >> 23);
                self.frame_mix[k][0] += (v * er) >> 8;
                self.frame_mix[k][1] += (v * el) >> 8;
                fw = fw.wrapping_add(step);
                let adv = fw >> 23;
                if adv != 0 {
                    fw &= 0x7F_FFFF;
                    p += adv as i64;
                    if p >= size {
                        if looping && size > loop_start {
                            p = loop_start + (p - size) % (size - loop_start);
                        } else {
                            stopped = true;
                            break;
                        }
                    }
                    s0 = sample(p);
                    d = sample(p + 1) - s0;
                }
            }
            c.fw = fw;
        }
        c.pos = p as usize;
        if stopped {
            c.flags = 0;
        }
    }
}

/// MidiKeyToCgbFreq: a Game Boy channel's frequency register for a key (the noise channel's
/// polynomial counter).
fn cgb_freq(ch: u8, key: u8, fine: u8) -> u32 {
    if ch == 4 {
        let k = if key <= 20 { 0 } else { (key as usize - 21).min(59) };
        return NOISE[k] as u32;
    }
    let (k, fine) = if key <= 35 { (0usize, 0i32) } else if key as usize - 36 > 130 { (130, 255) } else { (key as usize - 36, fine as i32) };
    let f = |k: usize| CGB_FREQ[(CGB_SCALE[k] & 0xF) as usize] >> (CGB_SCALE[k] >> 4);
    let (v1, v2) = (f(k), f(k + 1));
    (v1 + ((fine * (v2 - v1)) >> 8) + 2048) as u32
}

/// CgbModVol: a Game Boy channel's volume goal (0-15) and its side.
fn mod_vol(c: &mut Chan) {
    let (r, l) = (c.right as u32, c.left as u32);
    let hard = if r >= l { r / 2 >= l } else { l / 2 >= r };
    c.env_goal = ((l + r) / 16) as u8;
    if hard {
        c.pan = if r >= l { 0x0F } else { 0xF0 };
        c.env_goal = c.env_goal.min(15);
    } else {
        c.pan = 0xFF;
    }
    c.sustain_goal = ((c.env_goal as u32 * c.adsr[2] as u32 + 15) >> 4) as u8;
    c.pan &= c.pan_mask;
}

/// CgbOscOff
fn osc_off(apu: &mut Apu, ch: usize) {
    match ch {
        1 => { apu.write(0xFF12, 8); apu.write(0xFF14, 0x80); }
        2 => { apu.write(0xFF17, 8); apu.write(0xFF19, 0x80); }
        3 => apu.write(0xFF1A, 0),
        _ => { apu.write(0xFF21, 8); apu.write(0xFF23, 0x80); }
    }
}

/// A GBA sound register (an offset from REG_SOUND1CNT_L) as the Game Boy's.
fn gb_register(r: u8) -> Option<u16> {
    Some(match r {
        0x00 => 0xFF10, 0x02 => 0xFF11, 0x03 => 0xFF12, 0x04 => 0xFF13, 0x05 => 0xFF14,
        0x08 => 0xFF16, 0x09 => 0xFF17, 0x0C => 0xFF18, 0x0D => 0xFF19,
        0x10 => 0xFF1A, 0x12 => 0xFF1B, 0x13 => 0xFF1C, 0x14 => 0xFF1D, 0x15 => 0xFF1E,
        0x18 => 0xFF20, 0x19 => 0xFF21, 0x1C => 0xFF22, 0x1D => 0xFF23,
        0x20 => 0xFF24, 0x21 => 0xFF25,
        0x30..=0x3F => 0xFF30 + (r - 0x30) as u16,
        _ => return None,
    })
}

impl Engine for GbaMusic<'_> {
    fn frame(&mut self, apu: &mut Apu, frame: u32) {
        self.frame = frame;
        self.mplay_main(apu);
        self.cgb_sound(apu);
        self.sound_main();
    }

    fn progress(&self) -> &[Progress] {
        &self.progress
    }

    /// Add this frame's sampled sound to the Game Boy channels' samples (`out`, stereo from
    /// output sample `first`), resampled from 224 a frame.
    fn add(&mut self, out: &mut [i16], first: usize) {
        let n = out.len() / 2;
        let frame_cycles = 70224u64;
        let per_sample = (apu::CPU_HZ / apu::RATE) as u64; // cycles
        let base = self.frame as u64 * SAMPLES_PER_FRAME as u64;
        for m in 0..n {
            // where this output sample falls among the 224-a-frame samples, one sample behind
            let pos = (first + m) as u64 * per_sample * SAMPLES_PER_FRAME as u64;
            let idx = pos / frame_cycles;
            let frac = (pos % frame_cycles) as f32 / frame_cycles as f32;
            let get = |j: u64| -> [i32; 2] {
                if j < base { self.last } else { let k = ((j - base) as usize).min(SAMPLES_PER_FRAME - 1); let [r, l] = self.frame_mix[k]; [r, l] }
            };
            let (a, b) = (get(idx.saturating_sub(1)), get(idx));
            for (s, slot) in [1usize, 0].into_iter().enumerate() {
                // output is left then right; frame_mix holds right then left
                let v = a[slot] as f32 + (b[slot] - a[slot]) as f32 * frac;
                let o = &mut out[2 * m + s];
                *o = (*o as f32 + v * DMA_GAIN).clamp(-32768.0, 32767.0) as i16;
            }
        }
        let [r, l] = self.frame_mix[SAMPLES_PER_FRAME - 1];
        self.last = [r, l];
    }
}
