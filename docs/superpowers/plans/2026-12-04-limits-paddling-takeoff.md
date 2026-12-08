# Limits, Paddling and Take-off Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the real rider's limits (bogging, wipe-out, respawn, the edges of the wave, the Down states) and its paddling and take-off, so the engine reproduces a whole ride loop — respawn, paddle, stand up, ride, wipe out, respawn — one frame at a time.

**Architecture:** Same as plan 2: a written account read out of the binary (reviewed), then a port into `ksps_formats::engine` scored by `stepcheck` against the recordings, then free run over the whole loop. States are added to `step`'s dispatch; every other state stays identity.

**Tech Stack:** Rust (`crates/ksps-formats`); Python 3 + ctypes in WSL for the real side; capstone / headless Ghidra.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` — port order steps 2 and 3, finish line 1, free-run confirmation.

**This is plan 3.** Wave timeline, launch and flight, tricks, camera, attachment, controller and moving the viewer onto the new core are later plans.

## Global Constraints

Plan 2's Global Constraints apply unchanged (clean-room; no recordings tracked; `check_build`; restart-reversible writes only, else backup; `// FITTED:` labels; N+1's inputs/h/wave globals, N's `prev_buttons`/`prev_wave`; one formula both sides; measured vs inference; finish line 1; `cargo test -p ksps-formats` and `-p ksps-viewer` pass; no workspace `cargo fmt`; stage by name; commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; WSL invocation; `python3 -m unittest`). Plus:

- States in scope. Limits: `0x53` (bogged), `0x54` (wiped out) and its exit to `0x4`, `0x55`, `0x24`, `0x47`, `0x4e`, `0x4c`, `0x4f`, the crash codes of `FUN_004b0dd0` and the respawn routine at `0x4b0146`. Paddling and take-off: `0x4`, `0x5`, `0x6`, `0x2`, `0xe`.
- Known hidden state (PROBES.md): the stand-up (state 2) timer and the respawn delay live in neither the regions nor the image's globals. Each must be found and either recorded (new region) or derived; never fitted.
- Review policy (owner, 2026-12-03): Tasks 1, 2 reviewed (binary / live game); Tasks 3, 4, 5 tests only; one final review.
- Disk: C: is tight. Recordings are capped per file (`--max-mb`) and NTFS-compressed.

## Review Focus

1. **A wipe-out whose node leaves the body** (mode 3, |node − body| 2.6–16.8). Expected: the port moves body and node as the game does and the scorer measures body position for teleports (plan 1). Pinned in Task 3 (`wipeout_node_follows_its_own_path`).
2. **The respawn teleport.** Expected: the step that respawns reproduces the respawn position and state `0x4`; the scorer's teleport skip does not hide a wrong respawn — it is scored as its own row (`respawn`). Pinned in Task 3 (`respawn_is_scored_not_skipped`).
3. **Hidden timers.** Expected: with the timer recorded or derived, the stand-up's `2 → 4a` and the `0x54 → 0x4` exits land on the recorded frame. Pinned in Task 4 (`standup_exit_frame_matches`) and Task 3 (`respawn_exit_frame_matches`).
4. **Old recordings without the new region.** Expected: they still load; states needing it fall back to oracle reads, counted in the footer.
5. **States still unported** (tricks, air, tube). Expected: identity, unchanged rows.

---

## File Structure

| File | Responsibility |
| --- | --- |
| `tools/compare/LIMITS.md` (new) | The binary's limits: bogging, wipe-out motion and duration, respawn, edges, Down states. |
| `tools/compare/TAKEOFF.md` (new) | Prone, paddling, stand-up, the F-release jump; the stand-up timer. |
| `tools/compare/snap_real.py`, `SNAPSHOT.md` (modify) | A region for the hidden timers, if they must be recorded; recordings. |
| `crates/ksps-formats/src/engine/limits.rs`, `takeoff.rs` (new); `step.rs`, `state.rs` (modify) | The ports and dispatch. |
| `crates/ksps-formats/src/engine/freerun.rs`, `examples/freerun.rs` (modify) | Free run over the whole ported set. |

---

### Task 1: Read the limits out of the binary

**Files:** Create `tools/compare/LIMITS.md`; field names into both `field_map.json` copies and `FIELD_MAP.md`.

**Interfaces:** Consumes `RIDER_STEP.md` (crash test `FUN_004b0dd0`, respawn clock `0x4b0e31`, backward timer, lip routine), `WAVE_QUERY.md`, PROBES.md census. Produces `LIMITS.md` in `RIDER_STEP.md`'s shape: frame order deltas, per state handler + every transition and condition + every read/write, the wipe-out body and node motion, the respawn routine (where it places the rider, which wave it starts, how long `0x54` lasts and what times it), "Reads outside the snapshot", and worked examples (two consecutive records per state from `query_*.snap` with full inputs) agreeing to 1e-4 and exact state — verified multi-frame (chains, nothing reloaded), not with N+1's values copied.

