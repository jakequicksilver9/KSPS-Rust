//! Row 9's pier score events (`0x4abc48`, LEVEL_BRANCHES.md 6) as scripted
//! rides: rows named by number, the level table read at run time
//! (`examples/common/census_carve.rs`), one pier piece of row 9's own
//! script placed against the rider.

use std::path::Path;

use ksps_formats::engine::objects::{EVENT_OVER, EVENT_UNDER, Level, PIER, PIER_PIECE, Play, take_hit};
use ksps_formats::engine::points::{Chain, Combo};
use ksps_formats::engine::{Frame, Inputs, Session, frame_from, testdata};

#[path = "../examples/common/census_carve.rs"]
mod census_carve;
use census_carve::{carve, level_table};

/// Player-object offsets (LEVEL_BRANCHES.md 6, FIELD_MAP.md).
const MODE: usize = 0x34;
const AIRBORNE: usize = 0x454;
const WIPED: usize = 0xd74;
const LIST_A_COUNT: usize = 0x19dc;
const LIST_B_COUNT: usize = 0x19ec;
/// The rows: the pier's, and one without the branch.
const PIER_ROW: usize = 9;
const OTHER_ROW: usize = 0;

const NONE: Inputs = Inputs {
    stick_x: 0.0,
    stick_y: 0.0,
    buttons: 0,
};

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Event entries `id` in the live combo, and in its tail chain.
fn events(s: &Session, id: i32) -> (usize, usize) {
    let n = |ch: &Chain| ch.entries.iter().filter(|e| e.kind == 1 && e.id == id).count();
    Combo::read(&s.rider().raw_player)
        .map_or((0, 0), |c| (c.chains.iter().map(n).sum(), c.chains.last().map_or(0, n)))
}

/// One frame as the test sees it after the tick.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
struct Seen {
    state: u32,
    airborne: bool,
    wiped: bool,
    mode: u32,
    a: u32,
    b: u32,
    over: (usize, usize),
    under: (usize, usize),
}

fn seen(s: &Session) -> Seen {
    let pl = &s.rider().raw_player;
    Seen {
        state: s.rider().state,
        airborne: pl[AIRBORNE] != 0,
        wiped: pl[WIPED] != 0,
        mode: u32_at(pl, MODE),
        a: u32_at(pl, LIST_A_COUNT),
        b: u32_at(pl, LIST_B_COUNT),
        over: events(s, EVENT_OVER),
        under: events(s, EVENT_UNDER),
    }
}

/// The census carve until the rider has ridden (not prone, not wiped,
/// grounded) for 20 ticks in a row; the tick count.
fn ride(s: &mut Session, cap: usize) -> usize {
    let (mut prone, mut riding) = (0usize, 0usize);
    for t in 0..cap {
        let state = s.rider().state;
        prone = if matches!(state, 5 | 6) { prone + 1 } else { 0 };
        s.tick(carve(t, state, prone.saturating_sub(1), 0));
        let v = seen(s);
        let ok = !matches!(v.state, 5 | 6) && !v.wiped && v.mode != 3 && !v.airborne;
        riding = if ok { riding + 1 } else { 0 };
        if riding >= 20 {
            return t + 1;
        }
    }
    panic!("no ride within {cap} ticks");
}

/// The carve's riding input for `n` ticks from tick `t0`.
fn carve_on(s: &mut Session, t0: usize, n: usize) -> Vec<Seen> {
    (t0..t0 + n)
        .map(|t| {
            let state = s.rider().state;
            s.tick(carve(t, state, 0, 0));
            seen(s)
        })
        .collect()
}

