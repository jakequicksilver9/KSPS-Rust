# Trick List Complete Implementation Plan (plan 10, fifth lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every row of the recorded surfer's trick list can be asked for, played and scored in free surf as the game does, with the three-key specials always available in play.

**Architecture:** Lanes by code area, each an RE account (or an extension of one) then a port, as in plan 9. T trick input leftovers and H hold and tube rows are independent RE and start at once; L live feeds both; V is a small viewer switch; J joins. Accounts under `tools/compare/`, ports in `crates/ksps-formats/src/engine/`.

**Owner's play choices (2026-12-12):** no special meter in play, so the three-key specials are always available (the engine keeps the game's meter gate by default for the scoreboard; play turns it off, as with tube balance falls); no trick names or other HUD text on screen; one surfer only (the recorded one): other surfers' trick lists and the surfer choice are out of scope.

**Tech Stack:** Rust (`crates/ksps-formats`, `crates/ksps-viewer`, Bevy), Python 3 (`tools/compare`), REA MCP / the Ghidra export in `captures/re/`, the frame-oracle recordings, the live game under Wine in WSL.

**Spec:** `docs/superpowers/specs/2026-11-13-one-to-one-play-feel-design.md` (§6 finish lines). Built from: `docs/superpowers/notes/2026-12-10-gameplay-gaps.md` items 5, 8, 9, 12 and the HUD appendix; the 2026-12-12 trick scout (in the plan-10 ledger); `tools/compare/TRICK.md` §12, `FACETRICK.md` §8-10, `TUBE.md`, `SCORE.md`.

**Already done (do not redo):** the matcher `FUN_004f1c30`, state 1, the face arms and `0x2e`, the tube trick `0x4f`, the score object and the special meter `0x1570/0x1574` (plan 9 B2/B3), the unlock test as the port option `points::specials_unlocked` (on unless set), the F-lane clip calls (plan 9 F1-F2).

## Global Constraints

