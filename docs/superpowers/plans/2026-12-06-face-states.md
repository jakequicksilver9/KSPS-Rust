# Face States Implementation Plan (plan 5, first lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the most frequent rider states the engine still leaves unported in play (22 to 32 percent of play ticks in plan 4's soak): `0x29/0x2a/0x30`, `0x1d/0x3e`, `0x23`, `0x07`, `0x56`, `0x2c`.

**Architecture:** Four state families, one lane each (design §8). Each lane writes one reviewed account of its states from the binary, then ports it into its own `engine/<family>.rs` (`STATES`, `FAMILY`, an `impl Sim<'_>` block of handlers). A seam task pre-registers the four families as empty modules so ports touch only their own file; a scout confirms the split from the handler table; one live task records whatever the scout finds uncovered; a join task checks cross-family chains and a long soak.

**Tech Stack:** Rust (`crates/ksps-formats`), Python 3 (`tools/compare`; `python` on Windows Git Bash, `python3` in WSL), capstone / Ghidra export in `captures/re/`, the frame-oracle recordings.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` (§6 finish line 1; port order). Lane method: `.superpowers/agent-structure-design.md` §7.5, §8.

## Global Constraints

- Plans 2-4's constraints apply: clean-room; no recordings or game data in tracked paths or embedded in binaries; `// FITTED:` / `// ORACLE-FED:` labels; one formula both sides; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Read `tools/compare/PRIMER.md` first, then only the headings the brief names.
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes in the lane. No engine lane builds `ksps-viewer`.
- Finish line 1 (spec §6): per state, next-state agreement ≥ 99 %, one-frame p95 error < 0.02 units in position and < 2 % in speed.
- No port may make another state's scoreboard row worse than the plan baseline `captures/compare/scoreboard-base-plan5.md` (written by Task 1).
- Play has no recording: every ORACLE-FED read a port adds needs a play-time behaviour, stated in the account and pinned by a session test.
- Never a junction or symlink to `captures/` or the game folder; never `git worktree remove --force`.

## Review Focus

