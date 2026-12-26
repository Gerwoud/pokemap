//! The GBA map table and names, against what the Python reader finds (`cargo test --release --test
//! gba_rom -- --ignored --nocapture`, with the ROMs in ../roms and pokemap-rs/tests/gba_maps.txt
//! written by the Python side).
use pokemap::gba::rom::Rom;

#[test]
#[ignore]
fn maps_like_python() {
    let want = std::fs::read_to_string("tests/gba_maps.txt").unwrap();
    let mut got = String::new();
    let mut files: Vec<_> = std::fs::read_dir("../roms").unwrap().filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gba"))).collect();
    files.sort();
    for p in files {
        let rom = Rom::new(std::fs::read(&p).unwrap()).unwrap();
        for m in rom.maps_in_order() {
            got.push_str(&format!("{} {} {}x{} {:x} {:x} {:x} {} {} {}\n", rom.code, m.key(), m.width, m.height, m.header_offset, m.primary, m.secondary, m.mapsec, m.map_type, m.name));
        }
    }
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let diff: Vec<_> = w.iter().zip(&g).filter(|(a, b)| a != b).take(5).collect();
    println!("{} maps, {} lines differ: {:?}", g.len(), w.iter().zip(&g).filter(|(a, b)| a != b).count(), diff);
    assert_eq!(w.len(), g.len());
    assert!(diff.is_empty());
}