fn bounds(v: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in v {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// Row 9's first script entry named like a pier piece whose collide box
/// has width in x and y, with the board's collide shape.
fn piece(game: &Path, levels: &[census_carve::Level]) -> Level {
    let mut p = Session::with_seed(game, &levels[PIER_ROW].id, 7).expect("row 9");
    let src = p.objects_mut().level().expect("row 9's list").clone();
    let e = src
        .entries
        .iter()
        .find(|e| {
            e.name.contains(PIER_PIECE)
                && e.shape.as_ref().is_some_and(|sh| {
                    let (lo, hi) = bounds(&sh.verts);
                    hi[0] > lo[0] && hi[1] > lo[1]
                })
        })
        .expect("a pier piece")
        .clone();
    Level {
        entries: vec![e],
        board: src.board.clone(),
        current_break: 0,
    }
}

/// `lv`'s piece with its collide box centred on the rider's body in x and
/// z and its top at body y + `top`, held there (`dont_move`) and spawned
/// by the next tick (the clock past the script's time), and so active. Its collide
/// triangles are dropped: the pier tests read only the vertices' box and
/// the sphere, and the crash test's FITTED mesh stand-in (objects.rs) puts
/// the board on a post anywhere inside a piece's box.
fn place(s: &mut Session, lv: &Level, top: f32) {
    let mut lv = lv.clone();
    let b = s.rider().body_pos;
    let e = &mut lv.entries[0];
    if let Some(sh) = e.shape.as_mut() {
        sh.tris.clear();
    }
    let (lo, hi) = bounds(&e.shape.as_ref().unwrap().verts);
    e.position = [b[0] - (lo[0] + hi[0]) * 0.5, b[1] + top - hi[1], b[2] - (lo[2] + hi[2]) * 0.5];
    e.dont_move = true;
    lv.reset();
    let remaining = s.timeline().remaining;
    let play = s.objects_mut();
    *play = Play::with_level(Some(lv), remaining);
    play.set_clock(30.0, remaining);
}

/// Recorded flights on level-table row 9: the landing recordings
/// (`plan6_land_*`, smallest first) whose beach is row 9 at run time; in
/// each, every record `i` airborne in a landing state whose next record is
/// grounded in it, with eight consecutive airborne records before. Each
/// candidate is the frames from `i - 8` and the beach; `f` returns true to
/// stop.
fn recorded_flights(levels: &[census_carve::Level], mut f: impl FnMut(&str, &[Frame]) -> bool) {
    let dir = testdata::captures().join("compare");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "snap")
                && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("plan6_land_"))
        })
        .collect();
    files.sort_by_key(|p| std::fs::metadata(p).map_or(u64::MAX, |m| m.len()));
    let want = levels[PIER_ROW].id.to_ascii_uppercase().replace(' ', "");
    let landing = |r: &ksps_formats::engine::RiderState| matches!(r.state, 0xb | 0xc);
    for path in files {
        let Ok((header, records)) = ksps_formats::snapshot::open(&path) else {
            continue;
        };
        if header.beach.to_ascii_uppercase().replace(' ', "") != want {
            continue;
        }
        let v: Vec<Frame> = records.into_iter().filter_map(|r| frame_from(&header, &r)).collect();
        for i in 9..v.len().saturating_sub(1) {
            let (a, b) = (&v[i].rider, &v[i + 1].rider);
            if !(a.airborne && landing(a) && !b.airborne && landing(b)) {
                continue;
            }
            if (i - 8..=i).all(|k| v[k].rider.airborne && v[k + 1].frame == v[k].frame + 1)
                && f(&header.beach, &v[i - 8..])
            {
                return;
            }
        }
    }
}

