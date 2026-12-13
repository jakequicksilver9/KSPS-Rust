//! Which beaches the ported engine starts, rides and has checked.
//!
//! `beach_census [--game <dir>] [--out FILE] [--ticks 1800] [--seed 7]
//!               [--inputs carve.csv] [--only N[,N...]] [--paddle N]`
//!
//! One row per row of the install's level table (read at run time: no beach
//! name is written here). For each row:
//!
//! - starts: `Session::with_seed(game, id, seed)` returns a session; the
//!   error (or the panic) if not.
//! - carve run: `ticks` ticks of the *carve* input stream end without a
//!   panic. With `--inputs` the stream is a CSV with the columns
//!   `stick_x,stick_y,buttons` (the drift guard's `carve.csv`), replayed as
//!   is. Without it, a fixed script of the same shape: in the lying /
//!   paddling states (5, 6) paddle in (stick up, the stand-up button 1 held
//!   for 30 ticks out of 60); in any other state alternate turns (stick
//!   left / right, 60 ticks each) with the carve button (bit 3) held.
//!   `--paddle N` paddles N ticks (stick up, no button) after each entry to
//!   state 5 or 6 before the stand-up button goes down (held from then on);
//!   the default 0 is the script above.
//! - what the run saw: the first tick in a riding state (`0x4a`, `0x1c`,
//!   `0x3d`), respawns (reseeds), ticks in a state the step does not port,
//!   ticks with a non-finite rider, the most frequent note.
//! - timeline checked: the row's id is in `timeline::CHECKED_BEACHES`.
//! - fallbacks: for every wave slot of the row's level file,
//!   `WaveSetup::load` again, and whether any of its lookups fell back
//!   (the grid file is not the slot's own `wave` column, the slot's break
//!   file is missing, the wave parameter record is not the slot's own, the
//!   level-table row found is not this row). A beach that starts on another
//!   beach's tables starts, but is not that beach.
//!
//! Writes a markdown table (`--out`, else stdout); prints a short summary
//! by row number on stderr.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use ksps_formats::engine::step::ported;
use ksps_formats::engine::timeline::CHECKED_BEACHES;
use ksps_formats::engine::{Inputs, RiderState, Session, WaveSetup};

/// The last panic's message and place, kept by the hook.
static PANIC: Mutex<Option<String>> = Mutex::new(None);

/// One row of the level table, as the census needs it.
struct Level {
    display: String,
    id: String,
    stash: String,
    /// A stash file named after the row's stash column is in the install
    /// (the viewer and the web pack find a beach by it).
    stash_found: bool,
}

/// What the census found for one row.
struct Census {
    starts: Result<(), String>,
    run: Option<Run>,
    load_ms: u128,
    /// One line per wave slot: what its setup resolved to, and whether a
    /// lookup fell back.
    slots: Vec<(String, bool)>,
}

#[derive(Default)]
struct Run {
    panic: Option<String>,
    ticks: usize,
    first_riding: Option<usize>,
    respawns: usize,
    unported: usize,
    nan: usize,
    states: BTreeMap<u32, usize>,
    notes: BTreeMap<String, usize>,
    wave_rows: u32,
}

fn main() {
    let mut out: Option<PathBuf> = None;
    let mut game: Option<PathBuf> = None;
    let mut ticks = 1800usize;
    let mut seed = 7u32;
    let mut inputs: Option<PathBuf> = None;
    let mut only: Option<Vec<usize>> = None;
    let mut paddle = 0usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_else(|| usage(&a));
        match a.as_str() {
            "--out" => out = Some(val().into()),
            "--game" => game = Some(val().into()),
            "--ticks" => ticks = val().parse().unwrap_or_else(|_| usage("--ticks")),
            "--seed" => seed = val().parse().unwrap_or_else(|_| usage("--seed")),
            "--inputs" => inputs = Some(val().into()),
            "--paddle" => paddle = val().parse().unwrap_or_else(|_| usage("--paddle")),
            "--only" => {
                only = Some(
                    val()
                        .split(',')
                        .map(|n| n.trim().parse().unwrap_or_else(|_| usage("--only")))
                        .collect(),
                )
            }
            _ => usage(&a),
        }
    }
    let Some(game) = game.or_else(ksps_formats::engine::testdata::game) else {
        eprintln!("no game install (set KSPS_GAME or pass --game)");
        std::process::exit(1);
    };
    let stream = match &inputs {
        Some(p) => Some(read_inputs(p)),
        None => None,
    };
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
        let c = census(&game, level, row, seed, ticks, paddle, stream.as_deref());
        eprintln!(
            "row:{row} {}; {} of {} slots fell back",
            summary(&c),
            c.slots.iter().filter(|s| s.1).count(),
            c.slots.len()
        );
        results.push((row, level, c));
    }

    let md = report(&results, seed, ticks, inputs.as_deref());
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
    let starting = results.iter().filter(|r| r.2.starts.is_ok()).count();
    let ran = results
        .iter()
        .filter(|r| r.2.run.as_ref().is_some_and(|r| r.panic.is_none()))
        .count();
    let checked = results
        .iter()
        .filter(|r| CHECKED_BEACHES.contains(&r.1.id.to_ascii_uppercase().as_str()))
        .count();
    eprintln!(
        "{} rows: {starting} start, {ran} run {ticks} ticks without a panic, {checked} timeline-checked",
        results.len()
    );
}

