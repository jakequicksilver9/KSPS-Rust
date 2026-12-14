use std::path::PathBuf;

fn main() {
    let mut game = None;
    let mut out = PathBuf::from("target/pack");
    let mut a = std::env::args().skip(1);
    while let Some(k) = a.next() {
        match k.as_str() {
            "--game" => game = a.next().map(PathBuf::from),
            "--out" => out = a.next().map(PathBuf::from).expect("--out needs a path"),
            _ => panic!("usage: ksps-pack --game <Game/Data dir> --out <dir>"),
        }
    }
    let game = game.expect("--game <Game/Data dir> is required");
    match ksps_pack::build_pack(&game, &out) {
        Ok(b) => {
            println!("raw {} B, brotli {} B (unique files)", b.total_raw, b.total_br);
            println!("shared+surfer+tables {} B", b.base_br);
            for (k, v) in &b.beach_br {
                println!("{k}: {v} B own files");
            }
        }
        Err(e) => {
            eprintln!("ksps-pack: {e}");
            std::process::exit(1);
        }
    }
}
