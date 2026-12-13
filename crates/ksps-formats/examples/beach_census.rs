//! Which beaches the ported engine starts, rides and has checked.
//!
//! `beach_census [--game <dir>] [--out FILE] [--ticks 1800] [--seeds 1,7,13]
//!               [--cap 10800] [--inputs carve.csv] [--only N[,N...]] [--paddle N]`
//!
//! One row per row of the install's level table (read at run time: no beach
//! name is written here). For each row and each seed:
//!
//! - starts: `Session::with_seed(game, id, seed)` returns a session; the
//!   error (or the panic) if not.
//! - carve run: `ticks` ticks of the *carve* input stream end without a
//!   panic. With `--inputs` the stream is a CSV with the columns
//!   `stick_x,stick_y,buttons` (the drift guard's `carve.csv`), replayed as
//!   is. Without it, the script of `common/census_carve.rs`: in the lying /
//!   paddling states (5, 6) stick up with the stand-up button (bit 0) held
//!   30 ticks out of 60; in any other state alternate turns (stick right /
//!   left, 60 ticks each) with the carve button (bit 3) held. `--paddle N`
//!   paddles N ticks (stick up, no button) after each entry to state 5 or 6
//!   before the stand-up button goes down (held from then on).
//! - wave slots: the run goes on past `ticks` (up to `--cap`) until every
//!   wave slot of the level file has been ridden into by a take-off that
//!   ended, so slots 1 and 2 are ticked as well as slot 0 (the session moves
//!   to the next slot at each respawn).
//! - take-offs: each state 5/6 -> 2 step, its slot, its class word
//!   (`trunc(3 ratio)`, `0x168`) and how it ended: rides (a riding state),
//!   late (`0x56`), wipe-out (`0x54`) or another state. "First take-off
//!   rides" is the first ended take-off's outcome.
//! - what the first `ticks` ticks saw: the first tick in a riding state,
//!   respawns, ticks in a state the step does not port, ticks with a
//!   non-finite rider, and the `unported:` notes with their counts.
//! - timeline checked: the row's id is in `timeline::CHECKED_BEACHES`.
//! - fallbacks: for every wave slot of the row's level file,
//!   `WaveSetup::load` again, and whether any of its lookups fell back
//!   (the grid file is not the slot's own `wave` column, the slot's break
//!   file is missing, the wave parameter record is not the slot's own, the
//!   level-table row found is not this row). A beach that starts on another
//!   beach's tables starts, but is not that beach.
//!
//! Writes a markdown table (`--out`, else stdout); prints a short summary
//! by row number on stderr. Per-seed cells are joined with `/` in seed
//! order.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use ksps_formats::engine::step::ported;
use ksps_formats::engine::timeline::CHECKED_BEACHES;
use ksps_formats::engine::{Inputs, RiderState, Session, WaveSetup};

#[path = "common/census_carve.rs"]
mod census_carve;
use census_carve::{Level, Outcome, RIDING, Tracker, carve, level_table};

/// The last panic's message and place, kept by the hook.
static PANIC: Mutex<Option<String>> = Mutex::new(None);

/// What one seed's run found.
#[derive(Default)]
struct Run {
    seed: u32,
    starts: Option<String>,
    load_ms: u128,
    panic: Option<String>,
    ticks: usize,
    first_riding: Option<usize>,
    respawns: usize,
    unported: usize,
    nan: usize,
    states: BTreeMap<u32, usize>,
    notes: BTreeMap<String, usize>,
    wave_rows: u32,
    slot_ticks: BTreeMap<u32, usize>,
    tracker: Tracker,
}

impl Run {
    fn started(&self) -> bool {
        self.starts.is_none()
    }
    fn unported_notes(&self) -> usize {
        self.notes
            .iter()
            .filter(|(k, _)| k.starts_with("unported:"))
            .map(|(_, n)| n)
            .sum()
    }
}

/// What the census found for one row.
struct Census {
    runs: Vec<Run>,
    /// One line per wave slot: what its setup resolved to, and whether a
    /// lookup fell back.
    slots: Vec<(String, bool)>,
}

struct Opts {
    ticks: usize,
    cap: usize,
    paddle: usize,
}

