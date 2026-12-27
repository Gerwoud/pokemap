//! The Game Boy's sound chip: two square-wave channels (the first with a pitch sweep), a wave
//! channel playing 32 four-bit steps from its own memory, and a noise channel. The sound engines
//! (gb1.rs, gbc.rs) write its registers once a frame, as the games do; this turns those registers
//! into stereo samples.
//!
//! Each sample is the average of what the channels put out over its 128 clock cycles (4194304 Hz /
//! 32768 Hz), which smooths the square waves' edges instead of sampling them at a point.

pub const RATE: u32 = 32768;
pub const CPU_HZ: u32 = 4_194_304;
const CYCLES: u32 = CPU_HZ / RATE; // per sample
const SEQ_CYCLES: u32 = 8192; // the frame sequencer: 512 steps a second (lengths, sweep, envelopes)

const DUTY: [u8; 4] = [0b0000_0001, 0b1000_0001, 0b1000_0111, 0b0111_1110];
const NOISE_DIV: [u32; 8] = [8, 16, 32, 48, 64, 80, 96, 112];

#[derive(Default, Clone)]
struct Envelope {
    volume: u8,
    up: bool,
    period: u8,
    timer: u8,
}

impl Envelope {
    fn trigger(&mut self, reg: u8) {
        self.volume = reg >> 4;
        self.up = reg & 8 != 0;
        self.period = reg & 7;
        self.timer = self.period;
    }
    fn clock(&mut self) {
        if self.period == 0 {
            return;
        }
        self.timer = self.timer.saturating_sub(1);
        if self.timer == 0 {
            self.timer = self.period;
            if self.up && self.volume < 15 {
                self.volume += 1;
            } else if !self.up && self.volume > 0 {
                self.volume -= 1;
            }
        }
    }
}

#[derive(Default, Clone)]
struct Square {
    on: bool,
    freq: u16,
    timer: u32,
    step: u8,
    length: u16,
    env: Envelope,
    // the sweep (channel 1 only)
    sweep_timer: u8,
    sweep_on: bool,
    shadow: u16,
}

#[derive(Default, Clone)]
struct Wave {
    on: bool,
    freq: u16,
    timer: u32,
    pos: u8,
    length: u16,
}

#[derive(Default, Clone)]
struct Noise {
    on: bool,
    timer: u32,
    lfsr: u16,
    length: u16,
    env: Envelope,
}

pub struct Apu {
    /// FF10-FF3F as last written
    pub regs: [u8; 0x30],
    sq: [Square; 2],
    wave: Wave,
    noise: Noise,
    seq_timer: u32,
    seq_step: u8,
    cap: [f32; 2],
    /// Every register write, when set (for tests).
    pub log: Option<Vec<(u16, u8)>>,
    /// One channel at full volume, as a share of the 16-bit range.
    pub gain: f32,
}

impl Default for Apu {
    fn default() -> Self {
        let mut regs = [0u8; 0x30];
        regs[0x16] = 0x80; // NR52: sound on
        Apu { regs, sq: Default::default(), wave: Wave::default(), noise: Noise { lfsr: 0x7FFF, ..Default::default() }, seq_timer: SEQ_CYCLES, seq_step: 0, cap: [0.0; 2], log: None, gain: 0.25 * 0.7 }
    }
}

impl Apu {
    pub fn read(&self, addr: u16) -> u8 {
        self.regs[(addr - 0xFF10) as usize]
    }

