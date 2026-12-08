# Wave Query and Riding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the real game's wave surface query and its rider update for standing, turning and coasting (states `0x4a`, `0x1c`, `0x3d`, `0x32`) into the rebuild's engine, each proven against the frame oracle.

**Architecture:** Both ports go into the pure `ksps_formats::engine` module built by the frame-oracle plan. Each starts from a written account of the binary's logic (reverse-engineering task, reviewed), is checked against what the real game recorded (the query's own outputs at the rider; the next frame's rider), and is scored by an example that regenerates a table. The rider keeps the real object's layout (`RiderState::raw_player`, `raw_body`) as its working memory, so a field the port has not named yet is still carried.

**Tech Stack:** Rust (workspace `crates/ksps-formats`); Python 3 stdlib + ctypes inside WSL for the real side (`tools/compare/gamectl.py`, `coverage_real.py`, `snap_real.py`); capstone and headless Ghidra dumps for disassembly (the REA server is unreliable).

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` — port order steps 0 and 1, finish line 1, and the free-run check that confirms each step.

**This is plan 2.** Limits, paddling and take-off, the wave timeline, launch and flight, tricks, the camera, attachment, the controller, and switching the viewer onto the new core are later plans. The old rider model stays playable throughout this plan.

## Global Constraints

- Clean-room: never consult, search for, or quote leaked source code of this game in any form. Binary, data files and runtime observation only. Repeat this in every subagent brief.
- No game assets, captures, recordings or snapshots in tracked paths. Outputs go under `captures/compare/` (gitignored).
- Tap addresses are valid only for `ksps.exe` PE timestamp `0x3f40da1b`. Every tool that touches the process calls `gamectl.check_build` first.
- Writing to the real game: anything a restart undoes is allowed; anything it does not (profile, registry, Wine prefix, exe) is backed up first to `/root/kspswine-backups/<date>/`.
- A fitted constant may stand in only where the binary's logic is ported and a data value is genuinely missing, and is labelled `// FITTED:` with what it replaces.
- The step from record N to N+1 uses record N+1's inputs and `h` (`SNAPSHOT.md`, "Which record's inputs").
- One formula on both sides of every comparison. Measured facts are kept apart from inference in every document.
- Finish line 1 (spec): per state, next-state agreement ≥ 99%, one-frame error p95 < 0.02 units in position and < 2% in speed.
- `cargo test -p ksps-formats` and `cargo test -p ksps-viewer` pass after every task. Never run `cargo fmt` on the workspace; `rustfmt <file>` on touched files only.
- Stage files by name; never `git add -A`. Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- WSL from Git Bash: `MSYS_NO_PATHCONV=1 wsl.exe -d Ubuntu -- bash -c "..."`. Python tests: `python3 -m unittest` (no pytest).
- Review policy (owner, 2026-12-03): Tasks 1, 2 and 4 are reviewed (they read the binary or drive the real game); Tasks 3, 5 and 6 get their tests only; one final whole-branch review.

## Review Focus

1. **A recording from a different beach or wave slot than the port loaded.** Expected: the check refuses the file and names the mismatch rather than scoring a wrong surface. Pinned in Task 3 (`refuses_beach_mismatch`).
2. **Old snapshots without the wave-region extension.** Expected: they still load; the surface check skips them with a count ("no extended wave region"), and the rider scoreboard still runs. Pinned in Task 2 (`old_wave_region_still_reads`) and Task 3.
3. **A query point off the grid** (past either end, over the back, in the flat). Expected: the port returns whatever the binary returns there (Task 1 documents it), never a panic or NaN. Pinned in Task 3 (`off_grid_points_do_not_panic`).
4. **The rider's update reading a field the snapshot does not hold** (heap animation state, a global outside the regions). Expected: Task 4 lists it, the port reads it from the next record if that is the only source, labelled `// ORACLE-FED:`, and the scoreboard footer counts such reads. Pinned in Task 5 (`oracle_fed_reads_are_listed`).
5. **Frames in states this plan does not port.** Expected: `step` returns the identity for them exactly as before, so their rows do not move. Pinned in Task 5 (`unported_states_are_identity`).

---

## File Structure

