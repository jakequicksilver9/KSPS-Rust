# Free Surf Complete Implementation Plan (plan 9, fourth lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Free surf on the recorded beaches with nothing stood in: the tube, scoring and the special meter, collision with level objects, the duck dive's ratio table, the rest of the wipe-out, and the small carried leftovers.

**Architecture:** Lanes by code area, each an RE account then a port (ksps-lanes shape). A tube, B score, D collision and E duck are independent RE and start at once; C wipe-out and F small ports are port-only; L live feeds A, B, F; J joins. Accounts go under `tools/compare/`, ports into new or existing files under `crates/ksps-formats/src/engine/`.

**Tech Stack:** Rust (`crates/ksps-formats`), Python 3 (`tools/compare`), REA MCP / capstone / the Ghidra export in `captures/re/`, the frame-oracle recordings, the live game under Wine in WSL.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` (§6 finish lines). Gap survey this plan is built from: `docs/superpowers/notes/2026-12-10-gameplay-gaps.md` (items 1-5, 7-10, 12; items 6, 11, 13, 14 go to later plans).

## Global Constraints

- Plans 2-7's constraints apply: clean-room (no recordings, install data or clip lengths in tracked paths or binaries); `// FITTED:` / `// ORACLE-FED:` labels; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Read `tools/compare/PRIMER.md` first, then only the headings the brief names.
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes in every lane. No engine lane builds `ksps-viewer`.
- Finish line 1 (spec §6): per state, next-state agreement ≥ 99 %, one-frame p95 error < 0.02 units in position and < 2 % in speed.
- No port may make another state's row worse than `captures/compare/scoreboard-base-plan9.md` (written by Task 1).
- Every per-event port also gets a free-run Session test from each recorded trial's start (plan 6's lesson); every ORACLE-FED read gets a play-time behaviour pinned by a session test.
- `py tools/clean_audit.py --check --only beach_name,format_name,asset_name,trademark,include,io_read` passes in every lane (no new original names in `engine/` or `look/`; surf-game fork stays cheap).
- Only `ksps-live` drives the game, under the lease; gameplay frames only, never demo/attract.
- New recordings go to `captures/compare/` or `captures/live/`; each `.snap` under 250 MB.

## Review Focus