fn usage(what: &str) -> ! {
    eprintln!(
        "bad argument {what}\nusage: beach_census [--game DIR] [--out FILE] [--ticks N] [--seed N] [--inputs CSV] [--only N,...]"
    );
    std::process::exit(2);
}

/// The level table, from the first stash under `game` that holds it.
fn level_table(game: &Path) -> Option<Vec<Level>> {
    let mut stack = vec![game.to_path_buf()];
    let mut stashes = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                stashes.push(p);
            }
        }
    }
    // Small stashes first: the table sits in a small one.
    stashes.sort_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX));
    let stems: Vec<String> = stashes
        .iter()
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_ascii_uppercase()))
        .collect();
    for p in stashes {
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        let Ok(stash) = ksps_formats::st2::Stash::parse(&bytes) else {
            continue;
        };
        for entry in &stash.entries {
            let Ok(name) = entry.name() else { continue };
            if !name.to_ascii_uppercase().ends_with("BEACHDATA.DAT") {
                continue;
            }
            let rows = ksps_formats::beachdata::parse(stash.payload(entry).ok()?).ok()?;
            return Some(
                rows.iter()
                    .map(|b| Level {
                        display: b.display_name().to_string(),
                        id: b.id().to_string(),
                        stash: b.stash().to_string(),
                        stash_found: stems.contains(&b.stash().to_ascii_uppercase()),
                    })
                    .collect(),
            );
        }
    }
    None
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

