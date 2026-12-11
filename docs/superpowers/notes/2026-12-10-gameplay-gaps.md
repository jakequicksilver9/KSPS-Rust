# What is left for 1:1 gameplay (survey, 2026-12-10)

Read-only survey at `c1cdb74` (branch `lane/gameplay-gaps`). No code was changed.

## Summary

The rider step is close on the three recorded beaches: 25 of 32 judged states pass one-step scoring over 364545 pairs, and the 7 that fail are the tube (3), the wipe-out, the duck dive and two rider-node rows.
What a player would still notice, in order: there is no tube, no score or
special meter, the wipe-out body is partly stood in, nothing collides with level
objects, and only one surfer on three beaches has ever been checked. Everything
outside free surf (competition, challenges, career, two players) has not been
started.

Sources: the step scoreboard re-run for this survey (`tools/compare/stepcheck_all.sh`
at `c1cdb74`, output `.superpowers/lane/gameplay-gaps-all.md`, not committed),
the plan-7 soak (`captures/compare/soak-plan7.md` in the main checkout), the
"Outcome and carried" sections of plans 5 to 7, the "Not settled" sections of the
accounts in `tools/compare/`, and the `unported:` / `oracle:` / `FITTED` markers
in `crates/ksps-formats/src/engine`.

Effort: S is one lane-day or less, M is an RE account plus a port, L is several
accounts or a new subsystem. "Needs" says what the work is made of: RE (reading
the binary), live (a new recording from the real game), port (the account exists).

## Scoreboard today

364545 pairs scored, 22437 skipped, 25 of 32 judged states pass (unchanged from
`scoreboard-base-plan7b.md` except that the face-trick states are now in the
ported list). Failing rows, by beach:

| state | all files | INDOOR | SEBASTIAN | TRESTLES | what fails |
| --- | --- | --- | --- | --- | --- |
| `0x54` wipe-out | fail (43279 frames) | pass | fail, pos p95 219.26 | pass | position |
| `0x59` | fail (12795) | pass | pass | fail, pos p95 0.6192 | position |
| `0x57` | fail (6520) | fail, pos p95 0.6192 | pass | pass | position |
| `0x47` duck dive | fail (4918) | fail, speed 0.032 | fail, speed 0.132 | fail, speed 0.059 | speed p95 |
| `0x4c` tube | fail (1790) | fail, next-state 96.3 % | not recorded | not recorded | everything |
| `0x4e` tube | fail (1282) | fail, 93.3 % | fail, 97.9 % | fail, 98.3 % | everything |
| `0x4f` tube trick | fail (918) | fail, 98.9 % | not recorded | not recorded | everything |

`0x30` (23 frames) and `0x58` (15) are too few to judge. The scoreboard groups by
beach, not by file; which Sebastian file carries the `0x54` row was not separated
here (see item 3).

ORACLE-FED reads still counted: `clip_finished` 116755 (files without `timers`),
`anim_offset` 30361, `pelvis_query` 28107, `pelvis_bone` 6636, `clip_blend_done`
4142, `flight_query` 2825, `duck_ratio` 1241, and the query outputs on the
262273 pairs whose record has no `wave2`.

Unported paths the scored frames hit (scoreboard footer):

| note | frames |
| --- | --- |
| `unported:FUN_004ab790` | 39522 |
| `unported:pelvis query row window` | 3963 |
| `unported:0x47 momentum without wave2` | 3699 |
| `unported:0xe collision test FUN_004ab790` | 1253 |
| `unported:wipe phase 1 (FUN_004c8f40)` | 364 |
| `unported:trick unlock test FUN_00561e60 (taken as true)` | 340 |
| `lip:zone-0 move` | 32 |
| `unported:wipe phase-1 capture` | 12 |
| `check:no water entry, as recorded` | 9 |
| `orientation:fallback` | 8 |

Recordings that score nothing: `fm_demo`, `fm_demo2` (MUNDAKA2) and `fm_demo3`
(BELLS) are demo playback, 16014 pairs skipped by rule; `plan5_e30_sebastian_1`
and `plan5_late_sebastian_1..7` hold no scorable pair. So Bells and Mundaka have
no step evidence at all.

