# Lane Enablement Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the repo safe and cheap to work on with several agents at once, each in its own git worktree, so later parity plans can run as parallel lanes.

**Architecture:** The design is `.superpowers/agent-structure-design.md` (owner-approved 2026-12-05). This plan builds its §7.1 items E1–E6. Each task's brief names the design sections it implements; workers read those sections, not the whole document.

**Tech Stack:** Rust (`crates/ksps-formats`, `crates/ksps-viewer`), Python 3 (`tools/compare`, WSL), bash, Claude Code project files under `.claude/`.

**Spec:** the design document above (§3 Isolation, §4 Live game, §7 Concrete changes, §10 Token budget).

## Global Constraints

- No recordings or game data in tracked paths. Never create a directory junction or symlink to `captures/` or the game folder inside a worktree (design §0 item 1: `git worktree remove --force` deleted a junction target's contents on this machine's git 2.38).
- Behaviour without data: with `KSPS_REQUIRE_DATA=1`, every test or example that currently prints SKIP for missing recordings/game files must fail instead. Without it, behaviour is unchanged.
- Scoreboards byte-identical before and after (`stepcheck --game`, `wavecheck`, `timelinecheck`, `freerun` on the `query_*`/`takeoff_*` recordings) for any engine change.
- No workspace `cargo fmt`; stage by name; commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; `cargo test -p ksps-formats` and `-p ksps-viewer` pass; Python tests `python3 -m unittest` in WSL.
- Token rules (design §10.4 items 6–8): read by excerpt; never read `tools/compare/field_map.json` whole; tool output to files; build output through `tail`.
- Review policy: E4 is reviewed (it guards the live game); the rest are tests only; one final review.

## Tasks

### Task 1 (E1): Data root lookup and required data

**Files:** `crates/ksps-formats` (a data-root helper and every SKIP site), `tools/compare/*.py` path helpers, tests.

Implements design §3.3. One lookup for the recordings directory and the game directory: env var (`KSPS_CAPTURES`, `KSPS_GAME`) else the main checkout's paths found from the worktree's git common dir, else the current defaults. `KSPS_REQUIRE_DATA=1` turns every SKIP into a failure. Lane output paths (`--out`) as §3.3 specifies.

- [ ] Tests first: lookup order (env, common-dir, default); `KSPS_REQUIRE_DATA=1` with no data fails; a worktree finds the main checkout's `captures/`. They fail.
- [ ] Implement; tests pass; count the SKIP sites converted (design says 24).
- [ ] Commit.

### Task 2 (E2): State-family table in `engine/step.rs`

**Files:** `crates/ksps-formats/src/engine/step.rs` (and callers).

Implements design §2.2/§7.1 E2: one table of state ids → family/handler replacing the three hard-coded lists in `ported`, `oracle_reads` and the handler switch, so a lane adds its family in one place.

- [ ] Record scoreboards before.
- [ ] Refactor; a test that the table, `ported()` and dispatch agree for every state id 0..=0xff.
- [ ] Scoreboards byte-identical after; commit.

### Task 3 (E3): Field-map fragments

**Files:** `tools/compare/field_map.d/`, `tools/compare/fm_merge.py`, tests.

Implements design §3.5: lanes write fragments; `fm_merge.py` merges them into both `field_map.json` copies (tools/compare and crates/ksps-formats/src/engine, byte-identical) and fails on conflicting names for one offset.

- [ ] Tests (merge, conflict, idempotence, both copies identical) fail; implement; pass; commit.

### Task 4 (E4): Live-game lease (reviewed)

**Files:** `tools/compare/lease.py`, the live tools that attach (`gamectl.py`, `snap_real.py`, `coverage_real.py`, `drive_real.py`, `tap_real.py`), WSL unit test.

Implements design §4.1: a lease directory with owner, pid and time; attaching tools refuse without the lease; release always runs `gamectl --recover`; a stale lease (dead pid) can be broken with a logged message.

- [ ] Tests (acquire, refuse, release runs recover, stale break) fail; implement; pass in WSL.
- [ ] Do not attach to the live game in tests (mock the attach).
- [ ] Commit.

### Task 5 (E5): Project agent files, landing script, primer, smoke test

**Files:** `.claude/agents/*.md`, `.claude/skills/ksps-lanes/SKILL.md`, `.claude/settings.json` (only the keys design §7.2 gives), `tools/lane-land.sh`, `tools/compare/PRIMER.md`, `.gitignore`.

Implements design §7.2–§7.5 and §10.4 items 1–13 as stated in those sections' exact file contents (adjusted for anything Tasks 1–4 named differently). `attrib +R` on existing `.snap` files. Smoke test: dispatch one `ksps-port` agent in its worktree that only runs `cargo test -p ksps-formats` with `KSPS_REQUIRE_DATA=1` and reports the count of tests run (must equal the main checkout's count).

- [ ] Write files; smoke test; commit.

### Task 6 (E6): Ghidra decompilation export (may fail)

**Files:** a script under `tools/compare/` writing to `captures/re/` (untracked).

Implements design §3.6. If headless Ghidra cannot run here, report why and stop; lanes keep using capstone.

- [ ] Export decompilation and disassembly of `kspsOLD.exe` for the functions named in the accounts; commit the script only.
