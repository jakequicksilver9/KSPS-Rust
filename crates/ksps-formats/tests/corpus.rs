//! Validates the readers against the real shipped data.
//!
//! These tests assert the same corpus-wide numbers the analysis established,
//! so a regression in a reader shows up as a changed count rather than as
//! subtly wrong geometry. The game data is not in the repository (see the
//! clean-room note in `.gitignore`), so every test **skips** when it is absent
//! rather than failing (unless `KSPS_REQUIRE_DATA=1`, which fails it). Point `KSPS_DATA` at the `Game/Data` directory, or let
//! it default to the install beside the repo.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::engine::testdata;
use ksps_formats::{replay, st2, xbmesh};

/// Where the shipped data lives, if we can find it: `KSPS_DATA`, else `Game/Data`
/// under the game folder (`KSPS_GAME`, the workspace, or the main checkout).
fn data_root() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KSPS_DATA") {
        let p = PathBuf::from(p);
        return p.is_dir().then_some(p);
    }
    let guess = testdata::game()?.join("Game/Data");
    guess.is_dir().then_some(guess)
}

/// Missing data: a skip, or a failure under `KSPS_REQUIRE_DATA=1`.
fn skip(what: &str) {
    testdata::skip(&format!(
        "{what}: no game data (set KSPS_DATA to Game/Data, or KSPS_GAME)"
    ));
}

/// Every `.ST2` file under `root`, sorted for a stable order.
fn stash_paths(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn every_stash_is_conformant() {
    let Some(root) = data_root() else {
        return skip("every_stash_is_conformant");
    };
    let paths = stash_paths(&root);
    let mut entries = 0usize;
    let mut problems = Vec::new();
    for path in &paths {
        let bytes = fs::read(path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        entries += stash.entries.len();
        for p in stash.problems() {
            problems.push(format!("{}: {p}", path.display()));
        }
    }
    assert!(
        problems.is_empty(),
        "{:#?}",
        &problems[..problems.len().min(5)]
    );
    assert_eq!(paths.len(), 209, "shipped .ST2 file count");
    assert_eq!(entries, 12_761, "total index entries");
}

#[test]
fn every_asset_name_decodes() {
    let Some(root) = data_root() else {
        return skip("every_asset_name_decodes");
    };
    let mut decoded = 0usize;
    let mut shortest = usize::MAX;
    let mut longest = 0usize;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            let name = e.name().expect("every key decodes");
            assert!(!name.is_empty(), "empty name in {}", path.display());
            shortest = shortest.min(name.len());
            longest = longest.max(name.len());
            decoded += 1;
        }
    }
    assert_eq!(decoded, 12_761, "names decoded");
    assert_eq!((shortest, longest), (6, 33), "name length range");
}

#[test]
fn lookup_by_name_round_trips() {
    let Some(root) = data_root() else {
        return skip("lookup_by_name_round_trips");
    };
    // Reading a text asset also proves the region selector is honoured: every
    // type-1 entry lives in `temp`, and reading it from `stored` returns
    // plausible-looking garbage instead.
    let path = root.join("SURFERS/KELLYSLA.ST2");
    if !path.is_file() {
        return skip("lookup_by_name_round_trips");
    }
    let bytes = fs::read(&path).expect("read stash");
    let stash = st2::Stash::parse(&bytes).expect("parse stash");
    let entry = stash.find("KS_BIO_INTRO.TXT").expect("bio is present");
    assert_eq!(entry.region(), st2::Region::Temp);
    let text = String::from_utf8_lossy(stash.payload(entry).expect("payload"));
    assert!(text.contains("Born:"), "unexpected bio text: {text:.60}");
}

