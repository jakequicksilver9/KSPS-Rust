# Frame Oracle and Scoreboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the frame-by-frame oracle on the real game, the single-step scoreboard that scores the rebuild against it, the census of states to match, and the render mirror — the foundation every later port step is judged by.

**Architecture:** The real game is stepped one frame at a time under ptrace and its rider state dumped to a binary snapshot file. A pure Rust module holds the rider's state in the real object's own layout and a `step` function, scored by an example that reads snapshots; `step` starts as "predict no change", so the scoreboard runs end to end and shows the baseline every port then has to beat. The viewer is un-mirrored by rendering to a texture and flipping it once.

**Tech Stack:** Python 3 stdlib + ctypes (inside WSL, as root) for the real side; Rust (workspace `crates/ksps-formats`, `crates/ksps-viewer`, Bevy 0.20) for the rebuild; Wine 11.20 Staging in WSL Ubuntu.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md`

**This is plan 1 of several.** The spec's port steps (wave surface port, standing and turning, limits, paddling and take-off, wave timeline, launch and flight, tricks), the camera match, rider attachment and the controller pass each get their own plan, written from the scoreboard and census this plan produces. They cannot be planned honestly before those exist.

## Global Constraints

- Clean-room: never consult, search for, or quote leaked source code of this game in any form. Binary, data files and runtime observation only. Repeat this in every subagent brief.
- No game assets, captures, recordings or snapshots in tracked paths. All outputs go under `captures/compare/` (gitignored).
- Tap addresses are valid only for the Wine install's `ksps.exe`, PE timestamp `0x3f40da1b` (SHA-256 `0e454e45…f5c6d`). Every tool that touches the process calls `tap_real.check_build` first and refuses any other build.
- Writing to the real game: anything a restart of the game undoes is allowed. Anything it does not undo (save profile, registry, files in `/root/kspswine`, the exe on disk) is backed up first to `/root/kspswine-backups/<date>/`.
- The rebuild runs a fixed 1/60 step. The single-step check uses each snapshot's own step length.
- Physics stays in the wave grid's coordinates. Nothing in physics changes to make the screen look right.
- With no `KSPS_*` environment variable set, the viewer's behaviour changes only by the mirror (Task 8).
- `cargo test --workspace` passes after every task (162 tests at the start).
- One formula over both sides in every comparison; never a number from one tool against a number from another.
- Measured facts are kept apart from inference in every document written.
- WSL is invoked from Git Bash as `MSYS_NO_PATHCONV=1 wsl.exe -d Ubuntu -- bash -c "..."`. cargo is at `C:\Users\jakeq\.cargo\bin`.
- Commits end with `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.

## Review Focus

1. **The real game exits or hangs mid-recording** (it has done both, unprompted). Expected: the recorder closes the snapshot file cleanly with the frames it has, reports the frame it stopped on, and detaches; a truncated file still reads. Pinned in Task 2 (`test_truncated_file_reads_whole_frames`) and Task 1 (`--selftest` detach check).
2. **The rider pointer is null or stale** at menus, loading screens and between respawns. Expected: those frames are written with the `NO_RIDER` flag and no regions, never as garbage. Pinned in Task 2 (`test_no_rider_frame_roundtrip`) and Task 3 step 4.
3. **A snapshot from a different layout or build is fed to the scorer.** Expected: a clear refusal naming the mismatch, not a wrong table. Pinned in Task 2 (`rejects_wrong_magic_and_build`).
4. **Frames that are not consecutive** (a missed stop, a paused game, a respawn teleport). Expected: the pair is skipped and counted, never scored. Pinned in Task 6 (`skips_non_consecutive_pairs`).
5. **A state seen for only a handful of frames.** Expected: the scoreboard shows the row with its count and marks it "too few to judge" below 30 frames instead of printing percentiles. Pinned in Task 6 (`marks_thin_states`).

---

## File Structure

