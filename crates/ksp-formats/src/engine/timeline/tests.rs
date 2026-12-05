use super::*;
use crate::engine::state::frame_from;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Kelly Slater's Pro Surfer");
    p.exists().then_some(p)
}

/// Within the rounding of the document's printed digits.
fn close(got: f32, want: f32) -> bool {
    (got - want).abs() <= 3e-6 * want.abs().max(1.0)
}

macro_rules! check {
    ($got:expr, $want:expr) => {{
        let (g, w): (f32, f32) = ($got, $want);
        assert!(close(g, w), "{}: {g} vs {w}", stringify!($got));
    }};
}

/// Sebastian's wave constants (WAVE_TIMELINE.md section 6: WAVEDATA 9).
fn sebastian(t: &mut Timeline) {
    t.sx = 0.104_002_2;
    t.sz = 0.120_257_7;
    t.bc0 = 0.572_012_1;
    t.bb8 = -0.601_288_6;
    t.ex = 0.5;
    t.ez = 2.9;
    t.flip = 1;
    t.life = 1000.0;
    t.ps = [0.0, 5.0, 995.0];
    t.pd = [5.0, 990.0, 5.0];
}

/// Sebastian A's schedule: four keyframes; only the times matter here.
fn sebastian_a() -> Row {
    Row {
        life: 1000.0,
        keyframes: [40.0, 70.0, 120.0, 160.0]
            .iter()
            .map(|&time| crate::breakfile::Keyframe {
                time,
                weights: [0.0; 6],
            })
            .collect(),
    }
}

const DT61: f32 = 0.016_666_668;

#[test]
fn timeline_worked_examples() {
    // 6.1 Building (query_sebastian_1, record 1001).
    let mut t = Timeline::bare();
    sebastian(&mut t);
    t.rows = vec![sebastian_a()];
    t.chosen = vec![Some(0); 4];
    t.clock = 0.766_666_6;
    t.wk = 0.153_333_32;
    t.phase = -1518.7393;
    t.phase_z = -1741.2517;
    t.sk = 0.019_166_665;
    t.durations[0] = [40.0, 10.0, 2.5, 0.0, 0.0, 10.0];
    t.starts[0] = [0.0, 40.0, 50.0, 52.5, 52.5, 52.5];
    t.tick(DT61, None);
    check!(t.clock, 0.783_333_24);
    check!(t.vel, -0.124_838_46);
    check!(t.rate, -1.200_344_4);
    check!(t.c, -2.649_088_9);
    check!(t.phase, -1518.7593);
    check!(t.wk, 0.156_666_65);
    check!(t.sk, 0.019_583_331);
    assert_eq!((t.wphase, t.stage, t.mode), (0, 0, 0));

    // 6.2 Stage 5 (query_sebastian_long_1, record 7288).
    let mut t = Timeline::bare();
    sebastian(&mut t);
    t.rows = vec![sebastian_a()];
    t.chosen = vec![Some(0); 4];
    t.clock = 52.549_37;
    t.wphase = 1;
    t.wk = 0.048_029_66;
    t.stage = 5;
    t.rate = -5.5;
    t.vel = -0.572_012_1;
    t.durations[0] = [40.0, 10.0, 2.5, 0.0, 0.0, 10.0];
    t.starts[0] = [0.0, 40.0, 50.0, 52.5, 52.5, 52.5];
    t.tick(DT61, None);
    check!(t.clock, 52.566_036);
    check!(t.vel, -0.582_412_36);
    check!(t.rate, -5.600_000_4);
    check!(t.wk, 0.048_046_5);
    check!(t.sk, 0.006_603_622_3);
    assert_eq!(t.stage, 5);

    // 6.3 The negative sk begins (query_sebastian_1, record 12443): every
    // keyframe rolled "none", the cursor sits on a zero slot.
    let mut t = Timeline::bare();
    sebastian(&mut t);
    t.rows = vec![sebastian_a()];
    t.chosen = vec![Some(6); 4];
    t.cursor = 4;
    t.clock = 0.999_999_7;
    t.wk = 0.199_999_94;
    t.sk = 0.999_999_7;
    t.durations[0] = [1.0, 10.0, 2.5, 0.0, 0.0, 10.0];
    t.starts[0] = [0.0, 1.0, 11.0, 13.5, 13.5, 13.5];
    t.tick(DT61, None);
    check!(t.clock, 1.016_666_4);
    assert_eq!((t.stage, t.mode, t.cursor), (0, 0, 5));
    assert_eq!(t.sk, 0.0);
    check!(t.durations[0][0], -1.016_666_4);
    let want = [1.016_666_4, 0.0, 10.0, 12.5, 12.5, 12.5];
    for (g, w) in t.starts[0].iter().zip(want) {
        check!(*g, w);
    }
    // From the next tick on, sk is negative and falls.
    t.tick(DT61, None);
    assert!(t.sk < 0.0);

    // 6.4 Wavehouse (query_wavehouse_1, record 3000): no keyframes.
    let mut t = Timeline::bare();
    t.sx = 0.068_508_46;
    t.sz = 0.078_130_91;
    t.bc0 = 0.685_084_6;
    t.bb8 = -0.546_916_4;
    t.ez = 3.0;
    t.flip = 1;
    t.life = 1000.0;
    t.ps = [0.0, 5.0, 995.0];
    t.pd = [5.0, 990.0, 5.0];
    t.rows = vec![Row {
        life: 1000.0,
        keyframes: vec![],
    }];
    t.cursor = 1;
    t.clock = 9.550_026;
    t.wphase = 1;
    t.sk = -8.393_470_8;
    t.durations[0][0] = -1.016_666_4;
    t.starts[0] = [1.016_666_4, 0.0, 10.0, 12.5, 12.5, 12.5];
    t.tick(DT61, None);
    check!(t.clock, 9.566_692_4);
    check!(t.vel, -0.685_084_6);
    check!(t.rate, -10.0);
    check!(t.c, -7.0);
    check!(t.sk, -8.409_863_5);
}

