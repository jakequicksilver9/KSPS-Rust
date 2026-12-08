# Playable Engine Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the ported engine playable in the viewer with a controller: port the wave's timeline so the engine needs no recording, start a session from the shipped data alone, and drive the viewer's rider and wave from it.

**Architecture:** Two reverse-engineering accounts (reviewed): the wave timeline, and how a session starts (the player object's initial state, the default controls). A pure `engine::timeline` port scored against the recorded wave globals, then `engine::session::Session` that owns wave and rider and ticks both at a fixed 1/60. The viewer gains an engine mode, default on, that reads gamepad/keyboard into the real game's input form, ticks the session in `FixedUpdate`, and draws from it; the old rider model stays behind `KSPS_OLD_RIDER=1`.

**Tech Stack:** Rust (`crates/ksps-formats` engine, `crates/ksps-viewer` Bevy 0.20); capstone / headless Ghidra; the frame-oracle recordings for checks.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` — port order step 4 (the wave's timeline), §5 "What the player sees", finish line 3 (hands, keyboard) and 4 (controller); "the old model stays playable until the new one passes step 1, then is removed".

## Global Constraints

Plan 2's and plan 3's Global Constraints apply (clean-room; no recordings or game data in tracked paths or embedded in binaries; `// FITTED:` / `// ORACLE-FED:` labels; one formula both sides; measured vs inference; no workspace `cargo fmt`; stage by name; commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; `cargo test -p ksps-formats` and `-p ksps-viewer` pass). Plus:

- The session needs **no recording** at run time: everything comes from the shipped game files and the ported logic. An `ORACLE-FED` path in the engine is unavailable in play; each must have a play-time behaviour (Task 3) and be listed on screen when it fires.
- The engine steps at a fixed 1/60 (spec "Step length"); the viewer's render rate is independent.
- Input reaches the engine in the real game's form only: `Inputs { stick_x, stick_y ∈ {−1, 0, +1}, buttons }` (keyboard-equivalent; analogue is finish line 4's later work).
- States the engine does not port (tricks, air beyond the crash flight, tube, `0x29`, `0x2a`, ...): the session shows "not ported: state 0xNN" and respawns the rider after 2 s. Never a silent freeze, never an invented behaviour.
- Physics stays in grid coordinates; the render mirror (plan 1) is the only flip.
- Review policy: Tasks 1 and 2 reviewed; 3, 4, 5 tests only; one final review. The owner's hands check (finish line 3) follows.

## Review Focus

1. **A state the engine does not port is entered in play.** Expected: on-screen "not ported: state 0xNN", respawn after 2 s. Pinned in Task 3 (`unported_state_respawns_after_two_seconds`).
2. **The controller disconnects or none is present.** Expected: keyboard keeps working; reconnect resumes. Pinned in Task 4 (`keyboard_works_without_a_pad`).
3. **A beach whose wave or break the timeline port has not been checked on** (only Sebastian, Trestles, Wave House are recorded). Expected: it plays, and the overlay says "timeline unchecked on this beach". Pinned in Task 5.
4. **A long session** (wave lives cycling, phase accumulators growing to thousands). Expected: no drift into NaN or stuck stages; `rw_phase` is never reset at a wave start (REAL_TAP.md). Pinned in Task 3 (`ten_minute_session_stays_finite`).
5. **Render frame time far from 1/60** (slow machine, debug build). Expected: the engine still steps at 1/60, catching up at most 4 steps per frame. Pinned in Task 4 (`fixed_step_caps_catch_up_at_four`).

---

## File Structure

| File | Responsibility |
| --- | --- |
| `tools/compare/WAVE_TIMELINE.md` (new) | The wave's per-tick update, life phases, stage machine, break schedule, wave start/advance. |
| `tools/compare/SESSION_START.md` (new) | Player object construction and level-load init, the wave's start, the default control mapping. |
| `crates/ksps-formats/src/engine/timeline.rs` (new), `examples/timelinecheck.rs` (new) | The ported wave tick and its scoreboard. |
| `crates/ksps-formats/src/engine/session.rs` (new) | `Session`: setup, wave, rider, controllers; `new`, `tick`. |
| `crates/ksps-viewer/src/engine_mode.rs` (new), `main.rs`, `pad.rs` (modify) | Input mapping, fixed-step ticking, drawing rider and wave from the session; `KSPS_OLD_RIDER`. |

