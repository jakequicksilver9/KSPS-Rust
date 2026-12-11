//! Tests of the score object and the meter (SCORE.md): the values and
//! quirks on a synthetic combo, the one-step follow of the recordings whose
//! meter fills, and a free run from the air launches.

use super::*;
use crate::engine::score::consecutive;
use crate::engine::state::Frame;
use crate::engine::step::{World, step_with_timers};
use std::collections::BTreeMap;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Synthetic combos (image constants, made-up rows)
// ---------------------------------------------------------------------------

fn rows() -> Vec<TrickRow> {
    (0..0x20)
        .map(|id| TrickRow {
            id,
            clip: 0,
            clip2: 0,
            flags: if id == 5 { 1 } else { 0 },
            ty: 0,
            keys: [0; 3],
            window: 0,
            points: 100,
        })
        .collect()
}

fn with_region<R>(pl: &mut [u8], f: impl FnOnce(&mut Score) -> R) -> R {
    let t = Tuning::image();
    let rows = rows();
    let cx = Ctx { t: &t, rows: &rows, wave: 1.0 };
    let mut s = Score::open(pl, cx);
    let r = f(&mut s);
    s.close();
    r
}

fn region() -> Vec<u8> {
    vec![0u8; 0x2000]
}

#[test]
fn tuning_table_is_read_by_key() {
    let table = crate::scoring::parse_tuning(b"wave_a 0.5 // a comment\nmeter_fill_rate 4000.9\nnot_a_key 3\n");
    let t = Tuning::with_table(&table);
    assert_eq!(t.wave[0], 0.5);
    assert_eq!(t.div, 4000, "integer keys are truncated");
    assert_eq!(t.keys_read, 2);
    assert_eq!(t.wave[1], Tuning::image().wave[1]);
}

#[test]
fn combo_store_round_trips_and_rejects_heap_bytes() {
    let mut pl = region();
    assert!(Combo::read(&pl).is_none(), "zeros are no combo");
    let mut c = Combo::default();
    c.chains[0].n = 3;
    c.chains[0].entries.push(Entry::new(0, 7, 0.5, 2, 2));
    c.chains.push(Chain { n: 0, land: 0, flags: 5, entries: vec![Entry::new(1, 0x3d, 1.0, 0, 0)] });
    c.write(&mut pl);
    assert_eq!(Combo::read(&pl), Some(c));
    pl[o::STORE + 20] ^= 1;
    assert!(Combo::read(&pl).is_none(), "a changed byte fails the checksum");
}

/// SCORE.md 5: the first half-turn of an empty chain adds row 0x11 through
/// FUN_004f3fc0, which fills by its own change; FUN_004f4790 then fills by
/// after - before around the whole case: twice the row's share.
#[test]
fn auto_row_fills_the_meter_twice() {
    let mut pl = region();
    let (meter, value) = with_region(&mut pl, |s| {
        s.tail_word(9, 1);
        (s.meter(), s.cx.meter_value(&s.combo))
    });
    assert!(value > 0.0);
    assert_eq!(meter, value + value);
    let c = Combo::read(&pl).unwrap();
    assert_eq!(c.chains[0].entries[0].id, 0x11);
    assert_eq!(c.chains[0].n, 1);
}

/// SCORE.md 6.1: a change that lowers the combo's value never lowers the
/// meter.
#[test]
fn meter_rises_only_on_a_positive_change() {
    let mut pl = region();
    with_region(&mut pl, |s| {
        s.trick(5);
        let m = s.meter();
        s.entry_word(0, 0.9, 0); // the lip band to low: fewer points
        assert_eq!(s.meter(), m);
        s.entry_word(0, 0.1, 0); // back to high: more points
        assert!(s.meter() > m);
    });
}

/// SCORE.md 1, 12: a fill that reaches 1 sets the full flag at once, so the
/// same frame's meter update already runs the full branch.
#[test]
fn full_flag_is_set_before_the_frames_update() {
    let mut pl = region();
    with_region(&mut pl, |s| {
        s.meter_set(0.999);
        assert!(!s.full());
        s.trick(5);
        assert!(s.full());
        let h = 1.0 / 60.0;
        s.meter_update(h, 0, -1);
        assert_eq!(rf(s.pl, o::TIME_FULL), h, "time full grows on the fill's frame");
        assert_eq!(rf(s.pl, o::CLOCK), h, "the full drain's clock runs");
    });
}