fn main() {
    let mut out: Option<PathBuf> = None;
    let mut game: Option<PathBuf> = None;
    let mut opts = Opts {
        ticks: 1800,
        cap: 10800,
        paddle: 0,
    };
    let mut seeds = vec![1u32, 7, 13];
    let mut inputs: Option<PathBuf> = None;
    let mut only: Option<Vec<usize>> = None;
    let mut args = std::env::args().skip(1);
    let list = |v: String, what: &str| -> Vec<u32> {
        v.split(',')
            .map(|n| n.trim().parse().unwrap_or_else(|_| usage(what)))
            .collect()
    };
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_else(|| usage(&a));
        match a.as_str() {
            "--out" => out = Some(val().into()),
            "--game" => game = Some(val().into()),
            "--ticks" => opts.ticks = val().parse().unwrap_or_else(|_| usage("--ticks")),
            "--cap" => opts.cap = val().parse().unwrap_or_else(|_| usage("--cap")),
            "--seed" | "--seeds" => seeds = list(val(), "--seeds"),
            "--paddle" => opts.paddle = val().parse().unwrap_or_else(|_| usage("--paddle")),
            "--inputs" => inputs = Some(val().into()),
            "--only" => {
                only = Some(list(val(), "--only").into_iter().map(|n| n as usize).collect())
            }
            _ => usage(&a),
        }
    }
    opts.cap = opts.cap.max(opts.ticks);
    let Some(game) = game.or_else(ksps_formats::engine::testdata::game) else {
        eprintln!("no game install (set KSPS_GAME or pass --game)");
        std::process::exit(1);
    };
    let stream = inputs.as_deref().map(read_inputs);
    let Some(levels) = level_table(&game) else {
        eprintln!("no level table under {}", game.display());
        std::process::exit(1);
    };

    std::panic::set_hook(Box::new(|info| {
        let place = info
            .location()
            .map(|l| format!(" at {}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".to_string()
        };
        if let Ok(mut p) = PANIC.lock() {
            *p = Some(format!("{msg}{place}"));
        }
    }));

    let mut results = Vec::new();
    for (row, level) in levels.iter().enumerate() {
        if only.as_ref().is_some_and(|o| !o.contains(&row)) {
            continue;
        }
        let runs: Vec<Run> = seeds
            .iter()
            .map(|&seed| run(&game, level, seed, &opts, stream.as_deref()))
            .collect();
        let n = runs.iter().map(|r| r.wave_rows).max().unwrap_or(0);
        let c = Census {
            slots: slots(&game, level, row, n),
            runs,
        };
        eprintln!("row:{row} {}", summary(&c));
        results.push((row, level, c));
    }

    let md = report(&results, &seeds, &opts, inputs.as_deref());
    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(&p, md) {
                eprintln!("cannot write {}: {e}", p.display());
                std::process::exit(1);
            }
            eprintln!("wrote {}", p.display());
        }
        None => print!("{md}"),
    }
    let all = |f: &dyn Fn(&Run) -> bool| results.iter().filter(|r| r.2.runs.iter().all(f)).count();
    let starting = all(&|r| r.started());
    let ran = all(&|r| r.started() && r.panic.is_none());
    let first = all(&|r| first_outcome(r) == Some(Outcome::Rides));
    let checked = results
        .iter()
        .filter(|r| CHECKED_BEACHES.contains(&r.1.id.to_ascii_uppercase().as_str()))
        .count();
    eprintln!(
        "{} rows, seeds {seeds:?}: {starting} start, {ran} run without a panic, \
         {first} ride their first take-off, {checked} timeline-checked",
        results.len()
    );
}

fn usage(what: &str) -> ! {
    eprintln!(
        "bad argument {what}\nusage: beach_census [--game DIR] [--out FILE] [--ticks N] \
         [--seeds N,...] [--cap N] [--paddle N] [--inputs CSV] [--only N,...]"
    );
    std::process::exit(2);
}

/// `stick_x,stick_y,buttons` rows (a header line is skipped).
fn read_inputs(path: &Path) -> Vec<Inputs> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {e}", path.display());
        std::process::exit(1);
    });
    text.lines()
        .filter_map(|l| {
            let mut f = l.split(',').map(str::trim);
            let x = f.next()?.parse().ok()?;
            let y = f.next()?.parse().ok()?;
            let b = f.next()?;
            let buttons = match b.strip_prefix("0x") {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => b.parse().ok()?,
            };
            Some(Inputs {
                stick_x: x,
                stick_y: y,
                buttons,
            })
        })
        .collect()
}