#[test]
fn rolls_follow_the_weights() {
    // FUN_005bddf0: r = draw * f32(1/32767); the first mode whose running
    // sum exceeds r; equality does not win, so weights summing to exactly 1
    // still roll "none" on the top draw.
    let w = [0.5, 0.0, 0.5, 0.0, 0.0, 0.0];
    assert_eq!(roll_keyframe(&w, 0), 0);
    assert_eq!(roll_keyframe(&w, 16383), 0);
    assert_eq!(roll_keyframe(&w, 16384), 2);
    assert_eq!(roll_keyframe(&w, 32767), 6);
    assert_eq!(roll_keyframe(&[0.0; 6], 0), 6);
}

#[test]
fn a_fresh_wave_starts_at_clock_zero() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let setups: Vec<WaveSetup> = (0..3)
        .map(|w| WaveSetup::load(&game, "SEBASTIAN", w).unwrap())
        .collect();
    let refs: Vec<&WaveSetup> = setups.iter().collect();
    let mut t = Timeline::new(&refs, Rolls::Lcg(0x1234)).unwrap();
    t.start(0, None);
    assert_eq!(
        (t.clock, t.wave, t.wphase, t.wk, t.stage),
        (0.0, 0, 0, 0.0, 0)
    );
    assert_eq!(t.life, 1000.0);
    assert_eq!(t.flip, 1);
    assert!(t.mode < 6);
    for _ in 0..600 {
        t.tick(DT, Some(0.0));
    }
    assert_eq!(t.wphase, 1, "the build lasts 5 s");
    t.next_wave(Some(0.0));
    assert_eq!((t.clock, t.wave, t.wphase), (0.0, 1, 0));
    let mut w = WaveGlobals {
        clock: 0.0,
        phase: 0.0,
        rate: 0.0,
        stage: 0,
        break_right: false,
        raw: vec![],
        extra: None,
    };
    t.write(&mut w);
    assert_eq!(w.raw.len(), 52);
    assert_eq!(u32::from_le_bytes(w.raw[32..36].try_into().unwrap()), 1);
    assert!(w.break_right);
}