In play (plan-7 soak, 18 runs of 10 minutes on Sebastian, Trestles, Wave House):
0.00 % ticks in an unported state and no NaN, but each run logs stand-ins. One
Wave House run (`INDOOR_random_1`): 1592 `FUN_004ab790`, 775 `0x47 ratio (held)`,
489 `pelvis query row window`, 238 `wipe phase 1`, 188 `pelvis bone (no pose)`.
The soak never enters the tube, because the engine cannot.

## Gaps, most player-visible first

### 1. The tube (mode 7) does not exist in play — RE + live + port, L

- `engine/limits.rs:790-800`: tube entry reads BEACHDATA column 40 with `float`
  where the column is an integer, so the entry is never taken; even when it is,
  the step notes `unported:tube (mode 7)` and stops.
- Scoreboard: `0x4c` (1790 frames, next-state 96.3 %), `0x4e` (1282, 97.3 %),
  `0x4f` (918, 98.9 %) are the only rows that fail on next state. They are not in
  the ported list; they are scored as the identity. `0x4c` and `0x4f` are recorded at Wave House only; `0x4e` on all three beaches.
- Not read: the mode-7 handler `FUN_004da5f0`, the tube balance `FUN_004db640`
  (`P+0x197c`, crash codes `0x11`/`0x12`), the tube trick `FUN_004da580`
  (`trick.rs:687`), the `0x11` tube entry from the air (`air/flight.rs:415`),
  mode-7 turn and momentum (`ride.rs`, `unported:mode-7 turn`, `mode-7 momentum`),
  `0x48/0x4e momentum` (`ride.rs:1558`). LIMITS.md 2.6 holds only what was read in
  passing; LIMITS.md section 7 says "out of scope".
- Carried from plan 7 as its first item.
- Live: tube runs on a barrel beach (Teahupoo, Pipeline) with the `timers` region; whether the existing tube rows carry `timers` was not checked here.

### 2. Score, trick credit and the special meter — RE + live + port, L

- The score object's calls are skipped everywhere they occur: `FUN_004f3fc0`,
  `FUN_004f4300`, `FUN_004f4570`, `FUN_004f4790`, `FUN_004f4990`
  (`engine/face.rs:232,452`, `air/flip.rs:144,387,492,526`, `air/landing.rs:227,379`,
  `air/flight.rs:535`). The landing grade's only use is an unread event,
  `FUN_0059b810` (LANDING.md section 12).
- The meter gates controls, so it is in scope by the feel spec's own rule: the
  stats-bonus meter `0x1570/0x1574` has no writer ported, and the unlock test
  `FUN_00561e60` is taken as true (`trick.rs:544`, 340 scored frames). State `0x5f` and the flag-`0x80`
  rows depend on it; `0x5f` has never been recorded (FACETRICK.md section 10).
  13 free-run `0x57 -> 0x12` launches come one record early, attributed to the
  meter by inference (plan 7 carried).
- The viewer's points come from `crates/ksps-formats/src/scoring.rs`, whose
  header says the matching policy is "a reimplementation's choice, not a reading".
- Live: the score object (`P+0x1008`) is not in the snapshot; a region must be added.

### 3. The wipe-out is partly stood in — port (account exists), M

- `unported:wipe phase 1 (FUN_004c8f40)` 364 scored frames, `wipe phase-1 capture`
  12, `pelvis query row window` 3963, `pelvis bone (no pose; the rider node stands
  in)` in play, `flight bounce (normal not recorded)` (`limits.rs:988,1071,1252,1529,1571,1646`).
- `0x54` fails on position: pos p95 125.9 over all files, 219.3 on Sebastian
  (pass on Trestles and Wave House). Plan 3 attributed it to
  `coverage_sebastian_2` (an all-`0x54` file, "likely written/frozen") and never
  checked; it needs one look before it is waved through.
- WIPEBODY.md found `anim_offset` 0.61 too high in the wipe phases; the fix is in
  flight in lane `wipe-fix`. Phase 4's 149 frames rest on a clip length alone;
  the J skip in phases 4/5 is not modelled (LIMITS.md section 7).
- The respawn momentum is off by 2.9e-2 from an input outside the player and
  body regions (TAKEOFF.md section 9).

### 4. Nothing collides with level objects — RE + live + port, M to L

- `FUN_004ab790` is never run: 39522 scored frames skip it, plus 1253 in `0xe`
  (`takeoff.rs:1310`); it reads the scene's objects (`*0x6e8d60`), which no model
  loads (LEFTOVER.md section 13). One recorded crash (`plan7_slide_seb_0xf`, code
  `0xc`) is explained only by it.
