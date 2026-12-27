//! The notes the sound engines start, against pret's music sources. Needs the ROMs in ../roms:
//! cargo test --release --test music_trace -- --ignored --nocapture

use pokemap::music::apu::Apu;
use pokemap::music::gb1::Gb1Music;
use pokemap::music::gbc::{GbcMusic, Tables};
use pokemap::music::Engine;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

fn rom(part: &str) -> Option<Vec<u8>> {
    let dir = std::fs::read_dir("../roms").ok()?;
    dir.flatten().find(|e| e.file_name().to_string_lossy().contains(part)).and_then(|e| std::fs::read(e.path()).ok())
}

/// (frame, register base, note name) of each note started, for `frames` frames.
fn trace(engine: &mut dyn Engine, apu: &mut Apu, frames: u32, base: u16) -> Vec<(u32, String)> {
    let mut out = vec![];
    for f in 0..frames {
        apu.log = Some(vec![]);
        engine.frame(apu, f);
        let mut buf = vec![];
        apu.render(548, &mut buf);
        for (a, v) in apu.log.take().unwrap() {
            if a == base + 4 && v & 0x80 != 0 {
                let freq = ((v as u32 & 7) << 8) | apu.read(base + 3) as u32;
                let mult = if base == 0xFF1A { 65536.0 } else { 131072.0 };
                let hz = mult / (2048 - freq) as f64;
                let env = apu.read(base + 2);
                let n = (12.0 * (hz / 440.0).log2()).round() as i32 + 57;
                let name = if env == 0x08 { "rest".to_string() } else { format!("{}{}", NAMES[n.rem_euclid(12) as usize], n.div_euclid(12)) };
                out.push((f, name));
            }
        }
    }
    out
}

fn show(t: &[(u32, String)]) {
    let line: Vec<String> = t.windows(2).map(|w| format!("{}({})", w[0].1, w[1].0 - w[0].0)).collect();
    println!("{}", line.join(" "));
}

#[test]
#[ignore]
fn red_pallet_town() {
    let Some(data) = rom("Red Version") else { return };
    let mut apu = Apu::default();
    // MUSIC_PALLET_TOWN in bank 2; the bank's wave shapes at $4361
    let mut e = Gb1Music::new(&data, 2, 2 * 0x4000 + 0x361, 186, &mut apu);
    let t = trace(&mut e, &mut apu, 400, 0xFF10);
    show(&t[..16]);
}

#[test]
#[ignore]
fn crystal_new_bark_town() {
    let Some(data) = rom("Crystal") else { return };
    let mut apu = Apu::default();
    let at = |b: usize, a: usize| b * 0x4000 + a - 0x4000;
    let t = Tables { frequencies: at(0x3A, 0x4D80), waves: at(0x3A, 0x4DB2), drumkits: at(0x3A, 0x4E52) };
    let h = at(0x3A, 0x506E) + 3 * 0x3C; // MUSIC_NEW_BARK_TOWN
    let mut e = GbcMusic::new(&data, data[h], u16::from_le_bytes([data[h + 1], data[h + 2]]), t, &mut apu);
    let tr = trace(&mut e, &mut apu, 600, 0xFF10);
    show(&tr[..16.min(tr.len())]);
}

#[test]
#[ignore]
fn red_viridian_drums() {
    let Some(data) = rom("Red Version") else { return };
    let mut apu = Apu::default();
    let mut e = Gb1Music::new(&data, 2, 2 * 0x4000 + 0x361, 195, &mut apu); // MUSIC_CITIES1
    let t = trace(&mut e, &mut apu, 600, 0xFF1F);
    println!("noise hits in 10 s: {}", t.len());
    let w = trace(&mut e, &mut apu, 300, 0xFF1A);
    show(&w[..12]);
}
