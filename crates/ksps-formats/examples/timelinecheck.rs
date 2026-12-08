//! Check the ported wave timeline (`engine::timeline`) against recordings.
//!
//! ```text
//! timelinecheck <snap>... --game <dir> [--no-render]
//! ```
//!
//! A port of `tools/compare/checks/timeline/timeline_check.py`. For each
//! file, two checks:
//!
//! - **single**: every consecutive pair of records: the timeline rebuilt from
//!   record N alone (`Timeline::from_wave`), one tick with record N+1's `dt`
//!   (and, where N+1 shows a wave start, the respawn's `next_wave`),
//!   compared with record N+1;
//! - **free**: each run of consecutive records started from its first record
//!   and ticked with nothing reloaded to its end, through every wave start
//!   (a whole life and more).
//!
//! Compared: the 13 `wave` words, `c` (wave2 `+0`), the six stage starts of
//! all six mode objects, the 50 render columns (wave2 `+8`, unless
//! `--no-render`), and at each wave build the six mode column distributions
//! (exactly). Everything the timeline uses comes from the shipped files
//! (`WaveSetup::load`); the inputs from outside are the `dt`, the respawn
//! moments (a record whose clock is 0 after one that is not), the active
//! body's x, and the rolls.
//!
//! ORACLE-FED: the roll outcomes. The game reseeds its generator from
//! `QueryPerformanceCounter` at every respawn and other code draws from it,
//! so at each install the checker reads back from the recording which
//! keyframe was installed and its mode (as `timeline_check.py` does). Every
//! outcome fed is checked to be possible under the `.BREAK` weights, and for
//! break record 0 against the rolled modes the recording holds.
//!
//! Exit status 1 if anything differs by more than 1e-6.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ksps_formats::engine::timeline::{
    self, COLUMNS, Dist, RollQuery, Rolls, Timeline, match_install, roll_keyframe, w2,
};
use ksps_formats::engine::{Frame, WaveSetup, frame_from};
use ksps_formats::snapshot;

const TOL: f64 = 1e-6;
/// The six mode objects' addresses (WAVE_QUERY.md): the recorded
/// distributions' pointers are relative to them.
const MODE_OBJ: [u32; 6] = [0x92bcd8, 0x90d5f0, 0x92c370, 0x951fd0, 0x951bf8, 0x90e0d0];
const WORDS: [&str; 13] = [
    "clock", "wphase", "wk", "phase", "phase_z", "rate", "vel", "life", "wave", "stage", "sk",
    "mode", "flip",
];
const INT_WORDS: [usize; 5] = [1, 8, 9, 11, 12];

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn extra(f: &Frame) -> &[u8] {
    f.wave.extra.as_deref().expect("wave2")
}
fn word(f: &Frame, i: usize) -> u32 {
    u32_at(&f.wave.raw, 4 * i)
}
fn starts(f: &Frame, m: usize) -> [f32; 6] {
    let o = w2::MODES + w2::MODE_SIZE * m + w2::STARTS;
    std::array::from_fn(|i| f32_at(extra(f), o + 4 * i))
}

/// The recorded distribution of mode `m` (object `+0x20`: n, x*, w*, v*;
/// the arrays lie inside the object).
fn recorded_dist(f: &Frame, m: usize) -> Dist {
    let o = w2::MODES + w2::MODE_SIZE * m;
    let e = extra(f);
    let n = u32_at(e, o + 0x20) as usize;
    let rd = |p: u32, c: usize| -> Vec<f32> {
        let at = o + p.wrapping_sub(MODE_OBJ[m]) as usize;
        (0..c).map(|i| f32_at(e, at + 4 * i)).collect()
    };
    let (px, pw, pv) = (
        u32_at(e, o + 0x24),
        u32_at(e, o + 0x28),
        u32_at(e, o + 0x2c),
    );
    if n == 0 || n > 64 {
        return Dist::default();
    }
    Dist {
        x: rd(px, n),
        w: rd(pw, n - 1),
        v: rd(pv, n - 1),
    }
}