- Plans 2-9's constraints apply: clean-room (no recordings, install data, clip lengths or trick names in tracked paths or binaries); `// FITTED:` / `// ORACLE-FED:` labels; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Read `tools/compare/PRIMER.md` first, then only the headings the brief names.
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats` passes in every engine lane; `cargo test -p ksps-viewer` in the viewer lane. No engine lane builds `ksps-viewer`.
- Finish line 1 (spec §6): per state, next-state agreement ≥ 99 %, one-frame p95 error < 0.02 units in position and < 2 % in speed.
- No port may make another state's row worse than `captures/compare/scoreboard-base-plan10.md` (Task 1).
- Every per-event port gets a free-run Session test from each recorded trial's start; every ORACLE-FED read gets a play-time behaviour pinned by a session test.
- `py tools/clean_audit.py --check --only beach_name,format_name,asset_name,trademark,include,io_read` passes in every lane.
- Only `ksps-live` drives the game, under the lease; gameplay frames only, never demo/attract; never ride while paused; don't restart the game or start a career without need. L tasks need the owner to type the unlock cheat first.
- Only one `ksps-viewer-dev` at a time.
- The viewer keeps its play choices: tube balance falls off (`Session::set_balance_falls(false)`) and the special-meter gate off (`Session::set_meter_gate(false)`, Task 4).

## Review Focus

1. **A three-key special in play.** Expected: with the gate off (play) the special row matches at any meter level and `0x5f` (or the row's state) runs with its clip and points; with the gate on (default, scoreboard) it needs the full meter exactly as the game. Pinned in Task 4 (`special_row_gate_on_needs_full_meter`, `special_row_gate_off_always`, free-run from L1's special trials).
2. **The air-assist trick (type 6, after request `0x27`).** Expected (TRICK.md 12.1): it holds in its loop clip until the touchdown, which takes `FUN_004b0c10`; releasing the keys does nothing. Pinned in Task 4 (`held_trick_follows_recording`, expecting the trick to last to the touchdown).
3. **A second trick asked for while one is playing.** Expected: queued or dropped exactly as the game does, never two clips at once. Pinned in Task 4 (`second_request_in_state_1`).
4. **A trick in the barrel other than the recorded one.** Expected: hold and tube rows (flags `0x02`/`0x04`) and trick `0x4d` run as in the game, not as `0x4f`'s copy. Pinned in Task 6 (`tube_rows_from_recording`).

## Lanes

| lane | family | items | account | engine file |
| --- | --- | --- | --- | --- |
| T | trick input | held type 6 (`0x462`), three-key third consume (`trick.rs:664`), second request inside state 1, state-1 clip-length exit, `clip2` on state-1 crash exits, face row 5 (port or prove unreachable) | TRICK.md §12+, FACETRICK.md §10 | engine/trick.rs, engine/air/flip.rs, engine/face.rs |
| H | hold and tube rows | flags `0x02`/`0x04` rows, trick `0x4d` `FUN_005b4460`, `tube trick row (no trick table)` | TUBE.md (new section) | engine/tube.rs |
| L | live | tricks landed and failed per kind; specials with meter full; held tricks; tube tricks on two beaches | tools/compare/LIVE_NOTES.md | - |
| V | viewer | turn the meter gate off in play | - | crates/ksps-viewer/src/engine_mode.rs |

---

### Task 1 (S0): Seam — baseline
**Lane:** S  **Kind:** seam  **Needs:** -  **Review:** no
**Owns:** captures/compare/scoreboard-base-plan10.md (untracked), the plan-10 ledger `.superpowers/sdd/2026-12-12-tricks/progress.md`
- [x] Run `tools/compare/stepcheck_all.sh captures/compare/scoreboard-base-plan10.md`; confirm 31/32 states pass as plan 9 left them (record any change); start the ledger with the scout's table; commit the ledger only.

### Task 2 (L1): Live — tricks, specials, held
**Lane:** L  **Kind:** live  **Needs:** S0, owner types the cheat  **Review:** yes  **Live:** owner
**Owns:** captures/compare/plan10_*.snap, tools/compare/LIVE_NOTES.md (tricks section)
- [ ] With the score region in the snapshot: per kind (air type 0/9, face, held type 6, three-key special with the meter filled by riding, tube trick) at least 5 landed and 3 failed trials on Sebastian; tube tricks also on one left. Recorded surfer only. Note the keys pressed per trial. **Open (J1):** recorded on Sebastian, Wave House and Teahupoo except failed specials, a landed type 6, holds for `0x45`/`0x47`/`0x48`/`0x4a`/`0x4b`/`0x4c`, and 3 starts for `0x50`/`0x48` (see Outcome).

### Task 3 (T1): Account — trick input leftovers
**Lane:** T  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TRICK.md (§12 onward), FACETRICK.md §10, tools/compare/checks/trick/
- [x] Read the type-6 held path (`0x462` and its loop clip), the three-key third consume, a second request while in state 1, the state-1 exit on clip length, `clip2` on state-1 crash exits, and whether face row 5 can be requested; extend `trick_model.py`/`check_trick.py` to the existing recordings, then L1's.

### Task 4 (T2): Port — trick input leftovers
**Lane:** T  **Kind:** port  **Needs:** T1, S0 (L1 for its tests)  **Review:** yes
**Owns:** engine/trick.rs, engine/air/flip.rs, engine/face.rs (rows named in T1 only)
- [x] Port T1. Add `Session::set_meter_gate(on: bool)` (default true; a thread-local like `tube::hold_balance_falls`) that makes the flag-`0x80` rows skip the full-meter test when off. Tests: `special_row_gate_on_needs_full_meter`, `special_row_gate_off_always`, `held_trick_follows_recording`, `second_request_in_state_1`, `state1_ends_on_clip_length`, each a free-run from L1 trial starts; remove the matching `unported:` notes; scoreboard no worse than base.

### Task 5 (H1): Account — hold and tube rows
**Lane:** H  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TUBE.md (new section), tools/compare/checks/tube/
- [x] Read how rows with flags `0x02`/`0x04` are chosen and run in mode 7, `FUN_005b4460` (trick `0x4d`), and the tube trick row lookup; checker against the `0x4f` rows and L1's tube tricks.

### Task 6 (H2): Port — hold and tube rows
**Lane:** H  **Kind:** port  **Needs:** H1, S0 (L1 for its tests)  **Review:** yes
**Owns:** engine/tube.rs
- [x] Port H1. Test `tube_rows_from_recording` (free-run from each L1 tube-trick start); `0x4c/0x4e/0x4f` stay at 100 %; remove `unported:FUN_005b4460 (trick 0x4d)` and `tube trick row (no trick table)`.

### Task 7 (V1): Viewer — specials always available
**Lane:** V  **Kind:** viewer  **Needs:** T2  **Review:** no
**Owns:** crates/ksps-viewer/src/engine_mode.rs
- [x] Call `s.set_meter_gate(false)` next to `set_balance_falls(false)` with the owner's-call comment; `cargo test -p ksps-viewer`; a live check that a three-key special lands from a fresh ride.

### Task 8 (J1): Join
**Lane:** J  **Kind:** join  **Needs:** all  **Review:** branch
**Owns:** captures/compare/scoreboard-plan10.md, tools/compare/PRIMER.md (pointers), this plan's Outcome
- [x] Full scoreboard and `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats`; confirm no `unported:` note names a row of the recorded surfer's list (other surfers' lists stay out of scope); record the outcome here.

## Outcome (J1, 2026-12-12, from master 4431578)

### What landed

| task | commit(s) | what |
| --- | --- | --- |
| S0 | (ledger, untracked baseline) | `scoreboard-base-plan10.md`: 32 of 32 judged rows pass, 0 regressions against base-plan9 |
| T1 | 2675e45, e3ecb2d, add24a9 | TRICK.md 12-15, FACETRICK.md 10: type 6 lasts to the touchdown (Review Focus 2 corrected, 65cd5d1), the third consume, the meter gate, the second request in state 1, the clip-end exit, clip2 at a state-1 crash, face row 5 never requested |
| H1 | 810f2e5, 0f33349 | TUBE.md 13 and `check_tuberows.py`: hold rows never match, tube rows through the matcher, the clip offset X, `FUN_005b4460` effects only |
| T2 | 4bf4d6f | `Session::set_meter_gate` (default on; off skips only the full-meter test), the third consume's rule, `trick_enqueue` pub(super) |
| H2 | d81a053 | tube rows: X, the row's own clip2, N/M queued outside zone 9, `0x4d` effects only |
| V1 | 405dbc3 | the viewer turns the meter gate off (owner's call); viewer tests pass, no shader errors |
| L1 | 9f5377f, 518d4f0, 773ea4e, 51d4e0c, 44da3ab | LIVE_NOTES "Plan 10 L1": Sebastian `plan10_seb_a/c/d/e/f`; Wave House `ind_a`..`ind_f`; Teahupoo `tea_a/b` |
| T3 | abf98f1 | `engine/trick/tests/l1.rs`: free runs from the L1 trials (specials with the gate on and off, type 6 to the `0x54` touchdown, the `0x27`-in-`0x12` crash, the second request, the `0x31`/`0x19` clip-end exits, face rows 3/4/6/7/8); the air prologue tests `0x45d != 0` |
| H3 | 4431578 | `engine/tube/tests.rs` `tube_rows_from_l1_recordings`: 53 L1 trials free-run from the trigger, seven `0x4e` request drops reproduced; `tube_request` calls `trick_enqueue` |
| J1 | this commit | scoreboard and full tests; stale "no recording" text pointed to the L1 tests (face.rs `arm_5f`, TRICK.md 12.1/12.4/12.5); PRIMER pointers |

### Gate results

- Scoreboard `captures/compare/scoreboard-plan10.md`: 34 rows, 32 pass, `0x30` (23 frames) and `0x58` (15) too few to judge, as at base. `scorediff.py scoreboard-base-plan10.md scoreboard-plan10.md`: `OK: 34 rows compared (34 outside the family), 0 regressions`.
- `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats`: pass, 345 passed, 0 failed, 9 ignored (lib 307 + 9 ignored in 1400 s; 3, 35 and 0 in the other targets), no SKIP. `clean_audit --check` (Global Constraints) already fails at 4431578 in the engine test groups (beach_name +1, format_name +5, trademark +1, io_read +2 over the baseline); J1 adds none. Plan 11 should fix or refresh the baseline.
- `unported:` notes: the scoreboard footer lists one, `unported:FUN_004d9790 markers (no wave2)` (15954 frames), which names no trick row. The L1 tests fail on any `oracle:` note or any `unported:` note that names a trick or `0x5f` (`assert_no_oracle`), and they pass. The other trick-row notes in the code (`trick table (not in the install)`, `trick list of surfer (out of the table)`, `queued trick row outside the table`, `0x5f trick row outside the table`, `tube trick row (no trick table)`) fire only without the install's table or for a row outside it, and fire on no recording. No row of the recorded surfer's list is unported.
- S0 follow-up, skipped pairs 22437 -> 25479 (+3042): every one comes from plan 9 F2 (0b15a48), which added `score::placed_node`, the `0x57`/`0x59` placed-trial mask. It skips a pair from `0x57` or `0x59` when record N+1's rider node is off the board node's up axis, a recording artefact: the placement writes the rider's regions but not the skeleton. Per file against base-plan9: `coverage_trestles_1` +2346 skipped (the `0x59` row drops from 12795 to 10449 frames) and `coverage_wavehouse_1` +696 (`0x57` drops from 6520 to 5824). No other file or row changed. This is expected: all 3042 lie in the recorder's placed trials, none in a live recording.

### Owner's play choices (2026-12-12)

- No special meter in play: the three-key specials are always available (`set_meter_gate(false)` in the viewer). The engine keeps the game's gate by default, for the scoreboard.
- No trick names or other HUD text on screen.
- One surfer, the recorded one. Other surfers' trick lists and the surfer choice are out of scope.

### Still open

- Not recorded: failed specials; a landed type 6 (every type-6 run ends in the touchdown crash); holds for `0x45`/`0x47`/`0x48`/`0x4a`/`0x4b`/`0x4c`; fewer than 3 starts for `0x50` and `0x48`.
- The tube entry balance: its sign and magnitude (`ind_e` record 922, `ind_f` record 549; the `0x47` entry arm). The `tube_balance_sign` read is still ORACLE-FED (29 reads on the scoreboard).
- The tube crash record: the L1 tube free run (`tube_rows_from_l1_recordings`) crashes on the recorded record in 26 of 47 crash runs. The test asserts 26 as a floor and that every mismatch has the other first-kick balance sign at the entry; the crash record itself is not matched.
- The `seb_d` touchdown slack (`SEB_D_TOUCHDOWN` in `l1.rs`): seb_d's starts equal seb_c's except in `wave2`, and the game's first step already differs, so the engine's run from seb_d is seb_c's game and lands up to 4 records off.
- The `place()` stale-pointer crash rule (LIVE_NOTES): ksps.exe faulted at `0x4f3a68` in the beach unload after RETURN TO BOAT following placed trials (inferred stale pointers from `place()`). Live drivers avoid it by restarting; the rule is not traced.
- V1's live check that a three-key special lands from a fresh ride is not in the ledger (the viewer was checked by tests and a screenshot).