| File | Responsibility |
| --- | --- |
| `tools/compare/gamectl.py` (new) | Attach to the real process; stop it at each frame boundary; write memory; set fixed step; back up the profile. |
| `tools/compare/snapshot.py` (new) | The snapshot file format: writer, reader, layout table. |
| `tools/compare/snap_real.py` (new) | Recorder: drives `gamectl` + `snapshot` (+ `drive_real` keys) to produce `.snap` files. |
| `tools/compare/SNAPSHOT.md` (new) | The format and the region table, with evidence for each region's base and size. |
| `tools/compare/fieldscan.py`, `FIELD_MAP.md`, `field_map.json` (new) | Classify every word of the player object; the named, evidenced field map. |
| `tools/compare/coverage_real.py`, `census.py` (new) | Scripted coverage sessions; the census of states, transitions and keys. |
| `tools/compare/repeat_real.py` (new) | Run one input script through the real game twice; measure real-against-real divergence. |
| `crates/ksps-formats/src/snapshot.rs` (new) | Rust reader for `.snap`. |
| `crates/ksps-formats/src/engine/mod.rs`, `state.rs`, `step.rs` (new) | The new rider core: state in the real layout, and `step`. Pure; no Bevy. |
| `crates/ksps-formats/examples/stepcheck.rs` (new) | The scoreboard. |
| `crates/ksps-viewer/src/mirror.rs` (new), `main.rs` (camera setup, ~2620–2660) | Render-to-texture and one flip. |

---

### Task 1: Stop the real game at every frame

**Files:**
- Create: `tools/compare/gamectl.py`
- Modify: `tools/compare/REAL_TAP.md` (new section "Stepping and writing")

**Interfaces:**
- Consumes: `tap_real.Proc`, `tap_real.find_pid`, `tap_real.check_build`, and the globals `G_FRAME = 0xB7CF88`, `G_DT = 0x71C078`, frame-begin function at `0x5F7A10` (signature bytes in `tap_real.CODE_SIGNATURES`).
- Produces:
  - `class Game:` with `attach(pid=None)`, `detach()`, `step() -> int` (runs the game to the next frame boundary, returns the frame counter; raises `GameGone` if the process died, `GameStalled` after 5 s without a frame), `read(addr, size) -> bytes`, `write(addr, data: bytes)`, `set_fixed_step(on: bool)`, `frame() -> int`.
  - `backup_profile() -> str` (copies save files and `*.reg` from `/root/kspswine` to `/root/kspswine-backups/<YYYYMMDD-HHMMSS>/`, returns the path).
  - CLI: `gamectl.py --selftest [--frames N]`.