/// Single steps over a recording, from each record's own words (WAVE_TIMELINE.md
/// "Starting from a record"), skipping the ticks that install a keyframe or
/// start a wave (their rolls are ORACLE-FED; `timelinecheck` feeds them).
#[test]
fn single_steps_match_a_recording() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let snap = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../captures/compare/snap/query_sebastian_1.snap");
    let Ok((header, records)) = crate::snapshot::open(&snap) else {
        eprintln!("SKIP: no query recording");
        return;
    };
    let setups: Vec<WaveSetup> = (0..3)
        .map(|w| WaveSetup::load(&game, "SEBASTIAN", w).unwrap())
        .collect();
    let refs: Vec<&WaveSetup> = setups.iter().collect();
    let frames: Vec<_> = records
        .take(4000)
        .map(|r| frame_from(&header, &r))
        .collect();
    let mut checked = 0;
    for pair in frames.windows(2) {
        let (Some(a), Some(b)) = (&pair[0], &pair[1]) else {
            continue;
        };
        if b.frame != a.frame + 1 {
            continue;
        }
        let mut t = Timeline::from_wave(&refs, &a.wave, Rolls::Lcg(0)).unwrap();
        let before = (t.mode, t.cursor, t.starts[t.mode as usize]);
        t.tick(b.dt, Some(a.rider.body_pos[0]));
        if b.wave.clock == 0.0 || (t.mode, t.cursor, t.starts[t.mode as usize]) != before {
            continue;
        }
        let mut w = a.wave.clone();
        t.write(&mut w);
        assert_eq!(w.raw, b.wave.raw, "frame {}", b.frame);
        let e = |w: &WaveGlobals, o: usize, n: usize| w.extra.as_ref().unwrap()[o..o + n].to_vec();
        assert_eq!(e(&w, 0, 4), e(&b.wave, 0, 4), "c, frame {}", b.frame);
        assert_eq!(
            e(&w, w2::COLS, 200),
            e(&b.wave, w2::COLS, 200),
            "render columns, frame {}",
            b.frame
        );
        checked += 1;
    }
    assert!(checked > 3000, "{checked}");
}

#[test]
fn image_constants_match_the_executable() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let Ok(d) = std::fs::read(game.join("Game/kspsOLD.exe")) else {
        eprintln!("SKIP: no kspsOLD.exe");
        return;
    };
    let img = |va: u32| image_u32(&d, va).expect("file-backed");
    let tables = [
        0x684358u32,
        0x684390,
        0x6843c8,
        0x684400,
        0x684468,
        0x6844d0,
    ];
    for (m, t) in tables.iter().enumerate() {
        for i in 0..6 {
            assert_eq!(
                f32::from_bits(img(t + 4 * i as u32)),
                DURATIONS[m][i],
                "mode {m} D[{i}]"
            );
        }
    }
    for (i, w) in COL_WEIGHTS.iter().enumerate() {
        assert_eq!(f32::from_bits(img(0x684134 + 4 * i as u32)), *w);
    }
    assert_eq!(f32::from_bits(img(0x684170)), FOCUS_WEIGHT);
    assert_eq!(f32::from_bits(img(0x684174)), FOCUS_FRAC);
    assert_eq!(img(0x684334), PROBE_STEPS);
    assert_eq!(f32::from_bits(img(0x6841bc)), BUILD_TIME);
    assert_eq!(f32::from_bits(img(0x6841c0)), CLOSE_TIME);
    assert_eq!(f32::from_bits(img(0x6840e8)), MIN_LIFE);
    assert_eq!(f32::from_bits(img(0x62e364)), crate::breakfile::ROLL_SCALE);
    // The debug switches the tick's formulas assume (section 1).
    for (va, want) in [
        (0x6841f0u32, 0u32),
        (0x6841f4, 0),
        (0x6841f8, 0),
        (0x6842cc, 0),
        (0x6842dc, 0),
        (0x68427c, 0),
        (0x6842ac, 0),
        (0x684294, 0),
        (0x6841cc, 0),
        (0x6842d0, 1),
        (0x6842d4, 1),
        (0x6842d8, 1),
    ] {
        assert_eq!(img(va), want, "flag {va:#x}");
    }
}
