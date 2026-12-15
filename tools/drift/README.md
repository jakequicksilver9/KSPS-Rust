# Drift guard

Every move of game code out of the viewer is checked against a recording of
what the viewer did before it.

    py tools/drift/gen_inputs.py          # (re)write inputs/*.csv, synthetic, committed
    cargo build --release -p ksps-viewer
    py tools/drift/drift.py record --out captures/drift/base
    py tools/drift/drift.py check  --base captures/drift/base

`check` exits 0 and prints `no drift` when telemetry CSVs and camera traces are
byte-identical and every frame is within tolerance (per-pixel max channel
difference <= 8 on >= 99.9 % of pixels, which is GPU noise). Otherwise it
prints the first differing row or frame and exits 1.

How it is deterministic: `KSPS_CAPTURE` with `KSPS_INPUT_REPLAY` in engine mode
runs on a manual clock, one fixed step per frame, and `KSPS_CAPTURE_EVERY`
counts engine ticks (`engine_mode::TickRecord::tick`). `KSPS_SEED=1` fixes the
engine's rolls. Engine-mode `KSPS_TELEMETRY` writes one SCHEMA.md row per tick.
The beach-switch run uses `KSPS_DRIFT_SWITCH` (beach_switch/drift.rs); it has no
camera trace, since frames drawn while a beach prepares depend on how long it
takes.

Recordings go under `captures/` (ignored). A baseline is re-recorded only in a
commit that says why the picture is meant to change.

## Performance

`py tools/drift/perf.py --out <md>` writes the frame time of the SEBASTIAN carve run and
`measure_beach_load` for three beaches. `py tools/drift/frame_times.py --runs 3 OLD NEW`
runs several viewers in turn on the same run (guide hidden), for a before/after under
one load. `run_viewer` passes `KSPS_FRAME_LOG` through for both.