/// The roll oracle (ORACLE-FED), shared with the timeline's `Rolls::Fed`.
struct Oracle {
    frames: Rc<Vec<Option<Frame>>>,
    /// Install events: a record where the current mode or its first two
    /// stage starts change, or a wave starts: (clock, mode, S0, S1).
    events: HashMap<usize, (f32, u32, f32, f32)>,
    times: Vec<Vec<f32>>,
    weights: Vec<Vec<[f32; 6]>>,
    k: Cell<usize>,
    issues: RefCell<Vec<String>>,
    possible: RefCell<HashMap<[u32; 6], Vec<u32>>>,
    n_fed: Cell<usize>,
    impossible: RefCell<Vec<(usize, usize, u32)>>,
    rec0_same: Cell<usize>,
    rec0_diff: RefCell<Vec<(usize, usize, u32, u32)>>,
}

impl Oracle {
    fn roll(&self, q: RollQuery) -> u32 {
        let k = self.k.get();
        let Some(&ev) = self.events.get(&k) else {
            self.issues
                .borrow_mut()
                .push(format!("record {k}: install with no recorded install"));
            return 6;
        };
        let w = q.wave as usize;
        let times = &self.times[w];
        let (clock, mode, s0, s1) = ev;
        let Some(js) = match_install(times, q.keyframe, clock, mode, s0, s1) else {
            self.issues
                .borrow_mut()
                .push(format!("record {k}: recorded install matches no keyframe"));
            return mode;
        };
        let out = if q.keyframe < js { 6 } else { mode };
        self.n_fed.set(self.n_fed.get() + 1);
        let wts = self.weights[w][q.keyframe];
        let key = wts.map(f32::to_bits);
        let mut cache = self.possible.borrow_mut();
        let ok = cache
            .entry(key)
            .or_insert_with(|| {
                let mut o: Vec<u32> = Vec::new();
                for d in 0..32768 {
                    let r = roll_keyframe(&wts, d);
                    if !o.contains(&r) {
                        o.push(r);
                    }
                    if o.len() == 7 {
                        break;
                    }
                }
                o
            })
            .contains(&out);
        if !ok {
            self.impossible.borrow_mut().push((k, q.keyframe, out));
        }
        if w == 0 && q.keyframe <= 4 {
            if let Some(f) = &self.frames[k] {
                let o = w2::MODES + w2::MODE_SIZE + 0x26c + 0x20 * q.keyframe;
                let rec = u32_at(extra(f), o);
                if rec == out {
                    self.rec0_same.set(self.rec0_same.get() + 1);
                } else {
                    self.rec0_diff.borrow_mut().push((k, q.keyframe, out, rec));
                }
            }
        }
        out
    }
}

#[derive(Default, Clone)]
struct Worst(BTreeMap<String, f64>);

impl Worst {
    fn add(&mut self, k: &str, d: f64) {
        let e = self.0.entry(k.to_string()).or_insert(0.0);
        if d > *e || d.is_nan() {
            *e = d;
        }
    }
    fn merge(&mut self, o: &Worst) {
        for (k, v) in &o.0 {
            self.add(k, *v);
        }
    }
    fn max(&self) -> f64 {
        self.0
            .values()
            .fold(0.0, |a, &b| if b.is_nan() { f64::NAN } else { a.max(b) })
    }
    fn show(&self) -> String {
        let nz: Vec<String> = self
            .0
            .iter()
            .filter(|(_, v)| **v > 0.0 || v.is_nan())
            .map(|(k, v)| format!("{k} {v:.1e}"))
            .collect();
        if nz.is_empty() {
            "0 (bit-exact)".into()
        } else {
            nz.join(", ")
        }
    }
}