/// The scripted *carve* input for tick `t` in rider state `state`, `prone`
/// ticks after the last entry to state 5 or 6.
fn carve(t: usize, state: u32, prone: usize, paddle: usize) -> Inputs {
    if matches!(state, 5 | 6) {
        let buttons = if paddle == 0 {
            if (t / 30) % 2 == 0 { 1 } else { 0 }
        } else if prone < paddle {
            0
        } else {
            1
        };
        Inputs {
            stick_x: 0.0,
            stick_y: -1.0,
            buttons,
        }
    } else {
        Inputs {
            stick_x: if (t / 60) % 2 == 0 { 1.0 } else { -1.0 },
            stick_y: 0.0,
            buttons: 8,
        }
    }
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

fn census(
    game: &Path,
    level: &Level,
    row: usize,
    seed: u32,
    ticks: usize,
    paddle: usize,
    stream: Option<&[Inputs]>,
) -> Census {
    let t0 = Instant::now();
    let started = catch_unwind(AssertUnwindSafe(|| Session::with_seed(game, &level.id, seed)));
    let load_ms = t0.elapsed().as_millis();
    let mut s = match started {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return Census {
                starts: Err(e.to_string()),
                run: None,
                load_ms,
                slots: slots(game, level, row, 0),
            };
        }
        Err(_) => {
            return Census {
                starts: Err(format!("PANIC: {}", take_panic())),
                run: None,
                load_ms,
                slots: slots(game, level, row, 0),
            };
        }
    };
    let mut run = Run {
        wave_rows: s.setup().beach_rows,
        ..Run::default()
    };
    let done = catch_unwind(AssertUnwindSafe(|| {
        let mut prone = 0usize;
        for t in 0..ticks {
            let state = s.rider().state;
            prone = if matches!(state, 5 | 6) { prone + 1 } else { 0 };
            let input = match stream {
                Some(v) if !v.is_empty() => v[t % v.len()].clone(),
                _ => carve(t, state, prone.saturating_sub(1), paddle),
            };
            s.tick(input);
            run.ticks = t + 1;
            let r = s.rider();
            if run.first_riding.is_none() && matches!(r.state, 0x4a | 0x1c | 0x3d) {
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
        s.seeds().len().saturating_sub(1)
    }));
    match done {
        Ok(respawns) => run.respawns = respawns,
        Err(_) => run.panic = Some(take_panic()),
    }
    let n = run.wave_rows;
    Census {
        starts: Ok(()),
        run: Some(run),
        load_ms,
        slots: slots(game, level, row, n),
    }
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

fn summary(c: &Census) -> String {
    match (&c.starts, &c.run) {
        (Err(e), _) => format!("does not start: {e}"),
        (Ok(()), Some(r)) => match &r.panic {
            Some(p) => format!("starts; panics at tick {}: {p}", r.ticks),
            None => format!(
                "starts ({} ms); {} ticks, riding from {}, {} respawns, {} unported, {} NaN",
                c.load_ms,
                r.ticks,
                r.first_riding.map_or("never".to_string(), |t| t.to_string()),
                r.respawns,
                r.unported,
                r.nan
            ),
        },
        (Ok(()), None) => "starts".to_string(),
    }
}

/// Table cells may not hold a `|` or a line break.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}

fn report(results: &[(usize, &Level, Census)], seed: u32, ticks: usize, inputs: Option<&Path>) -> String {
    let mut md = String::from("# Beach census\n\n");
    let _ = writeln!(
        md,
        "`beach_census`: `Session::with_seed(.., {seed})` on every level-table row, then {ticks} ticks of {}. \
         Untracked: holds the install's beach names.\n",
        match inputs {
            Some(p) => format!("`{}`", p.display()),
            None => "the scripted carve (paddle in states 5/6, else alternate turns with carve held)".to_string(),
        }
    );
    md.push_str(
        "| row | display name | id | stash | stash file | starts | session error | carve run ok | riding from tick | respawns | unported ticks | NaN ticks | wave rows | slots with a fallback | load ms | timeline checked |\n",
    );
    md.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for (row, l, c) in results {
        let checked = CHECKED_BEACHES.contains(&l.id.to_ascii_uppercase().as_str());
        let err = match &c.starts {
            Err(e) => cell(e),
            Ok(()) => String::new(),
        };
        let (ok, riding, respawns, unported, nan, rows) = match &c.run {
            Some(r) => (
                match &r.panic {
                    Some(p) => format!("n (tick {}: {})", r.ticks, cell(p)),
                    None => "y".to_string(),
                },
                r.first_riding.map_or("never".to_string(), |t| t.to_string()),
                r.respawns.to_string(),
                r.unported.to_string(),
                r.nan.to_string(),
                r.wave_rows.to_string(),
            ),
            None => ("-".into(), "-".into(), "-".into(), "-".into(), "-".into(), "-".into()),
        };
        let _ = writeln!(
            md,
            "| {row} | {} | {} | {} | {} | {} | {err} | {ok} | {riding} | {respawns} | {unported} | {nan} | {rows} | {} | {} | {} |",
            cell(&l.display),
            cell(&l.id),
            cell(&l.stash),
            yn(l.stash_found),
            yn(c.starts.is_ok()),
            c.slots.iter().filter(|s| s.1).count(),
            c.load_ms,
            yn(checked)
        );
    }
    md.push_str("\n## Per row: setups, states and notes\n\n");
    for (row, l, c) in results {
        let _ = writeln!(md, "### row {row} ({})\n", cell(&l.id));
        for (line, _) in &c.slots {
            let _ = writeln!(md, "- {}", cell(line));
        }
        let Some(r) = &c.run else {
            md.push('\n');
            continue;
        };
        let states: Vec<String> = r
            .states
            .iter()
            .map(|(s, n)| format!("{s:#x}:{n}"))
            .collect();
        let _ = writeln!(md, "- states (ticks): {}", states.join(" "));
        let mut notes: Vec<(&String, &usize)> = r.notes.iter().collect();
        notes.sort_by(|a, b| b.1.cmp(a.1));
        for (n, k) in notes.iter().take(8) {
            let _ = writeln!(md, "- note x{k}: {}", cell(n));
        }
        md.push('\n');
    }
    md
}