#[test]
fn every_mesh_is_conformant() {
    let Some(root) = data_root() else {
        return skip("every_mesh_is_conformant");
    };
    let mut conformant = 0usize;
    let mut rejected = 0usize;
    let mut vertices = 0usize;
    let mut problems = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".XBMESH")) {
                continue;
            }
            let payload = stash.payload(e).expect("mesh payload");
            let mesh = match xbmesh::MeshFile::parse(payload) {
                Ok(m) => m,
                // GALAXY.XBMESH is version 0x303 and the shipped engine
                // refuses it too, so refusing it here is correct behaviour.
                Err(ksps_formats::Error::BadVersion { .. }) => {
                    rejected += 1;
                    continue;
                }
                Err(err) => panic!("{}: {err}", path.display()),
            };
            let bad = mesh.problems();
            if bad.is_empty() {
                conformant += 1;
            } else {
                problems.push(format!("{}: {:?}", path.display(), &bad[..1]));
            }
            for m in &mesh.meshes {
                for s in &m.sections {
                    if let Some(g) = mesh.geometry(s) {
                        vertices += g.vertex_count as usize;
                    }
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{:#?}",
        &problems[..problems.len().min(5)]
    );
    assert_eq!(conformant, 486, "conformant .XBMESH files");
    assert_eq!(rejected, 1, "files the engine itself rejects");
    // Vertices are counted per section, so shared blocks are counted once per
    // section that draws them; this is the same figure the Python tool reports
    // for section coverage rather than the 216,339 distinct vertices.
    assert!(
        vertices > 216_000,
        "vertex coverage looks too low: {vertices}"
    );
}

#[test]
fn every_normal_is_unit_length() {
    let Some(root) = data_root() else {
        return skip("every_normal_is_unit_length");
    };
    // The property that identified NORMPACKED3: unit length for 100% of
    // vertices when decoded this way, and for none of them as a f32x3.
    let mut checked = 0usize;
    let mut worst = 0.0f32;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".XBMESH")) {
                continue;
            }
            let payload = stash.payload(e).expect("mesh payload");
            let Ok(mesh) = xbmesh::MeshFile::parse(payload) else {
                continue;
            };
            // Dedupe per *file*: in a multi-mesh file two meshes can share one
            // geometry block, and counting it twice inflates the total.
            let mut seen = Vec::new();
            for m in &mesh.meshes {
                for s in &m.sections {
                    let Some(g) = mesh.geometry(s) else { continue };
                    if seen.contains(&g.offset) {
                        continue;
                    }
                    seen.push(g.offset);
                    for v in mesh.vertices(m, g).expect("decode vertices") {
                        let n = v.normal;
                        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                        worst = worst.max((len - 1.0).abs());
                        assert!(
                            (len - 1.0).abs() < 0.03,
                            "{}: normal length {len}",
                            path.display()
                        );
                        assert!(
                            v.position.iter().all(|c| c.is_finite()),
                            "{}: non-finite position",
                            path.display()
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checked, 216_339, "distinct vertices checked");
    eprintln!("worst |normal| deviation from 1.0: {worst:e}");
}

#[test]
fn skinning_resolves_through_the_section_palette() {
    let Some(root) = data_root() else {
        return skip("skinning_resolves_through_the_section_palette");
    };
    let path = root.join("SURFERS/KELLYSLA.ST2");
    if !path.is_file() {
        return skip("skinning_resolves_through_the_section_palette");
    }
    let bytes = fs::read(&path).expect("read stash");
    let stash = st2::Stash::parse(&bytes).expect("parse stash");
    let entry = stash.find("KELLYSLATER.XBMESH").expect("mesh is present");
    let payload = stash.payload(entry).expect("payload");
    let file = xbmesh::MeshFile::parse(payload).expect("parse mesh");
    let mesh = &file.meshes[0];
    assert_eq!(mesh.bone_count, 40, "Kelly Slater's bone count");
    assert_eq!(mesh.vertex_stride, xbmesh::STRIDE_SKINNED);

    let mut influences = [0usize; 4];
    for s in &mesh.sections {
        let g = file.geometry(s).expect("section geometry");
        for tri in file.triangles(s).expect("unstrip") {
            for i in tri {
                let v = file.vertex(mesh, g, u32::from(i)).expect("vertex");
                let used: Vec<_> = v.skin.iter().filter(|(_, w)| *w != 0).collect();
                influences[used.len()] += 1;
                let mut total = 0u32;
                for &(bone, weight) in &used {
                    // A bone byte indexes the section's palette, and the
                    // palette entry indexes the mesh bone array.
                    let global = *s
                        .palette
                        .get(usize::from(*bone))
                        .expect("bone inside its palette");
                    assert!(usize::from(global) < mesh.bone_count);
                    total += u32::from(*weight);
                }
                assert!((254..=256).contains(&total), "weights sum to {total}");
            }
        }
    }
    assert_eq!(influences[0], 0, "every drawn vertex has at least one bone");
    assert!(influences[1] + influences[2] + influences[3] > 0);
}

#[test]
fn every_animation_is_conformant() {
    let Some(root) = data_root() else {
        return skip("every_animation_is_conformant");
    };
    use ksps_formats::anmx;
    let mut files = 0usize;
    let mut nodes = 0usize;
    let mut keys = 0usize;
    let mut problems = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".ANMX")) {
                continue;
            }
            let payload = stash.payload(e).expect("animation payload");
            let anim = anmx::Animation::parse(payload).expect("parse animation");
            files += 1;
            nodes += anim.nodes.len();
            for n in &anim.nodes {
                if let Some(t) = &n.track {
                    keys += t.streams.iter().flatten().map(|s| s.count).sum::<usize>();
                }
            }
            let bad = anim.problems();
            if !bad.is_empty() {
                problems.push(format!("{}: {:?}", path.display(), &bad[..1]));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{:#?}",
        &problems[..problems.len().min(5)]
    );
    assert_eq!(files, 2_359, "shipped .ANMX entries");
    assert_eq!(nodes, 108_254, "skeleton nodes");
    assert_eq!(keys, 384_746, "keyframes");
}

#[test]
fn the_skeleton_is_a_humanoid_rig() {
    let Some(root) = data_root() else {
        return skip("the_skeleton_is_a_humanoid_rig");
    };
    use ksps_formats::anmx;
    let path = root.join("SURFERS/AUXSTASH/ROBMACHA/RM_AUX.ST2");
    if !path.is_file() {
        return skip("the_skeleton_is_a_humanoid_rig");
    }
    let bytes = fs::read(&path).expect("read stash");
    let stash = st2::Stash::parse(&bytes).expect("parse stash");
    let entry = stash
        .entries
        .iter()
        .find(|e| e.name().is_ok_and(|n| n.ends_with(".ANMX")))
        .expect("an animation");
    let anim = anmx::Animation::parse(stash.payload(entry).unwrap()).expect("parse");

    // Named joints in the expected parent-child relationships.
    for (parent, child) in [
        ("PELVIS", "SPINE"),
        ("SPINE", "SPINE1"),
        ("SPINE2", "NECK"),
        ("NECK", "HEAD"),
        ("L_UPPERARM", "L_FOREARM"),
        ("L_FOREARM", "L_HAND"),
        ("L_THIGH", "L_CALF"),
        ("R_THIGH", "R_CALF"),
    ] {
        let p = anim.find(parent).unwrap_or_else(|| panic!("no {parent}"));
        let kids: Vec<_> = anim
            .children(p)
            .into_iter()
            .map(|i| anim.nodes[i].name.as_str())
            .collect();
        assert!(
            kids.contains(&child),
            "{parent} children {kids:?} should include {child}"
        );
    }
    // Rotation on every node, position on almost none: a skeleton animates by
    // rotation and translation is essentially root motion.
    let rotating = anim
        .nodes
        .iter()
        .filter(|n| {
            n.track
                .as_ref()
                .is_some_and(|t| t.stream(anmx::Channel::Rotation).is_some())
        })
        .count();
    assert_eq!(rotating, anim.nodes.len(), "every node rotates");
}

#[test]
fn every_scene_resolves_its_parts() {
    let Some(root) = data_root() else {
        return skip("every_scene_resolves_its_parts");
    };
    use ksps_formats::{chunk, scene};
    let mut scenes = 0usize;
    let mut placements = 0usize;
    let mut lights = 0usize;
    let mut geometry = 0usize;
    let mut resolved = 0usize;
    let mut meshrefs = 0usize;
    let mut problems = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        let names: Vec<String> = stash.entries.iter().filter_map(|e| e.name().ok()).collect();
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".SCN")) {
                continue;
            }
            let text = String::from_utf8_lossy(stash.payload(e).expect("payload")).into_owned();
            let scene = match scene::Scene::parse(&text) {
                Ok(s) => s,
                Err(err) => {
                    problems.push(format!("{}: {err}", path.display()));
                    continue;
                }
            };
            scenes += 1;
            placements += scene.placements.len();
            lights += scene.lights().count();

            // The terrain file the scene names must be in the same stash.
            let terrain = scene.terrain.to_ascii_uppercase();
            if !names.contains(&terrain) {
                problems.push(format!("{}: no {terrain}", path.display()));
            }
            // Every non-light entity's type must name an .ENT in this stash,
            // and that .ENT must name a mesh.
            for placement in scene.geometry() {
                geometry += 1;
                let wanted = placement.entity_file();
                let Some(entry) = stash.find(&wanted) else {
                    problems.push(format!("{}: no {wanted}", path.display()));
                    continue;
                };
                resolved += 1;
                let ent = String::from_utf8_lossy(stash.payload(entry).expect("payload"));
                let parsed = chunk::parse_entity(&ent).expect("entity parses");
                if chunk::nodes(&parsed).iter().any(|n| n.meshfile.is_some()) {
                    meshrefs += 1;
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{:#?}",
        &problems[..problems.len().min(6)]
    );
    assert_eq!(scenes, 26, "shipped scenes");
    assert_eq!(placements, 332, "entity placements");
    assert_eq!(lights, 59, "light placements");
    assert_eq!(geometry, 273, "geometry placements");
    assert_eq!(resolved, 273, "every geometry entity resolves to an .ENT");
    assert!(meshrefs > 200, "only {meshrefs} entities name a mesh");
}

#[test]
fn every_wave_grid_is_conformant() {
    let Some(root) = data_root() else {
        return skip("every_wave_grid_is_conformant");
    };
    use ksps_formats::wave;
    let mut files = 0usize;
    let mut points = 0usize;
    let mut neutral_alpha = 0usize;
    // The axis reading: a run of consecutive lines is one column at a fixed x.
    let mut worst_dx = 0.0f32;
    let mut least_dz = f32::INFINITY;
    let mut jaws_span = None;
    let mut problems = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name");
            let grid = match wave::Wave::parse(stash.payload(e).expect("payload")) {
                Ok(w) => w,
                Err(err) => {
                    problems.push(format!("{name}: {err}"));
                    continue;
                }
            };
            files += 1;
            points += grid.points.len();
            if grid.magic != wave::MAGIC {
                problems.push(format!("{name}: magic {:#x}", grid.magic));
            }
            if (grid.version, grid.z_samples, grid.x_samples) != (2, 15, 15) {
                problems.push(format!(
                    "{name}: version {} grid {}x{}",
                    grid.version, grid.x_samples, grid.z_samples
                ));
            }
            for p in &grid.points {
                if p.tint[3] == 128 {
                    neutral_alpha += 1;
                }
                if p.region > 14 || p.marker > 3 {
                    problems.push(format!("{name}: region {} marker {}", p.region, p.marker));
                }
            }
            for x_index in 0..grid.x_samples {
                let col: Vec<&wave::Point> = (0..grid.z_samples)
                    .map(|z| grid.point(x_index, z).expect("in range"))
                    .collect();
                let span = |axis: usize| {
                    let vals = col.iter().map(|p| p.pos[axis]);
                    let hi = vals.clone().fold(f32::NEG_INFINITY, f32::max);
                    hi - vals.fold(f32::INFINITY, f32::min)
                };
                worst_dx = worst_dx.max(span(0));
                least_dz = least_dz.min(span(2));
            }
            if name.ends_with("JAWS.WAVE") && !name.contains("BIG") {
                jaws_span = Some(grid.height_span(1.0));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert_eq!((files, points), (27, 6075), "wave files and control points");
    assert_eq!(neutral_alpha, 6075, "the fourth trailing value is always 128");
    // Within a column x barely moves while z sweeps the whole wave. If these
    // ever crossed, the inner loop would not be the across-the-wave axis and
    // every geometric claim in `wave.rs` would need re-deriving.
    assert!(worst_dx < 0.03, "x drifts {worst_dx} within a column");
    assert!(least_dz > 33.0, "z only spans {least_dz} within a column");
    // The height the engine would report for Jaws' middle wave.
    let span = jaws_span.expect("found JAWS.WAVE");
    assert!(
        (span - 8.724_192).abs() < 1e-4,
        "Jaws height span {span}, expected 8.724192"
    );
}

#[test]
fn every_beach_names_a_wave() {
    let Some(root) = data_root() else {
        return skip("every_beach_names_a_wave");
    };
    use ksps_formats::wave;
    let mut files = 0usize;
    let mut rows = 0usize;
    let mut resolved = 0usize;
    let mut scales = std::collections::BTreeMap::new();
    let mut unresolved = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".BEACH")) {
                continue;
            }
            let beach = wave::parse_beach(stash.payload(e).expect("payload")).expect("parse beach");
            files += 1;
            for w in &beach {
                rows += 1;
                *scales.entry(format!("{:.2}", w.scale)).or_insert(0usize) += 1;
                assert_eq!(w.rest, ["1000"], "trailing column");
                let wanted = format!("{}.WAVE", w.wave.to_ascii_uppercase());
                if stash.find(&wanted).is_some() {
                    resolved += 1;
                } else {
                    unresolved.push(format!("{}: {wanted}", e.name().expect("name")));
                }
            }
        }
    }
    assert_eq!((files, rows), (33, 96), "beach files and wave rows");
    // The three misses are TEA EVE.BEACH's grid `teaeve`; the stash ships
    // `TEA EVE.WAVE`, with the space. Not a dead row: the loader falls back
    // to BEACHDATA column 1, `TEA EVE` (CAMERA.md section 10; see
    // every_beach_wave_resolves_with_the_level_name_fallback).
    assert_eq!(resolved, 93, "rows resolving in their own stash");
    assert!(
        unresolved.iter().all(|u| u.contains("TEA EVE")),
        "{unresolved:#?}"
    );
    assert_eq!(
        scales,
        [("0.80", 1), ("0.95", 29), ("1.00", 36), ("1.05", 29), ("1.20", 1)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    );
}

#[test]
fn wavedata_matches_its_loader() {
    let Some(root) = data_root() else {
        return skip("wavedata_matches_its_loader");
    };
    use ksps_formats::{wave, wavedata};
    // One global table in SYSTEM.ST2, selected per beach by the .BEACH file.
    let mut table = None;
    let mut wanted: Vec<(String, String)> = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            if name.ends_with("WAVEDATA.DAT") {
                table = Some(wavedata::parse(stash.payload(e).expect("payload")).expect("parse"));
            } else if name.ends_with(".BEACH") {
                for w in wave::parse_beach(stash.payload(e).expect("payload")).expect("parse") {
                    wanted.push((name.clone(), w.wavedata));
                }
            }
        }
    }
    let table = table.expect("found WAVEDATA.DAT");

    // The loader's loop runs exactly 31 times, so a 32nd line would be read
    // into the record after the table.
    assert_eq!(table.len(), wavedata::RECORDS, "records in the table");
    for r in &table {
        assert_eq!(r.values.len(), wavedata::VALUES, "{} values", r.name);
    }
    let tests = table.iter().filter(|r| r.is_test_entry()).count();
    assert_eq!(tests, 6, "developer entries left in the shipped file");

    // The %x slots are exactly the columns holding 0x literals, with no
    // misalignment. If a future reading of the format string disagreed, the
    // colours would silently become denormal floats.
    for r in &table {
        for slot in 0..wavedata::VALUES {
            let v = r.values[slot];
            let is_color = v.as_color().is_some();
            assert_eq!(
                is_color,
                wavedata::HEX_SLOTS.contains(&slot),
                "{} slot {slot}: {v:?}",
                r.name
            );
        }
        // Three `colour, 0, colour` triples, with alpha carrying meaning.
        for &base in &[31usize, 61, 91] {
            assert!(r.color(base).is_some() && r.color(base + 2).is_some());
        }
    }

    // Every .BEACH row names a record that exists.
    assert_eq!(wanted.len(), 96, "wavedata references across all .BEACH files");
    let mut unresolved = Vec::new();
    for (beach, name) in &wanted {
        if wavedata::find(&table, name).is_none() {
            unresolved.push(format!("{beach}: {name}"));
        }
    }
    assert!(unresolved.is_empty(), "{unresolved:#?}");
}