fn compare(
    t: &Timeline,
    w: &mut ksps_formats::engine::WaveGlobals,
    f: &Frame,
    render: bool,
) -> Worst {
    t.write(w);
    let mut e = Worst::default();
    for (i, name) in WORDS.iter().enumerate() {
        let (a, b) = (u32_at(&w.raw, 4 * i), word(f, i));
        let d = if INT_WORDS.contains(&i) {
            (a as f64 - b as f64).abs()
        } else {
            (f32::from_bits(a) as f64 - f32::from_bits(b) as f64).abs()
        };
        e.add(name, d);
    }
    let (we, fe) = (w.extra.as_deref().unwrap(), extra(f));
    e.add("c", (f32_at(we, 0) as f64 - f32_at(fe, 0) as f64).abs());
    let mut s = 0.0f64;
    for m in 0..6 {
        for i in 0..6 {
            let o = w2::MODES + w2::MODE_SIZE * m + w2::STARTS + 4 * i;
            s = s.max((f32_at(we, o) as f64 - f32_at(fe, o) as f64).abs());
        }
    }
    e.add("starts", s);
    if render {
        let mut c = 0.0f64;
        for i in 0..COLUMNS {
            let o = w2::COLS + 4 * i;
            c = c.max((f32_at(we, o) as f64 - f32_at(fe, o) as f64).abs());
        }
        e.add("cols", c);
    }
    e
}

struct FileResult {
    beach: String,
    single: Worst,
    single_pairs: usize,
    single_bad: usize,
    free: Worst,
    free_runs: usize,
    free_steps: usize,
    free_bad: usize,
    wave_starts: usize,
    dist_bad: Vec<(usize, Vec<usize>)>,
    ok: bool,
}