/// Row 9's pier events (LEVEL_BRANCHES.md 6), on each row's own session
/// with the census carve:
///
/// - **under** (`0xaa`): a piece's box centred on the riding board, its
///   top 3 above the body: list B holds the piece until the ride carries
///   the board out of the box; that frame list B empties and one `0xaa` is
///   added;
/// - **over** (`0xab`, [`over_recorded`]): a recorded flight on row 9
///   over a piece;
/// - **wiped**: a wiped rider under a piece: list B is cleared every
///   frame, no `0xaa`.
///
/// On row 0 list B stays empty and no event is added.
#[test]
fn row_9_pier_scores() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install for the pier scores");
        return;
    };
    let levels = level_table(&game).expect("the level table");
    let lv = piece(&game, &levels);
    for row in [PIER_ROW, OTHER_ROW] {
        let id = levels[row].id.clone();
        let pier = row == PIER_ROW;

        // Under.
        let mut s = Session::with_seed(&game, &id, 7).expect("the session");
        assert_eq!(s.setup().level, Some(row as u32));
        let t = ride(&mut s, 1800);
        place(&mut s, &lv, 3.0);
        let v = carve_on(&mut s, t, 240);
        if pier {
            assert!(v.iter().all(|x| x.mode != 3 && !x.wiped), "the ride under the pier crashed");
            let k = v.iter().position(|x| x.b > 0).expect("list B holds the piece");
            let j = k + v[k..].iter().position(|x| x.b == 0).expect("the board leaves the piece");
            assert!(v[k..j].iter().all(|x| x.b == 1 && x.under.0 == 0), "{:?}", &v[k..j]);
            assert_eq!(v[j].under.0, 1, "0xaa the frame list B empties: {:?}", v[j]);
            assert!(v[j..].iter().all(|x| x.under.1 <= 1 && x.b <= 1));
        } else {
            assert!(v.iter().all(|x| x.b == 0 && x.under.0 == 0), "row {row}: {v:?}");
        }

        // Over: row 9's recorded flight only (no other row's flight is
        // recorded); the level gate of the `0xab` part is the unit test
        // `pier_frame_gates` (objects/tests.rs).
        if pier {
            over_recorded(&game, &levels, &lv);
        }

        // Wiped: a fresh session with no input wipes out early.
        let mut s = Session::with_seed(&game, &id, 7).expect("the session");
        let mut k = 0;
        while !seen(&s).wiped {
            s.tick(NONE);
            k += 1;
            assert!(k < 600, "row {row}: no wipe-out with no input");
        }
        place(&mut s, &lv, 3.0);
        let mut checked = 0;
        for _ in 0..30 {
            s.tick(NONE);
            let x = seen(&s);
            if x.wiped {
                assert_eq!((x.b, x.under.0), (0, 0), "row {row}: wiped under the piece: {x:?}");
                checked += 1;
            }
        }
        assert!(checked > 0, "row {row}: the rider stayed wiped");
    }
}

/// A session seeded eight records before a recorded clean touchdown on row
/// 9 (the first candidate that seeds and whose free run touches down
/// without a crash), fed the recorded inputs, over a piece centred under
/// the rider with its top 3 below the water (y 0): in flight the board
/// update lists the piece (list A); the manager update of the touchdown
/// frame (after the player update, `0x52832e` then `0x528349`) adds one
/// `0xab`; the landing state's exit empties list A and no second `0xab`
/// is added.
fn over_recorded(game: &Path, levels: &[census_carve::Level], lv: &Level) {
    let mut done = false;
    recorded_flights(levels, |beach, v| {
        let Ok(mut s) = Session::from_frame(game, beach, &v[0], v[0].timers.clone(), 1) else {
            return false;
        };
        assert_eq!(s.setup().level, Some(PIER_ROW as u32));
        let top = -3.0 - s.rider().body_pos[1];
        place(&mut s, lv, top);
        let mut seen_v = Vec::new();
        for f in v.iter().skip(1).take(180) {
            s.tick(f.inputs.clone());
            seen_v.push(seen(&s));
        }
        let Some(land) = seen_v.iter().position(|x| !x.airborne) else {
            return false;
        };
        if land == 0 || seen_v[land..].iter().take(30).any(|x| x.mode == 3) {
            return false;
        }
        assert!(seen_v[..land].iter().all(|x| x.over.0 == 0), "no 0xab while airborne");
        assert_eq!(seen_v[land - 1].a, 1, "list A holds the piece in flight");
        assert_eq!(seen_v[land].over, (1, 1), "0xab on the touchdown frame");
        let adds = seen_v.windows(2).filter(|w| w[1].over.0 > w[0].over.0).count();
        assert_eq!(adds, 1, "one 0xab");
        assert!(seen_v[land..].iter().any(|x| x.a == 0), "the landing exit empties list A");
        done = true;
        true
    });
    if !done {
        testdata::skip("no recorded flight on row 9 that seeds and lands");
    }
}

