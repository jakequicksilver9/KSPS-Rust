//! The session start's wave terms from the shipped files alone (SESSION_START.md
//! section 1): for each beach and wave slot, the marker points `0x33`, `0x17`
//! and `0x1d` (`WaveSetup::marker_point`, the `.WAVE` grid), WAVEDATA's
//! `+0x10`/`+0x14` (`speeds[0]`, `speeds[1]`), the grid box, the break flag
//! (BEACHDATA.DAT), then the respawn point (`FUN_004b0110`) and the axis
//! words `P+0xe00`/`P+0xe14` (`FUN_004ae080`). One JSON object per line.
//!
//!   session_wave --game DIR BEACH[:SLOT,...] ...
use std::path::PathBuf;

use ksps_formats::engine::surface::WaveSetup;

/// Marker records (index, column, row): the static parameters the marker
/// table's initialiser writes (limits.rs `M_RESPAWN`, takeoff.rs, ride.rs).
const M33: (f32, f32) = (9.2, 4.0);
const M17: (f32, f32) = (11.0, 9.0);
const M1D: (f32, f32) = (13.0, 9.0);

fn main() {
    let mut args = std::env::args().skip(1);
    let mut game: Option<PathBuf> = None;
    let mut beaches = Vec::new();
    while let Some(a) = args.next() {
        if a == "--game" {
            game = args.next().map(PathBuf::from);
        } else {
            beaches.push(a);
        }
    }
    let game = game.expect("--game DIR");
    for b in beaches {
        let (name, slots) = match b.split_once(':') {
            Some((n, s)) => (n.to_string(), s.split(',').map(|x| x.parse().unwrap()).collect()),
            None => (b.clone(), vec![0u32]),
        };
        for slot in slots {
            let setup = WaveSetup::load(&game, &name, slot).expect("load wave");
            let flag = setup.beach_row.as_ref().map(|r| r.breaks_right()).expect("beach row");
            let m = |(c, r): (f32, f32)| setup.marker_point(c, r, flag);
            let (m33, m17, m1d) = (m(M33), m(M17), m(M1D));
            let (f10, f14) = (setup.speeds[0], setup.speeds[1]);
            let mut at = [m33[0] - 3.5 * (if flag { f10 } else { -f10 }), m33[1], m33[2] + 3.5 * f14];
            at[0] += if flag { -5.0 } else { 5.0 };
            at[0] = at[0].max(setup.xlo + 5.0).min(setup.xhi - 5.0);
            at[2] = at[2].max(setup.zlo + 5.0).min(setup.zhi - 5.0);
            // FUN_004ae080: a = unit(d - (d.up) up), c = +-(a x up) (minus when the flag is set).
            let d = [m1d[0] - m17[0], 0.0, m1d[2] - m17[2]];
            let n = (d[0] * d[0] + d[2] * d[2]).sqrt();
            let a = [d[0] / n, 0.0, d[2] / n];
            let c_z = if flag { -a[0] } else { a[0] };
            println!(
                "{{\"beach\": \"{name}\", \"slot\": {slot}, \"flag\": {flag}, \"m33\": {m33:?}, \"m17\": {m17:?}, \
                 \"m1d\": {m1d:?}, \"wd10\": {f10}, \"wd14\": {f14}, \"box\": [{}, {}, {}, {}], \
                 \"pos\": {at:?}, \"axis_x\": {}, \"axis2_z\": {c_z}}}",
                setup.xlo, setup.xhi, setup.zlo, setup.zhi, a[0]
            );
        }
    }
}