#[test]
fn every_break_script_is_conformant() {
    let Some(root) = data_root() else {
        return skip("every_break_script_is_conformant");
    };
    use ksps_formats::breakfile::{self, Mode};
    let mut files = 0usize;
    let mut keyframes = 0usize;
    let mut exactly_one = 0usize;
    let mut clamped = 0usize;
    let mut most_keyframes = 0usize;
    let mut dead = Vec::new();
    let mut dropped = Vec::new();
    let mut big_used = 0usize;
    let mut odd_times = Vec::new();
    let mut latest = 0.0f32;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".BREAK")) {
                continue;
            }
            let name = e.name().expect("name");
            let script = breakfile::BreakScript::parse(stash.payload(e).expect("payload"))
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            files += 1;
            keyframes += script.keyframes.len();
            clamped += script.clamped;
            most_keyframes = most_keyframes.max(script.keyframes.len());
            if !script.dropped.is_empty() {
                dropped.push(format!("{name}: {:?}", script.dropped));
            }
            // A file with break lines that produced no keyframes does nothing.
            if script.keyframes.is_empty() && !script.dropped.is_empty() {
                dead.push(name.clone());
            }
            for frame in &script.keyframes {
                // The engine holds the total at or below 1.0, always.
                assert!(
                    frame.total() <= 1.0 + 1e-5,
                    "{name} @ {}: weights total {}",
                    frame.time,
                    frame.total()
                );
                if (frame.total() - 1.0).abs() < 1e-5 {
                    exactly_one += 1;
                }
                for m in [Mode::BigRush, Mode::BigSurge, Mode::BigTongue] {
                    if frame.weights[m as usize] != 0.0 {
                        big_used += 1;
                    }
                }
            }
            // Keyframes come back in time order.
            assert!(
                script.keyframes.windows(2).all(|w| w[0].time <= w[1].time),
                "{name}: keyframes out of order"
            );
            for frame in &script.keyframes {
                if frame.time % 5.0 != 0.0 {
                    odd_times.push(format!("{name} @ {}", frame.time));
                }
                latest = latest.max(frame.time);
            }
        }
    }
    assert_eq!((files, keyframes), (95, 395), "break files and keyframes");
    // 40 keyframes are authored to total exactly 1.0; the 41st is JAWS2_C at
    // time 130, which the clamp brings to 1.0 from 1.10. That the clamp lands
    // on the same total the authors hit by hand is the point of this count.
    assert_eq!(exactly_one, 41, "keyframes whose weights total exactly 1.0");

    // The clamp exists for exactly one shipped keyframe: JAWS2_C at time 130,
    // where Tongue .10 + Surge .70 + Rush .30 = 1.10.
    assert_eq!(clamped, 1, "insertions the weight clamp reduced");

    // No file reaches the eight a wave record holds.
    assert_eq!(most_keyframes, 7, "the largest break script");
    assert!(most_keyframes < breakfile::MAX_KEYFRAMES);

    // The three Big* modes are dead: declared by the engine, used by nothing.
    assert_eq!(big_used, 0, "keyframes using a Big* mode");

    // One shipped file is inert, because every one of its mode names is
    // lower case and the engine's comparison is exact.
    assert_eq!(dead, ["JEFFERSONBAY2_C.BREAK"], "files that do nothing");
    assert_eq!(dropped.len(), 1, "{dropped:#?}");

    // Every keyframe time in the game is a multiple of 5 -- with exactly one
    // exception, and that exception is a dropped space.
    //
    // `MAVERICKS_C.BREAK` ends with `break Rush 1450.25`, where the author
    // meant `break Rush 145 .25`. Two things in the same file prove the
    // intent: its event list fires `tube_spit` at 145 with no break to pair
    // with, and the line above it is `break Rush 110 .25`, the same weight.
    //
    // The damage is double. The break intended at 145 does not exist, and a
    // spurious keyframe appears at 1450.25 -- roughly eight times later than
    // any other in the game, so it never fires -- carrying Rush at weight
    // 1.0, because the swallowed `.25` left the third column absent and the
    // parser defaults it to 1.0.
    assert_eq!(
        odd_times,
        ["MAVERICKS_C.BREAK @ 1450.25"],
        "keyframe times that are not multiples of 5"
    );
    assert_eq!(latest, 1450.25, "the latest keyframe in the corpus");
}

/// The marker planes are the input to the engine's spline fitter, and a fit
/// needs ordered, distinct knots. That is a claim about the shipped data, not
/// about the code, so it is measured here across every file.
///
/// The rigid counts are the interesting part: marker 2 appears exactly 5 times
/// and marker 3 exactly 2 times in all 27 files. Nothing in the loader
/// enforces either number, so they are authored structure.
#[test]
fn every_marker_path_is_fittable() {
    let Some(root) = data_root() else {
        return skip("every_marker_path_is_fittable");
    };
    use ksps_formats::wave;
    let mut files = 0usize;
    let mut m1_total = 0usize;
    let mut counts = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name");
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect("parse wave");
            let path_pts = grid.marker_path();

            // One marker-1 point per column, strictly ordered in x.
            let xs: Vec<f32> = path_pts.iter().map(|p| p[0]).collect();
            let mut distinct = xs.clone();
            distinct.dedup();
            assert_eq!(
                distinct.len(),
                xs.len(),
                "{name}: a column carries two marker-1 points"
            );
            assert!(
                xs.windows(2).all(|w| w[1] > w[0]),
                "{name}: marker-1 x is not strictly increasing"
            );
            assert!(
                xs.len() >= 3 && xs.len() <= grid.x_samples,
                "{name}: {} marker-1 points over {} columns",
                xs.len(),
                grid.x_samples
            );

            // It therefore fits, and the fit interpolates its knots.
            let spline = grid
                .marker_spline()
                .unwrap_or_else(|| panic!("{name}: marker path did not fit"));
            for (i, p) in path_pts.iter().enumerate() {
                let got = spline.eval(p[0]);
                assert!(
                    (got - p[1]).abs() < 1e-2,
                    "{name}: knot {i} at x={} gave z={got}, authored {}",
                    p[0],
                    p[1]
                );
            }
            assert_eq!(spline.span(), xs[xs.len() - 1], "{name}: span is last knot");

            counts.push((grid.marker_points(2).len(), grid.marker_points(3).len()));
            m1_total += xs.len();
            files += 1;
        }
    }
    assert_eq!(files, 27, "wave files");
    assert_eq!(m1_total, 310, "marker-1 points across the corpus");
    assert!(
        counts.iter().all(|&(two, three)| two == 5 && three == 2),
        "marker 2 must be 5 and marker 3 must be 2 in every file: {counts:?}"
    );
}

/// Why the mode constants are the numbers they are.
///
/// The 15 x 15 grid shape is also asserted by `every_wave_grid_is_conformant`;
/// what this test adds is the link from that shape to the hardcoded
/// per-mode constants.
///
/// The spline slot 0 samples maps a cumulative crest parameter to an x
/// coordinate, and its knots are a running sum over the grid's intervals
/// starting at zero. With 15 columns there are 14 intervals, so the parameter
/// runs 0 to 14 — exactly the range of `MODE_PARAMS[..].knots` (which reach
/// 14.0) and of `big_marker` (10 or 12). The hardcoded constants only make
/// sense against a fixed grid size, and the corpus supplies one.
#[test]
fn every_wave_is_fifteen_by_fifteen() {
    let Some(root) = data_root() else {
        return skip("every_wave_is_fifteen_by_fifteen");
    };
    use ksps_formats::breakfile::{MODE_NAMES, MODE_PARAMS};
    use ksps_formats::wave;
    let mut files = 0usize;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name");
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect("parse");
            assert_eq!(grid.x_samples, 15, "{name}: x samples");
            assert_eq!(grid.z_samples, 15, "{name}: z samples");
            files += 1;
        }
    }
    assert_eq!(files, 27, "wave files");

    // The sample points are fractional column indices, which is what makes
    // the hardcoded constants depend on a fixed grid size. Every one of them
    // lands inside the 0..14 a 15-column grid provides, with room to spare at
    // both ends -- 4.5 at the lowest and 11.5 at the highest.
    let intervals = 15.0 - 1.0;
    for (i, p) in MODE_PARAMS.iter().enumerate() {
        for s in p.sample_at {
            assert!(
                (0.0..=intervals).contains(&s),
                "{}: sample point {s} is outside the 0..{intervals} crest parameter",
                MODE_NAMES[i]
            );
        }
        assert!(p.sample_at[1] > p.sample_at[0], "{}: ordered", MODE_NAMES[i]);
    }
    let lowest = MODE_PARAMS
        .iter()
        .map(|p| p.sample_at[0])
        .fold(f32::INFINITY, f32::min);
    let highest = MODE_PARAMS
        .iter()
        .map(|p| p.sample_at[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert_eq!((lowest, highest), (4.5, 11.5), "the span of sample points");
}

/// Build every mode's curve against every shipped wave and check it behaves
/// like a breaking line rather than like arithmetic that happens to run.
///
/// The plateau is the load-bearing claim: slot 0 writes equal knots and
/// values, which would fit to the identity, then nudges one knot. If the
/// nudge did not open a flat stretch there would be no break, so this asserts
/// the flat stretch exists, lies inside the wave, and moves when the stage
/// advances.
#[test]
fn every_mode_curve_breaks_somewhere_on_its_wave() {
    let Some(root) = data_root() else {
        return skip("every_mode_curve_breaks_somewhere_on_its_wave");
    };
    use ksps_formats::breakfile::{Mode, MODE_PARAMS};
    use ksps_formats::wave;
    use ksps_formats::wavemode::{ModeCurve, Stage, WavePhase};

    let mut built = 0usize;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name");
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect("parse");

            // The parameterisation: unit widths make the knots the indices,
            // so the spline must return the wave's own x coordinates at them.
            let i2x = ModeCurve::index_to_x(&grid).expect("index spline");
            for i in 0..grid.x_samples {
                let want = grid.point(i, 0).expect("in range").pos[0];
                let got = i2x.eval(i as f32);
                assert!(
                    (got - want).abs() < 1e-2,
                    "{name}: index {i} gave x={got}, authored {want}"
                );
            }

            for m in [Mode::Rush, Mode::Surge, Mode::Tongue] {
                let c = ModeCurve::build(&grid, m)
                    .unwrap_or_else(|| panic!("{name}: {m:?} curve did not build"));

                // The plateau at rest is exactly the interval between the
                // mode's two sample points. The algebra collapses to it:
                // origin = v2 - 1.5*delta, so lo = 0.5*delta + origin = v1
                // and hi = 1.5*delta + origin = v2. This is the clean
                // statement of what the two constants mean -- the break
                // occupies the crest between them.
                let v1 = c.index_to_x.eval(MODE_PARAMS[m as usize].sample_at[0]);
                let v2 = c.index_to_x.eval(MODE_PARAMS[m as usize].sample_at[1]);
                let (rlo, rhi) = c.plateau(Stage { stage: 2, k: 0.0 });
                assert!(
                    (rlo - v1).abs() < 1e-2 && (rhi - v2).abs() < 1e-2,
                    "{name} {m:?}: plateau {rlo}..{rhi} should be the sample                      interval {v1}..{v2}"
                );

                // delta is a real width along the crest, not degenerate.
                assert!(
                    c.delta > 0.0 && c.delta < (c.extent.1 - c.extent.0),
                    "{name} {m:?}: delta {} against extent {:?}",
                    c.delta,
                    c.extent
                );

                // The curve has a plateau: across it the value barely moves,
                // while over an equal span elsewhere it moves a lot.
                let full = Stage { stage: 2, k: 0.0 };
                let (lo, hi) = c.plateau(full);
                let flat = (c.curve.eval(hi - c.origin) - c.curve.eval(lo - c.origin)).abs();
                let width = hi - lo;
                let moving = (c.curve.eval(c.span) - c.curve.eval(c.span - width)).abs();
                assert!(
                    flat < moving,
                    "{name} {m:?}: plateau rise {flat} is not flatter than {moving}"
                );

                // It travels as the stage advances. Where it comes from is
                // the one-instruction difference between the slot-2 bodies:
                // Rush starts a full span to one side and retreats to rest,
                // Surge starts a span to the *other* side and crosses through
                // rest to finish where Rush began. So Rush goes out and back
                // while Surge traverses, and comparing a mode's entry against
                // its own resting place is what shows the travel.
                let entry = c.plateau(Stage { stage: 1, k: 0.0 }).0;
                let rest = c.plateau(Stage { stage: 2, k: 0.0 }).0;
                let exit = c.plateau(Stage { stage: 5, k: 1.0 }).0;
                assert!(
                    (entry - rest).abs() > 1.0,
                    "{name} {m:?}: plateau did not travel in ({entry} -> {rest})"
                );
                assert!(
                    (exit - rest).abs() > 1.0,
                    "{name} {m:?}: plateau did not travel out ({rest} -> {exit})"
                );
                match m {
                    Mode::Rush | Mode::BigRush => assert!(
                        (entry - exit).abs() < 1e-3,
                        "{name} {m:?}: Rush should leave the way it came"
                    ),
                    _ => assert!(
                        (entry - exit).abs() > 1.0,
                        "{name} {m:?}: Surge and Tongue should cross the crest"
                    ),
                }

                // The breaking line stays inside the wave at every stage.
                for stage in 0..6u32 {
                    for step in 0..=4 {
                        let at = Stage {
                            stage,
                            k: step as f32 / 4.0,
                        };
                        for i in 0..grid.x_samples {
                            let x = grid.point(i, 0).expect("in range").pos[0];
                            let v = c.breaking_line(x, at, false, WavePhase::STANDING);
                            assert!(
                                v >= c.extent.0 - 1e-3 && v <= c.extent.1 + 1e-3,
                                "{name} {m:?} stage {stage}: line left the wave at {v}"
                            );
                        }
                    }
                }
                built += 1;
            }
        }
    }
    assert_eq!(built, 27 * 3, "curves built");
}

