//! `ksps_game::shader_lets` over Bevy's own shaders, as this build resolves
//! them (cargo metadata): every one is rewritten without an error, none
//! keeps a texture or sampler `let`, each rewritten file still parses as
//! WESL, and the PBR files Safari refused are among those rewritten.
use std::path::{Path, PathBuf};

use ksps_game::shader_lets::{has_handle_let, rewrite};

/// The source directories of the Bevy crates in this build.
fn bevy_dirs() -> Vec<PathBuf> {
    let out = std::process::Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .output()
        .expect("cargo metadata");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut dirs: Vec<PathBuf> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"].as_str().is_some_and(|n| n == "bevy" || n.starts_with("bevy_")))
        .filter_map(|p| Path::new(p["manifest_path"].as_str()?).parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

fn shaders(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            shaders(&p, out);
        } else if p.extension().is_some_and(|x| x == "wesl" || x == "wgsl") {
            out.push(p);
        }
    }
}

#[test]
fn every_bevy_shader_is_rewritten_cleanly() {
    let dirs = bevy_dirs();
    assert!(dirs.iter().any(|d| d.ends_with("bevy_pbr-0.20.0")), "no bevy_pbr 0.20.0 among {dirs:?}");
    let mut files = Vec::new();
    for d in &dirs {
        shaders(&d.join("src"), &mut files);
    }
    let mut rewritten = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        // naga_oil's `#if` files are left alone by the plugin.
        if f.extension().is_some_and(|x| x == "wgsl") && src.contains("#if") {
            assert!(!has_handle_let(&src), "{}: a texture let under #if", f.display());
            continue;
        }
        match rewrite(&src) {
            Ok(None) => assert!(!has_handle_let(&src)),
            Ok(Some((out, n))) => {
                assert!(!has_handle_let(&out), "{}: a let left", f.display());
                if f.extension().is_some_and(|x| x == "wesl") {
                    out.parse::<wesl::syntax::TranslationUnit>()
                        .unwrap_or_else(|e| panic!("{}: not WESL after the rewrite: {e}", f.display()));
                }
                let name = f.strip_prefix(f.ancestors().find(|a| a.ends_with("src")).unwrap()).unwrap();
                eprintln!("{}: {n} lets", name.display());
                rewritten.push(name.to_string_lossy().replace('\\', "/"));
            }
            Err(e) => panic!("{}: {e}", f.display()),
        }
    }
    eprintln!("{} shaders, {} rewritten", files.len(), rewritten.len());
    for want in ["render/pbr_fragment.wesl", "render/pbr_prepass.wesl", "render/pbr_prepass_functions.wesl"] {
        assert!(rewritten.iter().any(|r| r == want), "{want} not rewritten: {rewritten:?}");
    }
}