---

### Task 1: Read the wave timeline out of the binary

**Files:** Create `tools/compare/WAVE_TIMELINE.md`.

**Interfaces:** Consumes REAL_TAP.md "The real wave" (`FUN_005bb5d0` tick, `FUN_005bf230`, `FUN_005beac0`, `FUN_005bece0`, `FUN_005bdf00`/`FUN_005bdfb0` life phases, `FUN_005bdd10` wave start, `FUN_005bd8d0` mode install), WAVE_QUERY.md (wave2 contents, the 0x948cac ramp), `breakfile.rs`, `wavedata.rs`. Produces `WAVE_TIMELINE.md` in RIDER_STEP.md's shape: every global the tick writes (all 13 `wave` globals and every `wave2` word that changes per tick), in order, with formulas; the stage machine and how the `.BREAK` schedule picks modes and durations; wave start and the per-respawn advance (`rw_wave` cycling); `rw_life` 1000 in free surf; the negative `rw_stage_k` seen in REAL_TAP.md explained; worked examples from `query_*.snap` with full inputs, and a multi-frame check over whole wave lives with nothing reloaded, agreeing to 1e-6 (the tick is pure float arithmetic on its own state).

- [ ] Step 1: Tick order and every write, with addresses.
- [ ] Step 2: Stage machine, break schedule, life phases, wave start/advance.
- [ ] Step 3: Worked examples and the multi-frame check; checker committed under `tools/compare/checks/timeline/`.
- [ ] Step 4: Commit.

### Task 2: Read how a session starts out of the binary

Parallel with Task 1 (disjoint files).

**Files:** Create `tools/compare/SESSION_START.md`; checker under `tools/compare/checks/session/`.

