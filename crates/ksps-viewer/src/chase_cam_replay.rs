//! Replays of the recorded chase camera. They need the viewer (data root, the
//! engine adapters), so they live here and not in `chase_cam`, which is game code.
use crate::chase_cam::*;
use bevy::prelude::*;

fn bearing_deg(d: Vec3) -> f32 {
    d.z.atan2(d.x).to_degrees()
}

struct Row {
    state: u32,
    air: bool,
    vel: Vec3,
    eye: Vec3,
}

fn load_rows() -> Option<Vec<Row>> {
    let path = ksps_formats::engine::testdata::captures()
        .join("live/camera/sebastian/camera.csv");
    let text = std::fs::read_to_string(&path).ok()?;
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next()?.split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n).expect(n);
    let c = ["state", "air", "vx", "vy", "vz", "ex", "ey", "ez"].map(col);
    Some(
        lines
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                let g = |i: usize| f[c[i]].parse::<f32>().unwrap();
                Row {
                    state: f[c[0]].parse().unwrap(),
                    air: f[c[1]] != "0",
                    vel: Vec3::new(g(2), g(3), g(4)),
                    eye: Vec3::new(g(5), g(6), g(7)),
                }
            })
            .collect(),
    )
}

/// Sebastian's camera columns, scaled as `main.rs` scales them.
fn sebastian_columns() -> Option<(f32, f32)> {
    let root = crate::data_root();
    let c = crate::assets::beach_camera(&crate::data::DirData::new(&root), "SEBASTIA.ST2")?;
    Some((c[0] * 0.97, c[1] * 0.667 * 1.1))
}