fn run_file(
    path: &Path,
    game: &Path,
    render: bool,
    setups: &mut HashMap<String, Vec<WaveSetup>>,
) -> Option<FileResult> {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let (header, records) = match snapshot::open(path) {
        Ok(x) => x,
        Err(e) => {
            // KSPS_REQUIRE_DATA=1 turns this into a failure.
            ksps_formats::engine::testdata::skip(&format!("{name}: {e}"));
            return None;
        }
    };
    if !header.regions.iter().any(|r| r.name == "wave2") {
        eprintln!("{name}: no wave2 region, skipped");
        return None;
    }
    let beach = header.beach.to_ascii_uppercase();
    let ss = setups.entry(beach.clone()).or_insert_with(|| {
        let first = WaveSetup::load(game, &beach, 0).expect("load wave 0");
        let mut v = vec![first];
        for w in 1..v[0].beach_rows {
            v.push(WaveSetup::load(game, &beach, w).expect("load wave"));
        }
        v
    });
    let refs: Vec<&WaveSetup> = ss.iter().collect();
    let frames: Rc<Vec<Option<Frame>>> =
        Rc::new(records.map(|r| frame_from(&header, &r)).collect());
    let n = frames.len();
    let has = |k: usize| frames[k].as_ref().is_some_and(|f| f.wave.extra.is_some());
    let fr = |k: usize| frames[k].as_ref().unwrap();

    // Break record 0 overlaps the BigRush window from +0x260: its count
    // (+0x268) and keyframes j < 4 must be the parsed row-0 .BREAK.
    let k0 = (0..n).find(|&k| has(k))?;
    let kf0: Vec<_> = ss[0]
        .breaks
        .as_ref()
        .map(|b| b.keyframes.clone())
        .unwrap_or_default();
    let o = w2::MODES + w2::MODE_SIZE;
    let e0 = extra(fr(k0));
    let cnt = u32_at(e0, o + 0x268) as usize;
    let mut ok = true;
    if cnt != kf0.len() {
        println!(
            "{name}: break record 0 count {cnt}, .BREAK row 0 has {}",
            kf0.len()
        );
        ok = false;
    }
    for (j, k) in kf0.iter().enumerate().take(cnt.min(4)) {
        let at = o + 0x270 + 0x20 * j;
        let t = f32_at(e0, at);
        let wts: [f32; 6] = std::array::from_fn(|i| f32_at(e0, at + 4 + 4 * i));
        if t != k.time || wts != k.weights {
            println!(
                "{name}: break record 0 keyframe {j} ({t}, {wts:?}) differs from the file {k:?}"
            );
            ok = false;
        }
    }

    let mut events = HashMap::new();
    let mut prev: Option<(u32, [f32; 6], f32)> = None;
    for k in 0..n {
        if !has(k) {
            prev = None;
            continue;
        }
        let f = fr(k);
        let m = word(f, 11);
        let st = starts(f, m as usize);
        let clock = f.wave.clock;
        if let Some((pm, pst, pclock)) = prev {
            if m != pm || st[..2] != pst[..2] || (clock == 0.0 && pclock != 0.0) {
                events.insert(k, (clock, m, st[0], st[1]));
            }
        }
        prev = Some((m, st, clock));
    }
    let oracle = Rc::new(Oracle {
        frames: frames.clone(),
        events,
        times: ss
            .iter()
            .map(|s| {
                s.breaks
                    .as_ref()
                    .map(|b| b.keyframes.iter().map(|k| k.time).collect())
                    .unwrap_or_default()
            })
            .collect(),
        weights: ss
            .iter()
            .map(|s| {
                s.breaks
                    .as_ref()
                    .map(|b| b.keyframes.iter().map(|k| k.weights).collect())
                    .unwrap_or_default()
            })
            .collect(),
        k: Cell::new(0),
        issues: RefCell::new(Vec::new()),
        possible: RefCell::new(HashMap::new()),
        n_fed: Cell::new(0),
        impossible: RefCell::new(Vec::new()),
        rec0_same: Cell::new(0),
        rec0_diff: RefCell::new(Vec::new()),
    });
    let fed = || {
        let o = oracle.clone();
        Rolls::Fed(Box::new(move |q| o.roll(q)))
    };
    let wave_start_at = |k: usize| {
        k > 0 && has(k) && has(k - 1) && fr(k).wave.clock == 0.0 && fr(k - 1).wave.clock != 0.0
    };

    // Contiguous segments.
    let mut segs = Vec::new();
    let mut a: Option<usize> = None;
    for k in 0..n {
        let cont = a.is_some() && has(k) && has(k - 1) && fr(k).frame == fr(k - 1).frame + 1;
        if !cont {
            if let Some(s) = a {
                if k - s > 1 {
                    segs.push((s, k));
                }
            }
            a = has(k).then_some(k);
        }
    }
    if let Some(s) = a {
        if n - s > 1 {
            segs.push((s, n));
        }
    }

    let step = |t: &mut Timeline, k: usize| {
        oracle.k.set(k);
        let (p, c) = (fr(k - 1), fr(k));
        let bx = render.then_some(p.rider.body_pos[0]);
        t.tick(c.dt, bx);
        if wave_start_at(k) {
            // The respawn (FUN_005bdfd0(1) -> FUN_005be040), after the tick;
            // the table is recomputed with the respawned body.
            t.next_wave(render.then_some(c.rider.body_pos[0]));
        }
    };

    // Single steps.
    let (mut single, mut pairs, mut sbad) = (Worst::default(), 0, 0);
    let mut firsts = Vec::new();
    for &(s, e) in &segs {
        for k in s + 1..e {
            oracle.k.set(k - 1);
            let mut t = match Timeline::from_wave(&refs, &fr(k - 1).wave, fed()) {
                Ok(t) => t,
                Err(err) => {
                    println!("{name}: record {}: {err}", k - 1);
                    ok = false;
                    continue;
                }
            };
            if render {
                t.cols = vec![0.0];
            }
            step(&mut t, k);
            let mut w = fr(k - 1).wave.clone();
            let d = compare(&t, &mut w, fr(k), render);
            pairs += 1;
            if d.max() > TOL || d.max().is_nan() {
                sbad += 1;
                if firsts.len() < 5 {
                    firsts.push((k, d.show()));
                }
            }
            single.merge(&d);
        }
    }
    ok &= sbad == 0;
    println!(
        "{name}  single: {pairs} pairs, {sbad} over 1e-6, worst {}",
        single.show()
    );
    for (k, d) in &firsts {
        println!("    record {k}: {d}");
    }

    // Free runs.
    let (mut free, mut steps, mut fbad, mut starts_n) = (Worst::default(), 0, 0, 0);
    let mut dist_bad = Vec::new();
    let mut firsts = Vec::new();
    let check_dists = |t: &Timeline, k: usize| -> Vec<usize> {
        let b = t.builds[t.wave as usize].as_ref().unwrap();
        (0..6)
            .filter(|&m| b.dists[m] != recorded_dist(fr(k), m))
            .collect()
    };
    for &(s, e) in &segs {
        oracle.k.set(s);
        let Ok(mut t) = Timeline::from_wave(&refs, &fr(s).wave, fed()) else {
            ok = false;
            continue;
        };
        if render {
            t.cols = vec![0.0];
        }
        let d = check_dists(&t, s);
        if !d.is_empty() {
            dist_bad.push((s, d));
        }
        let mut w = fr(s).wave.clone();
        for k in s + 1..e {
            step(&mut t, k);
            if wave_start_at(k) {
                starts_n += 1;
                let d = check_dists(&t, k);
                if !d.is_empty() {
                    dist_bad.push((k, d));
                }
            }
            let d = compare(&t, &mut w, fr(k), render);
            steps += 1;
            if d.max() > TOL || d.max().is_nan() {
                fbad += 1;
                if firsts.len() < 5 {
                    firsts.push((k, d.show()));
                }
            }
            free.merge(&d);
        }
    }
    let issues = oracle.issues.borrow().clone();
    ok &= fbad == 0 && dist_bad.is_empty() && issues.is_empty();
    println!(
        "{name}  free:   {} runs, {steps} records ticked, {starts_n} wave starts, {fbad} over 1e-6, worst {}; mode distributions {}",
        segs.len(),
        free.show(),
        if dist_bad.is_empty() {
            "exact".to_string()
        } else {
            format!("DIFFER {:?}", &dist_bad[..dist_bad.len().min(3)])
        }
    );
    for (k, d) in &firsts {
        println!("    record {k}: {d}");
    }
    for x in issues.iter().take(5) {
        println!("    roll oracle: {x}");
    }
    let imp = oracle.impossible.borrow();
    let r0d = oracle.rec0_diff.borrow();
    ok &= imp.is_empty() && r0d.is_empty();
    println!(
        "{name}  rolls (ORACLE-FED): {} outcomes read back, {} impossible under the .BREAK weights; break record 0: {} agree with the recorded rolled modes, {} differ",
        oracle.n_fed.get(),
        imp.len(),
        oracle.rec0_same.get(),
        r0d.len()
    );
    Some(FileResult {
        beach,
        single,
        single_pairs: pairs,
        single_bad: sbad,
        free,
        free_runs: segs.len(),
        free_steps: steps,
        free_bad: fbad,
        wave_starts: starts_n,
        dist_bad,
        ok,
    })
}