    pub fn write(&mut self, addr: u16, v: u8) {
        if let Some(log) = self.log.as_mut() {
            log.push((addr, v));
        }
        let r = (addr - 0xFF10) as usize;
        if r >= 0x30 {
            return;
        }
        if r == 0x16 {
            self.regs[r] = (self.regs[r] & 0x7F) | (v & 0x80); // the channels' bits can't be written
            return;
        }
        self.regs[r] = v;
        match r {
            0x00..=0x09 => {
                let (i, base) = if r < 5 { (0, 0) } else { (1, 5) };
                let ch = &mut self.sq[i];
                match r - base {
                    1 => ch.length = 64 - (v & 0x3F) as u16,
                    2 => {
                        if v & 0xF8 == 0 {
                            ch.on = false; // the DAC is off
                        }
                    }
                    3 => ch.freq = (ch.freq & 0x700) | v as u16,
                    4 => {
                        ch.freq = (ch.freq & 0xFF) | ((v as u16 & 7) << 8);
                        if v & 0x80 != 0 {
                            self.trigger_square(i);
                        }
                    }
                    _ => {}
                }
            }
            0x0A => {
                if v & 0x80 == 0 {
                    self.wave.on = false;
                }
            }
            0x0B => self.wave.length = 256 - v as u16,
            0x0D => self.wave.freq = (self.wave.freq & 0x700) | v as u16,
            0x0E => {
                self.wave.freq = (self.wave.freq & 0xFF) | ((v as u16 & 7) << 8);
                if v & 0x80 != 0 {
                    let w = &mut self.wave;
                    w.on = self.regs[0x0A] & 0x80 != 0;
                    if w.length == 0 {
                        w.length = 256;
                    }
                    w.timer = (2048 - w.freq as u32) * 2;
                    w.pos = 0;
                }
            }
            0x10 => self.noise.length = 64 - (v & 0x3F) as u16,
            0x11 => {
                if v & 0xF8 == 0 {
                    self.noise.on = false;
                }
            }
            0x13 => {
                if v & 0x80 != 0 {
                    let env = self.regs[0x11];
                    let n = &mut self.noise;
                    n.on = env & 0xF8 != 0;
                    if n.length == 0 {
                        n.length = 64;
                    }
                    n.env.trigger(env);
                    n.lfsr = 0x7FFF;
                    n.timer = Self::noise_period(self.regs[0x12]);
                }
            }
            _ => {}
        }
    }

    fn trigger_square(&mut self, i: usize) {
        let base = i * 5;
        let env = self.regs[base + 2];
        let sweep = self.regs[0];
        let ch = &mut self.sq[i];
        ch.on = env & 0xF8 != 0;
        if ch.length == 0 {
            ch.length = 64;
        }
        ch.env.trigger(env);
        ch.timer = (2048 - ch.freq as u32) * 4;
        if i == 0 {
            let (period, shift) = ((sweep >> 4) & 7, sweep & 7);
            ch.shadow = ch.freq;
            ch.sweep_timer = if period == 0 { 8 } else { period };
            ch.sweep_on = period != 0 || shift != 0;
            if shift != 0 && Self::sweep_next(ch.shadow, sweep) > 2047 {
                ch.on = false;
            }
        }
    }

    fn sweep_next(shadow: u16, sweep: u8) -> u16 {
        let delta = shadow >> (sweep & 7);
        if sweep & 8 != 0 { shadow.wrapping_sub(delta) } else { shadow + delta }
    }

    fn noise_period(poly: u8) -> u32 {
        NOISE_DIV[(poly & 7) as usize] << (poly >> 4)
    }

    /// One step of the frame sequencer.
    fn sequence(&mut self) {
        let step = self.seq_step;
        self.seq_step = (step + 1) & 7;
        if step % 2 == 0 {
            // lengths count down only when the channel's register says so
            let len_on = [self.regs[0x04] & 0x40 != 0, self.regs[0x09] & 0x40 != 0, self.regs[0x0E] & 0x40 != 0, self.regs[0x13] & 0x40 != 0];
            for (i, ch) in self.sq.iter_mut().enumerate() {
                if len_on[i] && ch.length > 0 {
                    ch.length -= 1;
                    if ch.length == 0 {
                        ch.on = false;
                    }
                }
            }
            if len_on[2] && self.wave.length > 0 {
                self.wave.length -= 1;
                if self.wave.length == 0 {
                    self.wave.on = false;
                }
            }
            if len_on[3] && self.noise.length > 0 {
                self.noise.length -= 1;
                if self.noise.length == 0 {
                    self.noise.on = false;
                }
            }
        }
        if step == 2 || step == 6 {
            let sweep = self.regs[0];
            let ch = &mut self.sq[0];
            if ch.sweep_on {
                ch.sweep_timer = ch.sweep_timer.saturating_sub(1);
                if ch.sweep_timer == 0 {
                    let period = (sweep >> 4) & 7;
                    ch.sweep_timer = if period == 0 { 8 } else { period };
                    if period != 0 {
                        let f = Self::sweep_next(ch.shadow, sweep);
                        if f > 2047 {
                            ch.on = false;
                        } else if sweep & 7 != 0 {
                            ch.shadow = f;
                            ch.freq = f;
                            self.regs[3] = f as u8;
                            self.regs[4] = (self.regs[4] & !7) | (f >> 8) as u8;
                            if Self::sweep_next(f, sweep) > 2047 {
                                ch.on = false;
                            }
                        }
                    }
                }
            }
        }
        if step == 7 {
            for ch in self.sq.iter_mut() {
                ch.env.clock();
            }
            self.noise.env.clock();
        }
    }