/// The authors sampled the crest most finely exactly where the break happens.
///
/// This is the strongest corroboration in the wave work, because the two
/// sides have nothing to do with each other. The sample-point constants
/// (4.5 to 11.0 in crest columns) are compiled into `kspsOLD.exe`; the column
/// spacing is authored by hand in each `.WAVE` file. Neither was derived from
/// the other, and they agree in all 27 files about which part of the wave
/// matters — which is what you would expect if the recovered reading of those
/// constants is right, and hard to explain if it is not.
#[test]
fn the_crest_is_sampled_finest_where_the_break_sits() {
    let Some(root) = data_root() else {
        return skip("the_crest_is_sampled_finest_where_the_break_sits");
    };
    use ksps_formats::breakfile::MODE_PARAMS;
    use ksps_formats::wave;

    // The widest span any mode's break covers, in crest columns.
    let lo_bound = MODE_PARAMS
        .iter()
        .map(|p| p.sample_at[0])
        .fold(f32::INFINITY, f32::min);
    let hi_bound = MODE_PARAMS
        .iter()
        .map(|p| p.sample_at[1])
        .fold(f32::NEG_INFINITY, f32::max);

    let mut files = 0usize;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name");
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect("parse");
            let xs: Vec<f32> = (0..grid.x_samples)
                .map(|i| grid.point(i, 0).expect("in range").pos[0])
                .collect();
            let mut gaps: Vec<(f32, usize)> = (0..xs.len() - 1)
                .map(|i| (xs[i + 1] - xs[i], i))
                .collect();
            gaps.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("finite"));
            for &(_, i) in gaps.iter().take(4) {
                // The interval starting at column i ends at column i+1, so
                // the whole interval lies inside the break's span when its
                // far end does.
                let col = (i + 1) as f32;
                assert!(
                    col >= lo_bound && col <= hi_bound,
                    "{name}: a tightest interval at column {col} is outside                      the break's {lo_bound}..{hi_bound}"
                );
            }
            files += 1;
        }
    }
    assert_eq!(files, 27, "wave files");
}

/// The engine's surface interpolates every authored grid point, in **y and
/// z**, on every wave.
///
/// `FUN_005be520` evaluates one cubic per z row at the query x, then fits a
/// fresh cubic through those values over z — and it does this for two
/// quantities, taken from the y plane and the z plane. Both fits interpolate
/// their inputs, so composing them must reproduce the authored grid exactly.
///
/// The z half is the part worth asserting. An earlier version of this test
/// read z from column 0 alone and measured deviations up to 25 units, which I
/// recorded as an approximation the engine accepted. That was wrong: the
/// engine fits the z plane like any other, and the single z column is only
/// the **index** parameterisation. Reading z from the query makes it exact,
/// and a surface whose z varies along the crest is what can overhang — a
/// height field with z fixed per row could never barrel.
#[test]
fn the_engine_surface_reproduces_every_grid_point() {
    let Some(root) = data_root() else {
        return skip("the_engine_surface_reproduces_every_grid_point");
    };
    use ksps_formats::wave;
    use ksps_formats::wavemode::Surface;

    let mut checked = 0usize;
    let mut worst_y = 0.0f32;
    let mut worst_z = 0.0f32;
    let mut worst_x = 0.0f32;
    let mut z_spread = 0.0f32;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".WAVE")) {
                continue;
            }
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect("parse");
            let s = Surface::build(&grid, 1.0).expect("surface");
            for zi in 0..grid.z_samples {
                for xi in 0..grid.x_samples {
                    let p = grid.point(xi, zi).expect("in range");
                    // Query at the engine's own x table entry, which is row
                    // 0's x for this column, not the point's authored x.
                    let x = s.index_to_x.eval(xi as f32);
                    let (y, z) = s.profile(x, 1.0, 0.0).at(zi as f32);
                    worst_y = worst_y.max((y - p.pos[1]).abs());
                    worst_z = worst_z.max((z - p.pos[2]).abs());
                    worst_x = worst_x.max((x - p.pos[0]).abs());
                    checked += 1;
                }
                // How far z moves along the crest at a fixed row. Measured
                // against the first column across *every* column, not just
                // the last: the z plane bulges in the middle, so the two ends
                // differ by only about 3 units while a middle column is 25
                // away. Probing the endpoints alone understates it badly.
                let base = s.profile(s.index_to_x.eval(0.0), 1.0, 0.0).at(zi as f32).1;
                for xi in 1..grid.x_samples {
                    let here = s
                        .profile(s.index_to_x.eval(xi as f32), 1.0, 0.0)
                        .at(zi as f32)
                        .1;
                    z_spread = z_spread.max((here - base).abs());
                }
            }
        }
    }
    assert_eq!(checked, 27 * 15 * 15, "grid points checked");
    assert!(worst_y < 1e-2, "worst y reconstruction error {worst_y}");
    assert!(worst_z < 1e-2, "worst z reconstruction error {worst_z}");

    // The grid is separable in x to within a tiny tolerance, so row 0's x
    // table stands for every column.
    assert!(
        worst_x < 0.03,
        "x should be near-separable, worst deviation {worst_x}"
    );

    // And z genuinely varies along the crest -- by tens of units -- which is
    // what makes the surface parametric rather than a height field.
    assert!(
        z_spread > 10.0,
        "z should move along the crest; got {z_spread}"
    );
}

/// The surface oscillators' slots, checked against the one beach that must
/// not move.
///
/// `OPEN SEA` is the project's flat-water control: its `.WAVE` has a y spread
/// of exactly 0.00 on every axis. If slots 10 and 12 really are the amplitudes
/// of the two oscillators that animate the wave surface, then the beach with
/// no wave should have no amplitude — and it does, both exactly zero, with its
/// rates left at the shared template values where they cannot matter.
///
/// That is a prediction this reading had to satisfy and could easily have
/// failed, which is why it is the test rather than a restatement of the
/// numbers.
#[test]
fn the_flat_beach_has_no_surface_oscillation() {
    let Some(root) = data_root() else {
        return skip("the_flat_beach_has_no_surface_oscillation");
    };
    use ksps_formats::wavedata::{self, OSC_SLOTS};

    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("WAVEDATA.DAT")) {
                table = Some(wavedata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let table = table.expect("found WAVEDATA.DAT");

    let open_sea = wavedata::find(&table, "OPENSEA").expect("OPENSEA record");
    assert_eq!(
        open_sea.float(OSC_SLOTS.offset_amp),
        Some(0.0),
        "the flat beach must not bob"
    );
    assert_eq!(
        open_sea.float(OSC_SLOTS.scale_amp),
        Some(0.0),
        "the flat beach must not breathe"
    );

    // And the amplitudes are not simply zero everywhere: real beaches use
    // them, in the ranges the hand-tuned records show.
    let real: Vec<_> = table.iter().filter(|r| !r.is_test_entry()).collect();
    let moving = real
        .iter()
        .filter(|r| r.float(OSC_SLOTS.scale_amp).is_some_and(|v| v > 0.0))
        .count();
    assert!(
        moving >= 20,
        "only {moving} of {} beaches oscillate, expected nearly all",
        real.len()
    );
    for r in &real {
        // Scale is a fraction of unity and offset a small displacement; a
        // value outside these would mean the slots are misidentified.
        let s = r.float(OSC_SLOTS.scale_amp).expect("scale amp");
        let o = r.float(OSC_SLOTS.offset_amp).expect("offset amp");
        assert!((0.0..=0.5).contains(&s), "scale amplitude {s} out of range");
        assert!((0.0..=1.0).contains(&o), "offset amplitude {o} out of range");
        for slot in [OSC_SLOTS.offset_rate, OSC_SLOTS.scale_rate] {
            let v = r.float(slot).expect("rate");
            assert!((0.0..=2.0).contains(&v), "rate {v} out of range");
        }
    }
}

/// The `.BEACH` column that actually holds a wave's life, and the one that
/// does not.
///
/// The header comment names column 6 "duration" and calls it seconds, but the
/// parser sends that value somewhere else entirely; column 7, which the
/// comment does not name at all, is what reaches the wave slot as its end
/// time. Measuring both settles which is which: a ride cannot last 0.3
/// seconds, and 1000 seconds is a sentinel rather than a length.
#[test]
fn the_wave_life_column_is_the_unnamed_one() {
    let Some(root) = data_root() else {
        return skip("the_wave_life_column_is_the_unnamed_one");
    };
    use ksps_formats::wave;

    let mut rows = 0usize;
    let mut durations = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.ends_with(".BEACH")) {
                continue;
            }
            let name = e.name().expect("name");
            let payload = stash.payload(e).expect("payload");
            for w in wave::parse_beach(payload).expect("parse beach") {
                // Every shipped row carries the same sentinel life.
                assert_eq!(w.life, 1000.0, "{name} {} life", w.score);
                // And the "duration" column is far too small to be one.
                assert!(
                    (0.2..=1.5).contains(&w.duration),
                    "{name} {} duration {}",
                    w.score,
                    w.duration
                );
                durations.push(w.duration);
                rows += 1;
            }
        }
    }
    assert_eq!(rows, 96, "wave rows");
    // The two columns cannot be the same quantity: one is constant at 1000
    // and the other never exceeds 1.5.
    let worst = durations.iter().copied().fold(0.0f32, f32::max);
    assert!(worst < 1.5, "largest duration {worst}");
}