fn main() {
    let mut files = Vec::new();
    let mut game: Option<PathBuf> = None;
    let mut render = true;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--game" => game = Some(args.next().expect("--game <dir>").into()),
            "--no-render" => render = false,
            _ => files.push(a),
        }
    }
    let Some(game) = game.filter(|_| !files.is_empty()) else {
        eprintln!("usage: timelinecheck <snap>... --game <dir> [--no-render]");
        std::process::exit(2);
    };
    let _ = timeline::DT;
    let mut setups = HashMap::new();
    let mut ok = true;
    let mut per_beach: BTreeMap<
        String,
        (
            Worst,
            Worst,
            usize,
            usize,
            usize,
            usize,
            usize,
            usize,
            usize,
        ),
    > = BTreeMap::new();
    for f in &files {
        let Some(r) = run_file(Path::new(f), &game, render, &mut setups) else {
            continue;
        };
        ok &= r.ok;
        let e = per_beach.entry(r.beach.clone()).or_default();
        e.0.merge(&r.single);
        e.1.merge(&r.free);
        e.2 += r.single_pairs;
        e.3 += r.single_bad;
        e.4 += r.free_runs;
        e.5 += r.free_steps;
        e.6 += r.free_bad;
        e.7 += r.wave_starts;
        e.8 += r.dist_bad.len();
    }
    println!("\nper beach:");
    for (b, (s, fr, sp, sb, runs, st, fb, ws, db)) in &per_beach {
        println!(
            "  {b}: single {sp} pairs, {sb} over 1e-6, worst {}",
            s.show()
        );
        println!(
            "  {b}: free {runs} runs, {st} ticks, {ws} wave starts, {fb} over 1e-6, worst {}; distribution mismatches {db}",
            fr.show()
        );
    }
    println!("{}", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}
