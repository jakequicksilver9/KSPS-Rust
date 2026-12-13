"""Native vs wasm engine maths check (plan 11, Task 21).

Packs the files the engine opens for four beaches (install data: written
only under target/, never tracked), runs `frame_hash` natively and under
wasmtime (preopening only the directory with the pack), and compares the
per-tick hashes. Exit 0 if every beach matches.

  py tools/drift/wasm_engine_check.py --game "<game dir>" [--wasmtime PATH] [--ticks N]
"""
import argparse, os, subprocess, sys

BEACHES = ["SEBASTIAN", "TRESTLES", "INDOOR", "PIPELINE"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--game", default=os.environ.get("KSPS_GAME"))
    ap.add_argument("--wasmtime", default="wasmtime")
    ap.add_argument("--ticks", default="3600")
    a = ap.parse_args()
    if not a.game:
        sys.exit("need --game or KSPS_GAME")
    env = dict(os.environ, MSYS_NO_PATHCONV="1")
    sub = lambda *c: subprocess.run(c, check=True, env=env)
    sub("cargo", "build", "-q", "--release", "-p", "ksps-formats", "--example", "frame_hash")
    sub("cargo", "build", "-q", "--release", "-p", "ksps-formats", "--example", "frame_hash",
        "--target", "wasm32-wasip1")
    exe = "target/release/examples/frame_hash" + (".exe" if os.name == "nt" else "")
    wasm = "target/wasm32-wasip1/release/examples/frame_hash.wasm"
    work = os.path.join("target", "wasm_engine_check")
    os.makedirs(work, exist_ok=True)
    pack = os.path.join(work, "inst.pack")
    sub(exe, "pack", a.game, pack)
    bad = 0
    for b in BEACHES:
        n = subprocess.run([exe, "run", pack, b, a.ticks], check=True, capture_output=True).stdout
        w = subprocess.run([a.wasmtime, "run", "--dir", work + "::/p", wasm, "run", "/p/inst.pack",
                            b, a.ticks], check=True, capture_output=True, env=env).stdout
        nl, wl = n.splitlines(), w.splitlines()
        first = next((i for i, (x, y) in enumerate(zip(nl, wl)) if x != y), None)
        if nl == wl:
            print(f"{b}: SAME ({len(nl) - 1} ticks) {nl[-1].decode()}")
        else:
            bad += 1
            print(f"{b}: DIFFER, first differing line {first}")
    sys.exit(1 if bad else 0)


main()