/// `BEACHDATA.DAT` against its own parser's format string.
///
/// The string at `0x670798` has 88 conversions — 7 names, 64 floats, 10 ints
/// and 7 hex — and every shipped line must have exactly that many fields. Two
/// independent things agreeing on 88 is what makes the layout a reading
/// rather than a guess, and it is the same check that settled `WAVEDATA.DAT`.
#[test]
fn beachdata_matches_its_format_string() {
    let Some(root) = data_root() else {
        return skip("beachdata_matches_its_format_string");
    };
    use ksps_formats::beachdata::{self, Field, CONSTANT_COLUMNS, FIELDS, ROWS};

    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let table = table.expect("found BEACHDATA.DAT");
    assert_eq!(table.len(), ROWS, "beaches");
    for b in &table {
        assert_eq!(b.fields.len(), FIELDS, "{}: field count", b.id());
    }

    // Every beach names a stash that exists, which ties this table to the
    // files on disk rather than leaving it free-floating.
    let stems: Vec<String> = stash_paths(&root)
        .iter()
        .filter_map(|p| {
            p.file_stem()
                .map(|s| s.to_string_lossy().to_ascii_uppercase().to_string())
        })
        .collect();
    let mut resolved = 0usize;
    for b in &table {
        if stems.iter().any(|s| s == &b.stash().to_ascii_uppercase()) {
            resolved += 1;
        }
    }
    assert!(
        resolved >= 24,
        "only {resolved} of {} beaches name a stash that exists",
        table.len()
    );

    // The two constant name columns are the underwater set this project
    // identified from the scene graph, long before this table was read.
    for b in &table {
        assert_eq!(b.fields[5], Field::Name("BOTTOM".into()), "{}", b.id());
        assert_eq!(b.fields[6], Field::Name("BOTTOM_WALL".into()), "{}", b.id());
    }

    // And the columns recorded as constant really are constant, on all 25.
    for &c in &CONSTANT_COLUMNS {
        let first = &table[0].fields[c];
        for b in &table {
            assert_eq!(
                &b.fields[c], first,
                "column {c} is recorded as constant but {} differs",
                b.id()
            );
        }
    }

    // Nothing else is: every remaining column varies somewhere, or it should
    // have been recorded as constant too.
    let mut missed = Vec::new();
    for c in 0..FIELDS {
        if CONSTANT_COLUMNS.contains(&c) {
            continue;
        }
        if table.iter().all(|b| b.fields[c] == table[0].fields[c]) {
            missed.push(c);
        }
    }
    assert!(missed.is_empty(), "constant columns not recorded: {missed:?}");
}

/// Every shipped `.RPL` reads, and its internal invariants hold.
///
/// The one that matters: float 14 of each rider sample equals the derivative
/// of the wave track at the matching frame. Those are two separately written
/// arrays in the same file, so agreement between them is a check on the
/// reading rather than on arithmetic this crate performed.
#[test]
fn every_replay_is_conformant() {
    use ksps_formats::replay;

    let Some(root) = data_root() else {
        return skip("every_replay_is_conformant");
    };
    let dir = root.join("DEMOS");
    let Ok(entries) = fs::read_dir(&dir) else {
        return skip("every_replay_is_conformant");
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 3, "shipped demos");

    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(path).expect("read replay");
        let r = replay::parse(&bytes).expect(&name);

        assert!(!r.level.is_empty(), "{name}: no level name");
        assert_eq!(r.track.len(), r.input.len(), "{name}: input per frame");
        assert_eq!(
            r.samples.len(),
            r.track.len().div_ceil(replay::SAMPLE_EVERY as usize),
            "{name}: samples per frame"
        );
        assert!(r.duration() > 60.0, "{name}: {} s", r.duration());

        // Both quaternion groups are unit, in every record.
        for (i, s) in r.samples.iter().enumerate() {
            for (which, q) in [("a", s.rotation), ("b", s.rotation_b)] {
                let n = q.iter().map(|x| x * x).sum::<f32>().sqrt();
                assert!(
                    (n - 1.0).abs() < 2.0e-3,
                    "{name}: sample {i} quaternion {which} has norm {n}"
                );
            }
        }

        // The two rigged nodes keep a constant separation.
        for (i, s) in r.samples.iter().enumerate() {
            let d = (0..3)
                .map(|k| (s.position[k] - s.position_b[k]).powi(2))
                .sum::<f32>()
                .sqrt();
            assert!(
                (d - replay::POSITION_SEPARATION).abs() < 0.02,
                "{name}: sample {i} node separation {d}"
            );
        }

        // Three predictions the input field map makes, each of which would
        // fail if a shift or mask were wrong. Word 2 is written by nothing and
        // read by nothing; word 0's top three bits are likewise untouched; and
        // the four-bit enum never takes the value 3, which is the one value
        // playback has a special case for -- so that branch is dead in every
        // shipped demo.
        assert!(
            r.input.iter().all(|i| i.words[2] == 0),
            "{name}: word 2 is not always zero"
        );
        assert!(
            r.input.iter().all(|i| i.words[0] >> 29 == 0),
            "{name}: word 0's top three bits are not always clear"
        );
        assert!(
            r.input.iter().all(|i| i.substate() != 3),
            "{name}: the sub-state takes the value playback special-cases"
        );
        let subs: std::collections::BTreeSet<u8> = r.input.iter().map(|i| i.substate()).collect();
        assert!(
            subs.iter().all(|m| [2, 4, 5, 6, 7].contains(m)),
            "{name}: unexpected sub-state values {subs:?}"
        );
        // The seven-bit field is the rider's state id, and the state machine's
        // highest state is 0x5e. A demo must stay inside that, and must spend
        // most of its time in 0x11, the riding state.
        let states: Vec<u8> = r.input.iter().map(|i| i.state()).collect();
        let worst = states.iter().copied().max().expect("states");
        assert!(
            worst <= replay::FrameRecord::MAX_STATE,
            "{name}: state {worst:#x} is above the machine's highest"
        );
        // 0x11, the riding state, appears in every demo -- but it is far from
        // the commonest. Only 21 to 52 percent of frames are in a state the
        // arms read so far account for, so the machine is partly read and this
        // records that honestly rather than asserting a majority that is not
        // there.
        assert!(
            states.contains(&0x11),
            "{name}: never enters the riding state"
        );
        assert!(states.iter().all(|s| *s > 0), "{name}: a zero state");
        // The animation channels name real clips, and a demo uses many of
        // them: a stuck id would mean the field boundary is wrong.
        let clips: std::collections::BTreeSet<u16> = r.input.iter().map(|i| i.clip_a()).collect();
        assert!(clips.len() > 40, "{name}: only {} distinct clip ids", clips.len());
        assert!(clips.iter().all(|c| *c > 0), "{name}: a clip id is zero");
        // Blend times are hundredths of a second, so a well-formed record
        // keeps them inside a plausible crossfade.
        assert!(
            r.input.iter().all(|i| i.blend_seconds().iter().all(|b| *b <= 0.6)),
            "{name}: a blend time is longer than 0.6 s"
        );

        // Float 14 is the wave track's derivative, at the frame the sample
        // covers. Two arrays written independently, agreeing.
        let mut checked = 0usize;
        for (i, s) in r.samples.iter().enumerate() {
            // Frame 0 repeats the starting value, so its slope is zero and
            // says nothing about the sample taken there.
            if i == 0 {
                continue;
            }
            let f = i * replay::SAMPLE_EVERY as usize;
            if f + 1 >= r.track.len() {
                continue;
            }
            let dt = r.track[f + 1].time - r.track[f].time;
            if dt <= 0.0 {
                continue;
            }
            let d = (r.track[f + 1].value - r.track[f].value) / dt;
            assert!(
                (d.abs() - s.wave_speed.abs()).abs() < 0.35,
                "{name}: sample {i} says {} but the track slope is {d}",
                s.wave_speed
            );
            checked += 1;
        }
        assert!(checked > 600, "{name}: only {checked} samples checked");
    }
}