/// Row 9 free surf as measured live (`captures/compare/b6-pier-bit18.md`,
/// LEVEL_BRANCHES.md 6.5): no input for 80 s, so the rider lies prone,
/// wipes out and respawns, and the session moves 0 -> 1 -> 2 -> 0 through
/// the wave slots (the break index `mgr+0x2a0`). The eleven pier pieces
/// spawn once (`+0x10` 0 -> 1) on the tick the session clock passes 25 s,
/// all active (bit 18 clear), and despawn at the next break change
/// (`FUN_004ab480`), bit 9 cleared and `+0x10` kept, so no later life
/// spawns them again; piece 0 is left where the live log reads it. No
/// pier event is scored and no object is hit (the prone rider is not near
/// the pier).
#[test]
fn row_9_free_surf_pier_once() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install for row 9 free surf");
        return;
    };
    let levels = level_table(&game).expect("the level table");
    let mut s = Session::with_seed(&game, &levels[PIER_ROW].id, 7).expect("row 9");
    let lv = s.objects_mut().level().expect("row 9's list");
    let pieces = lv.entries.iter().filter(|e| e.name.contains(PIER)).count();
    assert_eq!(pieces, 11, "row 9's pier pieces");
    let _ = take_hit();
    let mut log = Vec::new();
    let mut prev = (0usize, 0usize, s.timeline().wave, s.objects_mut().clock());
    for t in 0..4800 {
        s.tick(NONE);
        let v = seen(&s);
        assert_eq!((v.a, v.b, v.over.0, v.under.0), (0, 0, 0, 0), "tick {t}: {v:?}");
        assert!(take_hit().is_none(), "tick {t}: an object was hit");
        let wave = s.timeline().wave;
        let clock = s.objects_mut().clock();
        let lv = s.objects_mut().level().expect("row 9's list");
        let now = (lv.spawned(), lv.active(), wave, clock);
        assert_eq!(now.0, now.1, "tick {t}: active is spawned (bit 18 clear)");
        assert!(lv.entries.iter().all(|e| e.times_spawned <= 1), "tick {t}: once per load");
        if now.0 != prev.0 || now.2 != prev.2 {
            eprintln!("tick {t}: spawned {} -> {} wave {} -> {} clock {:.3} -> {:.3} state {:#x} at {:?}",
                prev.0, now.0, prev.2, now.2, prev.3, now.3, v.state, lv.entries[0].at);
            log.push((t, prev, now, v.state));
        }
        prev = now;
    }
    let spawns: Vec<_> = log.iter().filter(|(_, a, b, _)| a.0 == 0 && b.0 > 0).collect();
    let despawns: Vec<_> = log.iter().filter(|(_, a, b, _)| a.0 > 0 && b.0 == 0).collect();
    assert_eq!(spawns.len(), 1, "one spawn per load: {log:?}");
    let (_, a, b, state) = spawns[0];
    assert_eq!(b.0, 11);
    assert!(a.3 <= 25.0 && b.3 > 25.0, "the spawn on the tick the clock passes 25 s: {a:?} -> {b:?}");
    // Live: the spawn comes in break 1 (`mgr+0x2a0`), on the frame the
    // rider enters the wipe-out 0x54 (its +10 takes the clock past 25 s).
    assert_eq!(b.2, 1, "the spawn in break 1: {a:?} -> {b:?}");
    assert_eq!(*state, 0x54, "the rider's state at the spawn");
    assert_eq!(despawns.len(), 1, "one despawn: {log:?}");
    let (_, a, b, _) = despawns[0];
    assert_ne!(a.2, b.2, "the despawn on the break change's tick: {a:?} -> {b:?}");
    // Live piece 0 (the list's first entry) stays at (-28.13, 0, -230.12)
    // after the despawn: its script position plus about 4 s of drift. One
    // live frame (~25 fps) drifts about 0.22.
    let at = s.objects_mut().level().unwrap().entries[0].at;
    let live = [-28.13f32, 0.0, -230.12];
    assert!(at.iter().zip(&live).all(|(x, y)| (x - y).abs() < 0.25), "piece 0 at {at:?}, live {live:?}");
}