fn wrap(a: f32) -> f32 {
    (a + 540.0) % 360.0 - 180.0
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Replay the Sebastian recording through the viewer's own camera
/// (`ChaseCam::frame`, the code `orbit` runs), inputs from record N
/// only: the rider node, `h`, the player fields through
/// `engine_mode::rider_cam_inputs`, the markers from the record's
/// `wave2` (checked against the viewer's own `marker_point` build), the
/// water from the session's surface query. Scored on the eye's bearing
/// from the rider against the recorded view eye (CAMERA.md section 9:
/// the account's chain reaches 0.411 deg max; the old viewer model 40.6).
#[test]
fn replay_matches_the_recorded_sebastian_camera() {
    use ksps_formats::engine::{state, testdata};
    let require = testdata::require_data();
    let Some(rows) = load_rows() else {
        testdata::skip_with(require, "no camera.csv");
        return;
    };
    let Some((scale, rate)) = sebastian_columns() else {
        testdata::skip_with(require, "no BEACHDATA");
        return;
    };
    let snap = testdata::captures().join("live/camera/sebastian/plan8_camera_seb.snap");
    let Ok((header, records)) = ksps_formats::snapshot::open(&snap) else {
        testdata::skip_with(require, "no camera snapshot");
        return;
    };
    let root = testdata::game().unwrap_or_default().join("Game/Data");
    let Ok(session) = ksps_formats::engine::session::Session::with_seed(&root, "SEBASTIAN", 1)
    else {
        testdata::skip_with(require, "no game install");
        return;
    };
    let setup = session.setup();
    let flip = session.timeline().flip & 0xff != 0;
    let beach = CamBeach { right: true, scale, rate };
    let mut cam = ChaseCam::default();
    let mut errs: Vec<(f32, Branch, bool, f32)> = Vec::new();
    let mut marker_err = 0.0f32;
    let mut node2_err = 0.0f32;
    let mut node2_other = std::collections::BTreeMap::new();
    // Wipe-outs: (records, worst x/z drift from the crash eye before
    // phase 4/5, bearing errors under water).
    let (mut wipe_hold, mut wipe_under) = (0.0f32, Vec::new());
    let mut wipe_dy = Vec::new();
    let mut crash_eye: Option<Vec3> = None;
    let mut prev_mode = 0;
    for (i, rec) in records.enumerate() {
        let r = &rows[i];
        let frame = state::frame_from(&header, &rec).expect("rider record");
        let w2 = rec.region(&header, "wave2").expect("wave2");
        let n2 = rec.region(&header, "node2").expect("node2");
        let mk = |(k, _, _): (usize, f32, f32)| {
            let o = 0x4d74 + 8 + 32 * k;
            Vec3::new(f32_at(w2, o), f32_at(w2, o + 4), f32_at(w2, o + 8))
        };
        let rec_m = [mk(M_MID_A), mk(M_MID_B), mk(M_LIP)];
        if i == 0 {
            for (m, idx) in rec_m.iter().zip([M_MID_A, M_MID_B, M_LIP]) {
                let ours = Vec3::from(setup.marker_point(idx.1, idx.2, flip));
                marker_err = marker_err.max(ours.distance(*m));
            }
        }
        let mut inp = crate::engine_mode::rider_cam_inputs(&frame.rider, None);
        let n2_err = (inp.node2_z - f32_at(n2, 0x38)).abs();
        if inp.mode == 2 {
            node2_err = node2_err.max(n2_err);
        } else if n2_err > 1e-3 {
            *node2_other.entry(inp.mode).or_insert(0usize) += 1;
        }

        inp.curl = Some(CurlMarkers::new(rec_m[0], rec_m[1], rec_m[2]));
        let wave = frame.wave.clone();
        let (eye, _) = cam.frame(
            &inp,
            rec.dt,
            &beach,
            |p| crate::engine_mode::surface_height(setup, &wave, p),
            |t| t,
        );
        let o = eye - inp.rider;
        let e = r.eye - inp.rider;
        let err = wrap(bearing_deg(o) - bearing_deg(e)).abs();
        if inp.mode == 3 {
            if prev_mode != 3 {
                crash_eye = Some(eye);
            }
            if let Some(c) = crash_eye {
                if matches!(inp.wipe_phase, 4 | 5) {
                    wipe_under.push(err);
                    wipe_dy.push((eye.y - r.eye.y).abs());
                } else if i > 0 {
                    let d = Vec2::new(r.eye.x - c.x, r.eye.z - c.z).length();
                    wipe_hold = wipe_hold.max(d);
                }
            }
        } else {
            let riding = matches!(r.state, 0x4a | 0x1c | 0x3d | 0x32) && !r.air;
            errs.push((err, cam.beach.last_branch(), riding, r.vel.x));
        }
        prev_mode = inp.mode;
    }
    let pct = |mut v: Vec<f32>, q: f32| {
        v.sort_by(|a, b| a.total_cmp(b));
        if v.is_empty() { f32::NAN } else { v[((v.len() - 1) as f32 * q) as usize] }
    };
    let all: Vec<f32> = errs.iter().map(|e| e.0).collect();
    let sel = |f: &dyn Fn(&(f32, Branch, bool, f32)) -> bool| -> Vec<f32> {
        errs.iter().filter(|e| f(e)).map(|e| e.0).collect()
    };
    let max = |v: &[f32]| v.iter().copied().fold(0.0f32, f32::max);
    let curl = sel(&|e| e.1 == Branch::Curl);
    let fast = sel(&|e| e.2 && e.3 > 18.0);
    eprintln!(
        "Sebastian chain through ChaseCam: {} records, bearing error 50/90/99/max {:.3} {:.3} {:.3} {:.3} deg",
        all.len(),
        pct(all.clone(), 0.5),
        pct(all.clone(), 0.9),
        pct(all.clone(), 0.99),
        max(&all)
    );
    eprintln!(
        "  curl n={} max {:.3}; riding vx>18 n={} max {:.3}; markers vs marker_point {:.2e}; board node z {:.2e}",
        curl.len(),
        max(&curl),
        fast.len(),
        max(&fast),
        marker_err,
        node2_err
    );
    eprintln!("  board node z off by > 1e-3 outside mode 2 (records by mode): {node2_other:?}");
    eprintln!(
        "  wipe-out: recorded eye x/z drift from our crash eye before phase 4/5 max {:.3}; under water n={} bearing err p50 {:.1} max {:.1}, eye height err p50 {:.2} max {:.2} (pelvis = rider node, *inference*)",
        wipe_hold,
        wipe_under.len(),
        pct(wipe_under.clone(), 0.5),
        max(&wipe_under),
        pct(wipe_dy.clone(), 0.5),
        max(&wipe_dy)
    );
    assert!(marker_err < 1e-3, "marker constants: {marker_err}");
    assert!(node2_err < 1e-3, "board node z: {node2_err}");
    assert!(curl.len() > 150, "curl branch taken {} times", curl.len());
    assert!(max(&all) < 1.0, "bearing error max {}", max(&all));
    assert!(wipe_hold < 0.1, "crash eye not held: {wipe_hold}");
}

/// The recorded eye of a snapshot record: `-t R^T` of the view matrix
/// (the region's rows at `+0x40`), and the look direction, its column 2.
fn view_eye_look(view: &[u8]) -> (Vec3, Vec3) {
    let m = |i: usize, j: usize| f32_at(view, 0x40 + 4 * (4 * i + j));
    let t = [m(3, 0), m(3, 1), m(3, 2)];
    let eye = Vec3::new(
        -(t[0] * m(0, 0) + t[1] * m(0, 1) + t[2] * m(0, 2)),
        -(t[0] * m(1, 0) + t[1] * m(1, 1) + t[2] * m(1, 2)),
        -(t[0] * m(2, 0) + t[1] * m(2, 1) + t[2] * m(2, 2)),
    );
    (eye, Vec3::new(m(0, 2), m(1, 2), m(2, 2)))
}

/// CAMERA.md 11: the tube. The Sebastian free-surf snapshot is replayed
/// through `ChaseCam::frame`, the code the live camera runs, with the
/// inputs `engine_mode::rider_cam_inputs` builds from the record's rider
/// and the session's wave. Scored on the tube records (`P+0x34 == 7`):
/// the eye against the recorded view's eye and the look against its
/// column 2. The tube inputs the session builds are checked against the
/// record's own `wave2` first.
#[test]
fn replay_matches_the_recorded_tube_camera() {
    use ksps_formats::engine::{state, testdata};
    let require = testdata::require_data();
    let path = testdata::snap_dir().join("query_sebastian_1.snap");
    let Ok((header, records)) = ksps_formats::snapshot::open(&path) else {
        testdata::skip_with(require, "no query_sebastian_1 snapshot");
        return;
    };
    let Some((scale, rate)) = sebastian_columns() else {
        testdata::skip_with(require, "no BEACHDATA");
        return;
    };
    let root = testdata::game().unwrap_or_default().join("Game/Data");
    let Ok(session) = ksps_formats::engine::session::Session::with_seed(&root, "SEBASTIAN", 1)
    else {
        testdata::skip_with(require, "no game install");
        return;
    };
    let setup = session.setup();
    let flip = session.timeline().flip & 0xff != 0;
    let beach = CamBeach { right: true, scale, rate };
    let mut cam = ChaseCam::default();
    let (mut eye_err, mut look_err, mut input_err) = (Vec::new(), Vec::new(), 0.0f32);
    for rec in records {
        let frame = state::frame_from(&header, &rec).expect("rider record");
        let inp = crate::engine_mode::rider_cam_inputs(&frame.rider, Some((setup, flip)));
        let wave = frame.wave.clone();
        let (eye, look) = cam.frame(
            &inp,
            rec.dt,
            &beach,
            |p| crate::engine_mode::surface_height(setup, &wave, p),
            |t| t,
        );
        if inp.mode != 7 {
            continue;
        }
        let (Some(w2), Some(view)) = (rec.region(&header, "wave2"), rec.region(&header, "view")) else {
            continue;
        };
        let t = inp.tube.expect("a wave with WAVEDATA gives the tube inputs");
        for (ours, o) in [
            (t.xlo, 0x190),
            (t.xhi, 0x194),
            (t.s115, 0x68dc + 4 * 115),
            (t.s116, 0x68dc + 4 * 116),
            (t.s118, 0x68dc + 4 * 118),
            (t.s119, 0x68dc + 4 * 119),
            (t.s120, 0x68dc + 4 * 120),
        ] {
            input_err = input_err.max((ours - f32_at(w2, o)).abs());
        }
        let (rec_eye, rec_look) = view_eye_look(view);
        eye_err.push(eye.distance(rec_eye));
        let want = (inp.rider + cam.beach.look_offset() - eye).normalize();
        let _ = look;
        look_err.push(want.angle_between(rec_look).to_degrees());
    }
    let pct = |v: &[f32], q: f32| {
        let mut v = v.to_vec();
        v.sort_by(|a, b| a.total_cmp(b));
        v[((v.len() - 1) as f32 * q) as usize]
    };
    assert!(eye_err.len() > 20, "only {} tube records", eye_err.len());
    eprintln!(
        "tube replay: {} records, eye error p50 {:.4} p90 {:.4} max {:.4}; look vs recorded column 2 p50 {:.3} max {:.3} deg; tube inputs vs wave2 {:.2e}",
        eye_err.len(),
        pct(&eye_err, 0.5),
        pct(&eye_err, 0.9),
        pct(&eye_err, 1.0),
        pct(&look_err, 0.5),
        pct(&look_err, 1.0),
        input_err
    );
    assert!(input_err < 1e-6, "tube inputs differ from the record's wave2: {input_err}");
    assert!(pct(&eye_err, 1.0) < 1e-3, "eye max {}", pct(&eye_err, 1.0));
    assert!(pct(&look_err, 1.0) < 0.1, "look max {}", pct(&look_err, 1.0));
}