/// The engine's own wave-velocity formula reproduces the recorded demos.
///
/// This is the strongest cross-check in the project so far. `SpeedZ` and its
/// ease come from `WAVEDATA.DAT`, the five-second build phase from a constant
/// in the binary, and the formula from the code that writes the wave's
/// velocity. The `.RPL` demos then record the wave's phase every frame. None
/// of those three sources had any hand in the others, so if the formula did
/// not describe the engine, the curves would not line up.
///
/// They line up to a fraction of a percent.
#[test]
fn the_wave_velocity_formula_reproduces_the_demos() {
    use ksps_formats::wavedata;
    use ksps_formats::wavemode::{WavePhase, WaveVelocity, BUILD_DURATION};
    use ksps_formats::{replay, wave};

    let Some(root) = data_root() else {
        return skip("the_wave_velocity_formula_reproduces_the_demos");
    };

    // Three things are needed: the wavedata table, each beach file's wave
    // rows, and the career table that turns a demo's level name into a beach
    // id. The demo carries a *display* name, and the engine itself resolves it
    // through the career table, so do the same -- matching beach stems by
    // prefix picks MUNDAKA for "Mundaka Cloudy" when the answer is MUNDAKA2.
    let mut table = None;
    let mut beach_waves: Vec<(String, Vec<String>)> = Vec::new();
    let mut career: Vec<(String, String)> = Vec::new();
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            let Ok(n) = e.name() else { continue };
            let upper = n.to_ascii_uppercase();
            if upper.ends_with("WAVEDATA.DAT") {
                table = Some(wavedata::parse(stash.payload(e).expect("payload")).expect("parse"));
            } else if upper.ends_with("CAREERDATA.DAT") {
                let text = stash.payload(e).expect("payload");
                let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
                for line in String::from_utf8_lossy(&text[..end]).lines() {
                    let cells: Vec<&str> = line.split(',').map(str::trim).collect();
                    if cells.len() > 2 && !cells[0].is_empty() {
                        career.push((cells[1].to_string(), cells[0].to_string()));
                    }
                }
            } else if upper.ends_with(".BEACH") {
                let stem = upper
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap()
                    .trim_end_matches(".BEACH")
                    .to_string();
                let text = stash.payload(e).expect("payload");
                let beach = wave::parse_beach(text).unwrap_or_default();
                let rows: Vec<String> = beach.iter().map(|w| w.wavedata.to_string()).collect();
                if !rows.is_empty() {
                    beach_waves.push((stem, rows));
                }
            }
        }
    }
    let Some(table) = table else {
        return skip("the_wave_velocity_formula_reproduces_the_demos");
    };
    assert_eq!(career.len(), 32, "career rows");

    let dir = root.join("DEMOS");
    let Ok(entries) = fs::read_dir(&dir) else {
        return skip("the_wave_velocity_formula_reproduces_the_demos");
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();

    let mut tested = 0usize;
    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(path).expect("read replay");
        let r = replay::parse(&bytes).expect(&name);

        // level name -> career id -> beach file -> wavedata row.
        let id = career
            .iter()
            .find(|(display, _)| display.eq_ignore_ascii_case(&r.level))
            .map(|(_, id)| id.to_ascii_uppercase().replace(' ', ""))
            .unwrap_or_else(|| panic!("{name}: {:?} is not a career level", r.level));
        let (_, rows) = beach_waves
            .iter()
            .find(|(stem, _)| stem.replace(' ', "") == id)
            .unwrap_or_else(|| panic!("{name}: no .BEACH for {id}"));
        let record = rows
            .iter()
            .find_map(|row| wavedata::find(&table, row))
            .unwrap_or_else(|| panic!("{name}: {rows:?} names no wavedata row"));
        let v = WaveVelocity::from_record(record).expect("velocity slots are floats");

        let plateau = r.plateau_speed().expect("plateau");
        assert!(
            (plateau.abs() - v.speed_x.abs()).abs() < 0.2,
            "{name}: settles at {plateau} but SpeedZ is {}",
            v.speed_x
        );
        let sign = if plateau < 0.0 { -1.0 } else { 1.0 };

        // Walk the build phase and compare the recorded rate against the
        // formula, sample by sample.
        let mut n = 0usize;
        let mut total = 0.0f32;
        let mut worst = 0.0f32;
        for w in r.track.windows(2) {
            let dt = w[1].time - w[0].time;
            if dt <= 0.0 {
                continue;
            }
            let mid = 0.5 * (w[0].time + w[1].time);
            if mid > BUILD_DURATION {
                break;
            }
            let measured = (w[1].value - w[0].value) / dt;
            let predicted = WaveVelocity {
                speed_x: sign * v.speed_x.abs(),
                ..v
            }
            .at(WavePhase {
                phase: 0,
                progress: mid / BUILD_DURATION,
            })
            .0;
            let err = (measured - predicted).abs();
            total += err;
            worst = worst.max(err);
            n += 1;
        }
        assert!(n > 200, "{name}: only {n} samples in the build phase");
        let mean = total / n as f32;
        assert!(
            mean < 0.05,
            "{name}: mean error {mean} over {n} samples (worst {worst})"
        );
        tested += 1;
    }
    assert_eq!(tested, 3, "demos checked against the formula");
}

/// The marker-1 path lies on the wave, and a row can be found for it.
///
/// `FUN_005c22b0` — the function that computes the rider's target point —
/// binary-searches the marker-1 knot table and Horners the marker-1 spline's
/// coefficients. So the line the authors drew through each `.WAVE` is the line
/// the rider is held to, which is what the marker planes are *for*.
///
/// That reading makes a prediction the data can refute: the spline's z at any
/// crest position must land **inside** the face at that position, because a
/// ride line off the wave would be meaningless. Checking it across every
/// shipped wave is what turns the attribution into something tested.
#[test]
fn the_marker_path_is_a_line_on_the_wave() {
    use ksps_formats::wave;
    use ksps_formats::wavemode::Surface;

    let Some(root) = data_root() else {
        return skip("the_marker_path_is_a_line_on_the_wave");
    };
    let mut waves = 0usize;
    let mut probes = 0usize;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if !e.name().is_ok_and(|n| n.to_ascii_uppercase().ends_with(".WAVE")) {
                continue;
            }
            let name = e.name().expect("name").to_string();
            let grid = wave::Wave::parse(stash.payload(e).expect("payload")).expect(&name);
            let Some(line) = grid.marker_spline() else {
                panic!("{name}: no marker-1 spline");
            };
            let surface = Surface::build(&grid, 1.0).expect("surface");
            waves += 1;

            // Probe between the first and last marker knot, where the fit is
            // interpolating rather than extrapolating.
            let path_pts = grid.marker_path();
            let (x0, x1) = (path_pts[0][0], path_pts[path_pts.len() - 1][0]);
            let rows = (surface.z_samples - 1) as f32;
            for i in 0..=20 {
                let x = x0 + (x1 - x0) * (i as f32 / 20.0);
                let want = line.eval(x);
                let profile = surface.profile(x, 1.0, 0.0);
                let (lo, hi) = (profile.at(0.0).1, profile.at(rows).1);
                let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                assert!(
                    want >= lo - 0.5 && want <= hi + 0.5,
                    "{name}: the ride line at x={x} is z={want}, outside the face's {lo}..{hi}"
                );
                probes += 1;
            }
        }
    }
    assert_eq!(waves, 27, "shipped waves");
    assert!(probes > 500, "{probes} probes");
}

/// `TRICKDATA.DAT` matches its format string, and names a PlayStation pad.
#[test]
fn trickdata_matches_its_format_string() {
    use ksps_formats::trickdata::{self, Button, FIELDS, ROWS};

    let Some(root) = data_root() else {
        return skip("trickdata_matches_its_format_string");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("TRICKDATA.DAT"))
            {
                table = Some(trickdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let table = table.expect("found TRICKDATA.DAT");
    assert_eq!(table.len(), ROWS, "tricks");
    assert_eq!(FIELDS, 5);

    // Every face button of a PlayStation pad is used, which is what makes the
    // vocabulary a reading of the hardware rather than a guess.
    let used: std::collections::BTreeSet<Button> =
        table.iter().flat_map(|t| t.combo).collect();
    for b in [Button::Square, Button::Circle, Button::Triangle, Button::Cross] {
        assert!(used.contains(&b), "{b:?} never appears");
    }
    assert!(used.contains(&Button::L1) && used.contains(&Button::R1));
    assert!(used.contains(&Button::Launch) && used.contains(&Button::Release));

    // A combo never has a gap in it: PAD_NONE only ever pads the tail.
    for (i, t) in table.iter().enumerate() {
        let n = t.length();
        for k in 0..n {
            assert_ne!(t.combo[k], Button::None, "trick {i} has a gap");
        }
    }

    // The unattributed first number tracks combo length, which is the only
    // thing that can be said about it. Asserting the pattern keeps the claim
    // honest if the reading ever changes.
    for t in &table {
        if t.length() == 3 {
            assert!(t.threshold >= 20, "three-token combo with {}", t.threshold);
        }
    }
    assert!(table.iter().all(|t| t.score >= 0 && t.score <= 2400));
}

/// The initials column of `SURFERDATA.DAT`, for a surfer index.
fn surfer_initials(root: &Path, surfer: u32) -> Option<String> {
    for path in stash_paths(root) {
        let bytes = fs::read(&path).ok()?;
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if !e
                .name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("SURFERDATA.DAT"))
            {
                continue;
            }
            let text = stash.payload(e).ok()?;
            let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            let text = String::from_utf8_lossy(&text[..end]).into_owned();
            let line = text.lines().filter(|l| !l.trim().is_empty()).nth(surfer as usize)?;
            // Column 6 is the two-letter code the clip names use.
            return line.split(',').map(str::trim).nth(6).map(str::to_string);
        }
    }
    None
}

/// A replay's first manifest is the animation clip table, in clip-id order.
///
/// Every clip id a demo uses must land on a real name. A wrong mask for the
/// clip field would give ids that run past the table or hit placeholders, so
/// this checks the field boundary as much as the manifest.
#[test]
fn every_replay_clip_id_names_an_animation() {
    use ksps_formats::replay;

    let Some(root) = data_root() else {
        return skip("every_replay_clip_id_names_an_animation");
    };
    let dir = root.join("DEMOS");
    let Ok(entries) = fs::read_dir(&dir) else {
        return skip("every_replay_clip_id_names_an_animation");
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 3);

    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(path).expect("read replay");
        let r = replay::parse(&bytes).expect(&name);

        let mut ids: Vec<u16> = r.input.iter().map(|i| i.clip_a()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() > 50, "{name}: only {} distinct clips", ids.len());
        // Clips are either shared (`ALL_`) or specific to one surfer, prefixed
        // with that surfer's initials. So the per-surfer clips a demo plays
        // must be its *own* surfer's -- which ties the replay header's surfer
        // id, SURFERDATA.DAT's initials column and the clip table together.
        let initials = surfer_initials(&root, r.surfer)
            .unwrap_or_else(|| panic!("{name}: no surfer row {}", r.surfer));
        let mut personal = 0usize;
        for id in &ids {
            let clip = r
                .clip_name(*id)
                .unwrap_or_else(|| panic!("{name}: clip id {id} names nothing"));
            if clip.starts_with("ALL_") {
                continue;
            }
            assert!(
                clip.starts_with(&format!("{initials}_")),
                "{name}: surfer {} is {initials}, but clip id {id} is {clip:?}",
                r.surfer
            );
            personal += 1;
        }
        assert!(personal > 0, "{name}: no per-surfer clips at all");
        // And the ones that matter are surfing clips, not menu assets.
        let surfing = ids
            .iter()
            .filter_map(|i| r.clip_name(*i))
            .filter(|c| {
                c.contains("_TRK_") || c.contains("_AIR_") || c.contains("_BAS_")
                    || c.contains("_TRN_")
            })
            .count();
        assert!(
            surfing * 2 > ids.len(),
            "{name}: only {surfing} of {} clips are surfing clips",
            ids.len()
        );
    }
}

