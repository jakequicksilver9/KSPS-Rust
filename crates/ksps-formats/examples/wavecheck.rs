//! Score the ported wave surface query against the real game's recordings.
//!
//! ```text
//! wavecheck <snap>... [--game <dir>] [--out captures/compare/wavecheck.md] [--worst N]
//! ```
//!
//! For every record whose `wave2` region shows a fresh main query call, the
//! port is run on the tap's request (`P`, `warm`, `on_water`, `d1`, `d2`),
//! the previous record's main record (warm start) and the previous record's
//! iteration cap, and its outputs are compared with what the game wrote.
//! Tables per beach and per recorded zone; footer counts what was skipped.
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ksps_formats::engine::surface::{self, Check, Skip, WaveSetup};
use ksps_formats::engine::{Frame, frame_from};
use ksps_formats::snapshot;

#[derive(Default)]
struct Group {
    n: usize,
    zone_ok: usize,
    vetoed: usize,
    restored: usize,
    sp: Vec<f32>,
    nd: Vec<f32>,
    wv: Vec<f32>,
    t: Vec<f32>,
    line: Vec<f32>,
    qp: Vec<f32>,
    line_exact: usize,
    ok_agree: usize,
}

impl Group {
    fn add(&mut self, c: &Check) {
        self.n += 1;
        self.zone_ok += usize::from(c.zone_agrees);
        self.vetoed += usize::from(c.vetoed);
        self.restored += usize::from(c.restored);
        self.sp.push(c.surface_point_err);
        self.nd.push(c.normal_deg);
        self.wv.push(c.water_velocity_err);
        self.t.push(c.t_err);
        self.line.push(c.line_err);
        self.qp.push(c.query_point_err);
        self.line_exact += usize::from(c.line_err == 0.0);
        self.ok_agree += usize::from(c.ok_recorded == c.ok_computed);
    }
}

fn pct(v: &[f32], q: f64) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    let mut s: Vec<f32> = v
        .iter()
        .map(|x| if x.is_nan() { f32::INFINITY } else { *x })
        .collect();
    s.sort_by(f32::total_cmp);
    s[(((s.len() - 1) as f64) * q).round() as usize]
}