    /// The four channels' average output over the next `CYCLES`, each 0..15 (None: DAC off).
    fn levels(&mut self) -> [Option<f32>; 4] {
        let mut out = [None; 4];
        for i in 0..2 {
            let dac = self.regs[i * 5 + 2] & 0xF8 != 0;
            if !dac {
                continue;
            }
            let duty = DUTY[(self.regs[i * 5 + 1] >> 6) as usize];
            let ch = &mut self.sq[i];
            if !ch.on {
                out[i] = Some(0.0);
                continue;
            }
            let period = (2048 - ch.freq as u32) * 4;
            let (mut left, mut acc) = (CYCLES, 0u32);
            while left > 0 {
                let n = ch.timer.min(left);
                if duty >> (7 - ch.step) & 1 != 0 {
                    acc += n;
                }
                ch.timer -= n;
                left -= n;
                if ch.timer == 0 {
                    ch.timer = period;
                    ch.step = (ch.step + 1) & 7;
                }
            }
            out[i] = Some(acc as f32 * ch.env.volume as f32 / CYCLES as f32);
        }
        if self.regs[0x0A] & 0x80 != 0 {
            let level = self.regs[0x0C];
            let shift = match (level >> 5) & 3 { 0 => 4, 1 => 0, 2 => 1, _ => 2 };
            let three_quarters = level & 0x80 != 0; // the GBA's "75%" bit (m4a's gCgb3Vol)
            let w = &mut self.wave;
            if !w.on {
                out[2] = Some(0.0);
            } else {
                let period = (2048 - w.freq as u32) * 2;
                let (mut left, mut acc) = (CYCLES, 0u32);
                while left > 0 {
                    let n = w.timer.min(left);
                    let b = self.regs[0x20 + (w.pos / 2) as usize];
                    let s = if w.pos % 2 == 0 { b >> 4 } else { b & 0xF };
                    acc += if three_quarters { (s as u32 * 3 / 4) * n } else { (s >> shift) as u32 * n };
                    w.timer -= n;
                    left -= n;
                    if w.timer == 0 {
                        w.timer = period;
                        w.pos = (w.pos + 1) & 31;
                    }
                }
                out[2] = Some(acc as f32 / CYCLES as f32);
            }
        }
        if self.regs[0x11] & 0xF8 != 0 {
            let poly = self.regs[0x12];
            let n = &mut self.noise;
            if !n.on {
                out[3] = Some(0.0);
            } else {
                let period = Self::noise_period(poly);
                let (mut left, mut acc) = (CYCLES, 0u32);
                while left > 0 {
                    let k = n.timer.min(left);
                    if n.lfsr & 1 == 0 {
                        acc += k;
                    }
                    n.timer -= k;
                    left -= k;
                    if n.timer == 0 {
                        n.timer = period;
                        let bit = (n.lfsr ^ (n.lfsr >> 1)) & 1;
                        n.lfsr = (n.lfsr >> 1) | (bit << 14);
                        if poly & 8 != 0 {
                            n.lfsr = (n.lfsr & !0x40) | (bit << 6);
                        }
                    }
                }
                out[3] = Some(acc as f32 * n.env.volume as f32 / CYCLES as f32);
            }
        }
        out
    }

    /// The next `n` stereo samples, added to `out` as 16-bit pairs.
    pub fn render(&mut self, n: usize, out: &mut Vec<i16>) {
        // the capacitor that takes the DC out of the output (as the Game Boy's does)
        let charge = 0.999958f32.powi(CYCLES as i32);
        for _ in 0..n {
            let lv = self.levels();
            let (pan, vol) = (self.regs[0x15], self.regs[0x14]);
            let mut mix = [0.0f32; 2];
            for (i, l) in lv.iter().enumerate() {
                let Some(d) = l else { continue };
                let a = 1.0 - d / 7.5; // the DAC: 0..15 to +1..-1
                if pan & (0x10 << i) != 0 {
                    mix[0] += a;
                }
                if pan & (1 << i) != 0 {
                    mix[1] += a;
                }
            }
            mix[0] *= (((vol >> 4) & 7) + 1) as f32 / 8.0;
            mix[1] *= ((vol & 7) + 1) as f32 / 8.0;
            for s in 0..2 {
                let v = mix[s] - self.cap[s];
                self.cap[s] = mix[s] - v * charge;
                out.push((v * self.gain * 32767.0).clamp(-32768.0, 32767.0) as i16);
            }
            self.seq_timer -= CYCLES;
            if self.seq_timer == 0 {
                self.seq_timer = SEQ_CYCLES;
                self.sequence();
            }
        }
    }
}