| File | Responsibility |
| --- | --- |
| `tools/compare/WAVE_QUERY.md` (new) | The binary's surface query: call tree, every input, the algorithm in plain terms, worked examples. |
| `tools/compare/RIDER_STEP.md` (new) | The binary's rider update for `0x4a/0x1c/0x3d/0x32`: order of operations, every read and write, mapped to `field_map.json` names. |
| `tools/compare/snap_real.py`, `SNAPSHOT.md`, `coverage_real.py` (modify) | Extended wave region; the query recordings. |
| `crates/ksps-formats/src/engine/state.rs` (modify) | Extended `WaveGlobals`; `RiderState::get_vec3`. |
| `crates/ksps-formats/src/engine/surface.rs` (new) | `WaveSetup` and `query`: the ported surface query. |
| `crates/ksps-formats/examples/wavecheck.rs` (new) | The surface scoreboard. |
| `crates/ksps-formats/src/engine/ride.rs` (new), `step.rs` (modify), `score.rs` (modify) | The ported rider update; `step` dispatch; the world passed to it. |
| `crates/ksps-formats/examples/freerun.rs` (new) | Free-running replay against the yardstick. |
| `tools/compare/field_map.json` + engine copy, `FIELD_MAP.md` (modify) | Names found by Tasks 1 and 4. The two JSON copies stay byte-identical. |

---

### Task 1: Read the surface query out of the binary

**Files:** Create `tools/compare/WAVE_QUERY.md`; modify `tools/compare/field_map.json`, `crates/ksps-formats/src/engine/field_map.json`, `FIELD_MAP.md` (names only).

**Interfaces:**
- Consumes: `FIELD_MAP.md` "The wave query block"; existing readings in `crates/ksps-formats/src/wavemode.rs`, `wave.rs`, `breakfile.rs`, `crates/ksps-viewer/src/wave.rs` (`FUN_005c0030`, `FUN_005be2b0`, `FUN_005be520`, `FUN_005c0cd0`); `REAL_TAP.md` "The real wave".
- Produces: `WAVE_QUERY.md` with these sections, which Tasks 2 and 3 code against:
  - **Call tree** of `FUN_005c25d0` (as called at `0x4b2b08`) and `FUN_005c22b0` (at `0x4b2bdf`), to the leaves.
  - **Inputs**: every global, table and file-derived value read, each with address, type, where it is written, and whether the snapshot's 13-global wave region holds it. Anything not held is listed under "Missing from the snapshot" with the smallest address range that covers it.
  - **Algorithm**: each function in plain prose and formulas, enough to write it without the disassembly. No decompiler output pasted.
  - **Outputs**: exactly which of `zone`, `surface_normal`, `water_velocity`, `surface_point`, `query_point`, the record words and `query_cell_a/b` each function writes, and the request flags that select them.
  - **Edges**: what happens for a point past either end of the grid, behind the crest, and in the flat.
  - **Worked examples**: three records from `captures/compare/snap/fm_ride.snap` (frame numbers given), one each in zones 6, 7 and a third zone, with the recorded inputs and outputs, and the function's result computed by hand (a scratch script is fine) from the algorithm as written — agreeing to 1e-4.

- [ ] **Step 1:** Disassemble the call tree (capstone in WSL on `kspsOLD.exe`; headless Ghidra if it helps) and write "Call tree" and "Inputs".
- [ ] **Step 2:** Write "Algorithm", "Outputs" and "Edges", reusing what `wavemode.rs` and the viewer already establish (cite them; re-check every reused claim against the disassembly and say so).
- [ ] **Step 3:** Compute the three worked examples from the written algorithm and record their agreement. If an example disagrees, the algorithm text is wrong: fix it, not the example.
- [ ] **Step 4:** Name any record words or player fields the query writes that are still `unk_*` in `field_map.json`; copy the file to the engine copy; `cargo test -p ksps-formats` (the identity test checks the copies match).
- [ ] **Step 5:** Commit `WAVE_QUERY.md`, both `field_map.json` copies and `FIELD_MAP.md`.

### Task 2: Record what the query needs

**Files:** Modify `tools/compare/snap_real.py`, `tools/compare/SNAPSHOT.md`, `tools/compare/coverage_real.py`, `crates/ksps-formats/src/engine/state.rs`; test in `tools/compare/test_snap_real.py` and `state.rs` tests.

**Interfaces:**
- Consumes: Task 1's "Missing from the snapshot".
- Produces:
  - A new snapshot region `wave2` (name fixed; contents = the ranges Task 1 listed, in its order, documented in `SNAPSHOT.md`). The existing `wave` region is unchanged, so old files keep their meaning.
  - `WaveGlobals { .., pub extra: Option<Vec<u8>> }` filled from `wave2` when the record has it, `None` otherwise.
  - Recordings `captures/compare/snap/query_<beach>_<n>.snap` for Sebastian, Trestles and Wave House: per beach, at least 3 waves from respawn (so every life phase and break stage the beach reaches is in it) and at least 6,000 rider records of riding (states `0x4a/0x1c/0x3d/0x32`), random-arrow steering, `h` pinned (`coverage_real.HPin`).