1. **Riding into the barrel on Teahupoo/Pipeline.** Expected: the rider enters the tube (mode 7) as in the game, balances, and exits or is crushed (crash `0x11`/`0x12`). Pinned in Task 4 (`tube_entry_from_recorded_start`, free-run from each L1 tube trial start).
2. **Landing a trick and watching the score.** Expected: points and the special meter move as the game's do; the meter gate opens `0x5f` and the flag-`0x80` rows only when the game's does. Pinned in Task 6 (`score_and_meter_follow_recording`, free-run over L2's trick trials).
3. **Hitting the Sebastian pier or a boat.** Expected: a collision crash (`0xc`) at the same frame as the game. Pinned in Task 8 (`plan7_slide_seb_0xf_collides`, plus one L-lane pier recording if L4 gets one).
4. **Duck-diving under white water.** Expected: speed ratio from the break-segment table, not 0.8; `0x47` speed row passes. Pinned in Task 10 (`duck_ratio_from_segment_table`).
5. **A long play session.** Expected: soak unported share does not grow; no NaN; chains ≥ 99.5 %. Pinned in Task 13.

## Lanes

| lane | family | items | account | engine file |
| --- | --- | --- | --- | --- |
| A | tube | mode 7: FUN_004da5f0, FUN_004db640, FUN_004da580, FUN_004da400, the 0x11 entry from the air; BEACHDATA column 40 read | tools/compare/TUBE.md | engine/tube.rs (new), limits.rs (entry only), ride.rs (mode-7 turn, momentum) |
| B | score | score object calls FUN_004f3fc0/4300/4570/4790/4990, meter writer 0x1570/0x1574, FUN_00561e60, FUN_0059b810 | tools/compare/SCORE.md | engine/score.rs (new); retire scoring.rs's invented policy |
| C | wipe-out | phase 1 FUN_004c8f40, phase-1 capture, pelvis row window, flight bounce, Sebastian 0x54 row | tools/compare/WIPEBODY.md, LIMITS.md | engine/limits.rs |
| D | collision | FUN_004ab790, scene object list *0x6e8d60, FUN_004b50e0, FUN_004ae810 | tools/compare/OBJECTS.md | engine/objects.rs (new), takeoff.rs (call site) |
| E | duck | break-segment table 0x90cd2c, 0x48, 0x47 request-0x15, clip-end exit | tools/compare/DUCK.md | engine/limits.rs (duck arm) or engine/duck.rs (new) |
| F | small | clip calls (picks 0x2d/0x33/0x26/0x27, 0x30/0x31, turns 0x1c/0x3d), item-10 leftovers, surfer stats FUN_004cb740 + stance byte | per item | per item |
| L | live | tube runs, score region, second/goofy surfer, never-recorded branches | tools/compare/LIVE_NOTES.md | - |

---

### Task 1 (S0): Seam — baseline and new family stubs
**Lane:** S  **Kind:** seam  **Needs:** -  **Review:** no
**Owns:** captures/compare/scoreboard-base-plan9.md (untracked), engine/mod.rs (pub mod tube, score, objects), engine/step.rs (FAMILIES entries, empty handlers)
- [ ] Run stepcheck over all recordings into `scoreboard-base-plan9.md`; add empty `tube.rs`, `score.rs`, `objects.rs` modules registered in `engine/mod.rs` and `step::FAMILIES` with no states; tests pass; commit.

### Task 2 (L1): Live — tube runs
**Lane:** L  **Kind:** live  **Needs:** S0  **Review:** yes  **Live:** owner
**Owns:** captures/compare/plan9_tube_*.snap, tools/compare/LIVE_NOTES.md (tube section)
- [ ] Free surf with the `timers` region: tube entries and exits (made and crushed) on Wave House, Sebastian and Teahupoo or Pipeline; at least 5 tube trials per beach; note whether earlier tube rows carry `timers`.

### Task 3 (A1): Account — the tube
**Lane:** A  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TUBE.md, tools/compare/checks/tube/
- [ ] Read FUN_004da5f0 (mode 7), FUN_004db640 (balance `P+0x197c`, crashes `0x11`/`0x12`), FUN_004da580 (tube trick), FUN_004da400, the `0x11` entry (air/flight.rs:415), mode-7 turn and momentum, `0x48/0x4e` momentum; the integer read of BEACHDATA column 40 (limits.rs:790-800). Checker against existing `0x4c/0x4e/0x4f` rows, then L1.

### Task 4 (A2): Port — the tube
**Lane:** A  **Kind:** port  **Needs:** A1 reviewed, S0, L1  **Review:** no
**Owns:** crates/ksps-formats/src/engine/tube.rs, limits.rs (column-40 entry), ride.rs (mode-7 arms), step.rs (one FAMILIES entry)
**Gate:** finish line 1 for `0x4c/0x4e/0x4f` on every beach with recordings; `tube_entry_from_recorded_start` free-run test; other rows unchanged vs `scoreboard-base-plan9.md`.

### Task 5 (B1): Account — score and the special meter
**Lane:** B  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only (L2)
**Owns:** tools/compare/SCORE.md, tools/compare/checks/score/
- [ ] Read the score object (`P+0x1008`) and its five calls, the meter writer `0x1570/0x1574`, the unlock test FUN_00561e60, the landing-grade event FUN_0059b810; name the snapshot region the live lane must add.

### Task 6 (B2): Port — score and meter
**Lane:** B  **Kind:** port  **Needs:** B1 reviewed, L2  **Review:** no
**Owns:** crates/ksps-formats/src/engine/score.rs, the five call sites (face.rs, air/flip.rs, air/landing.rs, air/flight.rs), trick.rs:544 (unlock test), crates/ksps-formats/src/scoring.rs (retire policy)
**Gate:** `score_and_meter_follow_recording`; state `0x5f` and flag-`0x80` rows if recorded; the 13 early `0x57 -> 0x12` launches fixed or explained; other rows unchanged.

### Task 7 (L2): Live — score region and tricks
**Lane:** L  **Kind:** live + recorder  **Needs:** B1 (region named)  **Review:** yes  **Live:** owner
**Owns:** tools/compare/gamectl.py / snapshot region code (the score region), captures/compare/plan9_score_*.snap, SNAPSHOT.md (region)
- [ ] Add the score object and `0x1570/0x1574` to the snapshot; record tricks landed and failed on Sebastian and Trestles until the meter fills at least once.

### Task 8 (D1+D2): Account and port — collision with level objects
**Lane:** D  **Kind:** RE then port  **Needs:** - (port: D1 reviewed)  **Review:** yes (D1)
**Owns:** tools/compare/OBJECTS.md, tools/compare/checks/objects/, crates/ksps-formats/src/engine/objects.rs, takeoff.rs:1310 (call site), the scene-object loader in crates/ksps-formats (read-only addition)
**Gate:** `plan7_slide_seb_0xf_collides`; the 39522 + 1253 skipped frames run the check with no row worse.

### Task 9 (C1): Port — the rest of the wipe-out
**Lane:** C  **Kind:** port  **Needs:** lane wipe-fix landed  **Review:** no
**Owns:** crates/ksps-formats/src/engine/limits.rs (wipe arms), tools/compare/LIMITS.md (wipe section)
**Gate:** phase 1 FUN_004c8f40 and its capture, pelvis query row window, flight bounce ported or each left with a measured reason; Sebastian `0x54` row explained (check `coverage_sebastian_2`) and passed or masked with evidence; the 4 water-entry frames 0.54-0.69 low (wipe-fix report) explained.

### Task 10 (E1+E2): Account and port — the duck dive
**Lane:** E  **Kind:** RE then port  **Needs:** - (port: E1 reviewed)  **Review:** yes (E1)
**Owns:** tools/compare/DUCK.md, tools/compare/checks/duck/, crates/ksps-formats/src/engine/limits.rs (duck arm) or engine/duck.rs
**Gate:** `duck_ratio_from_segment_table`; `0x47` speed passes on all three beaches; the 0.8 FITTED hold removed.

### Task 11 (F1-F3): Small ports
**Lane:** F  **Kind:** port  **Needs:** S0; F3 needs L3  **Review:** no
**Owns:** per item, listed in the lane's reply before editing
- [ ] F1 the missing clip calls (picks `0x2d/0x33/0x26/0x27`, `0x30/0x31`, turns `0x1c/0x3d`, `clip -1 played`); F2 item-10 leftovers (`0xe` body jump, `0x90cd38`, `.bss 0x6e9768`, `0x11` zone-7 keel, `0x58` launches, jturn mode-5 writes, `0x57`/`0x59` artefact mask with evidence); F3 surfer stats writer FUN_004cb740 and the stance byte, replacing session.rs:232-252 FITTED values.

### Task 12 (L3+L4): Live — surfers and unrecorded branches
**Lane:** L  **Kind:** live  **Needs:** S0  **Review:** yes  **Live:** owner
**Owns:** captures/compare/plan9_surfer_*.snap, plan9_branch_*.snap, LIVE_NOTES.md
- [ ] L3 a second surfer and a goofy surfer, free surf with wipe-outs; L4 the never-recorded branches of survey item 12, each with a named trial.

### Task 13 (J1): Join
**Lane:** J  **Kind:** join  **Needs:** all  **Review:** final whole-branch
**Owns:** captures/compare/scoreboard-plan9.md, docs (PRIMER pointers to new accounts), plan Outcome section
- [ ] Chains, soak with tube entries counted, new scoreboard vs base, free runs; `cargo test -p ksps-viewer` once; write the Outcome and carried items.
