#!/usr/bin/env python
"""Drift guard: record scripted viewer runs, and check a build against them.

    py tools/drift/drift.py record --out captures/drift/<name> [--viewer-bin P]
    py tools/drift/drift.py check  --base captures/drift/base  [--viewer-bin P]
    py tools/drift/drift.py check  --base A --new B      # compare two recordings
    py tools/drift/drift.py record --keys --out captures/drift/base-keys   # key-level replay
    ... --hide-guide                                      # KSPS_HIDE_GUIDE=1 (the controls guide off)

The key-level replay (--keys) plays tools/drift/inputs/keys_carve.csv (key down/up
events by engine tick, KSPS_KEY_REPLAY) through the viewer's keyboard system, on
SEBASTIAN only, and has its own baseline.

Runs the release viewer (engine mode, KSPS_NO_OVERLAY=1, 1280x720, seed 1) on
each of three beaches with each of three scripted inputs (tools/drift/inputs,
made by gen_inputs.py), and on one beach-switch run (SEBASTIAN, then TRESTLES,
then INDOOR, by KSPS_DRIFT_SWITCH). Capture counts engine ticks, on a manual
clock, so two runs of one build write the same bytes.

Per run: <beach>-<input>.telemetry.csv, <beach>-<input>.camtrace.csv and
<beach>-<input>.frames/frame_NNN.png (a frame every 300 ticks). The switch run
is switch-carve.* and has no camera trace: the frames the pause shows while a
beach prepares depend on how long it takes.

check compares the CSVs and traces byte for byte, and each frame by the
largest per-channel difference per pixel: at most 8 on at least 99.9 % of
pixels (GPU noise). It prints the first differing row or frame and exits 1.
The recordings live under captures/ (ignored); never commit them.
"""
import argparse
import os
import pathlib
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
BEACHES = [
    ("SEBASTIAN", "BEACHES/SEBASTIA.ST2"),
    ("TRESTLES", "BEACHES/TRESTLES.ST2"),
    ("INDOOR", "BEACHES/INDOOR.ST2"),
]
INPUTS = ["carve", "tricks", "wipeout"]
EVERY = 300
# Frame k is taken at tick k * EVERY, so 8 frames end the run at tick 2700, the last
# row of the input scripts: no tick reads the live pad or keyboard.
COUNT = 8
SWITCH_COUNT = 8
SWITCH_EVERY = 650
PIXEL_TOL = 8
PIXEL_SHARE = 0.999
TIMEOUT = 900


def data_root():
    if os.environ.get("KSPS_DATA"):
        return os.environ["KSPS_DATA"]
    game = os.environ.get("KSPS_GAME")
    if game:
        return str(pathlib.Path(game) / "Game" / "Data")
    return None


def find_bin(arg):
    if arg:
        return pathlib.Path(arg)
    exe = "ksps-viewer.exe" if os.name == "nt" else "ksps-viewer"
    for base in (os.environ.get("CARGO_TARGET_DIR"), ROOT / "target"):
        if base and (pathlib.Path(base) / "release" / exe).is_file():
            return pathlib.Path(base) / "release" / exe
    sys.exit("no release viewer found: build it (cargo build --release -p ksps-viewer) or pass --viewer-bin")


HIDE_GUIDE = False


