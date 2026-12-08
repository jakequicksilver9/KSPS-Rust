# Tricks and Leftovers Implementation Plan (plan 7, third lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the last states the engine leaves unported in play — `0x57` and `0xf` (all of plan 6's remaining soak share) — plus the trick inputs and state 1 (the 28 remaining chain misses), and clear plan 6's carried engine items, starting with the slide-launch landing bug (same class as the owner's crash-landing bug).

**Architecture:** Three lanes by code area. Lane A: the trick-input matcher `FUN_004f1c30` (via `FUN_004f1b40`/`FUN_004c8e40`) and state 1's trick table and clip logic, into a new family file `engine/trick.rs` plus state 1's arm in `air/flip.rs`. Lane B: states `0x57` and `0xf` in whichever family the scout places them (0x57 is the mode-2 arm of `FUN_004cf580` case 0x57 that launches into 0x12; 0xf's handler unknown). Lane C: plan 6's carried air fixes, first a port with no RE (the slide-branch landing ref), then a small RE+port for the rest. A live lane takes plan 6's carried live items and whatever the scout flags.

**Tech Stack:** Rust (`crates/ksps-formats`), Python 3 (`tools/compare`; `python` on Windows Git Bash, `python3` in WSL), capstone / Ghidra export in `captures/re/` (decomp of FUN_005974f0, FUN_004c8ca0 already exported), the frame-oracle recordings.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` (§6 finish line 1). Lane method: `.superpowers/agent-structure-design.md` §7.5, §8. Carried items: `docs/superpowers/plans/2026-12-06-air-states.md` "Carried to the next plan".

## Global Constraints

- Plans 2-6's constraints apply: clean-room (no recordings, install data or clip lengths in tracked paths or binaries); `// FITTED:` / `// ORACLE-FED:` labels; one formula both sides; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Read `tools/compare/PRIMER.md` first, then only the headings the brief names.
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes in the lane. No engine lane builds `ksps-viewer`.
- Finish line 1 (spec §6): per state, next-state agreement ≥ 99 %, one-frame p95 error < 0.02 units in position and < 2 % in speed.
- No port may make another state's scoreboard row worse than `captures/compare/scoreboard-base-plan7.md` (written by Task 1).
- **Plan 6's lesson:** any port scored per event (a touchdown, a launch, a trick) seeded from record N must also have a free-run Session test from each recorded trial's start, recorded inputs only, because a field the game writes earlier is otherwise copied from N and the engine's own write is never exercised.
- Play has no recording: every ORACLE-FED read needs a play-time behaviour, pinned by a session test.
- New recordings go to `captures/compare/` (never `captures/compare/snap/`); keep each `.snap` under 250 MB. Subagents return reports in their reply.
- Never a junction or symlink to `captures/` or the game folder; never `git worktree remove --force`; never run `fm_merge.py` without `--check` in a lane.

## Review Focus

1. **A launch while sliding** (steer_mode 1 or 2, or `M+0xf4`). Expected: lands clean when the nose is right, as from the face. Pinned in Task 3 (`slide_launch_sets_landing_ref`, a Session test asserting `landing_ref_dir` = `P+0x1934..0x193c` after the launch and a clean touchdown).
2. **A trick pressed in the air** (button + direction, per LIVE_NOTES: C+Up, G+Down). Expected: the rider enters state 1 and lands or crashes as the game does (live: every state-1 touchdown crashed through the trick branch). Pinned in Task 7 (`trick_in_air_enters_state_1`, free-run from plan6_land_seb_trick_* starts).
3. **The 0x57 launch into 0x12.** Expected: the same frame as the game, with `0x461 := 1` before the launch (AIR.md, FLIP.md 3.1). Pinned in Task 9 (`over_the_back_launch_chains`).
4. **Spin keys in the air with no controller active.** Expected: whatever FUN_005974f0's read gives — replacing the inferred `hold_spin_starts` gate. Pinned in Task 5 (`spin_keys_follow_the_action_read`).
5. **A long play session.** Expected: soak unported share < 0.3 % on every beach, no NaN; chains ≥ 99.5 %. Pinned in Task 11.

## Lanes

| lane | family | states / items | account | engine file |
| --- | --- | --- | --- | --- |
| A | trick | FUN_004f1c30 matcher, state 1 | tools/compare/TRICK.md | engine/trick.rs (new), air/flip.rs (state 1 arm) |
| B | leftover | 0x57, 0xf | tools/compare/LEFTOVER.md | per scout (ride.rs mode-2 arms / takeoff.rs / new file) |
| C | air fixes | slide ref, spin keys, FUN_004c8070 a==0, FUN_004ab790, rider node, panic-safe gate | tools/compare/AIRFIX.md | air/flight.rs, air/landing.rs, air.rs, session.rs |
| L | live | carried live items + scout flags | tools/compare/LIVE_NOTES.md | - |

Tasks 1 (S0), 2 (K0), 3 (C0) start at once; A1, B1, C1 start with them. L1 starts when K0 reports. Lane cap 4 (scout not counted). Lane B's engine file is ruled at dispatch of B2 from K0's handler table; if B2 needs ride.rs and lane C does too, B lands first and C rebases.

---

### Task 1 (S0): Seam — the trick family, the new baseline
**Lane:** S  **Kind:** port  **Needs:** -  **Review:** no
**Owns:** crates/ksps-formats/src/engine/trick.rs (stub), engine/mod.rs (one line), engine/step.rs (one FAMILIES entry)

- [ ] `trick.rs` in the shape of the other families (`STATES` empty, `FAMILY`, `chain` returning None, module doc naming TRICK.md) and `pub(super) fn trick_input(&mut self)` on `Sim` that does nothing — the call site for FUN_004f1c30 in the frame order (PRIMER: after the state machine's input read; place the one call line where PRIMER's frame order puts FUN_004f1c30, in ride.rs's frame loop). Behaviour unchanged.
- [ ] Run `tools/compare/stepcheck_all.sh`; copy to `C:/Projs/KSPS/captures/compare/scoreboard-base-plan7.md` (read-only). Report rows for 0x57, 0xf, 1.
- [ ] Tests pass. Commit.

### Task 2 (K0): Scout — handlers and coverage for 0x57, 0xf, state 1
**Lane:** K  **Kind:** scout  **Needs:** -  **Review:** no
**Owns:** <workspace>/scout-plan7.md

- [ ] For 0x57 and 0xf: mode(s) they occur in, handler function and arm address, which family file holds the mode's dispatch today, entries/exits from the census, recorded steps per beach (gate snap set and `captures/compare/plan6_*`). For state 1: steps per beach in plan6_* files. For FUN_004f1c30: callers and where it sits in the frame order. Flag anything below 50 steps. Reply under 15 lines.

### Task 3 (C0): Port the slide-branch landing ref
**Lane:** C  **Kind:** port  **Needs:** -  **Review:** no
**Owns:** crates/ksps-formats/src/engine/air/flight.rs, air/tests.rs
**Gate:** `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats && tools/compare/stepcheck_all.sh .superpowers/lane/gate.md && python tools/compare/scorediff.py C:/Projs/KSPS/captures/compare/scoreboard-base-plan7.md .superpowers/lane/gate.md` (until S0 lands, use scoreboard-base-plan6.md)

- [ ] Test first: `slide_launch_sets_landing_ref` (Review Focus 1). FUN_004af8d0's slide branch (LAB_004afece, decomp lines 186-199: steer_mode 1 or 2, or M+0xf4) writes `M+0xa5c := P+0x1934..0x193c` (P+0xdc8 in the player object); the port's generic branch (flight.rs:653) skips it. Port the write; cite the decomp lines. If any recording reaches the branch, add its touchdown to `air_landing_clean_in_play`.

### Task 4 (C1): Account for the remaining air items
**Lane:** C  **Kind:** RE  **Needs:** C0 landed  **Review:** yes  **Live:** request only
**Owns:** tools/compare/AIRFIX.md, tools/compare/checks/airfix/, tools/compare/field_map.d/airfix.json

- [ ] One section each, with addresses and the engine's current file:line and the smallest fix: (a) spin-key starts: FUN_004c8ca0 → FUN_005974f0 (decomp exported: a summed action-value read over the device's bindings) — what makes N/M not start a spin in the air live, and the rule that replaces `air::hold_spin_starts`; (b) FUN_004c8070 with a == 0 runs the 0x4c8148 tail (+4 := 0, +0x2c := 1 when count is 0, +8 := 0); (c) FUN_004ab790, the airborne collision test against level objects (what it reads, when it crashes; whether any beach has objects it can hit); (d) the Trestles 0x59 rider node sitting at node2 with no offset on 2386 records of coverage_trestles_1 (what writes the rider node there); (e) plan6_land_seb_steer frame 18484, the one touchdown the engine never reaches (the ported query keeps the rider above 0.05). Checker headlines where recordings exercise the item.

### Task 5 (C2): Port the remaining air items
**Lane:** C  **Kind:** port  **Needs:** C1 reviewed  **Review:** no
**Owns:** crates/ksps-formats/src/engine/air.rs, air/flight.rs, air/landing.rs, air/tests.rs, session.rs (the hold_spin_starts call), ride.rs only for (c)/(e) if the account puts them there
**Gate:** as Task 3 with `--family 0x59,0xb,0x11,0x12,0x25`

- [ ] One commit per item with a `<item>_matches_account` test; `spin_keys_follow_the_action_read` (Review Focus 4) replaces the ignored live test; `hold_spin_starts` removed or made panic-safe. 0x59 meets finish line 1 on Trestles if (d) is a port.

### Task 6 (A1): Read the trick input and state 1
**Lane:** A  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TRICK.md, tools/compare/checks/trick/, tools/compare/field_map.d/trick.json

- [ ] Account of FUN_004f1c30 (the matcher: input sequence → trick id; the table it reads), FUN_004f1b40 and FUN_004c8e40 (setting `trick_request`/`trick_pending` 0x1827, `trick_current` 0x1814, `trick_flag20` 0x15d8), state 1's arm (FLIP.md has its binary-only port: steering and settle) with its trick-table steps and clip logic, and every exit (including the trick-branch crash at landing, LANDING.md §4). What the trick table is (install data or exe constants) — install data stays out of tracked files. Checker headline: trick id and state-1 entry per recorded press, next state per state-1 step; plus a free-run of plan6_land_seb_trick_* from each trial start.

### Task 7 (A2): Port the trick input and state 1
**Lane:** A  **Kind:** port  **Needs:** A1 reviewed, S0  **Review:** no
**Owns:** crates/ksps-formats/src/engine/trick.rs (+ trick/tests.rs), air/flip.rs (state 1 arm only)
**Gate:** as Task 3 with `--family 0x1`

- [ ] Tests: `trick_in_air_enters_state_1` (Review Focus 2, free-run), `trick_runs_without_oracle`. Fill `trick_input`.

### Task 8 (B1): Read 0x57 and 0xf
**Lane:** B  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/LEFTOVER.md, tools/compare/checks/leftover/, tools/compare/field_map.d/leftover.json

- [ ] Account of 0x57 (FUN_004cf580 case 0x57: switch 0x4cfe81, byte 0x4d46c8[0x55]=54 → 0x4d0b8b; sets 0x461 := 1 at 0x4d0cb3 then launches FUN_004af8d0 at 0x4d0cba into 0x12 — AIR.md and CARRIED.md 1.2 have pieces) and 0xf (handler from K0). Entry, per-tick update, exits, fields, ORACLE-FED rules. Why 0x57 is at 90 % next-state today. Checker headline per state; free-run of the over-the-back launches from their starts.

### Task 9 (B2): Port 0x57 and 0xf
**Lane:** B  **Kind:** port  **Needs:** B1 reviewed  **Review:** no
**Owns:** the file K0/B1 place them in (ruled at dispatch) + its tests
**Gate:** as Task 3 with `--family 0x57,0xf`

- [ ] Tests: `over_the_back_launch_chains` (Review Focus 3), `leftover_runs_without_oracle`.

### Task 10 (L1): Live — carried items and coverage
**Lane:** L  **Kind:** live  **Needs:** K0  **Review:** yes  **Live:** owns the lease
**Owns:** captures/compare/plan7_*.snap/.log (untracked), tools/compare/LIVE_NOTES.md, tools/compare/live/

- [ ] First: a launch while sliding (steer_mode 1 or 2, by start write-back if needed) landed both nose-right and nose-wrong — the check for Task 3. Then: N/M pressed in the air with no controller active, in 0x25, 0xc, 0x12, 0xb; graded landings 1/0x10/0x12 and the 0x462 / zone-gate branches if reachable; whatever K0 flags for 0x57/0xf/state 1. Carried, best effort: the wave-restart gate's closed branch, the duck dive's clip-end exit, J-turn releases in the curl zones (0, 0xc, 7, 0x10, 8, 2, 0xf) and J held along +z in zones 0/0xc.

### Task 11 (J1): Join — chains, soak, play check
**Lane:** J  **Kind:** port  **Needs:** A2, B2, C2 landed  **Review:** no
**Owns:** tools/compare/checks/chains_plan7.py, tools/compare/PROBES.md (one section), captures/compare/soak-plan7.md (untracked)

- [ ] Chains over all recordings ≥ 99.5 %; soak unported < 0.3 % per beach, no NaN (Review Focus 5). Free-run every plan6_land_* and plan7_* trial from its start: touchdown outcome agreement reported. Controller after landing: `cargo test -p ksps-viewer`, launch the viewer for the owner's play-test (tricks, slide launches).

### Task 12 (E1): Errata
**Lane:** E  **Kind:** docs  **Needs:** A1, B1, C1 reviewed  **Review:** no
**Owns:** the errata items in the RE reports and plan 6's docs carry (settle_matches_account's input source; LANDING.md's spin-clock erratum against AIR.md/air_model), applied to the named docs (Sonnet)

- [ ] Apply each erratum with its proving address; one commit.

## Added at the owner's play-test (2026-12-08): face and lip tricks

The owner found face tricks missing (double-tap Square near the lip for a snap). Public PS2 control list (almarsguides.com): Square twice near the lip = rebound/snap; Circle twice = tail chuck; Triangle twice = revert cutback; Triangle+Square = layback slide; Square+Triangle = gouge; single Square = carve/snap. TRICK.md §4 names the mode-2 arms that read the request `0x181c` (`0x4d1ccf`, `0x4d1d73`, `0x4d1ed3`, `0x4d44b3..0x4d4510`) and mode 2's 16 `FUN_004c8f00` calls as out of scope; these tasks take them in.

### Task 13 (A3): Read the face and lip tricks out of the binary
**Lane:** A  **Kind:** RE  **Needs:** A2 landed  **Review:** yes  **Live:** request only
**Owns:** tools/compare/FACETRICK.md, tools/compare/checks/facetrick/, tools/compare/field_map.d/facetrick.json

- [ ] Which mode-2 states consume a trick request, the states they enter (ids, clips, exits), the lip/zone condition, the double-tap rule (two presses within a window: matcher rows or a separate timer), the mode-2 writers of `0x1814/0x1827/0x15d8`. Checker against the recordings plus L2's; free run from each trial's start, recorded inputs only.

### Task 14 (L2): Live — face and lip tricks
**Lane:** L  **Kind:** live  **Needs:** -  **Review:** yes
**Owns:** tools/compare/LIVE_NOTES.md (one section), tools/compare/live/ (new drivers), captures/compare/plan7_face_*

- [ ] On Sebastian and Trestles, record each face/lip input from the list above, near the lip and away from it, several trials each: single and double taps of each face button, the two-button pairs, direction + button on the face. Note per trial the state sequence and request id.

### Task 15 (A4): Port the face and lip tricks
**Lane:** A  **Kind:** port  **Needs:** A3 reviewed  **Review:** no
**Owns:** per A3 (new family file or the mode-2 arms), with its tests
**Gate:** as Task 3 with the new states' family, baseline scoreboard-base-plan7b.md

- [ ] Tests: `face_trick_snap_near_lip` (double-tap near the lip enters the snap state on the recorded frame, free-run), `face_tricks_run_without_oracle`.

## Outcome and carried (2026-12-08)

Landed on `tricks`: 0x57/0xf (engine/leftover.rs), the air fixes (spin keys follow the key edge, 0x1880, flight-time order, `Session::with_table_row`), the trick matcher and state 1 (engine/trick.rs, table read from the install at run time), the face and lip tricks (engine/face.rs, cf440 in the mode-2 chain, maneuver-7 force), the 0x4a stand clip block and the viewer's clip hold (owner play-test), stepcheck/handover on the played row, errata in 8 docs.
Join: chains 55917/55960 = 99.92 %; soak 0.00 % unported on every beach, no NaN (tube never entered: see below); free runs 729/793 trials whole, all 112 plan6_land_* whole; state 1 100 % on the played row; face states 100 % next-state; final review Ready.

Carried to the next plan:
- Mode 7 (tube) with the column-40 duck-dive read (limits.rs reads an integer column with `float`, so the tube is never entered; fix only with the tube port).
- The stats-bonus meter 0x1570/0x1574 writer and the 0x5f unlock test FUN_00561e60 (trick.rs treats it as true); 13 free-run 0x57->0x12 launches one record early (meter, inference).
- 0x48 and the 0x47 request-0x15 rule; the 0xe take-off body jump; the FUN_004ab790 collision test; the rider node in recorder-written cells (0x57/0x59 INDOOR pos p95 0.6192).
- clip2 on state-1 crash exits; the clip calls of picks 0x2d/0x33/0x26/0x27 and turns 0x1c/0x3d; 3 plan7_face_tre_away trials 0x4a->0x24.
- jturn mode-5 gate's missing c8f00 writes; FUN_004c8f10 in three copies.
- Clean-room: master's history before 0c685b7..ac2a9a1 holds 5 verbatim TRICKDATA.DAT rows in a trickdata.rs test literal (now replaced); rewriting history is the owner's call.