**Interfaces:** Consumes LIMITS.md (respawn `FUN_004b0110`, `FUN_004cbf80`), TAKEOFF.md (state 4 entry), field_map.json. Produces `SESSION_START.md`:
- The player object's construction and level-load initialisation: for every word of `player` (0x1a54 bytes) and `body` (0xc0) the engine reads, its initial value and where it comes from (constant, shipped file, computed). The result must let the engine build a first frame **with no recording**; any word whose source is not found is listed with the value every recording shows at session start (from `query_*`/`takeoff_*` first rider records) and labelled `FITTED`.
- How free surf's first rider frame is placed (is it the respawn routine?) and which wave slot starts.
- The default control mapping: which keyboard keys drive which `buttons` bits (as the tap reads them: `drive_real.py` knows F, J, G, C, N, M, KP7, KP9) and which PlayStation-named action each is (pad.rs's tutorial-text reading: Cross, Square, Circle, Triangle) — from the binary's default key table or the shipped config, not guessed.
- A check: building the first frame from the account and comparing with the first rider record of each `query_*`/`takeoff_*` file, word by word over the fields the engine reads.

- [ ] Step 1: Construction and level-load init.
- [ ] Step 2: First frame placement and wave slot.
- [ ] Step 3: Default control mapping.
- [ ] Step 4: The first-frame check; commit.

### Task 3: Port the timeline and build the session

**Files:** Create `engine/timeline.rs`, `engine/session.rs`, `examples/timelinecheck.rs`; modify `engine/mod.rs`.

**Interfaces:**
- Consumes: WAVE_TIMELINE.md, SESSION_START.md, `surface::WaveSetup`, `step`, `World`.
- Produces:
  - `pub fn tick(wave: &mut WaveGlobals, setup: &WaveSetup, dt: f32)` — the wave's per-frame update (writes `raw` and `extra` as the game does).
  - `timelinecheck <snap>... --game <dir>`: one-step and whole-life free-run error of every wave global and `wave2` word, per beach.
  - `pub struct Session` with `pub fn new(game_dir: &Path, beach: &str) -> crate::Result<Session>`, `pub fn tick(&mut self, inputs: Inputs)` (fixed 1/60: wave tick, then rider step with `h = 1/60`), `pub fn rider(&self) -> &RiderState`, `pub fn wave(&self) -> &WaveGlobals`, `pub fn notes(&self) -> &[String]` (unported state, oracle-unavailable paths fired this tick).
  - Play-time behaviour for every `ORACLE-FED` path (flight orientation, 0x47 ratio, 0xe settle, ...): use the predicted value the port already computes where one exists, else hold the previous value; each firing is a note.
  - Unported state: note "not ported: state 0xNN", respawn via the ported respawn routine after 120 ticks.

- [ ] Step 1: Tests: `timeline_worked_examples` (Task 1's), `ten_minute_session_stays_finite`, `session_first_frame_matches_account` (Task 2's first frame), `session_equals_engine_free_run` (a session seeded from a recorded respawn with recorded inputs equals `freerun`'s rebuild for 300 ticks), `unported_state_respawns_after_two_seconds`. They fail.
- [ ] Step 2: Implement; tests pass.
- [ ] Step 3: `timelinecheck` on all `query_*`/`takeoff_*`; done when every wave global agrees to 1e-6 single step and over whole lives. Failures fixed from the disassembly.
- [ ] Step 4: Commit.

### Task 4: Drive the viewer from the session

**Files:** Create `crates/ksps-viewer/src/engine_mode.rs`; modify `main.rs`, `pad.rs`.

**Interfaces:**
- Consumes: `Session`, SESSION_START.md's control mapping, the viewer's wave drawing (`warp_surface`, `wave.rs`), rider drawing (`spawn_rider`, `carry_rider`, `rider_pose`, `rider_clip`), mirror.
- Produces: engine mode (default; `KSPS_OLD_RIDER=1` restores the old model):
  - Input: gamepad left stick and d-pad → `stick_x/stick_y` at ±0.5 thresholds; face buttons → `buttons` by SESSION_START.md's mapping (Cross/A, Square/X, Circle/B, Triangle/Y); keyboard keys as in the real game. Mapping table shown on F1.
  - A `FixedUpdate` system at 60 Hz ticking `Session`, at most 4 ticks per frame.
  - Drawing: the board at the body (position, orientation), the rider at the node with the clip the controller holds (`rider_clip` by clip id where the viewer has it), the wave surface from the session's wave globals through the ported breaking line (`surface.rs`) instead of the viewer's own `Timeline`.
  - Overlay: state id and name, zone, speed, session notes, "timeline unchecked on this beach" where applicable.

- [ ] Step 1: Tests (viewer, no window): `inputs_map_to_real_form` (stick thresholds, each button), `keyboard_works_without_a_pad`, `fixed_step_caps_catch_up_at_four`, `old_rider_env_restores_old_model`. They fail.
- [ ] Step 2: Implement; tests pass.
- [ ] Step 3: Launch release on Sebastian, Trestles, Wave House; capture frames (`KSPS_CAPTURE`) through respawn → paddle → stand-up → ride → wipe-out → respawn with scripted inputs (`KSPS_INPUT_REPLAY`); check the frames show it.
- [ ] Step 4: Commit.

### Task 5: Play-test pass

**Files:** Modify as found; `tools/compare/PROBES.md` "Playing the engine".

**Interfaces:** Consumes everything above.

- [ ] Step 1: Scripted 10-minute sessions on each open beach (`KSPS_INPUT_REPLAY` with random arrows and buttons): no panic, no NaN, notes logged; table of which unported states fire and how often.
- [ ] Step 2: Fix anything that breaks play (not physics: physics changes go through the scoreboard).
- [ ] Step 3: Write "Playing the engine" in PROBES.md: what plays, what respawns as unported, the control table. Commit.