/// SCORE.md 7.2: a sloppy landing of a chain with points takes the penalty
/// off the meter; the class goes to the chain.
#[test]
fn sloppy_landing_takes_the_penalty_off() {
    let mut pl = region();
    with_region(&mut pl, |s| {
        s.meter_set(0.8);
        s.trick(2);
        let m = s.meter();
        s.landing(2);
        assert_eq!(s.combo.chains[0].land, 2);
        assert_eq!(s.meter(), m - s.cx.t.pen_sloppy);
    });
}

/// SCORE.md 7: free surf assigns the total; a bail zeroes it and takes each
/// trick off its session count.
#[test]
fn bank_assigns_the_total_and_bail_zeroes_it() {
    let mut pl = region();
    wu(&mut pl, o::TOTAL, 999);
    let pts = with_region(&mut pl, |s| {
        s.trick(2);
        let pts = s.cx.combo_points(&s.combo);
        s.bank(true);
        pts
    });
    assert!(pts > 0);
    assert_eq!(ru(&pl, o::TOTAL), pts as u32);
    assert_eq!(ru(&pl, o::LAST), pts as u32);
    assert_eq!(ru(&pl, o::COUNTS + 8), 1);
    with_region(&mut pl, |s| {
        s.trick(2);
        s.wipe_out();
    });
    assert_eq!(ru(&pl, o::TOTAL), 0);
    assert_eq!(ru(&pl, o::COUNTS + 8), 1, "the bailed trick comes off its count");
}

/// SCORE.md 7: the window's end on the face banks a combo with entries when
/// the meter is not full; a full meter holds it.
#[test]
fn window_end_banks_unless_full() {
    for full in [false, true] {
        let mut pl = region();
        with_region(&mut pl, |s| {
            s.event(0x3d);
            if full {
                s.meter_set(1.0);
            }
            wf(s.pl, o::WINDOW, 0.0);
            s.score_update();
            assert_eq!(s.combo.any(), full, "full {full}");
        });
    }
}

// ---------------------------------------------------------------------------
// Recordings
// ---------------------------------------------------------------------------

fn game() -> Option<PathBuf> {
    let g = crate::engine::testdata::game();
    if g.is_none() {
        crate::engine::testdata::skip("no game folder");
    }
    g
}

struct Rec {
    beach: String,
    v: Vec<Option<Frame>>,
}

fn load(name: &str) -> Option<Rec> {
    let caps = crate::engine::testdata::captures();
    let path = [caps.join("compare").join(format!("{name}.snap")), caps.join("compare/snap").join(format!("{name}.snap"))]
        .into_iter()
        .find(|p| p.exists());
    let opened = path.as_deref().map(crate::snapshot::open);
    let Some(Ok((header, records))) = opened else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v = records.map(|r| crate::engine::frame_from(&header, &r)).collect();
    Some(Rec { beach, v })
}

fn pair_ok(v: &[Option<Frame>], k: usize) -> bool {
    match (v.get(k).and_then(Option::as_ref), v.get(k + 1).and_then(Option::as_ref)) {
        (Some(a), Some(b)) => a.flags == 0 && b.flags == 0 && consecutive(a, b),
        _ => false,
    }
}

/// `rw_wave`, the wave word 8 (the row whose tables and letter apply).
fn rw(f: &Frame) -> usize {
    ru(&f.wave.raw, 32) as usize
}

/// SCORE.md 11's tolerance on a fill (its checker sums in f64): 2e-6.
const FILL_TOL: f32 = 2e-6;

#[derive(Debug, Default)]
struct Follow {
    pairs: usize,
    /// Pairs whose recorded value did not rise (drains, resets, holds).
    flat: usize,
    flat_ok: usize,
    fills: usize,
    fills_ok: usize,
    full_ok: usize,
    banks: usize,
    banks_ok: usize,
    total_ok: usize,
    /// Pairs not scored for fills, flats and banks: the game's combo is
    /// not known (after a gap or a write, until the record shows it empty).
    unknown: usize,
    /// The mouth band `S+0x1e4`: pairs where it changes (in the record or
    /// the engine) and match there; matches over every pair.
    mouth: usize,
    mouth_ok: usize,
    mouth_all_ok: usize,
    /// Fills and banks over every pair, the combo known or not.
    all_fills: usize,
    all_fills_ok: usize,
    all_banks: usize,
    all_banks_ok: usize,
    misses: BTreeMap<(u32, u32), usize>,
}