- [ ] Step 1: Handlers and transitions for `0x53, 0x54, 0x55, 0x24, 0x47, 0x4e, 0x4c, 0x4f`; crash codes → which state.
- [ ] Step 2: Wipe-out motion (body, node, orientation) and the respawn: position, state, wave restart, and the delay's timer (find it; if it lives in a heap object, name the object, its pointer path and offset).
- [ ] Step 3: Reads outside the snapshot; worked examples; multi-frame check.
- [ ] Step 4: Field names; `cargo test -p ksps-formats`; commit.

### Task 2: Read paddling and take-off out of the binary; record the hidden timers

Runs in parallel with Task 1 (`field_map.json` edits serialized: Task 2 waits for Task 1's commit).

**Files:** Create `tools/compare/TAKEOFF.md`; modify `snap_real.py`, `coverage_real.py`, `SNAPSHOT.md`, `engine/state.rs` if a region is added; tests in `test_snap_real.py` and `state.rs`.

**Interfaces:** Consumes the same docs plus Task 1's account of where the respawn delay lives (if Task 1 has committed). Produces `TAKEOFF.md` (same shape, for `0x4, 0x5, 0x6, 0x2, 0xe`, including the stand-up timer: where it lives, what sets and advances it) and, if either hidden timer is outside the regions, a region `timers` (name fixed) holding it, with `Frame`/`WaveGlobals`-style access `Frame::timers: Option<Vec<u8>>`, plus recordings `captures/compare/snap/takeoff_<beach>_<n>.snap` (Sebastian, Trestles, Wave House; `--query` so `wave2` is present; at least 20 respawn→stand-up cycles each; capped 300 MB each).

- [ ] Step 1: Handlers, transitions and the stand-up timer from the disassembly.
- [ ] Step 2: If a timer is outside the regions: tests `test_timers_region_roundtrip` (Python) and `old_files_have_no_timers` (Rust); add the region; tests pass.
- [ ] Step 3: Record the three beaches (only if ≥ 1 GB free; else record one beach and say so).
- [ ] Step 4: Worked examples from the new recordings (full inputs, multi-frame, 1e-4 / exact state).
- [ ] Step 5: Field names; tests; commit.

### Task 3: Port the limits

**Files:** Create `engine/limits.rs`; modify `step.rs`, `mod.rs`, `examples/stepcheck.rs`.

**Interfaces:** Consumes `LIMITS.md`, `surface::query`, `World`. Produces dispatch for the Task 1 states; a `respawn` row in the scoreboard (pairs that respawn are scored, not skipped, when the step predicts the respawn).

- [ ] Step 1: Tests: `worked_examples_limits` (Task 1's examples), `wipeout_node_follows_its_own_path`, `respawn_is_scored_not_skipped`, `respawn_exit_frame_matches`. They fail.
- [ ] Step 2: Implement; tests pass.
- [ ] Step 3: `stepcheck --game` over all snapshots; save `captures/compare/scoreboard.md`.
- [ ] Step 4: Done when every Task 1 state meets finish line 1 on the `query_*` and `takeoff_*` files; failures found in the disassembly, not fitted; report what remains.
- [ ] Step 5: Commit.

### Task 4: Port paddling and take-off

**Files:** Create `engine/takeoff.rs`; modify `step.rs`, `mod.rs`.

**Interfaces:** Consumes `TAKEOFF.md`, `Frame::timers` if added. Produces dispatch for `0x4, 0x5, 0x6, 0x2, 0xe`.

- [ ] Step 1: Tests: `worked_examples_takeoff`, `standup_exit_frame_matches`. They fail.
- [ ] Step 2: Implement; tests pass.
- [ ] Step 3: Scoreboard as in Task 3; done when the five states meet finish line 1 on the `takeoff_*` files.
- [ ] Step 4: Commit.

### Task 5: Free run over the loop

**Files:** Modify `engine/freerun.rs`, `examples/freerun.rs`, `tools/compare/PROBES.md`.

**Interfaces:** Consumes the full ported set. Produces runs seeded at a respawn (`0x4`) that continue through take-off, riding, wipe-out and the next respawn while the real rider stays in ported states; same table and censoring as plan 2, plus a column for respawns survived.

- [ ] Step 1: Test `runs_continue_through_respawn` (synthetic). Fails, then passes.
- [ ] Step 2: Run on `query_*` and `takeoff_*`; append "Free run, plan 3" to PROBES.md with medians against the yardstick (11.27 s / 17.82 s) — the real game's own repeat test parted at a respawn, so note whether the rebuild's respawns agree.
- [ ] Step 3: Commit.
