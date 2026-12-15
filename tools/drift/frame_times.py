#!/usr/bin/env python
"""Frame time of one or more release viewers on the SEBASTIAN carve run,
interleaved, so a before/after comparison shares the machine's load.

    py tools/drift/frame_times.py --runs 3 [--show-guide] BIN [BIN ...]

Each round runs every binary once, in the order given; each run prints the
mean, p99 and worst of the wall-clock time between frames
(`perf.frame_times`: KSPS_FRAME_LOG, the first 300 frames dropped). The
controls guide is hidden unless --show-guide (as the drift guard runs it).
Run it on a quiet machine, and report how loaded the machine was.
"""
import argparse
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import drift  # noqa: E402
import perf  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bins", nargs="+")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--show-guide", action="store_true")
    a = ap.parse_args()
    drift.HIDE_GUIDE = not a.show_guide
    bins = [pathlib.Path(b).resolve() for b in a.bins]
    results = {b: [] for b in bins}
    for r in range(a.runs):
        for b in bins:
            n, mean, p99, worst = perf.frame_times(b)
            results[b].append((mean, p99, worst))
            print(f"run {r + 1} {b.name}: {n} frames, mean {mean:.2f} ms, p99 {p99:.2f} ms, "
                  f"worst {worst:.2f} ms", flush=True)
    for b in bins:
        ms = results[b]
        print(f"{b.name}: mean {' / '.join(f'{m[0]:.2f}' for m in ms)}, "
              f"p99 {' / '.join(f'{m[1]:.2f}' for m in ms)}, "
              f"worst {' / '.join(f'{m[2]:.2f}' for m in ms)}")


if __name__ == "__main__":
    main()