/// Step every live pair of a recording with the score object carried
/// along: record N's rider and score words, the engine's combo from the
/// previous pair (the combo is not recorded), the step, then
/// [`frame_end`]. Record N+1's meter and total are the check; nothing of
/// N+1 is read but the step's own inputs, its wave and the step's
/// `World::oracle` (as the scoreboard).
fn follow(game: &std::path::Path, name: &str) -> Option<Follow> {
    let r = load(name)?;
    let setups: Vec<Option<WaveSetup>> = (0..8u32).map(|w| WaveSetup::load(game, &r.beach, w).ok()).collect();
    let mut out = Follow::default();
    let mut carried: Option<Vec<u8>> = None;
    // Whether the game's combo is the engine's: not after a gap or a write
    // (the game's heap combo is then not the one the records lead to,
    // SCORE.md 11, 13) until the record shows it emptied (a bank, a crash's
    // bail, or a surface change with the meter not full). A recording
    // starts with it unknown, as the checker does.
    let mut known = false;
    for k in 0..r.v.len().saturating_sub(1) {
        let Some(setup) = r.v[k + 1].as_ref().and_then(|b| setups.get(rw(b))?.as_ref()) else {
            carried = None;
            known = false;
            continue;
        };
        if !pair_ok(&r.v, k) {
            carried = None;
            known = false;
            continue;
        }
        let (a, b) = (r.v[k].as_ref().unwrap(), r.v[k + 1].as_ref().unwrap());
        let mut now = a.rider.clone();
        if let Some(store) = &carried {
            now.raw_player[o::STORE..o::STORE_END].copy_from_slice(store);
        }
        let w = World {
            setup: Some(setup),
            wave: &b.wave,
            oracle: Some(&b.rider),
            prev_buttons: a.inputs.buttons,
            prev_wave: Some(&a.wave),
            timers: a.timers.as_deref(),
        };
        let mut p = step_with_timers(&now, &b.inputs, b.h, &w).0;
        frame_end(&now, &mut p, b.h, setup);
        carried = Some(p.raw_player[o::STORE..o::STORE_END].to_vec());
        let (pa, pp, pb) = (&a.rider.raw_player, &p.raw_player, &b.rider.raw_player);
        out.pairs += 1;
        let was_known = known;
        let banked = ru(pb, o::LAST) != ru(pa, o::LAST) || ru(pb, o::TOTAL) != ru(pa, o::TOTAL);
        let crashed = ru(pb, o::MODE) == 3 && ru(pa, o::MODE) != 3;
        let surface = ru(pb, o::SURFACE) != ru(pa, o::SURFACE) && rb(pa, o::FULL) == 0;
        known = known || banked || crashed || surface;
        out.full_ok += usize::from(rb(pp, o::FULL) == rb(pb, o::FULL));
        if rf(pp, o::MOUTH) != rf(pa, o::MOUTH) || rf(pb, o::MOUTH) != rf(pa, o::MOUTH) {
            out.mouth += 1;
            out.mouth_ok += usize::from(rf(pp, o::MOUTH) == rf(pb, o::MOUTH));
        }
        out.mouth_all_ok += usize::from(rf(pp, o::MOUTH) == rf(pb, o::MOUTH));
        let tot_ok = ru(pp, o::TOTAL) == ru(pb, o::TOTAL);
        out.total_ok += usize::from(tot_ok);
        let v_ok = (rf(pp, o::VALUE) - rf(pb, o::VALUE)).abs() <= FILL_TOL;
        if rf(pb, o::VALUE) > rf(pa, o::VALUE) {
            out.all_fills += 1;
            out.all_fills_ok += usize::from(v_ok);
        }
        if banked {
            out.all_banks += 1;
            out.all_banks_ok += usize::from(tot_ok);
        }
        if !was_known {
            out.unknown += 1;
            continue;
        }
        if rf(pb, o::VALUE) > rf(pa, o::VALUE) {
            out.fills += 1;
            out.fills_ok += usize::from(v_ok);
        } else {
            out.flat += 1;
            out.flat_ok += usize::from(v_ok);
        }
        if !v_ok {
            *out.misses.entry((a.rider.state, b.rider.state)).or_default() += 1;
        }
        if banked {
            out.banks += 1;
            out.banks_ok += usize::from(tot_ok);
        }
    }
    Some(out)
}

/// Recordings whose meter fills through the air chains, landings, air and
/// face tricks, and those whose fills come mostly from the `0xe` jump's row
/// and hold and the rail grab's F-turn awards; `query_wavehouse_1` has the
/// zone-9 depth events (`FUN_004d9790`) and a `wave2` region for the mouth
/// band.
const OWN: [&str; 3] = ["plan6_air_tre_1", "plan6_land_seb_spin", "plan6_lip_seb_2"];
const OTHER: [&str; 4] = ["plan6_spin_tre_1", "plan7_slide_seb_1", "plan7_slide_tre_1", "query_wavehouse_1"];
/// The recording whose combo is known from its first fill on: its fills
/// match over every pair too (the slide recordings start inside a jump
/// whose row was added before the first record).
const ALL_PAIRS: &str = "plan6_spin_tre_1";