1. **A state of one family exits into another lane's state** (`0x1d` → `0x25`, `0x23` → `0x4a`, ...). Expected: the chain hands over within the same step as the real game. Pinned in Task 12 (`cross_family_chains` in `tools/compare/checks/chains_plan5.py`).
2. **A family state entered from a session with no recording.** Expected: no ORACLE-FED read stalls it; the rider leaves the state as in the account. Pinned in each port task (`<family>_runs_without_oracle` in the family's own `engine/<family>/tests.rs`).
3. **The mirrored half of a pair** (`0x2a` vs `0x29`, `0x3e` vs `0x1d`). Expected: identical rows up to the mirror; one handler with a side argument, not two copies. Pinned in Tasks 4 and 6 (`mirror_pair_is_one_handler`).
4. **A long play session through these states.** Expected: the 10-minute soak's unported share drops below 10 % and stays finite. Pinned in Task 12 (soak).
5. **A state the scout reassigns** (shares a handler with another lane's or an existing family's). Expected: it moves with its handler; nothing is ported twice. Pinned by `step.rs`'s existing family-table tests (one owner per state).

## Lanes

| lane | family | states | account | engine file |
| --- | --- | --- | --- | --- |
| A | fturn | 0x29, 0x2a, 0x30 | tools/compare/FTURN.md | engine/fturn.rs |
| B | jturn | 0x1d, 0x3e | tools/compare/JTURN.md | engine/jturn.rs |
| C | settle | 0x23 (and 0x25 if it shares the handler) | tools/compare/SETTLE.md | engine/settle.rs |
| D | extra | 0x07, 0x56, 0x2c | tools/compare/EXTRA.md | engine/extra.rs |

Tasks 1 (S0) and 2 (K0) start with A1, B1, C1. D1 starts when a lane frees. Ports start when their account's review has no [blocks-port] finding and S0 has landed. Lane cap 4 (scout not counted).

Ruling in the plan: `engine/<family>.rs` and the registration lines are created by S0 and owned by the family's port task after S0 lands (sequenced, never concurrent).

---

### Task 1 (S0): Seam — four empty families, the all-recordings runner, the row diff
**Lane:** S  **Kind:** port  **Needs:** -  **Review:** no  **Live:** none
**Owns:** crates/ksps-formats/src/engine/{fturn,jturn,settle,extra}.rs (stubs, no tests dir), engine/mod.rs (four lines), engine/step.rs (four FAMILIES entries), tools/compare/stepcheck_all.sh, tools/compare/scorediff.py, tools/compare/checks/test_scorediff.py

- [ ] Each family file: module doc naming the states and account, `pub const STATES: [u32; 0] = [];`, `pub const FAMILY: Family = Family { name: "<family>", states: &STATES, by_mode: &[], chain_only: &[], oracle_reads: &[], chain };`, `fn chain(_: u32) -> Option<Handler> { None }`. `pub mod` lines in `engine/mod.rs`; `FAMILIES` becomes `[ride, limits, takeoff, fturn, jturn, settle, extra]`.
- [ ] `tools/compare/stepcheck_all.sh <out.md>`: runs `cargo run --release -p ksps-formats --example stepcheck --` over `captures/compare/snap/*.snap`, `captures/compare/repeat_*/run*.snap`, `captures/compare/repeat_*/condition.snap` (data root by `KSPS_CAPTURES`, else the main checkout via `git rev-parse --git-common-dir`), `--game` from `KSPS_GAME` the same way, `--out <out.md>`. Prints the out path.
- [ ] `tools/compare/scorediff.py <base.md> <new.md> [--family 0xNN,...]`: parses the "All files" table; exit 1 if any row not in `--family` has next-state % lower by > 0.1 or pos p95 / speed p95 / yaw p95 higher by > 1e-4, or a family row's next-state % is lower than base; prints one line per family row with its finish-line-1 verdict and one summary line. Test: `tools/compare/checks/test_scorediff.py` (unchanged → exit 0; worse other row → exit 1; family row better → exit 0).
- [ ] Run `stepcheck_all.sh` at the seam's head and copy the result to `C:/Projs/KSPS/captures/compare/scoreboard-base-plan5.md` (named output; make it read-only). It must equal `captures/compare/scoreboard.md` row-for-row except where that file is stale; report any difference.
- [ ] `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes (the family-table tests accept empty families). Commit.

### Task 2 (K0): Scout — the handler table and coverage
**Lane:** K  **Kind:** scout  **Needs:** -  **Review:** no  **Live:** none
**Owns:** .superpowers/lane/scout-plan5.md (controller workspace copy only; nothing tracked)

- [ ] From the state-machine handler table (RIDER_STEP.md §2 for its address; `captures/re/` export), list the handler function for each of 0x07, 0x1d, 0x23, 0x25, 0x29, 0x2a, 0x2c, 0x30, 0x3e, 0x56. States sharing a handler: say so.
- [ ] From the census (`captures/compare/census.md`) and the scoreboard, for each state: frames recorded per beach, entries, exits. Flag every state with fewer than 50 recorded steps (needs live coverage, Task 11).
- [ ] Output a table `state | handler | lane per plan | lane by handler | steps | beaches | needs recording`. Reply in under 15 lines.

### Task 3 (A1): Read the F-turn states out of the binary
**Lane:** A  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/FTURN.md, tools/compare/checks/fturn/, tools/compare/field_map.d/fturn.json

- [ ] Account of 0x29, 0x2a, 0x30: entry conditions (who sets them), the per-tick update, the 15-frame dwell, exits (0x32, 0xe, others), every field read and written, ORACLE-FED reads each with a play-time rule. Note the already-ported entry into 0x30 (F + stick from the backward timer, WAVE_QUERY/plan 2).
- [ ] Checker `tools/compare/checks/fturn/check_fturn.py` reproducing the account's formulas on the recordings; headline per state: next state and position from record N plus the step's inputs.
- [ ] New fields as a fragment in `field_map.d/fturn.json`. Self-audit (agent file) before reporting.

### Task 4 (A2): Port the F-turn states
**Lane:** A  **Kind:** port  **Needs:** A1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/fturn.rs, engine/fturn/ tests.rs (`mod tests;` in the family file; session-run tests here too, via the public `Session` API)
**Gate:** `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats && tools/compare/stepcheck_all.sh .superpowers/lane/gate.md && python tools/compare/scorediff.py C:/Projs/KSPS/captures/compare/scoreboard-base-plan5.md .superpowers/lane/gate.md --family 0x29,0x2a,0x30`

- [ ] Tests first: `mirror_pair_is_one_handler` (0x29 and 0x2a run one function with a side), `fturn_runs_without_oracle` (a `Session::from_frame` seeded into 0x29 leaves it within the account's dwell, no `oracle:` key fires).
- [ ] Fill `STATES`, `chain`, `oracle_reads`; handlers as `impl Sim<'_>` in fturn.rs. Report finish-line-1 rows; below the line is DONE_WITH_CONCERNS with the numbers, not a block.

### Task 5 (B1): Read the J-turn states out of the binary
**Lane:** B  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/JTURN.md, tools/compare/checks/jturn/, tools/compare/field_map.d/jturn.json

- [ ] Account of 0x1d, 0x3e (1-frame dwell; exits 0x2f trick — a boundary, not ported —, 0x25, 0x32, 0x12). Why next-state agreement is ~45 % today: what decides the exit. Same deliverables as A1.

### Task 6 (B2): Port the J-turn states
**Lane:** B  **Kind:** port  **Needs:** B1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/jturn.rs, engine/jturn/ tests.rs (`mod tests;` in the family file; session-run tests here too, via the public `Session` API)
**Gate:** as Task 4 with `--family 0x1d,0x3e`

- [ ] Tests `mirror_pair_is_one_handler`, `jturn_runs_without_oracle`; exit into 0x2f leaves the family to the session's "not ported" path (asserted).

### Task 7 (C1): Read the settle state out of the binary
**Lane:** C  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/SETTLE.md, tools/compare/checks/settle/, tools/compare/field_map.d/settle.json

- [ ] Account of 0x23 (15-frame dwell; exits 0x25, 0x4a, 0x12), and 0x25 if K0 shows it shares the handler. Same deliverables as A1.

### Task 8 (C2): Port the settle state
**Lane:** C  **Kind:** port  **Needs:** C1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/settle.rs, engine/settle/ tests.rs (`mod tests;` in the family file; session-run tests here too, via the public `Session` API)
**Gate:** as Task 4 with `--family 0x23` (plus `0x25` if moved)

- [ ] Test `settle_runs_without_oracle`.

### Task 9 (D1): Read 0x07, 0x56, 0x2c out of the binary
**Lane:** D  **Kind:** RE  **Needs:** K0  **Review:** yes  **Live:** request only
**Owns:** tools/compare/EXTRA.md, tools/compare/checks/extra/, tools/compare/field_map.d/extra.json

- [ ] Account of the three (TAKEOFF.md lists 0x07 and 0x56 as unported: read its "unported" notes). If K0 places a state in an existing family's handler, the account says so and the port goes to that family's file (ruling recorded at dispatch). Same deliverables as A1; recordings from Task 11 if K0 flagged any.

### Task 10 (D2): Port 0x07, 0x56, 0x2c
**Lane:** D  **Kind:** port  **Needs:** D1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/extra.rs, engine/extra/ tests.rs (`mod tests;` in the family file; session-run tests here too, via the public `Session` API); takeoff.rs only if the D1 ruling says so
**Gate:** as Task 4 with `--family 0x7,0x56,0x2c`

- [ ] Test `extra_runs_without_oracle`.

### Task 11 (L1): Record what the scout found uncovered
**Lane:** L  **Kind:** live  **Needs:** K0  **Review:** yes  **Live:** owns the lease
**Owns:** captures/compare/plan5_*.snap and .log (untracked), tools/compare/LIVE_NOTES.md

- [ ] For each state K0 flagged (< 50 steps), drive the real game (`drive_real.py`/`snap_real.py`) into it and record at least 200 steps across two beaches. Lease acquire/release; `--recover` on release. Skip with a ledger line if K0 flags nothing.

### Task 12 (J1): Join — cross-family chains, soak, probes
**Lane:** J  **Kind:** port  **Needs:** A2, B2, C2, D2 landed  **Review:** no
**Owns:** tools/compare/checks/chains_plan5.py, tools/compare/PROBES.md (one section), captures/compare/soak-plan5.md (untracked)

- [ ] `chains_plan5.py`: every recorded transition between two of this plan's families, or into ride/limits/takeoff, agrees in the same step (`cross_family_chains`, exit 0 at ≥ 99 %).
- [ ] `cargo run --release --example soak` for 10 minutes on each recorded beach; unported share < 10 %, no NaN. Note results in PROBES.md.

### Task 13 (E1): Errata
**Lane:** E  **Kind:** docs  **Needs:** all RE reviewed  **Review:** no
**Owns:** the "Errata for other docs" items named in the four RE reports, applied to RIDER_STEP.md, LIMITS.md, TAKEOFF.md, PRIMER.md (Sonnet)

- [ ] Apply each erratum with its proving address; one commit.

---

## Outcome (2026-12-06)

Ported: fturn 0x29, 0x2a, 0x2b, 0x2c (finish line 1 met where recorded); mode 5 (jturn) 0x1d, 0x3e, 0x2f, 0x23 (next state 100 %; position/speed short only on the hand-overs to unported mode 6); 0x07 and 0x56 in takeoff.rs (0x07 meets finish line 1; 0x56 scored only on a forced-entry recording). Cross-family hand-overs 928/928. Soak unported share 14.0 / 9.6 / 8.8 % (Sebastian / Trestles / Wave House; plan 4: 22 / 32 / 29), 91-96 % of it mode 6. Gate baseline: captures/compare/scoreboard-base-plan5b.md. Task C2 was folded into B2 (0x23 shares mode 5's handler); 0x25 left for the air plan.

Carried to the next plan:
- Mode 6 (FUN_004d48d0: 1, 2, 0xb, 0xc, 0x11, 0x12, 0x25, 0x58, 0x59, 0x5e) — the whole remaining soak gap.
- Live: turn vs carve (Square) recorded side by side from the same start, on two beaches, to check maneuver 0xf's lean/turn/push against the real game (the engine makes carve ~15-20 % tighter; owner could not feel a difference without the animation); the wave-restart gate's closed branch (0x71c084 := 0 with 0x71c07c > 0x71c080); a natural 0x56 entry; the duck dive's clip-end exit (the port lands it under water and crashes 0xc — verify); lane B's J-turn releases in zones 0, 0xc, 7, 0x10, 8, 2, 0xf and the 0x57 exit; lane C's J held along +z in zones 0/5/0xc; Trestles counterparts of the snap/ plan5 files; commit the live drivers.
- Engine: ride.rs pick 0x30/0x31 omits clip calls (looped F-turn clip never starts in play); 0x1824 never cleared per frame; respawn momentum/y/rows after the duck dive's wave call; +5 s and the clock freeze (EXTRA.md §5); limits.rs slerp lacks the game's dead zone/acos table (flight-settle suspect); duck_settle still separate from limits' settle; final-review M5 (ride.rs store points), M6 (World API), M8 mirror-table half; j_frame_runs_the_clip_swap should check each of 0x29/0x2a.
- Docs: EXTRA.md:15/38 still say extra.rs; FTURN.md 2.0 "third and fourth copy" wording.