fn finite(r: &RiderState) -> bool {
    r.pos
        .iter()
        .chain(&r.body_pos)
        .chain(&r.velocity)
        .chain(&r.momentum)
        .all(|v| v.is_finite())
        && r.rot.iter().flatten().all(|v| v.is_finite())
}

fn take_panic() -> String {
    PANIC
        .lock()
        .ok()
        .and_then(|mut p| p.take())
        .unwrap_or_else(|| "panic (no message)".to_string())
}

fn first_outcome(r: &Run) -> Option<Outcome> {
    r.tracker.first().and_then(|k| k.outcome)
}

/// Every slot `0..wave_rows` has an ended take-off.
fn slots_covered(r: &Run) -> bool {
    (0..r.wave_rows).all(|s| {
        r.tracker
            .takeoffs
            .iter()
            .any(|k| k.slot == s && k.outcome.is_some())
    })
}

fn run(game: &Path, level: &Level, seed: u32, opts: &Opts, stream: Option<&[Inputs]>) -> Run {
    let mut run = Run {
        seed,
        ..Run::default()
    };
    let t0 = Instant::now();
    let started = catch_unwind(AssertUnwindSafe(|| Session::with_seed(game, &level.id, seed)));
    run.load_ms = t0.elapsed().as_millis();
    let mut s = match started {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            run.starts = Some(e.to_string());
            return run;
        }
        Err(_) => {
            run.starts = Some(format!("PANIC: {}", take_panic()));
            return run;
        }
    };
    run.wave_rows = s.setup().beach_rows;
    // `CENSUS_TRACE=1`: every state change on stderr.
    let trace = std::env::var_os("CENSUS_TRACE").is_some();
    run.tracker.begin(s.rider().state);
    let done = catch_unwind(AssertUnwindSafe(|| {
        let mut prone = 0usize;
        for t in 0..opts.cap {
            if t >= opts.ticks && slots_covered(&run) {
                break;
            }
            if t == opts.ticks {
                run.respawns = s.seeds().len().saturating_sub(1);
            }
            let state = s.rider().state;
            prone = if matches!(state, 5 | 6) { prone + 1 } else { 0 };
            let input = match stream {
                Some(v) if !v.is_empty() => v[t % v.len()].clone(),
                _ => carve(t, state, prone.saturating_sub(1), opts.paddle),
            };
            let slot = s.timeline().wave;
            *run.slot_ticks.entry(slot).or_default() += 1;
            s.tick(input);
            run.ticks = t + 1;
            let r = s.rider();
            run.tracker.after(t + 1, slot, r);
            if trace && r.state != state {
                eprintln!("  seed {seed} t{} slot {slot}: {state:#x} -> {:#x}", t + 1, r.state);
            }
            if t >= opts.ticks {
                continue;
            }
            if run.first_riding.is_none() && RIDING.contains(&r.state) {
                run.first_riding = Some(t + 1);
            }
            *run.states.entry(r.state).or_default() += 1;
            if !ported(r.state) {
                run.unported += 1;
            }
            if !finite(r) {
                run.nan += 1;
            }
            for n in s.notes() {
                let key = if n.starts_with("not ported: state") {
                    "not ported: state".to_string()
                } else {
                    n.clone()
                };
                *run.notes.entry(key).or_default() += 1;
            }
        }
        if run.ticks <= opts.ticks {
            run.respawns = s.seeds().len().saturating_sub(1);
        }
    }));
    if done.is_err() {
        run.panic = Some(take_panic());
    }
    run
}