fn main() {
    let mut snaps = Vec::new();
    let mut game = ksps_formats::engine::testdata::game()
        .unwrap_or_else(|| PathBuf::from("Kelly Slater's Pro Surfer"));
    let mut out = PathBuf::from("captures/compare/wavecheck.md");
    let mut worst = 10usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--game" => game = args.next().expect("--game <dir>").into(),
            "--out" => out = args.next().expect("--out <path>").into(),
            "--worst" => worst = args.next().expect("--worst N").parse().expect("N"),
            _ => snaps.push(PathBuf::from(a)),
        }
    }
    if snaps.is_empty() {
        eprintln!("usage: wavecheck <snap>... [--game <dir>] [--out <md>] [--worst N]");
        std::process::exit(2);
    }
    if !game.exists() {
        ksps_formats::engine::testdata::skip(&format!("no game install at {}", game.display()));
        std::process::exit(0);
    }

    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut groups: BTreeMap<(String, String), Group> = BTreeMap::new();
    let mut skips: BTreeMap<String, usize> = BTreeMap::new();
    let mut checked = 0usize;
    let mut tables = String::new();
    let mut tapnote: BTreeMap<String, (usize, usize, Vec<f32>)> = BTreeMap::new();
    let mut fails: Vec<(f32, String)> = Vec::new();
    let mut zone_misses: Vec<String> = Vec::new();
    let mut ok_misses: Vec<String> = Vec::new();

    for path in &snaps {
        let Ok((header, records)) = snapshot::open(path) else {
            ksps_formats::engine::testdata::skip(&format!("cannot read {}", path.display()));
            *skips.entry("unreadable file".into()).or_default() += 1;
            continue;
        };
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        let beach = header.beach.to_ascii_uppercase();
        eprintln!("{file}: {beach}");
        let mut prev: Option<Frame> = None;
        for rec in records {
            let Some(cur) = frame_from(&header, &rec) else {
                *skips.entry("no rider".into()).or_default() += 1;
                prev = None;
                continue;
            };
            let Some(extra) = cur.wave.extra.as_deref() else {
                *skips.entry("no wave2".into()).or_default() += 1;
                prev = Some(cur);
                continue;
            };
            let rw_wave = u32::from_le_bytes(cur.wave.raw[32..36].try_into().unwrap());
            let key = (beach.clone(), rw_wave);
            let setup = setups.entry(key.clone()).or_insert_with(|| {
                match WaveSetup::load(&game, &beach, rw_wave) {
                    Ok(s) => {
                        let _ = writeln!(
                            tables,
                            "\n### {beach} wave {rw_wave} ({}.WAVE, scale {}), first record {} of {file}\n\n| table | words | differ | max abs diff |\n| --- | --- | --- | --- |",
                            s.row.wave, s.row.scale, cur.frame
                        );
                        for (name, n, bad, d) in surface::compare_tables(&s, extra) {
                            let _ = writeln!(tables, "| {name} | {n} | {bad} | {d:.3e} |");
                        }
                        Some(s)
                    }
                    Err(e) => {
                        eprintln!("cannot load {beach} wave {rw_wave}: {e}");
                        None
                    }
                }
            });
            let Some(setup) = setup.as_ref() else {
                *skips.entry("setup not loadable".into()).or_default() += 1;
                prev = Some(cur);
                continue;
            };
            match surface::check_frame(setup, &header.beach, prev.as_ref(), &cur) {
                Ok(c) => {
                    checked += 1;
                    let tn = tapnote.entry(beach.clone()).or_default();
                    tn.0 += 1;
                    tn.1 += usize::from(c.px_matches_query_x);
                    tn.2.push(c.p_vs_body);
                    let mut labels =
                        vec!["all".to_string(), format!("zone {:>2}", c.zone_recorded)];
                    if c.stage != 0 {
                        labels.push(format!("stage {}", c.stage));
                        labels.push("stage != 0".into());
                    }
                    if c.wphase == 0 {
                        labels.push("phase 0 (building)".into());
                    }
                    if !c.on_grid {
                        labels.push("P off grid (gate)".into());
                    }
                    for l in labels {
                        groups.entry((beach.clone(), l)).or_default().add(&c);
                    }
                    let desc = format!(
                        "{file} frame {} zone {}->{} stage {} phase {} sp {:.2e} n {:.3}deg wv {:.2e} t {:.2e} line {:.2e} qp {:.2e} ok {}/{} evals {}",
                        cur.frame,
                        c.zone_recorded,
                        c.zone_computed,
                        c.stage,
                        c.wphase,
                        c.surface_point_err,
                        c.normal_deg,
                        c.water_velocity_err,
                        c.t_err,
                        c.line_err,
                        c.query_point_err,
                        u8::from(c.ok_recorded),
                        u8::from(c.ok_computed),
                        c.solved.evaluations
                    );
                    if !c.zone_agrees {
                        zone_misses.push(desc.clone());
                    }
                    if c.ok_recorded != c.ok_computed {
                        ok_misses.push(desc.clone());
                    }
                    let score = (c.surface_point_err / 1e-3)
                        .max(c.normal_deg / 0.1)
                        .max(c.water_velocity_err / 1e-3);
                    fails.push((if score.is_nan() { f32::INFINITY } else { score }, desc));
                }
                Err(s) => {
                    let name = match s {
                        Skip::BeachMismatch => "beach mismatch",
                        Skip::NoWave2 => "no wave2",
                        Skip::WaveMismatch => "wave mismatch",
                        Skip::NotConsecutive => "no previous record",
                        Skip::NoFreshQuery => {
                            "no fresh main query (airborne / off grid / tap count)"
                        }
                    };
                    *skips.entry(name.into()).or_default() += 1;
                }
            }
            prev = Some(cur);
        }
    }

    let mut md = String::new();
    let _ = writeln!(
        md,
        "# wavecheck: the ported surface query against the recordings\n\nGenerated by `cargo run -p ksps-formats --release --example wavecheck -- {}`.\n\nInput: the query tap's request point `P` and flag arguments (`wave2.request`), the previous record's main record (warm start) and iteration cap. Errors are `|computed - recorded|` (euclidean) for `surface_point` and `water_velocity`, and the angle between the normals. Zone agreement counts two board-update rewrites after the query as agreeing, and lists them: `vetoed`, a computed 16 that the zone-16 veto put back (recorded zone kept, `tube_refused` set); `restored`, a computed 0 that `FUN_004b1ed0` (called at `0x4b2cdc`) put back to the pre-query zone (`zone_prev`, `0x4b222c`). Tolerances (plan): zone >= 99.9%, surface_point p99 < 1e-3, normal p95 < 0.1 deg, water velocity p95 < 1e-3.\n",
        snaps
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let _ = writeln!(
        md,
        "| beach | rows | records | zone agree | vetoed | restored | sp p50 | sp p95 | sp p99 | normal p50 | normal p95 | normal p99 | wv p50 | wv p95 | wv p99 | t p99 | line p99 | line bit-exact | ok agree | pass |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for ((beach, label), g) in &groups {
        let zp = 100.0 * g.zone_ok as f64 / g.n as f64;
        let pass = zp >= 99.9
            && pct(&g.sp, 0.99) < 1e-3
            && pct(&g.nd, 0.95) < 0.1
            && pct(&g.wv, 0.95) < 1e-3;
        let _ = writeln!(
            md,
            "| {beach} | {label} | {} | {zp:.2}% | {} | {} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1e} | {:.1}% | {:.2}% | {} |",
            g.n,
            g.vetoed,
            g.restored,
            pct(&g.sp, 0.5),
            pct(&g.sp, 0.95),
            pct(&g.sp, 0.99),
            pct(&g.nd, 0.5),
            pct(&g.nd, 0.95),
            pct(&g.nd, 0.99),
            pct(&g.wv, 0.5),
            pct(&g.wv, 0.95),
            pct(&g.wv, 0.99),
            pct(&g.t, 0.99),
            pct(&g.line, 0.99),
            100.0 * g.line_exact as f64 / g.n as f64,
            100.0 * g.ok_agree as f64 / g.n as f64,
            if pass { "yes" } else { "**no**" }
        );
    }
    let _ = writeln!(
        md,
        "\n## The request point\n\n| beach | records | tap `P.x` == recorded `query_x` | `|P - (body + 0.2 row2)|` max component p50 / p90 / max |\n| --- | --- | --- | --- |"
    );
    for (b, (n, eq, d)) in &tapnote {
        let _ = writeln!(
            md,
            "| {b} | {n} | {eq} ({:.2}%) | {:.1e} / {:.1e} / {:.1e} |",
            100.0 * *eq as f64 / *n as f64,
            pct(d, 0.5),
            pct(d, 0.9),
            pct(d, 1.0)
        );
    }
    fails.sort_by(|a, b| b.0.total_cmp(&a.0));
    let _ = writeln!(
        md,
        "\n## Worst records (largest error relative to its tolerance)\n"
    );
    for (s, d) in fails.iter().take(worst) {
        let _ = writeln!(md, "- {s:.2}x: {d}");
    }
    let _ = writeln!(md, "\n## Zone disagreements ({})\n", zone_misses.len());
    for d in zone_misses.iter().take(worst * 3) {
        let _ = writeln!(md, "- {d}");
    }
    let rec0 = ok_misses.iter().filter(|d| d.contains(" ok 0/1 ")).count();
    let _ = writeln!(
        md,
        "\n## `ok` disagreements ({})\n\nNot a tolerance: the recorded byte is `query_ok_flags` byte 1 after the whole board update, which the arena clamp clears after the query (WAVE_QUERY.md, Outputs). Recorded 0 / computed 1: {rec0}; recorded 1 / computed 0: {}.\n",
        ok_misses.len(),
        ok_misses.len() - rec0
    );
    for d in ok_misses.iter().take(worst) {
        let _ = writeln!(md, "- {d}");
    }
    let _ = writeln!(
        md,
        "\n## Rebuilt tables against the recorded `wave2`\n{tables}"
    );
    let _ = writeln!(md, "\n## Footer\n\n- records checked: {checked}");
    for (k, v) in &skips {
        let _ = writeln!(md, "- skipped, {k}: {v}");
    }
    print!("{md}");
    if let Some(dir) = Path::new(&out).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&out, &md).expect("write report");
    eprintln!("wrote {}", out.display());
}
