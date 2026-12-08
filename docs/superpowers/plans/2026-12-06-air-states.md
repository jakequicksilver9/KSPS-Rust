# Air States Implementation Plan (plan 6, second lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port mode 6 (`FUN_004d48d0`: states 1, 2, `0xb`, `0xc`, `0x11`, `0x12`, `0x25`, `0x58`, `0x59`, `0x5e`), which is 91-96 % of what the engine still leaves unported in play (plan 5's soak), and clear plan 5's carried engine and live items, including the owner's turn-vs-carve check.

**Architecture:** Mode 6 is one handler with a shared prologue and one arm per state, so it is one family (`engine/air.rs`) split into two lanes by arm: the launch/flight arms plus the flight orientation `FUN_004d5bc0` (lane A, `engine/air/flight.rs`) and the upside-down/landing arms (lane B, `engine/air/flip.rs`). A seam task registers the family with the dispatch and two empty arm files so the lanes never share a file. Lane C works plan 5's carried engine items in the existing family files; lane L records what the scout and the carried live items need.

**Tech Stack:** Rust (`crates/ksps-formats`), Python 3 (`tools/compare`; `python` on Windows Git Bash, `python3` in WSL), capstone / Ghidra export in `captures/re/`, the frame-oracle recordings.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` (§6 finish line 1; port order). Lane method: `.superpowers/agent-structure-design.md` §7.5, §8. Carried items: `docs/superpowers/plans/2026-12-06-face-states.md` "Carried to the next plan".

## Global Constraints

- Plans 2-5's constraints apply: clean-room; no recordings or game data in tracked paths or embedded in binaries; `// FITTED:` / `// ORACLE-FED:` labels; one formula both sides; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Read `tools/compare/PRIMER.md` first, then only the headings the brief names. Mode 6's entry is already written up: SETTLE.md §1 and §3 (prologue, `0x25`/`0x12` entry values), JTURN.md (hand-overs into mode 6).
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes in the lane. No engine lane builds `ksps-viewer`.
- Finish line 1 (spec §6): per state, next-state agreement ≥ 99 %, one-frame p95 error < 0.02 units in position and < 2 % in speed.
- No port may make another state's scoreboard row worse than the plan baseline `captures/compare/scoreboard-base-plan6.md` (written by Task 1).
- Play has no recording: every ORACLE-FED read a port adds needs a play-time behaviour, stated in the account and pinned by a session test.
- New recordings go to `captures/compare/` (never `captures/compare/snap/`, the gate's input set). Subagents return reports in their reply, not in `.superpowers/lane/report.md`.
- Never a junction or symlink to `captures/` or the game folder; never `git worktree remove --force`.
- Branch `air-states` from `face-states` (1c7ca95); face-states is not yet merged (owner's decision pending), so this plan stacks on it.

## Review Focus

1. **The owner's case: a jump.** Press and release J on the face. Expected: the rider leaves mode 5 for `0x25`/`0x12`, flies, and lands or wipes out, with no "not ported" freeze. Pinned in Task 4 (`jump_release_flies_and_lands`, a session test from a mode-5 seed with J pressed then released, asserting no unported state is reached within 600 steps).
2. **A flight arm hands over to a flip/landing arm** (`0x25` → `0x58`, `0x12` → `0x1`/`0x2`). Expected: the same step as the real game, across the A/B file boundary. Pinned in Task 10 (`cross_family_chains` in `tools/compare/checks/chains_plan6.py`).
3. **Mode 6 entered from play with no recording.** Expected: no ORACLE-FED read stalls it. Pinned in Tasks 4 and 6 (`air_flight_runs_without_oracle`, `air_flip_runs_without_oracle`).
4. **The mirrored halves** (`0x1` vs `0x2`, `0xb` vs `0xc`, `0x58` vs `0x59` if the account shows they mirror). Expected: one function with a side. Pinned in Task 6 (`mirror_pair_is_one_handler`).
5. **A long play session.** Expected: the soak's unported share drops below 3 % on every recorded beach, no NaN. Pinned in Task 10 (soak).

## Lanes

| lane | family | states | account | engine file |
| --- | --- | --- | --- | --- |
| A | air (flight) | 0x11, 0x12, 0x25, prologue, FUN_004d5bc0 | tools/compare/AIR.md | engine/air.rs (prologue, dispatch), engine/air/flight.rs |
| B | air (flip) | 0x58, 0x59, 0x5e, 1, 2, 0xb, 0xc | tools/compare/FLIP.md | engine/air/flip.rs |
| C | carried | plan 5 engine items | tools/compare/CARRIED.md | ride.rs, limits.rs, takeoff.rs, session.rs, timeline.rs |
| L | live | coverage + carried live items | tools/compare/LIVE_NOTES.md | - |

Tasks 1 (S0), 2 (K0) start with A1, B1, C1. L1 starts when K0 reports. Lane cap 4 (scout not counted). Ruling in the plan: `engine/air.rs` belongs to lane A after S0 lands; lane B touches only `engine/air/flip.rs` (+ its tests) and calls nothing in air.rs beyond the signatures S0 fixes. If K0 shows an arm list different from the table, the arm moves with K0's finding (ruling at dispatch).

---

### Task 1 (S0): Seam — the air family, its two arm files, the new baseline
**Lane:** S  **Kind:** port  **Needs:** -  **Review:** no  **Live:** none
**Owns:** crates/ksps-formats/src/engine/air.rs, engine/air/flight.rs, engine/air/flip.rs (stubs), engine/mod.rs (one line), engine/step.rs (one FAMILIES entry), the mode-6 line of the mode dispatch (ride.rs, where mode 5's sits)

- [ ] `air.rs`: module doc naming the states and both accounts; `mod flight; mod flip;`; `pub const STATES: [u32; 0] = [];`, `pub const FAMILY: Family = Family { name: "air", states: &STATES, by_mode: &[], chain_only: &[], oracle_reads: &[], chain };`; a mode-6 entry `impl Sim<'_> { pub(super) fn mode6(&mut self) }` that returns the session's "not ported" path for every state. `flight.rs`: `impl Sim<'_> { pub(super) fn air_flight_arm(&mut self, state: u32) -> bool { false } }`; `flip.rs`: same with `air_flip_arm`. `mode6` calls the prologue (empty for now), then `air_flight_arm`, then `air_flip_arm`, else not ported. These three signatures are fixed for lanes A and B.
- [ ] `FAMILIES` gains `air`; the mode dispatch sends mode 6 to `mode6`. Behaviour unchanged (still "not ported").
- [ ] Run `tools/compare/stepcheck_all.sh` at the seam's head; copy to `C:/Projs/KSPS/captures/compare/scoreboard-base-plan6.md` (named output; read-only). Report its rows for the ten mode-6 states.
- [ ] `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes. Commit.

### Task 2 (K0): Scout — mode 6's arms and coverage
**Lane:** K  **Kind:** scout  **Needs:** -  **Review:** no  **Live:** none
**Owns:** .superpowers/lane/scout-plan6.md (controller workspace copy only)

- [ ] From `FUN_004d48d0` in the `captures/re/` export: the arm (address range) for each state, which arms share code, and every call out (notably `FUN_004d5bc0`). Is state `0xb`/`0xc` in mode 6 the same id as mode 4's paddle crash `0xb`? Say so.
- [ ] From `captures/compare/census.md` and the scoreboard: recorded steps per mode-6 state per beach. Flag any state below 50 steps.
- [ ] Table `state | arm addr | shares with | lane per plan | steps | beaches | needs recording`. Reply in under 15 lines.

### Task 3 (A1): Read mode 6's prologue, flight arms and flight orientation
**Lane:** A  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/AIR.md, tools/compare/checks/air/, tools/compare/field_map.d/air.json

- [ ] Account of the prologue (SETTLE.md §3 has its entry half: start there), arms `0x11`, `0x12`, `0x25`, and `FUN_004d5bc0` (flight orientation; the viewer lists it unported): per-tick update (gravity, rotation, board/rider node), exits (landing back to the face, `0x58`, wipe-out, others), every field read and written, ORACLE-FED reads each with a play-time rule.
- [ ] Checker `tools/compare/checks/air/check_air.py`; headline per state: next state and position from record N plus the step's inputs.
- [ ] Fragment `field_map.d/air.json`. Self-audit before reporting.

### Task 4 (A2): Port the prologue and flight arms
**Lane:** A  **Kind:** port  **Needs:** A1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/air.rs, engine/air/flight.rs, engine/air/tests.rs (`mod tests;` in air.rs; session-run tests via the public `Session` API)
**Gate:** `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats && tools/compare/stepcheck_all.sh .superpowers/lane/gate.md && python tools/compare/scorediff.py C:/Projs/KSPS/captures/compare/scoreboard-base-plan6.md .superpowers/lane/gate.md --family 0x11,0x12,0x25`

- [ ] Tests first: `jump_release_flies_and_lands` (Review Focus 1; until B2 lands, reaching a flip arm counts as a pass and the test names it), `air_flight_runs_without_oracle`.
- [ ] Fill `STATES`, `chain`, `oracle_reads`; the prologue in `mode6`; arms in `air_flight_arm`. Report finish-line-1 rows; below the line is DONE_WITH_CONCERNS with numbers.

### Task 5 (B1): Read mode 6's upside-down and landing arms
**Lane:** B  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/FLIP.md, tools/compare/checks/flip/, tools/compare/field_map.d/flip.json

- [ ] Account of arms `0x58`, `0x59`, `0x5e`, 1, 2, `0xb`, `0xc` (LIMITS.md row "6 `0x4d48d0` upside down (`0x58`)" is the starting point), what they share with the prologue (refer to AIR.md by section once A1 has it; until then name the addresses), exits, field reads/writes, ORACLE-FED rules. Same deliverables as A1.

### Task 6 (B2): Port the upside-down and landing arms
**Lane:** B  **Kind:** port  **Needs:** B1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/air/flip.rs, engine/air/flip_tests.rs (`#[cfg(test)] mod flip_tests;` in flip.rs)
**Gate:** as Task 4 with `--family 0x58,0x59,0x1,0xb,0xc` (ruling at B1 review: 2 is not an arm; 0x5e has no writer)

- [ ] Tests `mirror_pair_is_one_handler` (Review Focus 4), `air_flip_runs_without_oracle`. The family's `STATES` list is in air.rs (lane A): send the arm states to the controller in the report; the controller adds them at landing (one line, ruling recorded).

### Task 7 (C1): Account for the carried engine items that need the binary
**Lane:** C  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/CARRIED.md, tools/compare/checks/carried/

- [ ] One section each, with addresses: the limits slerp's dead zone and acos table (the flight-settle suspect); the per-frame clear of `0x1824`; respawn momentum, y and rows after the duck dive's wave call; the +5 s penalty and the clock freeze (EXTRA.md §5 has the reads: confirm and fill gaps); the clip calls ride.rs's pick `0x30`/`0x31` omits; whether `duck_settle` is limits' settle. Checker headlines where a recording exercises the item.

### Task 8 (C2): Port the carried engine items
**Lane:** C  **Kind:** port  **Needs:** C1 reviewed  **Review:** no
**Owns:** crates/ksps-formats/src/engine/{ride,limits,takeoff,session,timeline}.rs and their tests (not the mode-6 dispatch line, which is S0's), tools/compare/FTURN.md and EXTRA.md wording fixes
**Gate:** as Task 4 with `--family` empty (no row may get worse; rows that improve are reported)

- [ ] One commit per item: the CARRIED.md items; final-review M5 (ride.rs store points), M6 (World API), M8 (mirror-table half); `j_frame_runs_the_clip_swap` checks each of `0x29`/`0x2a`; EXTRA.md:15/38 say takeoff.rs; FTURN.md 2.0 wording. Each engine item has a test named after it (`<item>_matches_account`).

### Task 9 (L1): Record mode-6 coverage and the carried live items
**Lane:** L  **Kind:** live  **Needs:** K0  **Review:** yes  **Live:** owns the lease
**Owns:** captures/compare/plan6_*.snap and .log (untracked), tools/compare/LIVE_NOTES.md, tools/compare/live/ (the drivers, committed)

- [ ] **First, the owner's request:** turn vs carve (Square) from the same start, same stick, side by side, on two beaches; report maneuver, lean, turn rate and push per tick for both and compare with the engine's (`carve` ~15-20 % tighter). Ruling at report: if the real game's difference matches, note it; if not, a carried finding for C2.
- [ ] Mode 6 states K0 flagged: at least 200 steps across two beaches.
- [ ] Carried: the restart gate's closed branch (`0x71c084 := 0` with `0x71c07c > 0x71c080`); a natural `0x56` entry; the duck dive's clip-end exit; J-turn releases in zones 0, `0xc`, 7, `0x10`, 8, 2, `0xf` and the `0x57` exit; J held along +z in zones 0/5/`0xc`; Trestles counterparts of the snap/ plan5 files. Commit the live drivers. Lease acquire/release; `--recover` on release.

### Task 10 (J1): Join — chains, soak, play check
**Lane:** J  **Kind:** port  **Needs:** A2, B2, C2 landed  **Review:** no
**Owns:** tools/compare/checks/chains_plan6.py, tools/compare/PROBES.md (one section), captures/compare/soak-plan6.md (untracked)

- [ ] `chains_plan6.py`: every recorded transition into, within or out of mode 6 agrees in the same step (`cross_family_chains`, exit 0 at ≥ 99 %).
- [ ] Soak 10 minutes per recorded beach: unported share < 3 %, no NaN. PROBES.md section.
- [ ] Controller, after landing: `cargo test -p ksps-viewer`, then launch the viewer for the owner's play-test (jump, carve).

### Task 11 (E1): Errata
**Lane:** E  **Kind:** docs  **Needs:** A1, B1, C1 reviewed  **Review:** no
**Owns:** the "Errata for other docs" items in the three RE reports, applied to SETTLE.md, LIMITS.md, TAKEOFF.md, JTURN.md, PRIMER.md (Sonnet)

- [ ] Apply each erratum with its proving address; one commit.

### Task 12 (B3): Read the landing tests
**Lane:** B  **Kind:** RE  **Needs:** B1 landed  **Review:** yes  **Live:** request only
**Owns:** tools/compare/LANDING.md, tools/compare/checks/landing/, tools/compare/field_map.d/landing.json

- [ ] Added at B1's review (ruling): account of `FUN_004b19e0`, `FUN_004b11f0`, `FUN_004b1520` and `FUN_004b0c10` — every branch (including 0x1828/0x15d8 clear with 0x462 set → return 1 → `FUN_004b0c10(0x140, 0x141)`), the launch-heading rewrite of `0xdc8..0xdd0`, the crash's zeroing of `0x19d0..0x19ec`, and the landing grade from the spin controller. Checker headline: landing / crash outcome per recorded touchdown. Same deliverables as A1.

### Task 13 (B4): Port the landing tests
**Lane:** B  **Kind:** port  **Needs:** B3 reviewed, B2 landed, A2 landed  **Review:** no
**Owns:** crates/ksps-formats/src/engine/air/landing.rs (+ its tests; `mod landing;` line in flip.rs)
**Gate:** as Task 6

- [ ] Replace B2's "no crash" stub with the ported tests; test `landing_crash_on_bad_grade` and `clean_landing_returns_to_face`.

---

## Outcome (2026-12-06)

Ported: mode 6 whole — prologue, flight arms 0x11/0x12/0x25, launch FUN_004af8d0, spin controller FUN_004c8070/FUN_004c7e90 (engine/air.rs, air/flight.rs); flip arms 0x58/0x59/0xb/0xc/1 (air/flip.rs); landing tests FUN_004b19e0/FUN_004b11f0/FUN_004b1520/FUN_004b0c10 (air/landing.rs, tasks B3/B4 added at B1's review); plan 5's carried engine items (binary slerp + settle `flight_settle`, 0x1824/0x1828 clears, duck respawn turn, +5/+10 s and clock freeze, pick clips). Finish line 1 met by 0x11, 0x12, 0x25, 0xb on every beach; 0x59 meets it except Trestles (rider-node offset). Chains 99.04 %. Soak unported share 0.78 / 1.33 / 1.39 % (Sebastian / Trestles / Wave House; plan 5: 14.0 / 9.6 / 8.8). Touchdowns 333/334 vs recordings; free-run jump trials 40/40. Owner's carve question answered live: the real game's carve is tighter (rate cap 225 vs 180 °/s, lean +13 %) and the engine matches it tick for tick. Owner's play-test bug (every air from the face crash-landed: the 0x12 face launch never stored landing_ref_dir) fixed in 2a8acef.

Carried to the next plan:
- Engine: FUN_004af8d0's slide branch (LAB_004afece; steer_mode 1|2 or M+0xf4) writes landing_ref_dir 0xdc8 := P+0x1934..0x193c — the port skips it (flight.rs:653), so such a launch lands against a zero ref (crash band) — same class as the owner's bug, no recording reaches it. Spin-key starts in play: read FUN_005974f0/FUN_004c8ca0 (decomp exported) and replace the inferred `hold_spin_starts` gate. FUN_004c8070 with a == 0 runs the 0x4c8148 tail. Trick inputs FUN_004f1c30 and state 1's clip logic (the 28 remaining chain misses). 0x57 and 0xf (top soak leftovers). FUN_004ab790 (airborne collision vs level objects). Trestles 0x59 rider node at node2 with no offset. The one touchdown that never lands (plan6_land_seb_steer 18484). `hold_spin_starts` is not panic-safe (tests only).
- Live: the wave-restart gate's closed branch; the duck dive's clip-end exit; J-turn releases in the curl zones (0, 0xc, 7, 0x10, 8, 2, 0xf) and J held along +z in zones 0/0xc; grades 1/0x10/0x12 and the 0x462 / zone-gate landing branches (never recorded); a press of N/M with no controller active in 0xb.
- Docs: settle_matches_account's (R, T, u) inputs have no recorded source; LANDING.md's "spin clock reads 0" erratum against AIR.md/air_model.