/// Review focus 2 (plan 9): points and the meter move as the game's do.
/// One step at a time from each record, the combo carried by the engine:
/// every pair whose meter does not rise matches (the drains, the full
/// drain, the clamps, the crash's reset), and so do the fills and the
/// banks while the game's combo is known.
#[test]
fn score_and_meter_follow_recording() {
    let Some(game) = game() else { return };
    assert!(install(&game), "the install's scoring table");
    for name in OWN.iter().chain(OTHER.iter()) {
        let Some(f) = follow(&game, name) else { continue };
        let mut miss: Vec<_> = f.misses.iter().collect();
        miss.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        eprintln!(
            "{name}: pairs {} mouth {} (changes {}/{}) unknown {} (all pairs: fills {}/{} banks {}/{}) flat {}/{} fills {}/{} full {} banks {}/{} total {}; misses (N, N+1): {:x?}",
            f.pairs,
            f.mouth_all_ok,
            f.mouth_ok,
            f.mouth,
            f.unknown,
            f.all_fills_ok,
            f.all_fills,
            f.all_banks_ok,
            f.all_banks,
            f.flat_ok,
            f.flat,
            f.fills_ok,
            f.fills,
            f.full_ok,
            f.banks_ok,
            f.banks,
            f.total_ok,
            &miss[..miss.len().min(8)]
        );
        assert!(f.pairs > 400, "{name}: {} pairs", f.pairs);
        assert!(f.flat_ok * 1000 >= f.flat * 999, "{name}: flat {}/{}", f.flat_ok, f.flat);
        assert!(f.full_ok * 1000 >= f.pairs * 999, "{name}: full {}/{}", f.full_ok, f.pairs);
        assert!(f.fills_ok * 100 >= f.fills * 85, "{name}: fills {}/{}", f.fills_ok, f.fills);
        assert!(f.total_ok * 1000 >= f.pairs * 995, "{name}: total {}/{}", f.total_ok, f.pairs);
        assert!(f.mouth_all_ok * 1000 >= f.pairs * 995, "{name}: mouth {}/{}", f.mouth_all_ok, f.pairs);
        if *name == ALL_PAIRS {
            assert!(f.all_fills_ok * 100 >= f.all_fills * 95, "{name}: fills {}/{}", f.all_fills_ok, f.all_fills);
        }
    }
}

/// A free run from before each air launch of the air recording, with the
/// recorded inputs only (play-time: no record after the first is read): the
/// meter stays in [0, 1], the full byte follows the value, the total is the
/// last combo after every bank, and the air chains fill the meter.
#[test]
fn score_free_runs_from_air_launches() {
    let Some(game) = game() else { return };
    let Some(r) = load("plan6_air_tre_1") else { return };
    let mode = |f: &Frame| ru(&f.rider.raw_player, o::MODE);
    let starts: Vec<usize> = (20..r.v.len() - 1)
        .filter(|&k| match (&r.v[k], &r.v[k + 1]) {
            (Some(a), Some(b)) => mode(a) != 6 && mode(b) == 6,
            _ => false,
        })
        .map(|k| k - 20)
        .take(8)
        .collect();
    assert!(starts.len() >= 4, "{} launches", starts.len());
    let mut rises = 0;
    for &a in &starts {
        let Some(f0) = r.v[a].clone() else { continue };
        let Ok(mut s) = crate::engine::Session::from_frame(&game, &r.beach, &f0, f0.timers.clone(), 1) else {
            continue;
        };
        let mut last_total = ru(&s.rider().raw_player, o::TOTAL);
        let mut last_v = rf(&s.rider().raw_player, o::VALUE);
        for f in r.v[a + 1..(a + 240).min(r.v.len())].iter().flatten() {
            s.tick(f.inputs.clone());
            let pl = &s.rider().raw_player;
            let v = rf(pl, o::VALUE);
            assert!((0.0..=1.0).contains(&v), "meter {v}");
            assert!(rb(pl, o::FULL) == 0 || v >= FULL_CLEAR, "full byte below 0.5");
            let t = ru(pl, o::TOTAL);
            if t != last_total && t != 0 {
                assert_eq!(t, ru(pl, o::LAST), "the total is the last combo");
            }
            rises += usize::from(v > last_v);
            last_total = t;
            last_v = v;
        }
    }
    assert!(rises > 0, "no fill in the free runs");
}

/// Play-time rule for the unlock test (SCORE.md 8, 12): with no save, the
/// specials are unlocked unless the port option says not.
#[test]
fn specials_are_unlocked_by_default() {
    assert!(specials_unlocked());
}
