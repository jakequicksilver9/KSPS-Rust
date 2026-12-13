# Primer: read this, then only the headings your brief names

Do not read the accounts whole (30 documents here, about 900 KB; index in README.md) or `field_map.json` (344 KB).
Grep by name: `"name": "x"` with `-A 8`; fragments for new fields go in `field_map.d/`.
Recordings and the game folder exist only in the main checkout; `KSPS_CAPTURES`, `KSPS_GAME`
(then the workspace, then the main checkout) find them, and `KSPS_REQUIRE_DATA=1` makes a
skip a failure. Rust: `engine/testdata.rs`; Python: `tools/compare/dataroot.py`.

## Frame order (RIDER_STEP.md section 1; LIMITS.md section 1, TAKEOFF.md section 1 differ)

Input is read once, first. Then `h` (elapsed time, clamped at 0.1 s, 1/30 under a flag),
the wave tick (`FUN_005bb5d0`, `rw_clock += G_DT`), then the world update, which runs the
player update `FUN_004cc3d0`: idle timer, the trick-input matcher `FUN_004f1c30`, the state
machine `FUN_004d6f30(h)`, the rotation driver `FUN_004c7e90(P+0x184c, h)` (`0x4cc4f2`), body RK4
(`FUN_004eff90`), then the board update `FUN_004d78b0` (wave query, momentum, placement,
orientation, node mirror, lean). **The wave ticks before the rider**, so the step from
record N to N+1 sees N+1's wave globals, N+1's `inputs` and N+1's `h` (the step's own
values are recorded in the frame it lands on). The `timers` region and `prev_wave` are
record N's.

## Engine step API (`crates/ksps-formats/src/engine/`)