/// Each wave slot's setup (`n` slots; 0 = as many as load, at least one
/// tried): the files and record it resolved to, and whether one fell back.
fn slots(game: &Path, level: &Level, row: usize, n: u32) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut k = 0u32;
    loop {
        if n > 0 && k >= n {
            break;
        }
        let got = catch_unwind(AssertUnwindSafe(|| WaveSetup::load(game, &level.id, k)));
        let setup = match got {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                out.push((format!("slot {k}: no setup: {e}"), true));
                break;
            }
            Err(_) => {
                out.push((format!("slot {k}: PANIC: {}", take_panic()), true));
                break;
            }
        };
        let own_grid = setup
            .wave_file
            .eq_ignore_ascii_case(&format!("{}.WAVE", setup.row.wave));
        let has_break = setup.breaks.is_some();
        let rec = setup.wavedata.as_ref().map_or("", |r| r.name.as_str());
        let own_rec = rec.eq_ignore_ascii_case(&setup.row.wavedata);
        let own_row = setup.level == Some(row as u32);
        let fell = !(own_grid && has_break && own_rec && own_row);
        out.push((
            format!(
                "slot {k}: grid `{}` -> `{}`{}; break `{}`{}; wavedata `{}` -> `{rec}`{}; level row {:?}{}; grid {}x{}, scale {}, life {}",
                setup.row.wave,
                setup.wave_file,
                if own_grid { "" } else { " (FALLBACK)" },
                setup.row.brk,
                if has_break { "" } else { " (MISSING)" },
                setup.row.wavedata,
                if own_rec { "" } else { " (FALLBACK)" },
                setup.level,
                if own_row { "" } else { " (NOT THIS ROW)" },
                setup.cols,
                setup.rows,
                setup.row.scale,
                setup.row.life,
            ),
            fell,
        ));
        k += 1;
        if n == 0 && k >= setup.beach_rows {
            break;
        }
    }
    out
}

fn yn(b: bool) -> &'static str {
    if b { "y" } else { "n" }
}

fn outcome_cell(o: Option<Outcome>) -> String {
    match o {
        Some(Outcome::Rides) => "y".into(),
        Some(Outcome::Late) => "n (late)".into(),
        Some(Outcome::Wipe) => "n (wipe)".into(),
        Some(Outcome::Other(s)) => format!("n ({s:#x})"),
        None => "-".into(),
    }
}

/// Per-seed values joined with `/`.
fn per_seed(c: &Census, f: impl Fn(&Run) -> String) -> String {
    c.runs.iter().map(f).collect::<Vec<_>>().join("/")
}

/// Per slot: ticks run there, and take-offs that rode out of those that
/// ended, summed over the seeds.
fn slot_cells(c: &Census) -> (String, String) {
    let mut ticks: BTreeMap<u32, usize> = BTreeMap::new();
    let mut rides: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
    for r in &c.runs {
        for (s, n) in &r.slot_ticks {
            *ticks.entry(*s).or_default() += n;
        }
        for k in &r.tracker.takeoffs {
            if let Some(o) = k.outcome {
                let e = rides.entry(k.slot).or_default();
                e.1 += 1;
                if o == Outcome::Rides {
                    e.0 += 1;
                }
            }
        }
    }
    let t = ticks
        .iter()
        .map(|(s, n)| format!("{s}:{n}"))
        .collect::<Vec<_>>()
        .join(" ");
    let r = rides
        .iter()
        .map(|(s, (a, b))| format!("{s}:{a}/{b}"))
        .collect::<Vec<_>>()
        .join(" ");
    (t, r)
}

fn summary(c: &Census) -> String {
    if let Some(e) = c.runs.iter().find_map(|r| r.starts.as_ref()) {
        return format!("does not start: {e}");
    }
    if let Some(r) = c.runs.iter().find(|r| r.panic.is_some()) {
        return format!(
            "starts; seed {} panics at tick {}: {}",
            r.seed,
            r.ticks,
            r.panic.as_deref().unwrap_or("")
        );
    }
    let (ticks, rides) = slot_cells(c);
    format!(
        "starts; first take-off rides {}; riding from {}; slot ticks {ticks}; rides/take-offs {rides}; \
         {} unported notes; {} unported ticks; {} NaN; {} of {} slots fell back",
        per_seed(c, |r| yn(first_outcome(r) == Some(Outcome::Rides)).into()),
        per_seed(c, |r| r.first_riding.map_or("never".into(), |t| t.to_string())),
        per_seed(c, |r| r.unported_notes().to_string()),
        c.runs.iter().map(|r| r.unported).sum::<usize>(),
        c.runs.iter().map(|r| r.nan).sum::<usize>(),
        c.slots.iter().filter(|s| s.1).count(),
        c.slots.len()
    )
}

/// Table cells may not hold a `|` or a line break.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}

