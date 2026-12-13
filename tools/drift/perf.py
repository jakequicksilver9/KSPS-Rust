#!/usr/bin/env python
"""Performance baseline: frame time on the SEBASTIAN carve run, and the
beach-load measurement for three beaches, written as markdown.

    py tools/drift/perf.py --out captures/drift/perf-base.md [--viewer-bin P]

Frame time: the release viewer on the drift guard's carve run (KSPS_FRAME_LOG,
wall-clock time between frames; the first 300 frames, which include loading,
are dropped; the nine capture frames are in the figures). Beach load:
`cargo test -p ksps-viewer --release measure_beach_load -- --ignored --nocapture`
for SEBASTIAN, TRESTLES and INDOOR. Run it on an idle machine.
"""
import argparse
import os
import pathlib
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import drift  # noqa: E402

LOADS = [("SEBASTIAN", "BEACHES/SEBASTIA.ST2"), ("TRESTLES", "BEACHES/TRESTLES.ST2"),
         ("INDOOR", "BEACHES/INDOOR.ST2")]


def frame_times(binary):
    with tempfile.TemporaryDirectory() as d:
        out = pathlib.Path(d)
        log = out / "frames.txt"
        os.environ["KSPS_FRAME_LOG"] = str(log)
        drift.run_viewer(binary, drift.BEACHES[0][1], "carve", "perf", out)
        del os.environ["KSPS_FRAME_LOG"]
        ms = [float(x) for x in log.read_text().split()][300:]
    ms.sort()
    return len(ms), sum(ms) / len(ms), ms[int(len(ms) * 0.99) - 1], ms[-1]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--viewer-bin")
    a = ap.parse_args()
    n, mean, p99, worst = frame_times(drift.find_bin(a.viewer_bin))
    lines = ["# Performance baseline", "",
             f"Release build, SEBASTIAN carve run, {n} frames (first 300 dropped).", "",
             f"- frame time mean {mean:.2f} ms, p99 {p99:.2f} ms, worst {worst:.2f} ms", "",
             "## measure_beach_load (release)", ""]
    for beach, stash in LOADS:
        env = dict(os.environ, KSPS_MEASURE_BEACH=stash)
        r = subprocess.run(["cargo", "test", "-p", "ksps-viewer", "--release", "measure_beach_load",
                            "--", "--ignored", "--nocapture"], env=env, capture_output=True, text=True,
                           cwd=drift.ROOT)
        body = [l for l in r.stdout.splitlines() if l.strip() and not l.startswith(("running", "test "))]
        lines += [f"### {beach}", "", "```", *body, "```", ""]
    pathlib.Path(a.out).write_text("\n".join(lines) + "\n")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