def run_viewer(binary, stash, script, name, out, switch=None, keys=False):
    """One scripted run; returns the list of files written under out."""
    frames = out / f"{name}.frames"
    if frames.exists():
        shutil.rmtree(frames)
    frames.mkdir(parents=True)
    # Nothing inherited may steer the run: drop every KSPS_* and set what is needed.
    env = {k: v for k, v in os.environ.items() if not k.startswith("KSPS_")}
    # The frame log is a measurement, not a steer (perf.py, frame_times.py).
    if os.environ.get("KSPS_FRAME_LOG"):
        env["KSPS_FRAME_LOG"] = os.environ["KSPS_FRAME_LOG"]
    env.update(
        KSPS_NO_OVERLAY="1",
        KSPS_WINDOW="1280x720",
        KSPS_SEED="1",
        KSPS_TELEMETRY=str(out / f"{name}.telemetry.csv"),
        KSPS_CAPTURE=str(frames),
        KSPS_CAPTURE_EVERY=str(EVERY),
        KSPS_CAPTURE_COUNT=str(SWITCH_COUNT if switch else COUNT),
    )
    env["KSPS_KEY_REPLAY" if keys else "KSPS_INPUT_REPLAY"] = str(HERE / "inputs" / f"{script}.csv")
    if HIDE_GUIDE:
        env["KSPS_HIDE_GUIDE"] = "1"
    root = data_root()
    if root:
        env["KSPS_DATA"] = root
    if switch:
        env["KSPS_DRIFT_SWITCH"] = ",".join(switch)
        env["KSPS_DRIFT_SWITCH_EVERY"] = str(SWITCH_EVERY)
    else:
        env["KSPS_CAMTRACE"] = str(out / f"{name}.camtrace.csv")
    print(f"  {name} ...", flush=True)
    r = subprocess.run([str(binary), stash], env=env, cwd=out, timeout=TIMEOUT,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if r.returncode != 0:
        sys.exit(f"{name}: viewer exited {r.returncode}\n{r.stderr[-2000:]}")
    # frame_00.png -> frame_000.png
    for p in sorted(frames.glob("frame_*.png")):
        stem = p.stem.split("_")[1]
        p.rename(p.with_name(f"frame_{int(stem):03d}.png"))
    n = len(list(frames.glob("frame_*.png")))
    want = SWITCH_COUNT if switch else COUNT
    if n != want:
        sys.exit(f"{name}: {n} frames, wanted {want}")


def record(binary, out, keys=False):
    out.mkdir(parents=True, exist_ok=True)
    if keys:
        beach, stash = BEACHES[0]
        run_viewer(binary, stash, "keys_carve", f"{beach}-keys_carve", out, keys=True)
        return
    for beach, stash in BEACHES:
        for script in INPUTS:
            run_viewer(binary, stash, script, f"{beach}-{script}", out)
    run_viewer(binary, BEACHES[0][1], "carve", "switch-carve", out,
               switch=[b for b, _ in BEACHES[1:]])


def first_csv_diff(a, b):
    la = a.read_bytes().split(b"\n")
    lb = b.read_bytes().split(b"\n")
    for i, (x, y) in enumerate(zip(la, lb)):
        if x != y:
            return f"{a.name}: first differing row, line {i + 1}\n  base: {x.decode(errors='replace')}\n  new:  {y.decode(errors='replace')}"
    return f"{a.name}: {len(la)} lines against {len(lb)}"


STATS = []  # (frame, max channel difference, share of differing pixels)


def frame_diff(a, b):
    """None if the frames agree within tolerance, else a message."""
    import numpy as np
    from PIL import Image
    x = np.asarray(Image.open(a).convert("RGB"), dtype=np.int16)
    y = np.asarray(Image.open(b).convert("RGB"), dtype=np.int16)
    if x.shape != y.shape:
        return f"{a.parent.name}/{a.name}: size {x.shape} against {y.shape}"
    worst = np.abs(x - y).max(axis=2)
    share = float((worst <= PIXEL_TOL).mean())
    STATS.append((f"{a.parent.name}/{a.name}", int(worst.max()), float((worst > 0).mean())))
    if share < PIXEL_SHARE:
        ys, xs = np.nonzero(worst > PIXEL_TOL)
        return (f"{a.parent.name}/{a.name}: {share * 100:.3f} % of pixels within {PIXEL_TOL} "
                f"(need {PIXEL_SHARE * 100:.1f} %), first differing pixel ({xs[0]}, {ys[0]}), "
                f"largest difference {int(worst.max())}")
    return None


def compare(base, new):
    bad = []
    files = sorted(p for p in base.rglob("*") if p.is_file())
    if not files:
        sys.exit(f"nothing in {base}")
    for p in files:
        rel = p.relative_to(base)
        q = new / rel
        if not q.is_file():
            bad.append(f"{rel}: missing from the new run")
        elif p.suffix == ".csv":
            if p.read_bytes() != q.read_bytes():
                bad.append(first_csv_diff(p, q))
        elif p.suffix == ".png":
            m = frame_diff(p, q)
            if m:
                bad.append(m)
    for q in sorted(p for p in new.rglob("*") if p.is_file()):
        if not (base / q.relative_to(new)).is_file():
            bad.append(f"{q.relative_to(new)}: not in the base")
    return bad


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("record")
    r.add_argument("--out", required=True)
    r.add_argument("--viewer-bin")
    r.add_argument("--keys", action="store_true", help="the key-level replay only")
    r.add_argument("--hide-guide", action="store_true")
    c = sub.add_parser("check")
    c.add_argument("--base", required=True)
    c.add_argument("--new", help="compare this recording instead of recording a fresh one")
    c.add_argument("--viewer-bin")
    c.add_argument("--keys", action="store_true", help="the key-level replay only")
    c.add_argument("--hide-guide", action="store_true")
    a = ap.parse_args()
    global HIDE_GUIDE
    HIDE_GUIDE = a.hide_guide
    if a.cmd == "record":
        record(find_bin(a.viewer_bin), pathlib.Path(a.out).resolve(), a.keys)
        print("recorded", a.out)
        return 0
    base = pathlib.Path(a.base).resolve()
    if a.new:
        new = pathlib.Path(a.new).resolve()
    else:
        new = base.parent / "_check"
        if new.exists():
            shutil.rmtree(new)
        record(find_bin(a.viewer_bin), new, a.keys)
    bad = compare(base, new)
    if STATS:
        for name, mx, share in STATS:
            print(f"  {name}: max channel difference {mx}, {share * 100:.3f} % of pixels differ")
        print(f"  worst over {len(STATS)} frames: max {max(s[1] for s in STATS)}, "
              f"{max(s[2] for s in STATS) * 100:.3f} % of pixels")
    if bad:
        print(f"DRIFT: {len(bad)} difference(s); first:")
        for m in bad[:10]:
            print(" ", m)
        return 1
    print("no drift")
    return 0


if __name__ == "__main__":
    sys.exit(main())