- `step::step(&RiderState, &Inputs, h, &World) -> RiderState`; `step_with_timers` also
  returns the next `timers` region. `World` (step.rs) carries `setup`, `wave`, `oracle`
  (record N+1's rider, for ORACLE-FED reads), `prev_buttons`, `prev_wave`, `timers`.
- `state.rs`: `Frame { rider, query, wave, inputs, dt, h, frame, flags, timers }`;
  `Inputs { stick_x, stick_y, buttons }`; the field map is `engine/field_map.json`.
- `session.rs`: `Session::new/with_seed/from_frame`, `tick(Inputs)`, `rider()`, `wave()`;
  play has no recording, so every ORACLE-FED read needs a play-time behaviour.
- State families: `step::FAMILIES` (ride, limits, takeoff) feeds `ported`, `oracle_reads`
  and the chain switch. A new family is its own module (`STATES`, `FAMILY`, handlers), a
  `pub mod` in `engine/mod.rs` and one entry in `FAMILIES`.
- Check examples (`crates/ksps-formats/examples/`): `stepcheck <snap>... --game <dir>
  --out <file>` scores the step; also `takeoffcheck`, `timelinecheck`, `wavecheck`. Pass
  `--out .superpowers/lane/<name>.md` to stepcheck, never the shared scoreboard;
  `takeoffcheck` and `timelinecheck` take no `--out` (it would be read as a file name):
  redirect their stdout to `.superpowers/lane/<name>.md` instead.

## Label rules

- **measured**: read in the binary or reproduced by a named script on named recordings.
  Anything else is marked *inference*.
- **ORACLE-FED**: the checked value (or an input to it) comes from record N+1. State which
  inputs come from N and which from N+1. Count these in code; give each a play-time rule.
- **FITTED**: a constant chosen to match the recordings (`// FITTED:` in code).
- A headline figure is a prediction only if it is computed from record N plus the step's
  own inputs; otherwise label it. Checkers live in `tools/compare/checks/`, outputs in
  `.superpowers/lane/`.

## Which document holds what

| need | document, heading |
| --- | --- |
| snapshot layout, regions, `wave2`, `timers`, what a record means | SNAPSHOT.md: Layout, Regions, The `timers` region, What a record means |
| field names, step is not `G_DT`, wave query block | FIELD_MAP.md: Inputs, The player's step is not `G_DT`, The wave query block |
| standing, turning, coasting (0x4a, 0x1c, 0x3d, 0x32); board update | RIDER_STEP.md: 2 The state machine, 3 Board update, 5 One riding frame |
| bog, duck dive, tube, wipe-out, respawn | LIMITS.md: 2 The state handlers, 3 The wipe-out, 4 The respawn |
| prone, paddling, stand-up, jump, the animation controller | TAKEOFF.md: 2 The prone handler, 3 The hidden timer, 5 Mode 2 on the way up |
| mode 5 (J-turn, `0x23`, `0x1d`, `0x3e`, `0x2f`) | JTURN.md 1-2 |
| the F-turn `0x29`, `0x2a`, `0x30`; the rail grab `0x2b`, `0x2c` | FTURN.md 2 The handlers, 3 Entries, 4 Exits |
| the settle state `0x23` and the mode-6 arms | SETTLE.md 2 The mode-5 handler, 3 The mode-6 arms |
| the duck dive `0x07`, the late take-off `0x56`, `0x2b`/`0x2c` differences | EXTRA.md 1, 2, 3 |
| crash codes: which state raises which | LIMITS.md 3.1 |
| the F-release jump test (`0xe`) | TAKEOFF.md 5.3 |
| trick input leftovers: type 6 and `0x27`, the three-key third consume, the meter gate, a second request in state 1, the clip-end exit, face row 5 | TRICK.md: 12 Plan 10 (12.1 to 12.7); tests: `engine/trick/tests/l1.rs` |
| trick-table rows in the tube (hold `0x02`, tube `0x04`, trick `0x4d`) | TUBE.md: 13 (13.1 Answers, 13.6 what is recorded); tests: `engine/tube/tests.rs` `tube_rows_from_l1_recordings` |
| the plan-10 L1 trick recordings (`plan10_seb_a`..`seb_f`; the Wave House and Teahupoo tube trials), keys per trial, findings | LIVE_NOTES.md: Plan 10 L1: tricks, specials, type 6, tube tricks |
| reads outside the snapshot | RIDER_STEP.md 4, LIMITS.md 5, TAKEOFF.md 7 (each "ORACLE-FED") |
| worked examples and verification | section "Verification and worked examples" of each of the three |
| how a session starts, seed, default controls | SESSION_START.md: 1, 3, 4 |
| the wave query as a black box | WAVE_QUERY.md; WAVE_TIMELINE.md for the timeline |
| render columns and rows (`0x951088`, `0x950e38`; 51 and 31 entries, wave2 holds 50 and 30) | WAVE_TIMELINE.md: 5 The render columns (5.2 The column table); WAVEMESH.md: 3 Columns, rows and the ring |
| the drawn wave: vertices, colour, translucency mask, foam weight, shader, what the viewer needs | WAVEMESH.md: 0 The answer, 2, 4, 5, 8 |
| the player's camera (default, curl, prone, wipe-out, lefts); TEAEVE's wave file | CAMERA.md: 1, 3 to 6, 8, 10; SNAPSHOT.md: The `wave2` region (`markers`, point of marker `k` at `wave2 + 0x4d7c + 32k`); `wipe_phase` (`P+0x18c8`): FIELD_MAP.md, LIMITS.md 3.4 |
| spray sheet, particles, wake, sky and fog, CubeEnv, board shadow, rider lighting | VISUALS.md: 1 to 7 (7.2 for the port's shadow:lit target) |
| the live game: stepping, writing, input path | REAL_TAP.md: Stepping and writing (`gamectl.py`), The input path; PROBES.md |
| side-by-side capture, viewer options | README.md: Run it, Viewer options, Known failure modes |
| rebuild status and known gaps | docs/ride-reference.md: Where the rebuild stands; docs/real-game-reference.md |
| decompilation export (if present) | captures/re/ (written by tools/compare/ghidra_export.py) |

## Tools you must not use unless you own the lease

`gamectl.py`, `snap_real.py`, `coverage_real.py`, `probe_real.py`, `drive_real.py`,
`tap_real.py` attach to the real game. Only `ksps-live` does, after
`lease.py acquire --owner NAME` (lease at `<main checkout>/captures/live.lease`).

If you had to read more than this primer and your brief's headings, say which document and
heading in your report so this file improves.