- `FUN_004b50e0` (surface correction and collision) and `FUN_004ae810` are also
  unread. On the three recorded beaches this rarely fires; beaches with piers,
  rocks or boats will differ.

### 5. One surfer, regular stance — RE (small) + live + port, M

- `engine/session.rs:232-252`: surfer 3 hard-wired; stance byte and the four
  stats words (`0x19f4..0x1a00`: launch, speed, air turn and spin) are FITTED to
  the recorded values. Their writer `FUN_004cb740` (surfer stats and a board
  row) is not read. `fm_demo` shows surfer 6 has different values.
- Goofy stance, the mirrored clips (`alt`, `0x190c`, always 0 in the
  recordings), per-surfer trick lists and boards: no recording (SESSION_START.md
  section 7, FTURN.md section 9, WIPEBODY.md section 7).

### 6. 22 of 25 beaches have no evidence — live + small RE, M

- Scored beaches: SEBASTIAN, TRESTLES, INDOOR. Session tests also load PIPELINE.
- Unknown on the rest: left-breaking waves (the sign of `M+0xaa0` with the break
  flag clear, SESSION_START.md section 7), Surge and Tongue wave modes in a
  ride (recordings are Rush), the zone-9 clips that need BEACHDATA column 40
  (`takeoff.rs:1101`; 5 notes per soak run), `not ported: keyframe cursor past slot 8`
  (`timeline.rs:1087`), the wave-restart gate's closed branch, per-beach gravity.
- The cheat now unlocks every beach (graphics ledger, 2026-12-09 12:26), so the
  recordings can be made.

### 7. The duck dive under white water — RE + port, M

- `0x47` fails on speed (p95 0.077 all files, 0.13 Sebastian); 3699 frames
  `unported:0x47 momentum without wave2`.
- The ratio comes from a break-segment table (`0x90cd2c`) the wave's breaking
  code builds; it is not ported. Play holds the last ratio, 0.8 before the first
  (`limits.rs:1156-1158`, FITTED); 722 to 775 notes per 10-minute soak run.
  LIMITS.md section 7: 298 of 468 pairs need a ratio below 0.8.
- Also open: the duck dive's clip-end exit (never recorded; the port lands it
  under water and crashes `0xc`), `0x48` and the `0x47` request-`0x15` rule.

### 8. Trick input leftovers — RE (small) + live, S to M

- Held (type 6) tricks, hold rows and tube rows (flags `0x02`, `0x04`), the
  three-key rows' third consume (`trick.rs:658`), a second request inside
  state 1, `clip2` on state-1 crash exits: binary only or not traced (TRICK.md
  section 12, plan 7 carried).

### 9. Animation calls missing in play — port, S

- Picks `0x2d/0x33/0x26/0x27`, `0x30/0x31` and turns `0x1c/0x3d` omit their clip
  calls (plan 5 and plan 7 carried), so those poses never start in play.
- `unported:clip -1 played` (face, fturn, limits, flip), the clip length source
  for 53 `.ANMX` files whose two lengths differ (TAKEOFF.md section 9).

### 10. Small state leftovers — mostly port, S each

- `0xe`: take-off body jump, range list `0x90cd38` taken as empty, `.bss 0x6e9768`
  taken as 0. States `0x3` (read, never recorded) and `0x56` (never entered
  naturally). `0x11` zone-7 keel and orientation skip. `0x58` launch with `0x461`
  set, launch from `0x58` (`air/flip.rs:176`, `air/flight.rs:586`).
- jturn: the mode-5 gate's missing `c8f00` writes; `FUN_004c8f10` exists in three
  copies. 3 `plan7_face_tre_away` trials go `0x4a -> 0x24`.
- `0x57` (INDOOR) and `0x59` (TRESTLES) fail on pos p95 0.6192: the rider node in
  recorder-written cells, a recording artefact by plan 7's reading. Confirm, then
  mask in the scorer.
- `lip:zone-0 move` 32 frames, `orientation:fallback` 8, `no water entry` 9.

### 11. Frame time and analogue input — live + port, S to M

- `Session::tick` runs a fixed 1/60; the game steps the rider by wall-clock `h`
  clamped at 0.1 s (PRIMER.md). Slow frames play differently.