- [ ] **Step 1:** Python test `test_wave2_region_roundtrip`: a record with `wave2` writes and reads back byte-for-byte. Rust test `old_wave_region_still_reads`: a header and record without `wave2` give `extra == None` and the same `WaveGlobals` as before.
- [ ] **Step 2:** Add the region to `snap_real.REGIONS` and to `coverage_real`'s recorder; extend `WaveGlobals`. Tests pass.
- [ ] **Step 3:** Prove the region is complete for the query: on a live frame, read the `wave2` ranges twice across one held stop and confirm they are stable; then step once and confirm they change only where Task 1 says they are written per tick.
- [ ] **Step 4:** Record the three beaches. Log per file: records, rider records per state, waves, stages seen.
- [ ] **Step 5:** Commit the tools, `SNAPSHOT.md` and `state.rs`.

### Task 3: Port the query and score it

**Files:** Create `crates/ksps-formats/src/engine/surface.rs`, `crates/ksps-formats/examples/wavecheck.rs`; modify `engine/mod.rs`, `engine/state.rs`.

**Interfaces:**
- Consumes: `WAVE_QUERY.md`; `wave::Wave`, `wave::parse_beach`, `wavemode`, `breakfile`; `WaveGlobals` with `extra` (Task 2).
- Produces:
  - `pub struct WaveSetup` with `pub fn load(game_dir: &Path, beach: &str, wave_slot: u32) -> crate::Result<WaveSetup>` (reads the shipped `.BEACH`, `.WAVE`, `.BREAK` files from the install; nothing copied into the repo).
  - `pub struct SurfaceHit { pub surface_point: [f32; 3], pub normal: [f32; 3], pub water_velocity: [f32; 3], pub zone: u32 }`.
  - `pub fn query(setup: &WaveSetup, wave: &WaveGlobals, point: [f32; 3]) -> SurfaceHit`.
  - `RiderState::get_vec3(&self, name: &str) -> Option<[f32; 3]>` (reads `raw_player` by field-map name).
  - `wavecheck <snap>... [--game <dir>] [--out captures/compare/wavecheck.md]`: per beach and per zone, records checked, zone agreement %, and p50/p95/p99 of `|surface_point − recorded|`, normal angle (degrees) and `|water_velocity − recorded|`, with input `query_point` from the same record. Footer: records checked, skipped (no rider, no `wave2`, beach mismatch).

