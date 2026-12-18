//! Every WGSL module the page gave the browser, checked the way Safari
//! checks it: no `let` may hold a texture or a sampler (WebKit refuses a
//! `let` of a type that cannot be constructed; Chrome and naga accept it).
//!
//!     cargo run -p ksps-web --example wgsl_lets -- <dir of .wgsl files>
//!
//! Each file is parsed and validated with naga; every named expression (a
//! `let`) whose type is a texture, a sampler or a binding array of them is
//! listed with its line, and so is a file naga cannot check. Exits 1 when
//! any is, 0 when there are files and none is. `tools/drift/web_check.py
//! shaders` runs it over a replay's modules (drive.mjs --pipelines=1).
use std::path::PathBuf;
use std::process::ExitCode;

use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Function, Module, TypeInner};

fn is_handle(module: &Module, ty: &TypeInner) -> bool {
    match ty {
        TypeInner::Image { .. } | TypeInner::Sampler { .. } => true,
        TypeInner::BindingArray { base, .. } => is_handle(module, &module.types[*base].inner),
        _ => false,
    }
}

/// The handle-typed lets of one function: (name, line).
fn lets_of(module: &Module, f: &Function, info: &naga::valid::FunctionInfo, src: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for (h, name) in f.named_expressions.iter() {
        let ty = info[*h].ty.inner_with(&module.types);
        if is_handle(module, ty) {
            let line = f.expressions.get_span(*h).location(src).line_number;
            out.push((name.clone(), line));
        }
    }
    out
}

fn main() -> ExitCode {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: wgsl_lets <dir of .wgsl files>");
        return ExitCode::from(2);
    };
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(d) => d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "wgsl")).collect(),
        Err(e) => {
            eprintln!("{}: {e}", dir.display());
            return ExitCode::from(2);
        }
    };
    files.sort();
    let (mut bad, mut lets) = (0, 0);
    for path in &files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                println!("{name}: unreadable: {e}");
                bad += 1;
                continue;
            }
        };
        let module = match naga::front::wgsl::parse_str(&src) {
            Ok(m) => m,
            Err(e) => {
                println!("{name}: naga cannot parse it:\n{}", e.emit_to_string(&src));
                bad += 1;
                continue;
            }
        };
        let info = match Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module) {
            Ok(i) => i,
            Err(e) => {
                println!("{name}: naga cannot validate it:\n{}", e.emit_to_string(&src));
                bad += 1;
                continue;
            }
        };
        let mut found = Vec::new();
        for (h, f) in module.functions.iter() {
            let fname = f.name.clone().unwrap_or_default();
            found.extend(lets_of(&module, f, &info[h], &src).into_iter().map(|l| (fname.clone(), l)));
        }
        for (i, ep) in module.entry_points.iter().enumerate() {
            found.extend(
                lets_of(&module, &ep.function, info.get_entry_point(i), &src).into_iter().map(|l| (ep.name.clone(), l)),
            );
        }
        for (fname, (lname, line)) in &found {
            let text = src.lines().nth(*line as usize - 1).unwrap_or("").trim();
            println!("{name}:{line}: fn {fname}: let {lname} holds a texture or sampler: {text}");
        }
        lets += found.len();
    }
    println!("{} WGSL modules, {lets} texture or sampler lets, {bad} not checked", files.len());
    if files.is_empty() || lets > 0 || bad > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
