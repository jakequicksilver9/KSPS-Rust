//! SCRATCH: compare the data-derived clip lengths with every clip set seen in the recordings.
use std::collections::BTreeMap;
use std::path::Path;
use ksps_formats::engine::ride::{self, CLIP_DURS};
use ksps_formats::snapshot;
use ksps_formats::engine::frame_from;
fn main() {
    let n = ride::load_clip_durs(Path::new("C:/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data"));
    println!("ids with a length: {n}");
    // label -> (recorded dur bits, count) on records whose controller was just set (elapsed <= h)
    let mut seen: BTreeMap<u16, BTreeMap<u32, usize>> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let (h, recs) = snapshot::open(Path::new(&f)).unwrap();
        for r in recs {
            let Some(fr) = frame_from(&h, &r) else { continue };
            let Some(t) = fr.timers else { continue };
            let p = &fr.rider.raw_player;
            let mut id = u16::from_le_bytes(p[0x210..0x212].try_into().unwrap());
            if fr.rider.state == 4 { id = u32::from_le_bytes(p[0x18d4..0x18d8].try_into().unwrap()) as u16; }
            let dur = u32::from_le_bytes(t[8 + 0x50..8 + 0x54].try_into().unwrap());
            *seen.entry(id).or_default().entry(dur).or_default() += 1;
        }
    }
    let (mut ok, mut bad) = (0, 0);
    for (id, m) in &seen {
        let d = CLIP_DURS.with(|c| c.borrow().get(id).copied());
        for (bits, cnt) in m {
            let good = d.map(|x| x.to_bits()) == Some(*bits);
            if good { ok += 1 } else { bad += 1 }
            println!("{id:#x} recorded {} x{cnt} data {:?} {}", f32::from_bits(*bits), d, if good { "ok" } else { "DIFF" });
        }
    }
    println!("ids/lengths matching: {ok}, differing: {bad}");
    let rpl = ksps_formats::replay::parse(&std::fs::read("C:/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data/DEMOS/REPLAY8.RPL").unwrap()).unwrap();
    let mut differ = 0;
    for id in seen.keys() {
        let Some(name) = rpl.clip_name(*id) else { continue };
        let h = CLIP_DURS.with(|c| c.borrow().get(id).copied()).unwrap_or(f32::NAN);
        let td = ride::TRACK_DURS.with(|c| c.borrow().get(&name.to_ascii_uppercase()).cloned()).unwrap_or_default();
        if td.iter().any(|t| t.to_bits() != h.to_bits()) {
            differ += 1;
            println!("{id:#x} {name}: header {h} tracks {:?}", td.iter().map(|t| t.to_bits()).collect::<std::collections::BTreeSet<_>>().iter().map(|b| f32::from_bits(*b)).collect::<Vec<_>>());
        }
    }
    println!("recorded ids whose track durations differ from the header: {differ}");
}