fn report(results: &[(usize, &Level, Census)], seeds: &[u32], opts: &Opts, inputs: Option<&Path>) -> String {
    let mut md = String::from("# Beach census\n\n");
    let _ = writeln!(
        md,
        "`beach_census`: `Session::with_seed` on every level-table row with seeds {seeds:?} \
         (per-seed cells joined with `/` in that order), then {} ticks of {}, continued up to {} \
         ticks until every wave slot has an ended take-off. Untracked: holds the install's beach names.\n",
        opts.ticks,
        match inputs {
            Some(p) => format!("`{}`", p.display()),
            None if opts.paddle > 0 => format!(
                "the scripted carve with `--paddle {}` (paddle that long in states 5/6, then stand)",
                opts.paddle
            ),
            None => "the scripted carve (states 5/6: stand-up 30 of 60 ticks; else alternate turns with carve held)".to_string(),
        },
        opts.cap
    );
    md.push_str(
        "| row | display name | id | stash | stash file | starts | session error | carve run ok | \
         first take-off rides | first take-off class | riding from tick | respawns | unported ticks | \
         unported notes | NaN ticks | wave rows | slot ticks | rides/take-offs per slot | \
         slots with a fallback | load ms | timeline checked |\n",
    );
    md.push_str(&format!("|{}\n", " --- |".repeat(21)));
    for (row, l, c) in results {
        let checked = CHECKED_BEACHES.contains(&l.id.to_ascii_uppercase().as_str());
        let err = c
            .runs
            .iter()
            .find_map(|r| r.starts.as_ref())
            .map(|e| cell(e))
            .unwrap_or_default();
        let ok = per_seed(c, |r| {
            if !r.started() {
                "-".into()
            } else {
                match &r.panic {
                    Some(p) => format!("n (tick {}: {})", r.ticks, cell(p)),
                    None => "y".into(),
                }
            }
        });
        let (slot_ticks, slot_rides) = slot_cells(c);
        let _ = writeln!(
            md,
            "| {row} | {} | {} | {} | {} | {} | {err} | {ok} | {} | {} | {} | {} | {} | {} | {} | {} | {slot_ticks} | {slot_rides} | {} | {} | {} |",
            cell(&l.display),
            cell(&l.id),
            cell(&l.stash),
            yn(l.stash_found),
            yn(c.runs.iter().all(Run::started)),
            per_seed(c, |r| outcome_cell(first_outcome(r))),
            per_seed(c, |r| r.tracker.first().map_or("-".into(), |k| k.class.to_string())),
            per_seed(c, |r| r.first_riding.map_or("never".into(), |t| t.to_string())),
            per_seed(c, |r| r.respawns.to_string()),
            per_seed(c, |r| r.unported.to_string()),
            per_seed(c, |r| r.unported_notes().to_string()),
            per_seed(c, |r| r.nan.to_string()),
            per_seed(c, |r| r.wave_rows.to_string()),
            c.slots.iter().filter(|s| s.1).count(),
            per_seed(c, |r| r.load_ms.to_string()),
            yn(checked)
        );
    }
    md.push_str("\n## Per row: setups, take-offs, states and notes\n\n");
    for (row, l, c) in results {
        let _ = writeln!(md, "### row {row} ({})\n", cell(&l.id));
        for (line, _) in &c.slots {
            let _ = writeln!(md, "- {}", cell(line));
        }
        for r in &c.runs {
            if !r.started() {
                continue;
            }
            let _ = writeln!(md, "- seed {}: {} ticks run", r.seed, r.ticks);
            let ks: Vec<String> = r
                .tracker
                .takeoffs
                .iter()
                .take(12)
                .map(|k| {
                    format!(
                        "t{} slot {} class {} {}",
                        k.tick,
                        k.slot,
                        k.class,
                        outcome_cell(k.outcome)
                    )
                })
                .collect();
            let _ = writeln!(md, "  - take-offs: {}", ks.join("; "));
            let states: Vec<String> = r
                .states
                .iter()
                .map(|(s, n)| format!("{s:#x}:{n}"))
                .collect();
            let _ = writeln!(md, "  - states in the first {} ticks: {}", opts.ticks, states.join(" "));
            let mut notes: Vec<(&String, &usize)> = r
                .notes
                .iter()
                .filter(|(k, _)| k.starts_with("unported:") || k.starts_with("not ported"))
                .collect();
            notes.sort_by(|a, b| b.1.cmp(a.1));
            for (n, k) in notes {
                let _ = writeln!(md, "  - unported note x{k}: {}", cell(n));
            }
        }
        md.push('\n');
    }
    md
}
