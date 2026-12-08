//! How hard a real player holds the stick, from the lean step in clip names.
use std::collections::BTreeMap;
fn main() {
    let root = std::env::args().nth(1).expect("data root");
    let dir = std::path::Path::new(&root).join("DEMOS");
    let mut steps: BTreeMap<i32, usize> = BTreeMap::new();
    let mut total = 0usize;
    for e in std::fs::read_dir(&dir).expect("demos") {
        let p = e.expect("entry").path();
        if p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_uppercase())
            != Some("RPL".into())
        { continue; }
        let bytes = std::fs::read(&p).expect("read");
        let demo = ksps_formats::replay::parse(&bytes).expect("parse");
        for f in &demo.input {
            let id = f.clip_a();
            let name = demo.manifests[0]
                .get(id as usize)
                .cloned()
                .unwrap_or_default()
                .to_ascii_uppercase();
            if !name.contains("_TRN_") { continue; }
            total += 1;
            let tail = name.rsplit('_').next().unwrap_or("").to_string();
            if let Ok(n) = tail.parse::<i32>() { *steps.entry(n).or_default() += 1; }
        }
    }
    println!("{total} turn-clip frames");
    for (k, v) in &steps {
        println!("  step {k:>2}  {v:>6}  {:>5.1}%", 100.0 * *v as f32 / total as f32);
    }
}