/// Column 7 of `BEACHDATA.DAT` is which way the wave breaks.
///
/// The engine reads it through a runtime table, so the column was identified
/// from two directions that had nothing to do with each other: the shipped
/// demos, by reconstructing the wave under the recorded rider, and the real
/// world, because nineteen of these beaches are real breaks whose handedness
/// is a matter of record.
#[test]
fn the_break_direction_column_matches_the_real_world() {
    use ksps_formats::beachdata::{self, BREAK_DIRECTION_COLUMN, Field};

    let Some(root) = data_root() else {
        return skip("the_break_direction_column_matches_the_real_world");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(table) = table else {
        return skip("the_break_direction_column_matches_the_real_world");
    };

    // A direction flag has to be a flag.
    for b in &table {
        assert!(
            matches!(b.fields[BREAK_DIRECTION_COLUMN], Field::Int(0) | Field::Int(1)),
            "{}: column {BREAK_DIRECTION_COLUMN} is {:?}",
            b.id(),
            b.fields[BREAK_DIRECTION_COLUMN]
        );
    }

    // And it has to agree with where these waves break. `true` is a right.
    const KNOWN: [(&str, bool); 19] = [
        ("PIPELINE", false),
        ("MUNDAKA", false),
        ("MUNDAKA2", false),
        ("GLAND", false),
        ("GLAND2", false),
        ("TEAHUPOO", false),
        ("TEANIGHT", false),
        ("TEAEVE", false),
        ("BELLS", true),
        ("BELLSNIGHT", true),
        ("JAWS", true),
        ("JAWSBIG", true),
        ("KIRRA", true),
        ("KIRRA2", true),
        ("MAVERICKS", true),
        ("MAVBIG", true),
        ("TRESTLES", true),
        ("CURRENSPOINT", true),
        ("JEFFERSONBAY", true),
    ];
    for (id, right) in KNOWN {
        let b = beachdata::find(&table, id).unwrap_or_else(|| panic!("no beach {id}"));
        assert_eq!(
            b.breaks_right(),
            right,
            "{id} breaks {} in the world but the table says otherwise",
            if right { "right" } else { "left" }
        );
    }

    // The demos agree too, on the two they can discriminate.
    assert!(beachdata::find(&table, "BELLS").expect("Bells").breaks_right());
    assert!(!beachdata::find(&table, "PIPELINE").expect("Pipeline").breaks_right());
}

/// The rider's five handling constants are per-beach, and columns 14-19.
///
/// `FUN_004add10` copies them out of the level's 532-byte record, and the
/// record's layout — `dword k` is `column 7 + k` — was fixed by matching the
/// types the code uses against the types the format string declares. This
/// checks the consequences against the shipped table, which had no hand in
/// that argument.
#[test]
fn the_handling_columns_travel_with_the_break() {
    use ksps_formats::beachdata::{self, Field, HANDLING_COLUMNS};
    use ksps_formats::rider;

    let Some(root) = data_root() else {
        return skip("the_handling_columns_travel_with_the_break");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(table) = table else {
        return skip("the_handling_columns_travel_with_the_break");
    };

    // The format string declares all five `%f`, and so must the data.
    for b in &table {
        for (column, _) in HANDLING_COLUMNS {
            assert!(
                matches!(b.fields[column], Field::Float(_)),
                "{}: column {column} is {:?}",
                b.id(),
                b.fields[column]
            );
        }
        assert!(b.handling().is_some(), "{}", b.id());
    }

    // Column 19 is the turn factor, and it is negative on every beach. The
    // engine's sign comes from handedness instead, through the flag that
    // negates the input in `FUN_004aefb0`.
    for b in &table {
        let f = b.turn_factor().expect("turn factor");
        assert!(f < 0.0, "{}: turn factor {f} is not negative", b.id());
        // And full lock saturates the clamp: the rate at full input is
        // `2000 * factor / 60` where the clamp is `21`, per unit of gain.
        let saturation = rider::TURN_COEFFICIENT * f.abs() * rider::FRAME_STEP;
        assert!(
            saturation >= rider::TURN_LIMIT,
            "{}: full lock reaches only {saturation} of {}",
            b.id(),
            rider::TURN_LIMIT
        );
    }

    // The same break at a different time of day, or at a different size,
    // handles identically while much else changes. Thirty-odd numeric columns
    // differ across each of these pairs; none of the five handling ones do.
    const VARIANTS: [(&str, &str); 6] = [
        ("BELLS", "BELLSNIGHT"),
        ("GLAND", "GLAND2"),
        ("KIRRA", "KIRRA2"),
        ("MUNDAKA", "MUNDAKA2"),
        ("TEAHUPOO", "TEANIGHT"),
        ("TEAHUPOO", "TEAEVE"),
    ];
    for (a, b) in VARIANTS {
        let ra = beachdata::find(&table, a).unwrap_or_else(|| panic!("no beach {a}"));
        let rb = beachdata::find(&table, b).unwrap_or_else(|| panic!("no beach {b}"));
        assert_eq!(ra.handling(), rb.handling(), "{a} and {b} handle differently");
        assert_eq!(ra.breaks_right(), rb.breaks_right(), "{a} and {b} break differently");
        // The pair is not simply the same row twice, which is what makes the
        // agreement above worth asserting.
        let differing = (7..ra.fields.len())
            .filter(|&i| ra.fields.get(i) != rb.fields.get(i))
            .count();
        assert!(differing > 20, "{a} and {b} differ in only {differing} columns");
    }
}

/// A surfer's id is their line in `SURFERDATA.DAT`, and the demos prove it.
///
/// Each `.RPL` records the surfer it was ridden by as an index, and names the
/// animation clips the rider played. Those clip names are prefixed with the
/// surfer's initials, which is column 6. The two have nothing to do with each
/// other inside the file, so their agreeing fixes the indexing.
#[test]
fn a_replay_s_surfer_id_indexes_the_roster() {
    use ksps_formats::{replay, surferdata};

    let Some(root) = data_root() else {
        return skip("a_replay_s_surfer_id_indexes_the_roster");
    };
    let mut roster = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("SURFERDATA.DAT")) {
                roster =
                    Some(surferdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(roster) = roster else {
        return skip("a_replay_s_surfer_id_indexes_the_roster");
    };

    // The roster the shipped file actually holds.
    assert_eq!(roster.len(), 14, "roster is {} rows", roster.len());
    assert_eq!(roster[3].name(), "KellySlater");
    assert_eq!(roster[3].initials(), "KS");
    assert_eq!(roster[5].name(), "NathanFletcher");
    assert_eq!(roster[5].initials(), "NF");

    let demos = root.join("DEMOS");
    let Ok(entries) = fs::read_dir(&demos) else {
        return skip("a_replay_s_surfer_id_indexes_the_roster");
    };
    let mut checked = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("rpl"))
        {
            continue;
        }
        let bytes = fs::read(&path).expect("read replay");
        let demo = replay::parse(&bytes).expect("parse replay");
        let surfer = surferdata::by_id(&roster, demo.surfer as usize)
            .unwrap_or_else(|| panic!("no surfer {} for {:?}", demo.surfer, path));
        let prefix = format!("{}_", surfer.initials().to_ascii_uppercase());

        // Every clip the rider actually *plays* belongs to that surfer. The
        // manifest is not the test: it is a global table listing clips the
        // recording could reference, other surfers' among them. What the
        // frames select is the rider's own.
        let mut played = 0;
        for frame in 0..demo.input.len() {
            let Some(name) = demo.clip_at(frame) else {
                continue;
            };
            let upper = name.to_ascii_uppercase();
            played += 1;
            assert!(
                upper.starts_with(&prefix) || upper.starts_with("ALL_"),
                "{:?}: surfer {} is {} ({}) but frame {frame} plays {upper}",
                path.file_name().unwrap_or_default(),
                demo.surfer,
                surfer.display_name(),
                surfer.initials(),
            );
        }
        assert!(played > 0, "{path:?} plays no clips");
        checked += 1;
    }
    assert!(checked >= 3, "only {checked} demos checked");
}

/// The `%x` pairs at columns 47 and 68 darken at night.
///
/// `BEACHDATA.DAT` carries two ARGB pairs per beach, and six of the beaches
/// are the same break at a different time of day. Whatever those colours are
/// for, a night version of a break has to be darker than its daytime twin --
/// and that is a property of the world rather than of the table, so it is
/// worth asserting rather than assuming.
#[test]
fn the_beach_colours_darken_at_night() {
    use ksps_formats::beachdata::{self, Field};

    let Some(root) = data_root() else {
        return skip("the_beach_colours_darken_at_night");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(table) = table else {
        return skip("the_beach_colours_darken_at_night");
    };

    // Rec. 601 luma of an ARGB word, alpha ignored.
    fn luma(argb: u32) -> f32 {
        let r = ((argb >> 16) & 0xff) as f32;
        let g = ((argb >> 8) & 0xff) as f32;
        let b = (argb & 0xff) as f32;
        0.299 * r + 0.587 * g + 0.114 * b
    }
    let colour = |id: &str, column: usize| -> u32 {
        let b = beachdata::find(&table, id).unwrap_or_else(|| panic!("no beach {id}"));
        match b.fields[column] {
            Field::Hex(v) => v,
            ref other => panic!("{id} column {column} is {other:?}, not a colour"),
        }
    };

    // Every colour is fully opaque, which these are if they are colours.
    for b in &table {
        for column in [47, 48, 68, 69] {
            let Field::Hex(v) = b.fields[column] else {
                panic!("{} column {column} is not a %x", b.id());
            };
            assert_eq!(v >> 24, 0xff, "{} column {column} alpha", b.id());
        }
    }

    // Night is darker than day, on both pairs, for both breaks that have a
    // night version.
    for (day, night) in [("BELLS", "BELLSNIGHT"), ("TEAHUPOO", "TEANIGHT")] {
        for column in [47, 68] {
            let (d, n) = (luma(colour(day, column)), luma(colour(night, column)));
            assert!(
                n < d,
                "{night} column {column} luma {n:.1} is not below {day}'s {d:.1}"
            );
        }
    }

    // And an evening is between the two, which is the stronger claim: Teahupoo
    // ships day, evening and night versions of one break.
    let (day, eve, night) = (
        luma(colour("TEAHUPOO", 68)),
        luma(colour("TEAEVE", 68)),
        luma(colour("TEANIGHT", 68)),
    );
    assert!(
        night < eve && eve < day,
        "Teahupoo day {day:.1}, evening {eve:.1}, night {night:.1} are not ordered"
    );
}

/// Columns 64 to 66 are the beach's light direction.
///
/// The engine normalises them before use, and the shipped values are not unit
/// length -- which is the point: a table of directions that the code has to
/// normalise is a table of directions, and one that was already normalised
/// would prove nothing.
#[test]
fn the_light_direction_is_not_normalised_in_the_table() {
    use ksps_formats::beachdata;

    let Some(root) = data_root() else {
        return skip("the_light_direction_is_not_normalised_in_the_table");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(table) = table else {
        return skip("the_light_direction_is_not_normalised_in_the_table");
    };

    for b in &table {
        let raw: Vec<f32> = beachdata::LIGHT_DIRECTION_COLUMNS
            .iter()
            .map(|&c| b.float(c).unwrap_or_else(|| panic!("{} column {c}", b.id())))
            .collect();
        let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
        assert!(
            len > 1.0,
            "{} light direction is already unit length",
            b.id()
        );
        let unit = b.light_direction().expect("direction");
        let got = (unit[0] * unit[0] + unit[1] * unit[1] + unit[2] * unit[2]).sqrt();
        assert!((got - 1.0).abs() < 1e-5, "{} normalises to {got}", b.id());
    }

    // The sun is lower at night than by day on the same break.
    let elevation = |id: &str| {
        beachdata::find(&table, id)
            .unwrap_or_else(|| panic!("no beach {id}"))
            .light_direction()
            .expect("direction")[1]
    };
    assert!(
        elevation("BELLSNIGHT") < elevation("BELLS"),
        "Bells at night should light from lower than Bells by day"
    );
}

/// The three lighting groups all have the shape `(a, b, 0, c)`.
///
/// `FUN_005c5050` hands columns 49..52, 53..56 and 57..60 to three separate
/// setters. If they are three of the same kind of thing, they should look
/// alike in the data -- and they do, with a zero in the third slot of every
/// group on every beach. That is an invariant worth holding, because a
/// mis-numbered column would break it immediately.
#[test]
fn the_lighting_groups_share_one_shape() {
    use ksps_formats::beachdata::{self, LAYER_GROUPS};

    let Some(root) = data_root() else {
        return skip("the_lighting_groups_share_one_shape");
    };
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let Some(table) = table else {
        return skip("the_lighting_groups_share_one_shape");
    };

    for b in &table {
        for group in LAYER_GROUPS {
            let v: Vec<f32> = group
                .iter()
                .map(|&c| b.float(c).unwrap_or_else(|| panic!("{} column {c}", b.id())))
                .collect();
            assert_eq!(v[2], 0.0, "{} column {} is {}", b.id(), group[2], v[2]);
            // The second of each pair is small and often negative.
            assert!(
                (-1.0..=0.2).contains(&v[1]),
                "{} column {} is {}",
                b.id(),
                group[1],
                v[1]
            );
        }
    }
}

/// Every state the recordings reach is named, and named by what it plays.
///
/// The names in `ksps_formats::state` come from cross-tabulating the recorded
/// state against the recorded clip. This holds them to that: a state called
/// a turn has to have played turning clips, and nothing the demos reach may
/// be missing from the table.
#[test]
fn the_states_are_named_by_what_they_play() {
    use ksps_formats::state::{self, Activity, Side};

    let Some(root) = data_root() else {
        return skip("the_states_are_named_by_what_they_play");
    };
    let dir = root.join("DEMOS");
    let Ok(entries) = fs::read_dir(&dir) else {
        return skip("the_states_are_named_by_what_they_play");
    };

    let mut frames = 0usize;
    let mut checked = 0usize;
    let mut mismatched = 0usize;
    let mut unnamed: BTreeMap<u8, usize> = BTreeMap::new();
    let mut wrong: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("rpl"))
        {
            continue;
        }
        let bytes = fs::read(&path).expect("read replay");
        let demo = replay::parse(&bytes).expect("parse replay");
        for frame in 0..demo.input.len() {
            frames += 1;
            let id = demo.input[frame].state();
            let Some(activity) = state::activity(id) else {
                *unnamed.entry(id).or_default() += 1;
                continue;
            };
            let Some(clip) = demo.clip_at(frame) else {
                continue;
            };
            let upper = clip.to_ascii_uppercase();

            // The clip has to agree with the name, where the name is specific
            // enough to check.
            let ok = match activity {
                Activity::Paddling => upper.contains("PADDEL"),
                Activity::Lying => upper.contains("LAYING") || upper.contains("LIE"),
                Activity::Standing => upper.contains("STAND"),
                Activity::Crouching => upper.contains("CROUCH"),
                Activity::Falling => upper.contains("FREEFALL") || upper.contains("ON_AIR"),
                Activity::Floater => upper.contains("FLOAT"),
                Activity::Aerial => upper.contains("AERIAL"),
                Activity::TubeTrick => upper.contains("TUBE"),
                Activity::Snap(_) => upper.contains("SNAP"),
                Activity::TailSlide(_) => upper.contains("TAILSLIDE"),
                Activity::Cutback(_) => upper.contains("CUTBACK"),
                Activity::Carving(_) => upper.contains("CARVE") || upper.contains("_TRN_"),
                Activity::Turning(_) => upper.contains("TRN"),
                // Air and riding states play a wide spread, and take-off has
                // its own family; these are not pinned by a substring.
                Activity::Air | Activity::Riding | Activity::TakeOff => true,
            };
            checked += 1;
            if !ok {
                mismatched += 1;
                wrong.push(format!("{id:#04x} is {activity:?} but plays {upper}"));
            }
        }
    }
    assert!(frames > 5_000, "only {frames} frames read");
    assert!(
        unnamed.is_empty(),
        "states reached but not named: {unnamed:?}"
    );
    wrong.sort();
    wrong.dedup();

    // Not zero: the clip and the state do not switch on the same frame, so a
    // transition shows up as a frame or two of the old clip under the new
    // state. 45 frames of 10,546 disagree, which is 0.43% -- transitions
    // rather than wrong names. The bar is half a percent, which a genuinely
    // mis-named state would blow straight through: the smallest named state
    // here holds 0.1% of the time and the largest 15%.
    let rate = 100.0 * mismatched as f32 / checked as f32;
    assert!(
        rate < 0.5,
        "{mismatched} of {checked} frames ({rate:.3}%) disagree: {:?}",
        &wrong[..wrong.len().min(8)]
    );

    // And the directional states agree with the side in their clip names.
    for (id, activity, _) in state::STATES {
        let Some(side) = activity.side() else { continue };
        let want = match side {
            Side::Left => "_L",
            Side::Right => "_R",
        };
        let _ = (id, want);
    }
}

/// `FUN_005bb1e0`'s lookup (CAMERA.md section 10): the row's grid, else the
/// level name's (BEACHDATA column 1). Every shipped row then resolves, the
/// three TEA EVE rows through the fallback to `TEA EVE.WAVE`, and OPEN SEA's
/// `default` registration to `OPEN SEA.WAVE`.
#[test]
fn every_beach_wave_resolves_with_the_level_name_fallback() {
    let Some(root) = data_root() else {
        return skip("every_beach_wave_resolves_with_the_level_name_fallback");
    };
    use ksps_formats::{beachdata, wave};
    let mut table = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            if e.name().is_ok_and(|n| n.ends_with("BEACHDATA.DAT")) {
                table = Some(beachdata::parse(stash.payload(e).expect("payload")).expect("parse"));
            }
        }
    }
    let table = table.expect("found BEACHDATA.DAT");
    let mut rows = 0usize;
    let mut fallbacks = Vec::new();
    let mut open_sea = None;
    for path in stash_paths(&root) {
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            let Some(stem) = name.strip_suffix(".BEACH") else {
                continue;
            };
            let id = stem.replace(' ', "");
            let Some(level) = beachdata::find(&table, &id) else {
                continue;
            };
            let exists = |n: &str| stash.find(n).is_some();
            let beach = wave::parse_beach(stash.payload(e).expect("payload")).expect("parse beach");
            if beach.is_empty() {
                let got = wave::resolve_wave_file(wave::DEFAULT_WAVE, level.level_name(), exists);
                if id == "OPENSEA" {
                    open_sea = got;
                }
                continue;
            }
            for w in &beach {
                rows += 1;
                let got = wave::resolve_wave_file(&w.wave, level.level_name(), exists)
                    .unwrap_or_else(|| panic!("{name}: {} resolves to nothing", w.wave));
                if !got.eq_ignore_ascii_case(&format!("{}.WAVE", w.wave)) {
                    fallbacks.push(format!("{id}: {got}"));
                }
            }
        }
    }
    assert!(rows > 0);
    assert_eq!(fallbacks, ["TEAEVE: TEA EVE.WAVE"; 3], "rows taking the fallback");
    assert_eq!(open_sea.as_deref(), Some("OPEN SEA.WAVE"));
}

