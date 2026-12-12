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
- [ ] Run `tools/compare/stepcheck_all.sh captures/compare/scoreboard-base-plan10.md`; confirm 31/32 states pass as plan 9 left them (record any change); start the ledger with the scout's table; commit the ledger only.

### Task 2 (L1): Live — tricks, specials, held
**Lane:** L  **Kind:** live  **Needs:** S0, owner types the cheat  **Review:** yes  **Live:** owner
**Owns:** captures/compare/plan10_*.snap, tools/compare/LIVE_NOTES.md (tricks section)
- [ ] With the score region in the snapshot: per kind (air type 0/9, face, held type 6, three-key special with the meter filled by riding, tube trick) at least 5 landed and 3 failed trials on Sebastian; tube tricks also on one left. Recorded surfer only. Note the keys pressed per trial.

### Task 3 (T1): Account — trick input leftovers
**Lane:** T  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TRICK.md (§12 onward), FACETRICK.md §10, tools/compare/checks/trick/
- [ ] Read the type-6 held path (`0x462` and its loop clip), the three-key third consume, a second request while in state 1, the state-1 exit on clip length, `clip2` on state-1 crash exits, and whether face row 5 can be requested; extend `trick_model.py`/`check_trick.py` to the existing recordings, then L1's.

### Task 4 (T2): Port — trick input leftovers
**Lane:** T  **Kind:** port  **Needs:** T1, S0 (L1 for its tests)  **Review:** yes
**Owns:** engine/trick.rs, engine/air/flip.rs, engine/face.rs (rows named in T1 only)
- [ ] Port T1. Add `Session::set_meter_gate(on: bool)` (default true; a thread-local like `tube::hold_balance_falls`) that makes the flag-`0x80` rows skip the full-meter test when off. Tests: `special_row_gate_on_needs_full_meter`, `special_row_gate_off_always`, `held_trick_follows_recording`, `second_request_in_state_1`, `state1_ends_on_clip_length`, each a free-run from L1 trial starts; remove the matching `unported:` notes; scoreboard no worse than base.

### Task 5 (H1): Account — hold and tube rows
**Lane:** H  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/TUBE.md (new section), tools/compare/checks/tube/
- [ ] Read how rows with flags `0x02`/`0x04` are chosen and run in mode 7, `FUN_005b4460` (trick `0x4d`), and the tube trick row lookup; checker against the `0x4f` rows and L1's tube tricks.

### Task 6 (H2): Port — hold and tube rows
**Lane:** H  **Kind:** port  **Needs:** H1, S0 (L1 for its tests)  **Review:** yes
**Owns:** engine/tube.rs
- [ ] Port H1. Test `tube_rows_from_recording` (free-run from each L1 tube-trick start); `0x4c/0x4e/0x4f` stay at 100 %; remove `unported:FUN_005b4460 (trick 0x4d)` and `tube trick row (no trick table)`.

### Task 7 (V1): Viewer — specials always available
**Lane:** V  **Kind:** viewer  **Needs:** T2  **Review:** no
**Owns:** crates/ksps-viewer/src/engine_mode.rs
- [ ] Call `s.set_meter_gate(false)` next to `set_balance_falls(false)` with the owner's-call comment; `cargo test -p ksps-viewer`; a live check that a three-key special lands from a fresh ride.

### Task 8 (J1): Join
**Lane:** J  **Kind:** join  **Needs:** all  **Review:** branch
**Owns:** captures/compare/scoreboard-plan10.md, tools/compare/PRIMER.md (pointers), this plan's Outcome
- [ ] Full scoreboard and `KSPS_REQUIRE_DATA=1 cargo test -p ksps-formats`; confirm no `unported:` note names a row of the recorded surfer's list (other surfers' lists stay out of scope); record the outcome here.