- The joystick half of `FUN_004a1530` is unread and there is no joystick under
  Wine (REAL_TAP.md); the spec's finish line 4 (controller) has not been started.

### 12. Branches read but never recorded — live only, M in total

J-turn releases in the curl zones (0, 0xc, 7, 0x10, 8, 2, 0xf); J held along +z in
zones 0/0xc; landing grades 1/0x10/0x12 and the `0x462` and zone-gate landing
branches; all of `0x2b`; the F-turn's J exit and spin crashes `0x13/0x14`;
`0x25 -> 0xc` with `timers`; the session clock's +5 s, +10 s and freeze
(`0x71c07c..0x71c088` are not in the snapshot). Each is ported from the binary
and unchecked.

### 13. Finish lines 2 and 3 are not closed — measurement, S

Free run: 729 of 793 trials whole at plan 7. The owner's side-by-side hands-on
check (finish line 3) has only been done informally. Heap-garbage words at
session start are FITTED (`session.rs:295`), so the first read of `0x15b8`,
`0x15d4`, `0x1810` may differ from the real game.

### 14. Everything that is not free surf — RE + live + port, L or more

Not started: competition and heats, the session clock's rules as a mode,
challenges and icon goals (`Game/Data/CHALLENG/*.ST2`, `ICON.ST2`), career
progression and unlocks, the two-player modes (state 7's session gate is unread,
TAKEOFF.md section 9). This is the largest block of work and has no account.

## Suggested plan 9 outline

Goal: free surf on the recorded beaches with nothing stood in. Lanes follow the
ksps-lanes shape (RE account, review, port, join); one live lane.

| lane | tasks | depends on |
| --- | --- | --- |
| L (live) | L1 tube runs with `timers` on Wave House, Sebastian and one barrel beach. L2 add the score object and `0x1570/0x1574` to the snapshot, record tricks landed and failed. L3 a second surfer and a goofy surfer, free surf with wipe-outs. L4 the never-recorded branches of item 12. L5 one ride on a left and on a Surge/Tongue beach | lease |
| A (tube) | A1 TUBE.md: `FUN_004da5f0`, `FUN_004db640`, `FUN_004da580`, `FUN_004da400`, the `0x11` entry. A2 port `engine/tube.rs`, fix the column-40 read with it | L1 for scoring |
| B (score) | B1 SCORE.md: the score object's five calls, the meter's writer, `FUN_00561e60`, `FUN_0059b810`. B2 port; retire `scoring.rs`'s invented policy | L2 |
| C (wipe-out) | C1 port phase 1 (`FUN_004c8f40`), the capture, the pelvis row window, the bounce; explain Sebastian's `0x54` row | lane `wipe-fix` landed |
| D (collision) | D1 OBJECTS.md: `FUN_004ab790`, the scene object list, `FUN_004b50e0`. D2 port | - |
| E (duck) | E1 the break-segment table builder (`0x90cd2c`), `0x48`, request `0x15`. E2 port | - |
| F (small port) | F1 the clip calls of item 9. F2 item 10's leftovers. F3 surfer stats writer `FUN_004cb740` and the stance byte | L3 for F3 |
| J (join) | chains, soak with tube entries counted, new baseline `scoreboard-base-plan9.md`, free runs | all |

Lanes A, B, D and E are independent RE and can run at once. Plan 10 would then
take item 6 (all beaches) and plan 11 item 14 (modes).

## Appendix: non-gameplay gaps a 1:1 game still needs

- Audio: the viewer plays a riding loop, a tube loop and five splashes by its own rule (`crates/ksps-viewer/src/main.rs:1216-1224`: "which sound the engine plays when is not recovered"); `SOUNDDATA.DAT`'s 105 groups, music and voices are not read.
- HUD: score, trick names, special meter, timer, hint messages (hint ids 5 and 9 unread).
- Front end and menus: title, surfer and board select, beach map, options, pause menu (`FRONTEND.ST2`, `interface`).
- Saves: career file, unlocks, settings, high scores.
- Replays and attract mode as the game plays them; photo mode and videos.
- Controller support and key rebinding.
- Remaining graphics (the current plan): spray, particles, scenery, per-beach looks.
- Packaging: one executable that boots to the menu; the native-Windows invisible-wave fault is the real game's and not ours to fix.