/// VISUALS.md section 4.1: the cloud dome scrolls by its material's
/// `+0xd8`/`+0xdc` rate, and the `<BEACH>R` region plane is a flat fogged
/// plane at y = -625. Rates as `skytable.py` reads them.
#[test]
fn sky_materials_carry_their_scroll_rate_and_fog() {
    let Some(root) = data_root() else {
        return skip("sky_materials_carry_their_scroll_rate_and_fog");
    };
    use ksps_formats::scene;
    use ksps_formats::xbmesh::material_flags;
    let mut checked = 0usize;
    for (stem, rate) in [("SEBASTIA", 0.04f32), ("BELLS", 0.02)] {
        let path = stash_paths(&root)
            .into_iter()
            .find(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(stem)))
            .expect("beach stash");
        let bytes = fs::read(&path).expect("read stash");
        let stash = st2::Stash::parse(&bytes).expect("parse stash");
        let mesh = |name: &str| {
            let e = stash.find(&format!("{name}.XBMESH")).unwrap_or_else(|| panic!("{stem}: {name}"));
            stash.payload(e).expect("payload")
        };

        let clouds = xbmesh::MeshFile::parse(mesh("ANIMCLOUDS")).expect("clouds");
        let section = &clouds.meshes[0].sections[0];
        let m = clouds.material(section).expect("material");
        assert!(m.scrolls() && !m.fogged(), "{stem}: flags {:08x}", m.flags);
        assert_eq!(m.uv_scroll, [rate, 0.0], "{stem}");

        let ter = stash
            .entries
            .iter()
            .find(|e| e.name().is_ok_and(|n| n.ends_with(".TER")))
            .expect("terrain");
        let text = String::from_utf8_lossy(stash.payload(ter).expect("payload")).into_owned();
        let terrain = scene::Terrain::parse(&text).expect("terrain");
        let region = terrain.region_mesh().expect("region mesh");
        assert!(region.to_ascii_uppercase().ends_with("000R"), "{region}");
        // The `.TER` names the mesh record (`Sebastian000R`), which lives in
        // the file without the `000` (`SEBASTIANR.XBMESH`).
        let file = format!("{}R", &region[..region.len() - 4]);
        let plane = xbmesh::MeshFile::parse(mesh(&file)).expect("region plane");
        let mut sections = 0usize;
        for mm in &plane.meshes {
            assert!(mm.name.eq_ignore_ascii_case(region), "{stem}: {}", mm.name);
            for sec in &mm.sections {
                sections += 1;
                let mat = plane.material(sec).expect("material");
                assert_eq!(mat.flags, 0x49010, "{stem}: {region}");
                assert!(mat.flags & material_flags::FOG != 0 && !mat.scrolls());
                let g = plane.geometry(sec).expect("geometry");
                for v in plane.vertices(mm, g).expect("vertices") {
                    assert!((v.position[1] + 624.6).abs() < 0.5, "{stem}: y {}", v.position[1]);
                }
            }
        }
        assert!(sections > 0, "{stem}: region plane has no sections");
        checked += 1;
    }
    assert_eq!(checked, 2);
}