Decisions:
- The frame boundary is a software breakpoint (`0xCC`) at `0x5F7A10`, placed with ptrace (`PTRACE_SEIZE` on every thread in `/proc/<pid>/task`, including threads created later). On the trap: restore the original byte, rewind the instruction pointer by one, single-step the trapping thread, re-insert the breakpoint; the game is then held stopped until the next `step()`. All threads are stopped while the caller reads.
- If ptrace cannot be made to work on the Wine process, the fallback is `SIGSTOP` on a change of `G_FRAME` polled at 2 kHz, and the acceptance test below still has to pass; say in `REAL_TAP.md` which is in use and why.
- `set_fixed_step` writes bit 0 of the byte at `0x71C088` (the engine's own switch, per `REAL_TAP.md`); verify from the disassembly of the clock step at `0x577840` before relying on it, and record the evidence.
- `detach()` always removes the breakpoint first. It is registered with `atexit` and on SIGINT/SIGTERM.

- [ ] **Step 1: Write `--selftest`** — attaches, calls `step()` N times (default 2000), and asserts: the frame counter rises by exactly 1 on every step; with fixed step on, `G_DT` reads `1/60` (±1e-6) on every frame; the wave clock at `0x949840` advances by exactly `G_DT` between consecutive steps on every frame; after `detach()` the byte at `0x5F7A10` equals the original and the game's frame counter keeps rising unaided for 2 s. It prints one line per assertion with counts, and exits non-zero on any failure.
- [ ] **Step 2: Run it against a live free-surf session** (`launch_real.sh`, `drive_real.py --to-freesurf`). Expected before implementation: fails at import / attach.
- [ ] **Step 3: Implement `Game` and `backup_profile`.**
- [ ] **Step 4: Run `--selftest --frames 10000`.** Expected: every assertion `10000/10000`, detach check passes, game still running and responsive to an injected key afterwards.
- [ ] **Step 5: Kill-safety check** — run `--selftest --frames 100000` and `kill -9` the Python process mid-run; then run `gamectl.py --recover`, which re-attaches, restores the original byte if a `0xCC` is found at `0x5F7A10`, and detaches. Expected: game resumes. Document the command in `REAL_TAP.md`.
- [ ] **Step 6: Commit** (`gamectl.py`, `REAL_TAP.md`).

### Task 2: The snapshot format

**Files:**
- Create: `tools/compare/snapshot.py`, `tools/compare/SNAPSHOT.md`, `tools/compare/test_snapshot.py`, `crates/ksps-formats/src/snapshot.rs`
- Modify: `crates/ksps-formats/src/lib.rs` (add `pub mod snapshot;`)

**Interfaces:**
- Produces (file format, little-endian):
  - bytes 0–7: magic `KSPSNAP1`
  - u32: header length *H*; then *H* bytes of UTF-8 JSON: `{"pe_timestamp": int, "beach": str, "fixed_step": bool, "regions": [{"name": str, "size": int}, ...], "notes": str}`
  - then records until end of file: `u32 frame, f32 clock, f32 dt, u32 flags, f32 stick_x, f32 stick_y, u32 buttons`, followed by each region's bytes in header order. A record with flag `NO_RIDER` (bit 0) carries no region bytes. Other flags: bit 1 `DEMO` (a replay is playing), bit 2 `PAUSED`, bit 3 `WRITTEN` (the recorder wrote to game memory since the previous record).
  - A trailing partial record is ignored by readers.
- Produces (Python): `snapshot.Writer(path, header: dict)`, `.write(frame, clock, dt, flags, stick_x, stick_y, buttons, regions: list[bytes] | None)`, `.close()`; `snapshot.read(path) -> (header, iterator of Record)` where `Record` has those fields and `regions: dict[str, bytes]`.
- Produces (Rust): `pub struct Header { pub pe_timestamp: u32, pub beach: String, pub fixed_step: bool, pub regions: Vec<Region> }`, `pub struct Region { pub name: String, pub size: usize }`, `pub struct Record { pub frame: u32, pub clock: f32, pub dt: f32, pub flags: u32, pub stick_x: f32, pub stick_y: f32, pub buttons: u32, pub regions: Vec<Vec<u8>> }`, `pub const NO_RIDER: u32 = 1; pub const DEMO: u32 = 2; pub const PAUSED: u32 = 4; pub const WRITTEN: u32 = 8;`, `pub fn open(path: &Path) -> Result<(Header, impl Iterator<Item = Record>), SnapshotError>`, `impl Record { pub fn region(&self, header: &Header, name: &str) -> Option<&[u8]> }`, `pub const EXPECTED_PE_TIMESTAMP: u32 = 0x3f40_da1b;`.

- [ ] **Step 1: Write the failing tests.** Python (`test_snapshot.py`, run with `python -I -m unittest`): `test_roundtrip` (two regions of 16 and 8 bytes, three records, read back equal), `test_no_rider_frame_roundtrip`, `test_truncated_file_reads_whole_frames` (cut the file mid-record; reader yields the complete records only). Rust (in `snapshot.rs`): `roundtrip_matches_python_layout` (bytes built by hand in the test per the layout above), `no_rider_record_has_no_regions`, `truncated_tail_is_ignored`, `rejects_wrong_magic_and_build` (wrong magic → `SnapshotError::Magic`; `pe_timestamp` ≠ `EXPECTED_PE_TIMESTAMP` → `SnapshotError::Build { found }`).
- [ ] **Step 2: Run both; expect failures** (module missing).
- [ ] **Step 3: Implement writer, readers, and `SNAPSHOT.md`** (the layout above, verbatim, plus an empty region table that Task 3 fills).
- [ ] **Step 4: Run both; expect pass.** `cargo test --workspace` green.
- [ ] **Step 5: Commit.**

### Task 3: Record snapshots from the live game

**Files:**
- Create: `tools/compare/snap_real.py`
- Modify: `tools/compare/SNAPSHOT.md` (region table)

**Interfaces:**
- Consumes: `gamectl.Game`, `snapshot.Writer`, `tap_real.player_ptr`, `tap_real.InputModel`, `tap_real.beach_name`, the `rw_*` addresses in `REAL_TAP.md`, `drive_real`'s key sender.
- Produces: CLI `snap_real.py -o <path.snap> [--frames N | --seconds S] [--keys <script>] [--csv <path.csv>]`; also writes the existing telemetry CSV beside it when `--csv` is given, from the same stops. Key script format: one line per event, `<frame-offset> <down|up> <key>`, applied at the stop before that frame.
- Regions, in this order (names are the contract for later tasks):

| name | base | size |
| --- | --- | --- |
| `player` | `player_ptr(0)` | `0x2000` |
| `node` | `*(player+0x08) + 0x0c` | `0x40` |
| `node2` | `*(player+0xe18) + 0x0c` | `0x40` |
| `body` | `*(player+0x374)` | `0x100` |
| `wave` | globals `0x949840, 0x949698, 0x948ec0, 0x938758, 0x938754, 0x948cc8, 0x948cc0, 0x952a38, 0x952a2c, 0x90e3d4, 0x90e0b8, 0x684310, 0x952a20`, 4 bytes each, concatenated in this order | `52` |
| `view` | `0x953ff0` (projection then view matrix) | `0x80` |

  The `player` size is a floor: before fixing it, find the object's real size (allocation size at its constructor, or the highest offset any rider code touches) and raise `0x2000` if it is larger; record the evidence in `SNAPSHOT.md`.

- [ ] **Step 1: Write `--selftest`** — records 600 frames from a live session and asserts: frames strictly consecutive; every record with a rider has all six regions at their sizes; position read from `node` (+0x30, three floats) equals what `tap_real` reads at the same stop; `player[0x2c]` equals the tap's state; the file reads back through `snapshot.read` with the same record count.
- [ ] **Step 2: Run; expect failure.**
- [ ] **Step 3: Implement the recorder.** At each stop: read regions, compute inputs with `InputModel`, set flags (`NO_RIDER` when the player pointer or `*(player+8)` is null; `DEMO` when the replay object's mode at `0x6E3078+0x14` is 2; `WRITTEN` after any `Game.write`), write the record, apply due key events, `step()`.
- [ ] **Step 4: Null-rider check** — start recording at the title screen, run `drive_real.py --to-freesurf` alongside, stop after the rider has stood. Expected: leading records carry `NO_RIDER`, none carries regions of garbage, and rider records begin once in the water.
- [ ] **Step 5: Game-death check** — while recording, `wineserver -k`. Expected: recorder exits with a message naming the last frame, the file reads back whole.
- [ ] **Step 6: Run `--selftest`; expect pass. Commit.**

### Task 4: The field map

**Files:**
- Create: `tools/compare/fieldscan.py`, `tools/compare/field_map.json`, `tools/compare/FIELD_MAP.md`

**Interfaces:**
- Consumes: `.snap` files from Task 3.
- Produces: `field_map.json` — a list of `{"region": str, "offset": int, "type": "f32"|"u32"|"u8"|"vec3"|"mat3"|"ptr", "name": str, "role": "state"|"input"|"output"|"derived"|"constant"|"unknown", "confidence": "confirmed"|"inferred", "evidence": str}`. Names are `snake_case` and are the names `engine::RiderState` uses in Task 5.
- Produces: `fieldscan.py <snap>... --out <report.md>` — for every 4-byte word of `player` and `body`: constant / changes; looks like float, pointer (points into a mapped range), small int, or flags; the states in which it changes; correlation with position, velocity, yaw, stick and dt.

- [ ] **Step 1: Record the scan inputs** with `snap_real.py`: 2 minutes coasting and paddling, 5 minutes of steered riding (`drive_real` policy), several wipe-outs and respawns, one pass of each demo (flag `DEMO`). Paths under `captures/compare/snap/`.
- [ ] **Step 2: Implement `fieldscan.py` and run it.**
- [ ] **Step 3: Write the map.** Required entries, each with evidence: position, orientation (rotation rows), momentum, mass, state id, previous state if present, state timer/frame counter, airborne flag, zone (`0xdb4`) and the rest of the wave-query output block around it (surface height, normal, tangent, the column/row the query resolved), the lean/turn accumulators, the cached steering value (`0x15c8`), the input device key (`0x19f0`), angular velocity if present, and every word `fieldscan` reports as changing during riding — named if its meaning is established, `role: "unknown"` if not. An unknown changing word is a finding, not an omission. Use disassembly of the rider update (the state machine and the force block cited in `surf.rs`'s comments by address) to name fields; cite the address for each.
- [ ] **Step 4: Self-check** — `fieldscan.py --verify field_map.json <snap>` asserts every `vec3`/`f32` entry marked confirmed as position, momentum or yaw agrees with the telemetry CSV recorded beside the snapshot (same stop) to 1e-5. Expected: pass.
- [ ] **Step 5: Commit** (`fieldscan.py`, `field_map.json`, `FIELD_MAP.md`).

### Task 5: The new rider core's state, and a step that predicts no change

**Files:**
- Create: `crates/ksps-formats/src/engine/mod.rs`, `engine/state.rs`, `engine/step.rs`
- Modify: `crates/ksps-formats/src/lib.rs` (`pub mod engine;`)

**Interfaces:**
- Consumes: `snapshot::{Header, Record}`, `tools/compare/field_map.json` (embedded with `include_str!` from a copy at `crates/ksps-formats/src/engine/field_map.json`; a test asserts the two files are identical).
- Produces:
  - `pub struct RiderState { pub pos: [f32; 3], pub rot: [[f32; 3]; 3], pub momentum: [f32; 3], pub mass: f32, pub state: u32, pub airborne: bool, pub raw_player: Vec<u8>, pub raw_body: Vec<u8> }` — named fields for what the map confirms, the raw regions kept so unmapped words survive a round trip.
  - `pub struct WaveQuery { pub zone: u32, pub raw: Vec<u8> }` (`raw` is the wave-query output block sliced out of the `player` region at the offsets the field map gives) and `pub struct WaveGlobals { pub clock: f32, pub phase: f32, pub rate: f32, pub stage: u32, pub break_right: bool, pub raw: Vec<u8> }`.
  - `pub struct Inputs { pub stick_x: f32, pub stick_y: f32, pub buttons: u32 }`.
  - `pub struct Frame { pub rider: RiderState, pub query: WaveQuery, pub wave: WaveGlobals, pub inputs: Inputs, pub dt: f32, pub frame: u32, pub flags: u32 }`.
  - `pub fn frame_from(header: &Header, record: &Record) -> Option<Frame>` (`None` for `NO_RIDER`).
  - `pub fn step(now: &Frame) -> RiderState` — in this task returns `now.rider.clone()`.
  - `impl RiderState { pub fn get_f32(&self, name: &str) -> Option<f32>; pub fn speed(&self) -> f32; pub fn yaw(&self) -> f32 }` — `yaw` is `atan2(-rot[0][2], -rot[0][0])`, the tap's definition.

- [ ] **Step 1: Write the failing tests** in `engine/state.rs`: `frame_from_reads_named_fields` (build a `Record` by hand with position `(1.5, 2.5, -3.5)` at `node+0x30`, state `0x4a` at `player+0x2c`, airborne byte 1 at `player+0x454`, momentum `(4, 0, -2)` at `body+0x6c`, mass 1.0 at `body+0`; assert each named field); `no_rider_gives_none`; `yaw_matches_tap_definition` (rot row 0 = `(-1, 0, 0)` → yaw 0; row 0 = `(0, 0, -1)` → yaw π/2); `step_is_identity_for_now`; `embedded_field_map_matches_tools_copy`.
- [ ] **Step 2: Run; expect failures.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run; expect pass; `cargo test --workspace` green.**
- [ ] **Step 5: Commit.**

### Task 6: The scoreboard

**Files:**
- Create: `crates/ksps-formats/examples/stepcheck.rs`, `crates/ksps-formats/src/engine/score.rs`
- Modify: `crates/ksps-formats/src/engine/mod.rs`

**Interfaces:**
- Consumes: `engine::{Frame, RiderState, step, frame_from}`, `snapshot::open`.
- Produces:
  - `pub struct PairScore { pub state: u32, pub next_state_ok: bool, pub pos_err: f32, pub speed_err_rel: f32, pub yaw_err: f32 }`.
  - `pub fn score_pair(now: &Frame, next: &Frame, predicted: &RiderState) -> PairScore` — `pos_err` is the distance between predicted and real next positions; `speed_err_rel` is `|predicted speed − real speed| / max(real speed, 1.0)`; `yaw_err` is the wrapped absolute difference in radians.
  - `pub fn consecutive(now: &Frame, next: &Frame) -> bool` — true when `next.frame == now.frame + 1`, neither has `PAUSED`, `DEMO` or `WRITTEN` set on `next`, and the real position moved less than 60 units/s × dt (a respawn teleport is not a step).
  - `pub struct Table` with `pub fn add(&mut self, s: PairScore)`, `pub fn skipped(&mut self)`, `pub fn render(&self) -> String` — Markdown, one row per state sorted by frames descending: `state | frames | next-state % | pos p50 | pos p95 | speed p95 | yaw p95 | verdict`. Verdict: `too few to judge` under 30 frames; otherwise `pass` when next-state ≥ 99%, pos p95 < 0.02 and speed p95 < 0.02; else `fail`. A footer gives pairs scored, pairs skipped, and states passing out of states judged.
  - CLI: `cargo run -p ksps-formats --example stepcheck -- <snap>... [--out captures/compare/scoreboard.md]`.

- [ ] **Step 1: Write the failing tests** in `score.rs`: `identical_prediction_scores_zero`; `position_error_is_distance` (predicted 3 right and 4 up of real → 5.0); `speed_error_is_relative_with_floor` (real 0.5, predicted 1.0 → 0.5); `yaw_error_wraps` (π−0.01 vs −π+0.01 → 0.02 ±1e-4); `skips_non_consecutive_pairs` (frame gap, `PAUSED`, `WRITTEN`, and a 100-unit jump each give `consecutive == false`); `marks_thin_states` (29 frames → `too few to judge`, 30 → a verdict); `verdict_thresholds` (pos p95 0.019 passes, 0.021 fails; next-state 98.9% fails).
- [ ] **Step 2: Run; expect failures.**
- [ ] **Step 3: Implement `score.rs` and the example.**
- [ ] **Step 4: Run the tests; expect pass.**
- [ ] **Step 5: Run the scoreboard on Task 4's snapshots** and save it as `captures/compare/scoreboard-baseline.md`. Expected: it runs end to end; nearly every state fails (the predictor is "no change"), and the position p50 per state is close to speed × dt. This is the baseline every port has to beat; quote its footer in the commit message.
- [ ] **Step 6: Commit.**

### Task 7: Coverage, census, and the real game against itself

**Files:**
- Create: `tools/compare/coverage_real.py`, `tools/compare/census.py`, `tools/compare/repeat_real.py`
- Modify: `tools/compare/PROBES.md` (sections "Census" and "The real game against itself")

**Interfaces:**
- Consumes: `gamectl.Game` (including `write`), `snap_real` recording, `drive_real` keys and `--to-freesurf`, `field_map.json` (position, rotation, momentum offsets for placing the rider), `snapshot.read`.
- Produces:
  - `coverage_real.py --beach <name> --out captures/compare/snap/coverage_<beach>_<n>.snap` — runs the matrix below and records it all.
  - `census.py <snap>... --out captures/compare/census.md` — tables: every state id with frames, entries, median dwell, and the beaches seen on; every transition `from → to` with count and the keys held on the frame before; every action key with the states it was seen to cause.
  - `repeat_real.py --keys <script> --runs 2 --out captures/compare/repeat_<name>` — places the rider and wave in the same saved condition, runs the same key script, records each run, and prints the time for the two runs to part by 0.01, 0.1, 1 and 5 units.

Matrix for `coverage_real.py` (each cell at least 5 trials, both directions of travel where it applies): keys F, J, G, C, N, M, KP7, KP9, each alone and each with Left, Right, Up, Down held, in each situation — lying, paddling, standing slow (under 4 units/s), standing fast (over 10), mid-turn, climbing toward the lip, in zone 7 near the top, airborne rising, airborne falling, and in the tube if a tube zone exists on the beach (zone 1 under the lip). Situations a script cannot reach by riding are reached by placing: stop the game, write position, rotation and momentum taken from a recorded frame of that situation (from the demos' snapshots where live play has none), mark the record `WRITTEN`, and continue. Beaches: Sebastian, Trestles, Wave House. Before the first run, `backup_profile()`; then unlock Bells by the least invasive route found (a memory write reversible by restart is preferred over editing the profile) and add Bells and one left-breaking beach to the matrix.

`repeat_real.py`'s saved condition: fixed step on; at a chosen stop, save the `player`, `body`, node matrices and wave globals; for each run, write them back, then play the script. If writing the saved state back does not reproduce the same next frame (checked on the first frame after the write), report which words differ — that is a list of state living outside the dumped regions, and Task 3's region table is extended until the first frame repeats.

- [ ] **Step 1: Implement `census.py` with a test** (`test_census.py`): a hand-built snapshot with states `4a,4a,1c,1c,4a` and F down on the third frame yields transitions `4a→1c` ×1 (keys: F) and `1c→4a` ×1, dwell of `1c` = 2 frames.
- [ ] **Step 2: Implement placement in `coverage_real.py` and prove it**: place the rider from a recorded standing frame, step once, and assert the game's next frame matches the recorded next frame's position within 1e-3 (fixed step on, same wave globals written). If it does not, extend the regions as above and repeat.
- [ ] **Step 3: Run the matrix** on the three open beaches, then Bells and a left. Record how many trials each cell got and which cells could not be reached.
- [ ] **Step 4: Run `census.py` over everything recorded so far.** Write the "Census" section of `PROBES.md`: the state list, what each action key does where, and the cells still empty.
- [ ] **Step 5: Run `repeat_real.py`** on three scripts (a 20 s coast, a 20 s steered ride, a ride into a wipe-out), 2 runs each. Write "The real game against itself": the parting times. This is finish line 2's yardstick in the spec.
- [ ] **Step 6: Re-run the scoreboard over all snapshots**; save as `captures/compare/scoreboard-baseline.md` (replacing Task 6's). Commit tools and `PROBES.md`.

### Task 8: Un-mirror the picture

**Files:**
- Create: `crates/ksps-viewer/src/mirror.rs`
- Modify: `crates/ksps-viewer/src/main.rs` (camera spawn near lines 2620–2660; module declaration; plugin/system registration)
- Modify: `tools/compare/README.md` (viewer options)

**Interfaces:**
- Produces: `pub fn screen_x_sign(mirrored: bool) -> f32` (`-1.0` when mirrored, else `1.0`); `pub fn setup_mirror(...)` — makes the 3D camera render to an offscreen image the size of the window and shows that image full-window through a UI `ImageNode` with `flip_x: true`, on a 2D camera ordered after the 3D one and before the debug-text UI; a resize system keeps the image at the window's size. `KSPS_NO_MIRROR=1` turns it off (for comparing against old captures).

Decisions:
- The flip is done on the finished picture, not in the world: no transform, winding, normal, light, physics, telemetry or replay code changes. This is the "single reflection at the render boundary" of the spec.
- The debug text overlay and any UI are drawn after the flip and are not mirrored.
- `KSPS_CAPTURE` frames are the flipped picture (what the player sees).
- Anything that turns a screen position into a world direction (orbit camera drag, if it uses cursor x) multiplies by `screen_x_sign`.

- [ ] **Step 1: Write the failing test** in `mirror.rs`: `sign_flips_when_mirrored` (`screen_x_sign(true) == -1.0`, `screen_x_sign(false) == 1.0`), and `projected_plus_x_is_screen_right_when_mirrored`: with a camera at `(0, 5, -10)` looking at the origin with up `Y`, project world point `(1, 0, 0)` with Bevy's `Transform::looking_at` view and a perspective projection; assert its normalised device x is negative unmirrored and, multiplied by `screen_x_sign(true)`, positive — the real game's sense, where a camera on the shore side looking toward +z has +x on screen-right (`REAL_TAP.md`, "Is the picture mirrored?").
- [ ] **Step 2: Run; expect failure.**
- [ ] **Step 3: Implement `mirror.rs` and wire it into `main.rs`.**
- [ ] **Step 4: Run tests; expect pass.**
- [ ] **Step 5: Verify by eye against the real game.** `python tools/compare/launch.py --demo` with `KSPS_NO_OVERLAY=1`, capture the Bells demo in both at the same replay time (`KSPS_DEMO_START`, per `tools/compare/README.md`), compose, and open three paired frames: the broken water is on the same side of the rider in both pictures, and the rider travels the same screen direction. Then a 5 s interactive check on Sebastian: holding Left turns the rider toward screen-left. Record the frame paths in the commit message.
- [ ] **Step 6: Commit.**

---

## After this plan

The outputs — `scoreboard-baseline.md`, `census.md`, `FIELD_MAP.md`, the real-against-itself parting times — decide the next plans. In the spec's order: the wave surface (scored against the wave-query output block inside the `player` region, which the snapshots already carry and the field map names), then standing and turning, limits, paddling and take-off, the wave timeline, launch and flight, tricks; then the camera (scored against the `view` region), rider attachment, and the controller pass. Each plan's finish is its states turning to `pass` on the scoreboard.