- [ ] **Step 1: Tests first** in `surface.rs`: `worked_examples_match` (Task 1's three examples, inputs and outputs copied in as literals, to 1e-4); `off_grid_points_do_not_panic` (points 1000 units past each end, behind the crest and in the flat return finite values matching "Edges"); `refuses_beach_mismatch` (the check rejects a record whose header beach differs from the loaded setup). Run: they fail.
- [ ] **Step 2:** Implement `WaveSetup`, `query`, `get_vec3`. Tests pass.
- [ ] **Step 3:** Implement `wavecheck`; run it on the Task 2 recordings and save `captures/compare/wavecheck.md`.
- [ ] **Step 4:** Step 0 is done when, on every beach: zone agreement ≥ 99.9%, `surface_point` error p99 < 1e-3, normal angle p95 < 0.1°, water velocity error p95 < 1e-3. *(Tolerances: plan's call; float order differences should land well inside them.)* Where a row fails, the cause is found in the disassembly and the port or `WAVE_QUERY.md` corrected — not fitted. Report any row that cannot be brought inside with its cause.
- [ ] **Step 5:** Commit `surface.rs`, `mod.rs`, `state.rs`, `wavecheck.rs`.

### Task 4: Read the rider update out of the binary

Runs in parallel with Tasks 1–3 (different functions; no shared files except `field_map.json`, which Task 4 edits only after Task 1 has committed).

**Files:** Create `tools/compare/RIDER_STEP.md`; modify both `field_map.json` copies and `FIELD_MAP.md` (names only).

**Interfaces:**
- Consumes: `FIELD_MAP.md` (the RK4 body, `h`, the residual, `base_state`); existing readings in `crates/ksps-viewer/src/surf.rs` and `crates/ksps-formats/src/rider.rs` (`FUN_004aefb0`, `FUN_004cd180`, `FUN_004cd220`, `FUN_004cd8c0`, `FUN_004b2480`, `FUN_004b4d50`); PROBES.md (keys per state); census (`captures/compare/census.md`).
- Produces: `RIDER_STEP.md`:
  - **Frame order**: from the session tick to the player update `FUN_004cc3d0` (vtable `0x633880` slot 1), the order in which input is read, the wave is ticked, the board update and wave query run, the state handlers run, the body is integrated, the node is mirrored. In particular: does the wave tick before or after the rider in one frame (decides whether the step N→N+1 sees record N's or N+1's wave globals).
  - **Per state** `0x4a`, `0x1c`, `0x3d`, `0x32`: the handler, every transition out of it and its exact condition (including `0x32`'s re-pick every 1–2 frames), every field read and written.
  - **The direct position write** behind the 0.004 residual (candidates `0x4b0146`, `0x4b21e8`): which runs, and what it writes.
  - **Reads outside the snapshot** (heap objects, globals not in a region), each with what it holds; these are the port's `ORACLE-FED` list.
  - **Worked examples**: for each of the four states, two consecutive `fm_ride.snap` records (frame numbers given) where the written account, computed by hand or scratch script, reproduces record N+1's body position to 1e-4 and its state exactly.

- [ ] **Step 1:** Frame order, with addresses.
- [ ] **Step 2:** The four states' handlers and transitions; the position writer.
- [ ] **Step 3:** Reads outside the snapshot.
- [ ] **Step 4:** Worked examples, agreeing as stated; the account is fixed where they do not.
- [ ] **Step 5:** New field names into both `field_map.json` copies and `FIELD_MAP.md`; `cargo test -p ksps-formats`; commit.

### Task 5: Port standing, turning and coasting

**Files:** Create `crates/ksps-formats/src/engine/ride.rs`; modify `engine/step.rs`, `engine/score.rs`, `engine/mod.rs`, `examples/stepcheck.rs`.

**Interfaces:**
- Consumes: `RIDER_STEP.md`; `surface::{WaveSetup, query}` (Task 3); `score::score_step`.
- Produces:
  - `pub struct World<'a> { pub setup: Option<&'a WaveSetup>, pub wave: &'a WaveGlobals, pub oracle: Option<&'a RiderState> }`. `wave` is record N's or N+1's globals per `RIDER_STEP.md` "Frame order". `oracle` is record N+1's rider, used only for `ORACLE-FED` reads.
  - `pub fn step(now: &RiderState, inputs: &Inputs, h: f32, world: &World) -> RiderState` — dispatches `0x4a/0x1c/0x3d/0x32` to `ride.rs`, identity for every other state. The result's `raw_player` / `raw_body` carry every field the port writes.
  - `pub fn oracle_reads() -> &'static [&'static str]`: the `ORACLE-FED` field names; `stepcheck` prints them and how many pairs used each in its footer.
  - `stepcheck` gains `--game <dir>`; without it, `setup` is `None` and states needing the query are scored as identity (and counted in the footer).

- [ ] **Step 1: Tests first** in `ride.rs`: `worked_examples_step` (Task 4's eight examples as literal regions, to 1e-4 and exact state); `unported_states_are_identity` (a `0x6`, `0x54` and `0x12` frame come back unchanged); `oracle_fed_reads_are_listed` (every read marked `ORACLE-FED` in `ride.rs` appears in `oracle_reads()` — a source scan test). Run: they fail.
- [ ] **Step 2:** Implement `World`, the new `step`, `ride.rs`, and the scorer and `stepcheck` changes. Tests pass.
- [ ] **Step 3:** Run `stepcheck --game <install>` over `captures/compare/snap/*.snap`, the Task 2 recordings and the repeat runs; save `captures/compare/scoreboard.md`.
- [ ] **Step 4:** Step 1 is done when `0x4a`, `0x1c`, `0x3d` and `0x32` each meet finish line 1. Where a row fails, find the cause in the disassembly (update `RIDER_STEP.md`) — not by fitting. Report rows that cannot be brought inside with their cause and the error split by field (position, speed, yaw, next state).
- [ ] **Step 5:** Commit.

### Task 6: Free run

**Files:** Create `crates/ksps-formats/examples/freerun.rs`.

**Interfaces:**
- Consumes: `step`, `World` (Task 5); `snapshot` reader; `consecutive`.
- Produces: `freerun <snap>... --game <dir> [--out captures/compare/freerun.md]`. For each run of consecutive records that starts in `0x4a` and stays in the four ported states, seed from its first record, step with each next record's inputs, `h` and wave globals (the wave timeline is a later port), and report the time until the rebuild's body position parts from the real one by 0.01, 0.1, 1 and 5 units, or the run ends. Table: per file, runs, median and p10/p90 of each parting time; and the yardstick row from `PROBES.md` ("The real game against itself": 11.27 s coast, 17.82 s steered) for comparison.

- [ ] **Step 1: Test** `parting_times_on_a_synthetic_run`: a hand-built three-run sequence with known divergence at frames 10/20/30/never gives those times at 1/60 s each, and a run broken by a skipped pair ends there.
- [ ] **Step 2:** Implement; test passes.
- [ ] **Step 3:** Run on the Task 2 recordings and `fm_ride.snap`; save `captures/compare/freerun.md`. Not a pass gate in this plan; report the medians against the yardstick in `PROBES.md` under a new "Free run, plan 2" section.
- [ ] **Step 4:** Commit `freerun.rs` and `PROBES.md`.
