# Live notes: the runbook of the agent that drives the real game

Short, practical, kept current by the live agent. Evidence lives in REAL_TAP.md,
PROBES.md, TAKEOFF.md, LIMITS.md; this file is what to type and what bites.

## Lease

- `python3 tools/compare/lease.py acquire --owner NAME --task T --minutes N [--writes]`
  (in WSL, from the repo). Every attaching command then needs
  `KSPS_LEASE_OWNER=NAME` inside the same `bash -c`.
- `renew` takes **only** `--owner` (no `--minutes`; with `--minutes` it exits 2
  with "unrecognized arguments", and a `&&` chain behind it never runs).
- `release --owner NAME` runs the recover path first.

## Where recordings go

- New recordings: `captures/compare/planN_*.snap` (+ `.log`, `.cells.json`), N = the plan.
  New recordings go to `captures/compare/`, never `captures/compare/snap/`: that
  folder is the gate's input set and is read-only. (The first
  plan-5 Sebastian files, `snap/plan5_{duck,spin,bog30,e30,late}_*`, went
  there before this rule; they were left in place. The `e30` and `late`
  files hold a header and no records: those runs never reached their target.)

## Switching beach

Restart, then drive the menus: `WINEPREFIX=/root/kspswine wineserver -k`,
`setsid bash tools/compare/launch_real.sh &`, wait ~20 s, then
`drive_real.py --to-freesurf --beach-keys "..."`. On this profile the map cursor
starts on Sebastian: `"Right"` -> INDOOR (Wave House), `"Right Right"` -> TRESTLES.
A restart also undoes every live write.

All beaches unlocked (cheat, 2026-12-08; in memory, and saved as career slot `J`):
22 beaches, and the map cursor starts where it was last left, so key counts are not
beaches. Use `--to-freesurf --beach NAME` (finds the highlight ring on screen; names
in `MAP_SPOTS`). From a running session it goes pause menu -> BEACH SELECT (checked
row by row, never RETURN TO BOAT) -> map -> loads directly, no board select, no
restart. Session rows checked: Sebastian 9, Bells 1, Trestles 11, Wave House 12.
A WSLg reset (e.g. /mnt/wslg rebuilt after an RDP reconnect, 2026-12-09 10:16) drops the
game's X window: ksps.exe keeps running (frame counter advances) but `drive_real.py probe`
lists nothing and no grab or key works; only a game restart brings it back.
The unlock does NOT survive a restart (2026-12-09: FREESURF map after restart shows only
Sebastian, Wave House, Trestles; gfx-ref/_unlock/map-after-restart.png). Re-type the cheat after every restart
(the owner did; map-after-cheat2.png: 22 beaches). Loading career slot J (CAREER > SAVE/LOAD >
LOAD > J > YES, "load done") was tried before the cheat was re-typed, but the map was not checked
in between, so whether J restores the unlock is not known.
Boat menu: the boat opens on the menu it was left on (CAREER after a fresh start, FREESURF after a
free-surf session); one blind Left from FREESURF lands on OPTIONS. `--to-freesurf` now reads the
panel (`boat_menu`: CAREER and FREESURF known from l0-unlock grabs, the other three read as
"neither"), presses Left until FREESURF shows (at most 6) and presses J only then. NOT YET RUN
LIVE: check on the next restart that it reports CAREER, then FREESURF after one Left, and from a
boat left on FREESURF that it presses no Left. It does not check that INFINITE TIME is the
highlighted FREESURF row.
Session beach row = stash name: BEACH_ROWS[row] matches Data/BEACHES/<8-char>.ST2 (e.g.
JEFFERSONBAY -> JEFFERSO, CORTESBANK -> CORTESBA). Map -> row (2026-12-09): Mundaka Cloudy
MUNDAKA2, G-Land Cloudy GLAND2, Bells Night BELLSNIGHT, Kirra Dusk KIRRA, Kirra KIRRA2,
Teahupoo B.C. TEANIGHT, Teahupoo Evening TEAEVE. The open SOUNDS/Streams/*_ambtrk.bik
(/proc/PID/fd) names only the base beach (MUNDAKA2 plays mundaka_ambtrk).
Pause highlight: it pulses, median text colour (195,162,0) up to at least (241,239,91) on saved
grabs; the old fixed band (g < 200) lost it in the bright half ("pause menu highlight lost", game
left paused; `--beach TEAHUPOO` stopped on RETRY). `pause_row` now goes by hue (blue far below
red and green, any brightness) and needs four other rows of white text, so a ride frame is not a
menu; `pause_to_beach_select` takes each reading from two agreeing grabs, re-reads before J, and
on a lost highlight sends Escape (menu closes, play resumes) before returning the error.
Offline: `python -m unittest test_drive_real` (10 pause grabs incl. two bright ones, 6 boat grabs,
recoloured pulse phases). NOT YET RUN LIVE: (1) hold the menu open and call `pause_row` ~40 times
over 5 s on each of rows 0-5; every grab should read the row (row 5, RETURN TO BOAT, has no saved
grab at all: Down x5 from CONTINUE, and never
press J); (2) if the pulse peak is whiter than (255,255,165) the row reads None for those frames
and `pause_row_steady` rides it out; a None streak over ~1.5 s means the hue test needs widening;
(3) one `--to-freesurf --beach NAME` from a running session.
Menu pitfalls: NEW CAREER then G clears the running career; SAVE needs a career
with a surfer chosen; J types a letter on the save-name screen (Return confirms).

## Shell pitfall

`wsl.exe -d Ubuntu -- bash -c '...'` from Git Bash: shell variables set inside
the string (`S=...; $S`, `for` loop variables) came through empty. Put
multi-step jobs in a script file and run `wsl.exe -d Ubuntu -- bash file.sh`.

## Driving

- The game runs at Sebastian on this profile unless switched; `tap_real.beach_name`
  reads the beach. Keys are X keysyms: `f`, `g`, `j`, `Left`, `Right`, `Up`, `Down`.
- `coverage_real.Rig` = attach + fixed step + h pin + query tap + key injector;
  `Rig.keys([...])` holds exactly that set. A key is seen one record later.
- Holding F continuously from state 4 does **not** stand the rider up: 4 -> 6
  (with an arrow) and he washes in to 0x54. Tap F (a few frames down, then up).
- State 4 (get-up clip) lasts ~141 frames at Sebastian; the respawn glide
  carries the rider from z -8.7 to -5.2 meanwhile and nothing steers it.
- Prone, Up paddles toward +z (the face); Down does not move him back
  (he drifts to z ~4.9 and sticks); turning 180 deg prone takes ~90 frames.

## Reaching rare states (plan 5, measured at Sebastian)

| state | how | dwell |
|---|---|---|
| 0x07 | prone (5/6), G held, Left until the board heading has z > 0.707, Up to paddle; needs body z > marker 0x2b z | ~166 records, ends back in 5 near the spawn |
| 0x2c (0x2b) | standing (4a/1c/3d/32), G + F + Right (Left) pressed in the same frame and held: class 0x15b8 = 5 -> 0x31 -> 0x2c. 0x31 never shows at a stop; in 8 of 18 entries the records go straight 0x4a -> 0x2c | 50+ records, ends by release or the 14.45 rad crash |
| 0x30 | bogged: Down + Left held (4a -> 47 -> 53); in 0x53 add F (F + stick while the backward timer is past 0.65 X) | exactly 1 record per entry, always followed by 0x32 (0x29 never seen) |
| 0x30 via 0xe | not visible: 0xe -> 0x30 -> 29 chains inside one frame | 0 |
| J during an F-turn or rail grab | 0x2a / 0x2c, then J | 0x3e (mode 5) on the J record in every trial |
| 0x56 (forced) | `lease`-backed write `P+0x2c := 0x56` 10 records into state 2 (after `gamectl.py --backup`) | 51 records, then 0x54 |
| 0x56 | not reached naturally: needs trunc(3 ratio) >= 5 at take-off **and** at the end of the stand-up clip; the ratio falls ~1.1 over the clip and is at most ~2.15 when state 4 ends | - |

The ratio (TAKEOFF.md 2.1) can be read live: `sp.z = f32[P+0xdfc]`,
`node.z = f32[*(*(P+0xe18)+0x4c)+0x38]`, marker z = `f32[0x952268 + 32 idx + 0x10]`;
it reproduced 0x168 on every take-off tried.

The restart-gate test needs `0x71c084 := 0` as well as `0x71c07c > 0x71c080`:
the byte `0x71c084` appears to be set in free surf.

State 7 and the clock `0x71c07c`: it read 4401 s before any write and rose
with the game; on a 0x07 entry it jumps by +5.0 and then holds for the
state's ~166 records. `0x71c080` read 0.0 throughout. Writing `0x71c07c` to
1.0 mid-state did not change the dwell (166 records either way).

## Drivers (`tools/compare/live/`, plan 6, committed)

Run from that folder in WSL with `KSPS_LEASE_OWNER` set; each refuses to overwrite.
`common.Live` = Rig + Recorder + idle/pause handling; field offsets in `common.OFF`.

| driver | does |
|---|---|
| `restart.sh "<keys>"` | wineserver -k, launch, `--to-freesurf` ("" SEB, "Right" IND, "Right Right" TRE) |
| `status.py N` | beach + N stops |
| `carve.py --tag T --arrow A` | turn vs carve (arrow, arrow+C) from one start S written back; `turn2` repeats `turn` (placement noise: identical over 90 frames) |
| `air.py` | feedback ride + J holds/releases, air trick keys, `--lip` hard turns in zones 5/0xb, `--jturn`, `--jup`, `--climb`; records `--modes` with 30 before/20 after; `--ecsv` logs 0x6ecee0 in 0x57/0x12 |
| `hunt58.py --src F.snap` | places riding stops 4-25 frames before 0x58 entries of THIS session's files, holds a random arrow (+C/Up/Down): ~40-70 % of trials enter 0x58 |
| `force.py --state S --mode M` | forced entry (live write of P+0x2c/0x34) |
| `duck.py [--close-at K]` | duck dive 0x07; optional 0x71c084 := 0 at the K-th record in 7 |
| `late.py` | natural 0x56 at Trestles: duck dive, then Up + F taps |
| `spin.py` | rail grab G+F+arrow |
| `clock.py --csv` | 0x71c07c/080/084/088 + state/mode per frame across duck dives and a wipe-out |
| `jplace.py` | J-turn / J-toward-+z from placed starts in chosen zones (found no starts) |
| `jsummary.py`, `dwell.py`, `bindings.py` | offline summaries; `bindings.py` reads the action map (read-only) |
| `land.py --part jumps/steer/trick/spin` | landings from one start S written back per trial (`--start F.snap` = record 0 of a file of this session; `--hunt12 N --hunt-from F` finds a 0x4a start whose J release goes to 0x12); `--force-sm V` writes steer_mode at the J-release stop; logs J releases and touchdowns (flags, grade, code) |

## Learned in plan 6

- Carve: C (Square) gives maneuver 0xf: lean_max 59 / turn_scale 7.5 (turn: 52 / 6),
  turn-rate cap 225 (180), |lean| -> 1.028 (0.907), thrust 8.5 both; yaw swept in
  90 frames +2.8..+51.1 % (seb_c 3.091 vs 4.672 rad). Placement
  (`coverage_real.place`) reproduces a 90-frame trial exactly (turn2 == turn in
  tre_b, tre_c, seb_c). Release keys and step ~4 frames before placing, or the
  previous trial's button carries into record 1: `plan6_carve_tre_a_turn2` shows
  it (C carried, maneuver 0xf in record 1, lean off by ~1e-4 to record ~30);
  tre_a predates that 4-step release.
- Which carve trials the committed `carve.py` recorded: tre_a, tre_b, tre_c, seb_a
  and seb_b came from earlier versions (tre_a: no 4-step release; all five: no
  start check, so seb_b's start S is prone, state 4 mode 4, not a valid start).
  Only seb_c came from the committed driver (4-step release, start only in
  0x4a/0x32 grounded at speed > 4).
- 0x58 is entered from mode 2 riding (0x1c/0x3d/0x32/0x4a) high on the face in zone
  0xb (or 5), turning, when P+0xd64 goes negative; 1 record of 0x58, then 0x59.
  Rare by riding (0 in 9000 frames at SEB, 1-2 per 20000 at TRE/IND); use `hunt58.py`.
- 0x25 lasted 24 records (0.4 s of h at h = 1/60) in all 131 recorded runs and left
  to 0xc (clip end), 1 (trick key in the air) or 0x54. That is a clip-time
  threshold, not a record count: with lane A1's demo runs (23 steps = 0.3836 s)
  the exit lies in (0.3833, 0.3836] s; a port tests the clip length with >=. State 1 comes from trick keys in the air (0x25/0x12/0xb).
- Writing the byte 0x71c084 := 0 in free surf restarts the session at once (77 frames
  with no stop, clock to ~0.6, rider at the spawn, byte back to 1), with or without
  0x71c080 moved past the clock: the closed restart gate and the duck dive's clip-end
  exit are not reachable this way.
- 0x56 occurs naturally at Trestles when the stand-up follows a duck dive (4/4).
- Zones 0, 2, 7, 8, 0xf, 0x10 are the curl at TRE x > 53; the feedback steer with
  x range 50..95 never reached them grounded in 15000 frames (no J releases there).
- Action map: actions 0xbc/0xbf map to controls 0x10/0x11 (Spin Left N / Spin Right M),
  device 1, on this install (`bindings.py`, read live; its output was not saved).
  Static source: FUN_00513730 registers them (PUSH 0xbc at 0x51386b, PUSH 0xbf at
  0x51389b, device 1). N/M have not been pressed live yet.
- The step loop must not hold the game while a background shell times out: use
  `timeout` < the tool limit for long runs.
- Landings (L2, `land.py`, Sebastian, `captures/compare/plan6_land_seb_*`): a plain J
  hop from a crest-parallel 0x4a goes 0x23 -> 0x25 -> 0xc and lands level (tilt gate,
  grade 0) whatever the stick does after. A 0x4a start whose J release goes to
  0x12 (found by `--hunt12`: an arrow held ~19 frames from S, then standing) flies
  0x12 -> 0xb with the type-4 auto-yaw; those reach the graded branch (grades 0, 2,
  0x11, crash codes 2, 6). `--force-sm 2` at the release stop sets 0x460 (0x45f
  read 0 on the release record) and runs FUN_004b11f0; an arrow held through the
  release only gives steer_mode 4/5 (no 0x460).
- Trick keys need button + direction (C+Up, G+Down); G alone does nothing. In
  0x25/0xc C+Up enters state 1 at once and every touchdown in state 1 crashes
  (code 0); in 0x12/0xb the keys do nothing while the auto-yaw (0x1878) runs
  [corrected (plan 7): the entry test has no 0x1878 term (TRICK.md 5); the
  keys did nothing there for another reason, see TRICK.md].
- N/M (Spin Left/Right) reach the input model (bits 0x10/0x20) and run the
  controller's button clock 0x1854 while it is active, but start no spin in
  0x25/0xc/0x12/0xb (0x184c count 0, 0x1858 type unchanged) [corrected
  (plan 7): holds only for keys that went down outside 0xb/0xc; the L1
  report measures starts in 0xc and 0xb (AIRFIX.md errata)].
- `bash -c '...'` variables come through empty from Git Bash; also set
  `MSYS_NO_PATHCONV=1` before `wsl.exe ... bash /mnt/c/...script.sh`, or Git Bash
  rewrites the path.

## Drivers added in plan 7 (L1)

| driver | does |
|---|---|
| `slide.py --out T [--entries K] [--waits] [--jf] [--holds] [--noj-only] [--noj-arrows A,B]` | hunts the F-release jump state 0xe (feedback ride + F taps; 0xe in 12-1100 frames on all three beaches), then trials from each 0xe stop written back: no J (0xe -> 0xf -> 0x4a / 0x57 -> 0x12), or wait d, J jf, release (the slide launch), arrow h; logs state paths, J release (A 0x1934, ref 0xdc8, 0x460), touchdowns with vectors. `plan7_slide_<T>` |
| `spinkeys.py --start F --target S --out T [--cancel-j N --cancel-key Left]` | N/M pressed fresh once the rider is in state S, airborne, 0x1878 clear; `--cancel-j` holds an arrow first to clear a type-4 auto-yaw (0xb arm). `plan7_spinkeys_<T>` |
| `hunt57.py --start F --want 0x57 --out T` | fixed key plans from S, unrecorded; replays the hits with recording |
| `peek.py p:0xOFF[:f] a:0xADDR` | read-only P-relative / absolute words (no stepping) |
| `land.py` | now `--prefix` (file name), `--force-460`, `--vec` (A, ref, heading at the release and touchdowns) |

## Learned in plan 7 (L1)

- The natural slide launch: riding, an F tap whose release passes the jump test -> 0xe
  (steer_mode 2, A = P+0x1934 := (+-1,0,0)); J in 0xe -> 0x23 (mode 5, sm stays 2); the J
  release -> 0x25 with 0x460 set, landing_ref 0xdc8 := A. (That 0x23's exit also sets
  0x45f and the launch clears it is *inference* from the decomp: 0x45f reads 0 on the
  stop before and the release record.) The touchdown runs FUN_004b11f0, which rebuilds the
  ref from the wave axis 0xe00 (Seb (-0.7361,0,-0.6769)); with d = normalise(h.x, 0, h.z) .
  ref (h = heading 0x378 at N), |d| > 0.5 landed clean in 25/25, |d| <= 0.5 crashed in
  19/19 (codes 1,2,3,5,6,7; plan7_slide_{seb,tre,ind}_1).
- With 0xe never reached, P+0x1934 reads 0 (M+0x9c0 == P, read live): the forced
  steer_mode := 2 at a 0x23 release stop copies a zero ref (it is rebuilt at touchdown).
- J held in 0xe past its 0xf exit gives 0x23 from 0xf with 0x460 clear (0xf sets sm 0).
- 0xe -> 0xf exits on its own (no keys; 67-137 frames in 0xe, start-dependent). The zone on
  the 0xf-entry record decides: zone 7 -> 0x57 on the next record (14/14), then 0x12 with
  0x461; zone 5 -> 0x4a ~31 records later. plan7_slide_ind_0xf: 12 entries (8 -> 0x4a, 4
  -> 0x57); plan7_slide_seb_0xf also has 0xf -> 0x54 (Up held) and 0xe -> 0x54 right after
  a placement.
- Spin keys (measured): in 0xb/0xc a spin starts (0x184c 1, 0x1858 0, air_spin +-0.083
  /frame) on the record N or M goes down in that state; a key held over from 0x25 starts
  nothing (6/6), and a fresh press in 0x25 or 0x12 starts nothing. That the arm reads an
  edge (FUN_004c8ca0) is *inference* from the decomp. The type-4 auto-yaw does **not** block
  it (corrected, LIVE_REQUEST C1): N/M pressed in 0xb with 0x1878 = 1, 0x1858 = 4 start a
  spin on the key-down record (0x184c 0 -> 1, 0x1858 4 -> 0, 4/4,
  `spinkeys.py --any-controller`, plan7_spinkeys_seb_bany, 495 records; the earlier
  "blocked" came from the driver waiting for 0x1878 to clear, so it never pressed).
  Action 0xcb is control 2 (stick x); an arrow held clears 0x1878/0x184c
  within one frame (`spinkeys.py --cancel-key Left`, plan7_spinkeys_seb_b3 12/12,
  plan7_spinkeys_seb_bl3 4/4); J held 3 frames does not (`--cancel-key j`,
  plan7_spinkeys_seb_bj3: 0x1878 stays 1 until the touchdown, 4/4; the earlier
  plan7_spinkeys_seb_b2 came from a driver variant with J hard-wired, since replaced).
- `spinkeys.py` before the flown-flag fix ended a trial at once when S is grounded
  (plan7_spinkeys_seb_bj/_bl, 180 records each, hold no flight: void). In the 0x57 -> 0x12
  flight (plan7_spinkeys_seb_bj2/_bl2) 0xb runs with 0x1858 = 5 and 0x1878 clear: a press
  starts a spin with no cancel.
- `land.py`'s gate now reads row1y at N (the test's rows); N+1's row1y is post-placement.
- Bindings (device 1): 0xbc -> control 0x10 (N), 0xbf -> 0x11 (M), 0xcb -> 2 (stick x),
  0xcc -> 3, 0xcd -> 0xa (J), 0xce/0xcf -> 0xe (F). `bindings.py` needs `PYTHONPATH=..`.
- Run scripts in WSL via a script file taking one quoted command (`eval "$@"`): `$VAR`
  and loop variables inside it still came through empty; write literal paths.

## Level objects (LIVE_REQUEST C1, FUN_004ab790's list)

`levelobj.py` (read-only): list head `*(0x6e8d60)+0x29c`, linked through `+4`. Sebastian,
free surf, session clock 826 s (plan7_levelobj_seb_2.log): mgr+0x2a0 (current break) 2,
mgr+0x2a8 0; 23 entries.
- 11 entries with obj 0: +0xc 2 (x3, +0x16 1), 1 (x4), 0 (x4) (+0x16 0); +0x15 0, +0x18 0.
- 11 entries: +0xc -1, +0x15 0, +0x16 1, +0x18 1, vtable 0x62e6c8, obj+0x70 0x20010103 ->
  vtbl+0xa8 answer 0.
- 1 entry: +0xc -1, +0x15 0, +0x16 1, +0x18 0, vtable 0x62e6c8, obj+0x70 0x14300 -> answer 1.
- vtbl+0xa8 = 0x41b020: `8b 41 70 c1 e8 09 24 01 c3` = `mov eax,[ecx+0x70]; shr eax,9;
  and al,1; ret`: the answer is bit 9 of obj+0x70.
So no entry passes +0x16 && +0x18 && answer at Sebastian: the collision test tests nothing.

## Face and lip tricks (plan 7, task 14, L2)

Drivers: `face.py --out T [--kinds lip,away] [--inputs ...] [--away-fail] [--marker-z Z]`
hunts riding starts (feedback steer, not recorded; "lip" = zone 5/0xb, "away" = any
other zone), then per start and input: start written back, 2 stops idle, the keys
(tap 3 frames; double = tap, gap 4/8/12 frames by start index, tap), idle to 80 stops.
An input `row:N` presses trick row N's own keys, read from the installed game's
TRICKDATA.DAT at run time (nothing of the table is in the driver).
`--marker-z` writes f32 `0x9527d8` (marker 0x2b z, FUN_004cf440's height bound) live and
restores it. `facesum.py F.log...` (offline) prints per input: start zone, lip test,
key-down records, `0x181c` requests, non-riding states. Keys: c SQUARE, f TRIANGLE,
g CIRCLE, j CROSS (TRICK.md 2.1). Files `captures/compare/plan7_face_*` (3 starts x 23
inputs per file, 5589 records, 205 MB; keep files under 250 MB: a record is ~36.7 KB).

Measured (logs of plan7_face_{seb,tre}_{lip,away}, tre_highmarker; offsets are records
after the start record):
- A face trick starts on the record the second key goes down, in mode 2, from 0x4a/0x1c/
  0x3d/0x32. Request id -> state (two sets): SQ,SQ 3 -> 0x18 / 0x39; TRI,TRI 4 -> 0x17 /
  0x38; CIR,CIR 6 -> 0x19 / 0x3a; SQ then TRI (or both in one frame) 7 -> 0x1a / 0x3b;
  TRI then SQ 8 -> 0x1b / 0x3c. On that record `0x181c` = `0x1814` := id, `0x15d8` := 1,
  `0x1913` := 1 (back to 0 the next record), in all 66 entries.
- `0x1827` reads 0 on every face-entry record; it does go 0 -> 1 on 15 records, all in D,D
  trials (request 0x15). That the face path sets it and clears it within the frame is from
  the binary (FUN_004c8e40 sets it; FUN_004cf440 clears it at `0x4cf4c5` and stores
  `0x1913` := 1 and state 0x2e at `0x4cf4cd`/`0x4cf4d4`), not from the recordings; 0x2e
  was never recorded.
- Exits within 80 records (4 files): 0x18 -> 0x43 (4), 0x39 -> 0x43 (8), 0x38 -> 0x42 (1),
  0x19 -> 0x44 (3), 0x3a -> 0x44 (8), 0x1b / 0x3c -> 0x46 (3 / 3), and -> 0x24 from 0x19,
  0x1a, 0x1b (Tre away s2, +54 / +28 / +32). No exit within 80 records: 0x17 (4 of 4
  entries), 0x38 (2 of 3), 0x1a (6 of 7), 0x3b (17 of 17). `0x1814` := -1 and `0x15d8` := 0
  on the 0x42/0x43/0x44/0x46 records.
- Which set (0x17..0x1b or 0x38..0x3c) is entered is not a function of the start: from
  the same start (Seb lip s1) SQ+TRI in one frame (+3) gave 0x3b and SQ then TRI (+14)
  gave 0x1a. The set is chosen in the frame (by the 0x2e arm, per the binary; A3 reads it).
- Every ridden start passed FUN_004cf440's test (zones 3,6,9,0xb,0xe; body z = f32
  body+0x28 above marker z: Seb -1.272, Tre -8.563), "away" (zone 0xe, z -3.5..2) as much
  as "lip". With `--marker-z 30` (test fails), 42 trials: the face pairs set `0x181c` := id
  and no face-trick state was entered; `0x1814`, `0x15d8`, `0x1913` were not written on the
  face path. Other paths still ran: 0xe after TRI taps (`0x1814` := 0x40, 8 trials),
  0x47/0x48 on D,D, and 0x54 (`0x181c` := -1) from the zone-9 start.
- Single taps of SQ/CIR, and Up/Left/Right + SQ/CIR/TRI request nothing. Down + a button
  entered 0x47 in 18 of 36 trials (Seb lip 3/9, Seb away 6/9, Tre lip 0/9, Tre away 9/9).
  The three-tap direction-and-button sequences tried made no request in any trial. D,D
  requests 0x15 (the duck dive's id; 0x47 -> 0x48 when in 0x47).
- TRI taps: the release often passes the F-release jump test (0xe on key-down + 3), which
  flushes the matcher; then TRI,TRI and TRI then SQ start nothing (start-dependent).
- X (J) single or double: 0x23 -> 0x25 -> 0xc -> 0x11 (jump); no request.
- Sebastian never gave a riding start below the marker (seb_below.snap: header, 0 records,
  hunt with --z-target -6 --away-fail).

## Snap and the 0x2e stick branches (plan 7, LIVE_REQUEST A3)

`face.py` additions: `--kinds up` (zone 5/0xb/0xc, nose z = sin(yaw) > `--up-min` 0.34,
riding the next 12 stops), `--climb P` (hunt: steer toward yaw pi/2 +- 0.7 for up to 45
frames), input `NAME@KEY` (KEY held from the first lead stop through the taps), `--pbyte
OFF=V` (byte P+OFF := V after each placement and before each step; restored at the end;
every record of such a file is WRITTEN). `rngpeek.py` (stepping, read-only) prints two
pointer globals and their targets per frame.

Measured:
- `0x6ed9b8` = 0x1d4bdf4, `0x6edea8` = 0x1d4bdf8 (adjacent dwords, not the same address);
  targets 0xaacb3785 / 0xf5e70701 unchanged over 40 prone frames of one session
  (captures/compare/live/plan7-face-a3/rngpeek_seb.log). Whether they are one generator
  was not settled (no draw was seen).
- SQ,SQ riding up the face (start nose z 0.84..1.0), request 3 on the 2nd key-down record
  in all 36 trials (neutral in seb_up, seb_up2, tre_up; held arrow in seb_up2, tre_up).
  States: neutral 0x14 (10), 0x35 (4), 0x39 (2, zone 3); Left held 0x14 (8), 0x18 (2);
  Right held 0x35 (9), 0x39 (1, zone 3). The side (0x14.. vs 0x35..) follows FACETRICK's
  X . e at record N in 36/36 (`check_facetrick`, lane A3). The two Left 0x18 cases are
  different: one in zone 3, the other in zone 0xb with snap dot 0.319 (A3's figure), the
  only recorded test of the 0.342 bound. The yaws in the logs come from the record that
  already shows the face state; a yaw rule (e.g. "0x14 when yaw > pi/2") is *inference*
  and has a counterexample (seb_up s2: yaw 1.554 at the 1st tap, 0x14). That 0x14/0x35 is
  the snap is *inference* (A3).
- An arrow pressed on the same frame as the 2nd tap kills the request (seb_up cc_L/cc_R,
  12/12; A3's matcher model gives no request for all 12). Why: *inference* from the
  matcher model, the direction press lands between the two SQ presses in the event ring
  (TRICK.md 2.1 writes directions before buttons). Hold the arrow from before the first tap.
- P+0x1574 := 1 reads 0 on every record after the write: seb_row1574 wrote it only after
  each placement, seb_row1574b also before every step; 2560 of 2592 records read 0 (the 32
  ones are the start records). Rows 9..0x10 (`row:N`) made no request in either file, from
  lip and up starts. *Inference* (L3 review, from the binary): the write probably worked
  for the matcher, which runs (`0x4cc4de`) before FUN_004f6ae0 (`0x4cc55b`), and only
  FUN_004f6d80 sets or clears the byte (clear `0x4f6da0`, set `0x4f6ded`; reset
  `0x4f6ac5`); the likelier block is the unlock test FUN_00561e60 (virtual call `0x4cc4ba`
  not traced).

**Never start `drive_real.py ride` while the game is paused** (2026-12-09). Ride
reads state 4 and holds Up, which moves the pause highlight to RETURN TO BOAT,
and its clock-stall J taps then confirm it and walk the boat menus. Unpause
(and check the clock is running) first; stop ride the moment the clock stalls.

- 2026-12-09: `pause_row` lost the pulsing highlight again from a running session (`--beach TEAHUPOO` landed on RETRY). Escape closes the pause menu and resumes play; do that and stop rather than retry blind. (2026-12-10: detector rewritten, see Switching beach; the driver now sends that Escape itself.)

## Camera (plan 8, graphics-match)

- `live/camera.py --out DIR --snap F.snap [--frames N --curl-after K --curl-xmax X --shot-every M]`:
  FeedbackSteer ride, snapshot + `camera.csv` (eye/look from the view matrix 0x954030, rider,
  active camera) + `cams.bin` (active camera and BEACH_CAM objects raw) + window PNGs. Stops on
  PAUSED (never presses in a menu). Output: captures/live/camera/sebastian/ (README there).
- P+0x1a08 is the chase camera to come back to, not the camera being drawn: FUN_004ccc00
  writes it only for the chase cameras (P+0x1a0c, 0x1a3c, 0x1a38, 0x1a24, 0x1a18, 0x1a48).
  The drawn camera is the manager's, `*(DAT_0071bff4 + 0xb4 + 4*player)` (CAMERA.md 1).
  BEACH_CAM P+0x1a0c, WIPEOUT_CAM_2 P+0x1a34, FOLLOW_CLOSE_CAM P+0x1a3c, FPS_CAM P+0x1a48
  (toggle action 0xd6, latch P+0x204).
- Corrected (CAMERA.md 6): P+0x1a08 read BEACH_CAM on all 5000 records, but the wipe-outs
  are drawn by WIPEOUT_CAM_2; BEACH_CAM is not updated on mode-3 records after the first.
  So `camera.csv`'s "active camera" column and `cams.bin`'s "active camera" object are
  BEACH_CAM throughout, and BEACH_CAM+0x3c is the view eye only outside wipe-outs (the
  view matrix 0x954030 is right on every record). The view leaves the crash eye one record
  after wipe_phase (P+0x18c8) becomes 4/5. A wipe-out capture needs the manager pointer,
  WIPEOUT_CAM_2 +0x2e0..+0x300 and its matrix, and the pelvis bone (CAMERA.md 9, request 3).
- The game was found paused on CONTINUE (2026-12-10); Escape resumed it.
- test_lease prints "held by 'cli' ... lease released" from its temp lease: not the real one.

## Live batch (2026-12-10, graphics-match)

- Menus: G backs out of an EXTRAS item to the boat level; on the boat level Right was dropped
  twice during the camera fly-in and a third Right opened the attract demo's world map
  (Pipeline demo loading, REPLAY_MODE 3 then 2). Return from the demo -> loading -> title;
  then `--to-freesurf --beach NAME` works (boat opens on CAREER after the title).
- Changing beach without the pause-menu BEACH SELECT: Escape, Up (wraps to RETURN TO BOAT), J,
  Up (YES), J; ~20 s later the boat shows FREESURF with INFINITE TIME highlighted; J opens
  surfer select, then `--to-freesurf --beach NAME` (it starts from the surfer screen). Used for
  TEAHUPOO -> TEAHUPOO B.C. -> SEBASTIAN; check each step with `drive_real.py snap`.
- The game left running between attaches reaches the idle pause (CONTINUE highlighted, Escape
  resumes) and keeps riding unsteered: a run started then may begin inside a wipe-out.
- Teahupoo geometry (FeedbackSteer): spawn x ~64.5, z ~-16.4; standing, the rider heads -x;
  -x he reaches 26..32 m/s in zone 9, rides into the barrel and wipes out by x -20..-37;
  +x he slows to ~1 m/s near x 92. `--x-min 20 --x-max 70` holds a ride; `--curl-xmin -200`
  sends him into the curl. P+0xe00 = (0.99932, 0, 0.03676); break flag 0x952a20 = 0.
- The rider model with the bone names is `*(WIPEOUT_CAM_2 + 0x1f8)`; BIP01 PELVIS is node 0 of
  40 (names at model+0x200, 8-byte records, name object at +4, text at *obj).
- `camera.py` new flags: `--wipe-extra` (pelvis, WIPEOUT_CAM_2 +0x2e0..+0x300, wipe.bin),
  `--long` (BEACH_CAM +0x2a0..+0x2b4, 0x938748 and its target, 0x90e3d4; ends `--after-index`
  records after 0x90e3d4 != 0 or after `--max-tries` wipe-outs), `--x-min/--x-max/--z-target`,
  `--curl-xmin` (lefts), `--end-after-respawn N`, `--snap-split N` (parts `_pK.snap`; a
  record is ~36.7 KB, 7500 records ~275 MB). Every run now writes e00, wipe_phase and the
  manager camera (`mgr_ptr`, `mgr_name`).
- `live/visuals.py`: `explore` (print the ride every K frames, nothing written), `fog`, `clock`,
  `projector` (outputs in captures/live/visuals and captures/live/watersurf, READMEs there).

## Live batch 2 (2026-12-10, graphics-match)

- Pause highlight, measured (`live/pausecheck.py`, captures/live/pausecheck/bellsnight3): menu
  held open at BELLS NIGHT, 40 single grabs per row (1.8..3.6 s per row), rows 0..5 read
  right 240/240, no None, no wrong row; the steady read agreed on every row. The menu drops
  taps: one Down of five and one closing Escape were lost; Escape is also dropped in a
  wipe-out (the menu did not open). Re-read after every tap.
- The pause menu's BEACH SELECT map scrolls to the cursor (from BELLS NIGHT, Australia sits
  at the right-hand side). `--beach` from the pause menu gave "beach map did not appear
  after BEACH SELECT" once. **Cause not confirmed.** The first reading was that land filled
  the strip `screen()`'s ocean test reads, so it said "menu"; but the grab saved then
  (captures/live/pausecheck/after_bs.png) passes that ocean test (strip mean 44, 78, 91),
  so that grab does not show it. A frame caught while the map was still scrolling is one
  guess; nothing recorded settles it. `screen()` now also says "beach" when the green ring
  sits on a MAP_SPOTS spot. test_drive_real ScreenTest reaches that fallback only in its
  two land-sided tests (after_bs.png with the strip painted land-coloured: "beach" with the
  ring, "menu" without); the maps as saved never get there. Windows Python: wincap needs
  Windows.
- **J on TEAHUPOO in the pause-menu map hung the game** (from BELLS NIGHT, 2026-12-10 ~22:40):
  map frozen on screen, G_FRAME 0xb7cf88 stuck, main thread 100 % CPU in FUN_00603380 /
  FUN_00604fc0, keys ignored for > 10 min; only a restart helped. Whether one J or the
  driver's repeated J (tries=2) caused it is not known. Until settled, change beach by
  RETURN TO BOAT or a restart, not by BEACH SELECT.
- After that restart (no cheat): `--to-freesurf` read the boat panel live for the first time:
  CAREER, one Left, FREESURF, J (as designed).
- Surfer select (FREESURF): Left/Right switch; from KELLY SLATER, Right -> LISA ANDERSEN ->
  TOM CARROLL. `--to-freesurf --stop-at-surfer` stops there; `--surfer-keys "Right Right"`
  taps before J (only Left and Right are taken; J or any other key is refused before
  anything is sent). The surfer table (0x66a4c4 + 0x28c i, name at +0, stance byte +0x94, read
  live) has stance 1 for KalaniRobb (2), NathanFletcher (5), RobMachado (6), TomCarrol (7),
  Pastrana (10), TonyHawk (12), SURFREAK (13). Tom Carroll ridden: P+0x1598 = 7, P+0x1dc = 1.
- Break type P+0x478 (byte) read 0 at BELLS NIGHT, SEBASTIAN, INDOOR and TRESTLES, each
  with 0x90e3d4 = 0 (no break running). Seen once: right after a load TRESTLES read 0x5468
  there, then 0 (not explained; a wider read than the byte, by its size).
  It is only meaningful while a break runs (0x90e3d4 != 0); the keyframe table (0x10c-byte
  entries from 0x90d85c, u32 type at +0) gives the types at once: SEBASTIAN 0,0,0; TRESTLES
  4,0,0; INDOOR empty (captures/live/breaktype/README.md).
- `live/rtb.py`: pause menu -> RETURN TO BOAT -> YES. The pause row is read before and
  after every Up and before the first J; the YES/NO dialog has no reader, so Up (YES) and
  the last J go unread and only the boat's FREESURF panel says they took. 4/4 ran clean
  (boat on FREESURF ~10 s later) in that form. Added since, not yet run against the game:
  after the first J the pause rows must read gone, else it stops with no further key. With `--to-freesurf --beach NAME` after it, this is the
  way to change beach now. Surfer select opens on KELLY SLATER again after a boat return
  (`--surfer-keys "Left Left"` from there gave ROB MACHADO, index 6).
- Goofy wipe-outs: captures/live/wipe-goofy/sebastian (Tom Carroll, 6000 records, 7 wipe-outs).
- Running `pausecheck.py`/`rtb.py`: Python from /mnt/c starts slowly (~1 min for the first
  import after a while); allow for it in timeouts.

## Plan 10 L1: tricks, specials, type 6, tube tricks (2026-12-12)

Driver `live/tricks10.py` (doc string has the token grammar). Hunt (unrecorded) -> starts
file `plan10_<out>_starts.snap` (one record per start, kinds in the header after `KINDS:`);
`--starts-from` reuses a starts file of the SAME game session. Trials `KIND/tok.tok...`:
`J<n>`, `w<n>`, `r<id>` (row keys read from the install at run time), `R<id>` (last key set
held to the touchdown), `k<K+K>x<n>`, `?12`, `end`. `--search12 full,ride` finds per start
a dry recipe (arrow k frames, then J jf frames) whose launch reaches `0x12` with `0x45d` 1,
`0x461` 0, `0x460` 0; `KIND12/...` trials replay it (placement is exact, so every trial of
that start launches the same way). `--on12 PLANS` / `--on-tube [--tube-full]`: a recorded
ride that runs the next plan on each natural trigger (`--pre` stops before it recorded).
Extra regions per record: `hook` (trickhook.py, zeros without `--hook`) and `p10`
(`0x951b70`, the unlock globals and bytes of SCORE.md 10; layout in the doc string).

- **Never place an airborne start.** `place()` does not restore the rider's animation track,
  so a `0x25` written back never ends: the rider stays in `0x25`, airborne, and falls for
  ever (y -4e6 after 40000 frames; `plan10_seb_a` hop trials, records 528-2532,
  3061-5065, 5594-6796, are that and are void). Writing a grounded start back fixes it.
  Get air from a placed riding start plus J (or a `--search12` recipe).
- Meter: `--fill 0.03` (a face pair from rows 3,4,6,7,8 at random grounded frames) fills
  the special meter to 1.0 by riding in ~600 frames at Sebastian; full starts are then
  plentiful (187 of 424 riding candidates in 3000 frames). No memory write was needed.
- Unlock: after the owner's cheat `p10` reads byte `0x6e28cf` = 1 (the unlock test's
  "all" byte, SCORE.md 8), `0x6be139` 1, mode word 1, surfer 3 (P+0x1598 3, Kelly Slater).
  The specials 9, 0xa, 0xb started `0x5f` on every full-meter trial.
- `trickhook.py`: stub at `0x4f1aa1` logs (frame, EBP=id, EBX, ESP) per third consume;
  stub at `0x52832b` copies 0x320 bytes at the call's ESP every frame. `gamectl --recover`
  undoes both (counted with the query tap). ESP at the read was 0x23f728 on every hit.
- Third byte (BL), from the `hook` region (`live/tricks10sum.py`; CSV
  captures/compare/live/plan10-L1/hook_third.csv, 35 hits, summary.txt beside it):
  valid trials: id 9 0x3c (6/6), id 10 0x4d (3/3), id 11 0x10 (3/3), id 22 0x89 (4/4, seb_d
  r0x16), id 25 0x90 (4/4 seb_c r0x19; also 2 in void trials), id 40 0x00 (4/4, row 0x28),
  id 41 0x00 (4/4, seb_d r0x29). **Only from the void seb_a hop trials** (rider stuck in
  0x25): id 23 0x00 (2), id 24 0x10 (2), id 28 0xc4 (1).
  Dump check (LIVE_REQUEST 1): for every hit with id >= 18 the dump of the same frame
  (0x320 bytes at the 0x52832e call's ESP) holds the slot at offset 4 id - 0x48, and its low
  byte equals BL in 23 of 23 hits (ids 22 x4, 23 x2, 24 x2, 25 x6, 28 x1, 40 x4, 41 x4). Slot 24 read 0x02682010
  (the world update's `this`, low byte 0x10 = id 24's BL); slot 22 0x3c888889 (1/60);
  slots 40/41 0x00261c00. Ids 9-11 are below the dump (P-relative), not checked.
- Lip launch `0x12` with 0x45d set: ~1 per 3000 hunt frames by riding. `--lip 0.05 --climb
  0.01` in a recorded ride (seb_b2) gave none in 24000 frames (the run was killed, rc 143);
  seb_b's 40000 frames do not count (the rider was in the void 0x25 fall throughout). `--search12` found recipes on 4 of 6 full
  and 4 of 6 ride starts (arrow 10-30 frames, J 8-30 frames).
- Changing beach: the game was found in EXTRAS > CHEATS (the phone). G does nothing
  there; Escape twice leaves the phone (first Escape shows ENTER CODE / TOGGLE CHEAT:
  do not press J there), G backs to the boat, Right x2 from EXTRAS -> FREESURF, then
  `--to-freesurf --beach Sebastian`. `common.Live()` while the boat menu is up presses J
  up to 6 times ("the game stays paused"): check the screen first.
- **`rtb.py` from a Sebastian session (2026-12-12 ~20:37) crashed the game**: WSL
  /tmp/ksps_launch.log 20:37:28 `wine: Unhandled page fault on read access to 2E302071 at
  address 004F3A68`. 0x4f3a68 is `MOV ESI,[EBX]` in FUN_004f3a60 (a list clear, head
  [this+8]), reached from teardown paths during the beach unload after RETURN TO BOAT > YES;
  the head read was ASCII, i.e. stale. *Inference*: `place()` writes the whole player
  struct back, heap pointers included, from records ~117000 frames old (and the void
  falls are a second candidate). **Rule from now on: after any `place()` in a session,
  never RETURN TO BOAT or BEACH SELECT; restart the game instead** (a restart is cheap
  with the codes below). Making place() skip pointer fields is not done: which of the
  0x1a54 bytes are pointers is not known.
- Recordings (Sebastian, Kelly Slater, hook on, logs in
  captures/compare/live/plan10-L1/logs/): `plan10_seb_a` (specials 9/0xa/0xb x3 valid; hop
  trials void, see above; 256 MB), `seb_c` (24 trials from 0x12 launches: 0x27 then type 6,
  flags-0x28 and flag-0x80 rows to clip end, second requests), `seb_d` (32: type-6 two- and
  three-key rows after 0x27 with an 8-frame gap, air type 0 landed and crashed), `seb_e`
  (0x27 in 0x25 x3, face requests (see the face-pairs bullet below), specials from a
  non-full meter), `seb_f` (25 face trials from full starts). `seb_b`, `seb_b2`: header only.
- Type-6 two-key rows need a gap after 0x27's second TRI (`r0x27.w8.r0x2c` starts state 1;
  `r0x27.r0x2c` with no gap never did). The touchdown crash goes with 0x27, not with type 6:
  every trial with 0x27 asked in 0x12 crashed (0x54) at the touchdown, 26 of 26, including
  the 6 seb_c trials where no type-6 state ran; 0x462 still read 1 on the crash record in
  all 26. **Type 6: 0 landed of the 5 the plan asks for** (20 type-6 runs, all crashed).
- Air type 0 (`tricks10sum.py`, no 0x27; the label is loose: these counts also take in
  the flag-0x80 rows 0x19/0x16 and the flags-0x28 row 0x31): seb_c 12 landed / 2 crashed, seb_d 11 / 5
  (rows 0x32/0x37/0x34 alone 9 / 3); 23 landed / 7 crashed in all. The report's "10 / 6"
  was wrong.
- Face pairs (seb_e, seb_f): seb_e rep 0 (ride start 0, zone 0xb, full byte 0) entered a
  face state in 3 of 5 (and the meter jumped 0.495 -> 1.000 with 0x1574 0->1 at rec
  233->234); seb_e reps 1-2 (zone 0xe, full byte 0) entered none of 10 (0x181c set);
  seb_f (starts in zones 3, 6, 0xe, 0xe, 3, full byte 1) entered one in 23 of 25, all 10
  zone-0xe trials included. Zone does not explain the refusals; **cause unknown** (the full
  byte separates seb_e reps 1-2 from seb_f, *inference*, and seb_e rep 0 does not fit it).
- Second request in state 1 (TRICK 12.7 item 3; P+0x1e8 at N-1 and N of the record where
  0x181c changes, seb_c): hold 0x34 3 frames then 0x3a: the 0x34 request was replaced before
  state 1 ran, so 0x3a alone started (no request at 0x1e8 < 0.07 was recorded); 15 frames:
  asked at 0x1e8 0.1667 (N-1), 0x1827 stayed 1, 0x3a started 19 records later (x2);
  40 frames: asked at 0.5833, started on the same record (0x1e8 0.0167 at N) (x2); same
  trick twice (0x34 again): 0x181c did not change (x2); 0x3a during the flag-0x80 0x19:
  0x181c unchanged while 0x19 ran, 0x3a started after 0x19's clip end (0xb one record),
  then crashed (x2); during type 6: not recorded (the 0x2d of that plan never started).
- `plan10_seb_a_specials.snap` (1584 records, 60 MB): seb_a records 0-527, 2533-3060,
  5066-5593 (source record = k, k + 2005, k + 4010 in the three ranges; the file's own note
  states the offsets with the wrong sign).
- `tricks10.py` now logs argv and stops at --max-records on any stop (seb_a went to 6797
  because the limit was tested only between trials).
- **Cheat codes** (626 555-6043, 328 555-4497; the owner's, they unlock everything):
  boat menu > EXTRAS > CHEATS shows the phone. J on ENTER CODE, then type the 10 digits
  with the number keys (keysyms 0-9, `drive_real.py` keys). After the 10th digit it goes
  back to the menu, which now shows TOGGLE CHEAT: do not press J there. Do the second
  code the same way. Check with `p10`: byte 0x6e28cf = 1. A restart loses nothing else,
  so after any place() the way to change beach is restart, then retype both codes.
- Wave House tube (zone 9): zone 9 is reached heading +x at x 68-73 (FeedbackSteer
  x 20..80, speed ~23), usually followed by a wipe-out near x 85-110. With Down held
  40 frames from the zone-9 trigger, the rider reached mode 7 on 4 of 16 triggers (ind_a;
  one of them crashed at once), |yaw| 1.91-3.07; all 12 misses were below 1.44.
  `--on-z9 --z9-yaw 1.5` is a **driving aid, not a game rule**: with it ind_d entered 9 of
  18, ind_e 20 of 22, ind_f 9 of 9 (ind_d misses up to |yaw| 3.0). The trigger is the
  first stop meeting the zone/yaw test after one that does not, so it can fire twice in
  one zone-9 visit if |yaw| crosses the limit again after a trial (not fixed).
  ind_b's `--searchtube` placed 14 zone-9 starts (dry, nothing recorded; NOTUBE on all:
  slow or at the zone edge); that session then changed beach by restart, not by menu.
- Teahupoo is the other way round: the tube entries (tea_a) had |yaw| 0.33-1.55 and the
  misses 1.62-2.93 (one miss at 0.62), so use `--z9-yaw-max 1.6` there (tea_b: 11 of 12 triggers
  entered). Teahupoo steer `--x-min 20 --x-max 70`; zone 9 was met at x 0-19.
- Restart route that worked (2026-12-12 22:08): `wineserver -k`, launch, Return x2, Return
  (intro), the boat idle may fall into DEMO MODE: Return leaves it; CAREER shows, Right
  Right -> EXTRAS, J, Down x5 -> CHEATS, J, the codes, Escape Escape G Right Right ->
  FREESURF, `--to-freesurf --stop-at-surfer`, J -> map. The map matched
  gfx-ref/_unlock/map-after-cheat2.png (the 22-beach map, 17 spots), then G and
  `--to-freesurf --beach Teahupoo` from the surfer screen (TEAHUPOO row 10).
- Tube recordings (Kelly Slater, hook on; logs/ind_*.log, tea_*.log): Wave House
  `plan10_ind_a` (0x46 x2, a Down+Left+TRI hold), `ind_c` (0x49 x1; the cut trial is
  H0x49x70, which reached 0x4e and died on the H-token parse bug at rec 224), `ind_d`, `ind_e`, `ind_f` (full meter, |yaw| >= 1.5); Teahupoo
  `plan10_tea_a`, `tea_b` (0x47/0x48/0x4a/0x4c, plain tube rides). The only exits to
  riding (0x4a mode 2) are the six 0x4d trials; every other tube trial ended in 0x54.
  Hook ids for the tube specials: 0x4e -> 78 (BL 0x50), 0x4f -> 79 (BL 0xb0), 0x50 -> 80
  (BL 0x1f), one hook hit per trial; the dump check passes for all three.
  Row starts (P+0x1990) differ from trial counts: 0x46 2 taps + 2 holds, 0x49 2 taps + 5
  holds, 0x4d 6, 0x4e 5, 0x4f 3, 0x50 2, 0x47 4, 0x48 1, 0x4a 3, 0x4c 4. In 5 completed
  trials the keys were pressed while the rider was in 0x4e and no row started (0x1990
  stayed -1): the 0x4e request drop seen live (TUBE.md 13.9 calls it asm-only).
- tricks10 additions: `--on-z9`, `--z9-yaw`, `--z9-yaw-max`, `--tube-full`, `--searchtube KINDS`,
  tokens `?tube` / `?tubeD` (wait for / hold Down until mode 7, up to 60 frames) and
  `H<id>x<n>` (hold all of a row's keys n frames). `end` now also waits while mode is 7.

## Plan 11 B3: per-row timeline recordings (2026-12-13)

- `coverage_real.py --query` new flags: `--paddle-frames N` (no keys in state 4, then Up
  exactly N frames from the first state-5/6 stop, then F 12: a fixed "normal pause"
  take-off on every respawn), `--want-slot` (keep going until a life on wave row 1 or 2,
  `rw_wave != 0`, has ended), `--wait-random` (with `--feedback`: random arrows until the
  first respawn, so it wipes out; feedback only once recording starts). Files
  `captures/compare/plan11_b3_row<N>_<x>.snap`, index in `captures/compare/b3-batch1.md`.
- Writing to /mnt/c runs ~10 records/s (36.7 KB each), so 290 MB is ~13 min: run
  recorders with `run_in_background`, never under a `timeout` shorter than that. A
  `timeout` that kills wsl.exe also kills the recorder (log lost, file cut at a record
  boundary, pin and tap left in): `coverage_real.py --unpin` cleaned it up.
- `--feedback` alone never left the wait loop at row 6 (no wipe-out in 4000 frames: "no
  new wave", header-only file); hence `--wait-random`.
- Rows not on the beach map (24; also 17 and 20 by MAP_SPOTS): on the FREESURF map the
  highlighted spot's BEACHDATA row is a u32 on the heap (0x22ce4ac in the 2026-12-13
  session; found read-only by scanning for the row while moving the cursor: 7, 21, 5, 3,
  16). Writing 24 there, then J, board select J, loaded row 24 (a live write, undone by a
  restart; the address is per session, re-scan each time).
- Restart menus: after the intro the boat idles into DEMO MODE within ~15 s; Return leaves
  it (loading, then the title). Boat order seen: CAREER, Right -> MULTIPLAYER, Right ->
  EXTRAS, Right -> OPTIONS. In EXTRAS one Down per `drive_real.py key` call registered
  (several in one call: only the first); on the phone a repeated digit (5 5) is dropped
  even 1.3 s apart: send it in its own call and read the screen after each group. A
  wrong 10-digit code just goes back to ENTER CODE.
- RETURN TO BOAT (`live/rtb.py`) after sessions with no `place()` ran clean three times,
  then `--to-freesurf --beach NAME` loaded the next row. `--stop-at-surfer` then one J
  was dropped at the surfer screen; a second J opened the map.
- Beach map sweep (2026-12-13, batch 2): on the boat map J writes the level word
  `[*0x71bff4+0x268]` at once (board select shows; nothing loads) and G goes back to the
  map, so every map entry can be read in ~8 s: Right, J, read, G. 22 entries per Right cycle
  (rows 0-16, 18, 19, 21-23). G from board select once landed on surfer select instead.
- Menu J dropped after a recording (row 1 -> 2): pause menu on RETURN TO BOAT, arrows
  (xtest) moved the highlight but J did nothing, sendevent or xtest, 0.3 or 0.8 s hold,
  many tries; `drive_real.py probe` showed focus 0x0. Right after `coverage_real.py --unpin`
  (nothing to undo, "36 threads released") J took, twice. Running `--unpin` before `rtb.py`
  then went clean 4/4 (rows 3, 4, 5, 7).
- P+0x16c (late) is a byte: the u32 there read 0x026EA400, 0xFFFFFF00/01, 0x32200000/01
  depending on the beach. Read the low byte.
- Git Bash: `wsl.exe -- bash /mnt/c/...` gets the path rewritten to C:/Program Files/Git/mnt/...;
  use `wsl.exe -- bash -c 'bash /mnt/c/...'`. Do not rewrite a shell script while bash runs it
  (bash reads it by offset: the rest of the script ran garbled).
- Batch 3: `--unpin` + `rtb.py` went clean 5/5. J can also be dropped on board select
  (row 10, after load: `drive_real` says "no rider after loading"): repeated J, `--unpin`
  then J, and xtest J all failed while G worked; G back to the map, then J, J loaded it.

## Plan 11 B4 pier and B3 long rides (2026-12-13, lease owner live-b3b)

- `lease.py acquire` has `--minutes`, not `--expect-minutes`.
- Row 9 pier: 11 entries named `sebastian_pier*` (`obj+0x7c`), fixed at x -28.13 (z -5..-230), never drift;
  obj+0x70 = 0x20010103, bit 9 = 0, and both pier gates (`0x4abdfa`, `0x4ac1f5`) call vtbl+0xa8 = 0x41b020
  (bit 9). Box/radius readable live: collide `[obj+0x13c]`, records `[c+0x10]`, count `([c+0x24]-[c+0x20])/0x24`,
  radius `c+0x84`. Index: `captures/compare/b4-pier-live.md`.
- `live/pier.py`: per-frame CSV of lists A/B, the model / 0xd28 / BOARD node translations and the tail chain;
  `--dive-at X`, `--paddle-tilt T` (prone, never stands), `--bit9` (live write of bit 9 on the pier pieces,
  restored in `finally`). With bit 9 set the rider wiped at x -24.2 on the shoulder (piece 10 was-hit).
- Sebastian geometry: standing on the shoulder the rider creeps to x -31 at z ~8.5 (2400+ frames); prone he is
  carried +x from the x 7.2 respawn whatever he paddles. FeedbackSteer with x_min -60 sometimes heads +x
  anyway (a1).
- `coverage_real.py --feedback` now takes `--fb-x-min/--fb-x-max/--fb-z-target` (defaults = Sebastian's -1/20/5.8).
  Lefts (break flag 0: rows 3, 7, 23) spawn near x 60-70 and with the default window ride -x past -1 and wipe;
  `--fb-x-min 20 --fb-x-max 70` held row 7 for 91 s, but in break stages 1-3 the rider ran to x ~5 and wiped.
- Stage 0 can last ~95 s (row 7 wave 1: sk 0.947 at record 5400 of a 200 MB file): a ride through stage 5 can need
  ~7200 records; use `--max-mb 290` (still under 300 MB). Break schedule live: `0x90d850 + 0x10c*b`, count
  `[0x90e6fc]`, keyframes (mode u32, time f32) from +0xc, 32 bytes each.
- Long rides that held through stage 5 (index `captures/compare/b3-long.md`): lefts at the shoulder, window from about
  the spawn x to spawn + 35 (row 7 60..95, 23 75..110, 3/16 68..100, 8 58..93, 10 62..96); Bells (row 1) 10..47
  with `--fb-z-target -24`. Windows below the spawn x let the rider run back into zone 9 and wipe in stage 3.
  Row 2 (CORTESBANK) has no break keyframes: stage 0 for the whole 131 s life.
- 290 MB files wrote at ~3-4 min each late in the session, ~25 min early on (same command): budget for the slow case.
- Batch 4 (rows 18, 19, 21, 22): all four map loads and RETURN TO BOAT clean with `--unpin` first.

## Plan 11 B6 pier spawn (2026-12-14, lease owner live-pier2, read-only)

- `live/pierspawn.py --out DIR --tag T`: no ptrace, polls /proc/PID/mem (~20 ms); start it, then load the beach. Logs per
  `sebastian_pier*` entry +0x10 (spawn counter, FUN_004b8900 adds 1), +0x14 (spawned), +0x15..+0x20, obj+0x70/+0x18c,
  break mgr+0x2a0/2a4/2a8, rider state, the 0x71b708 debug table. Play timer starts on a new list or a clock reset.
- Row 9: the pier spawns once per load, at the first 0x54 entry in break 1 (second life with no input), bit 9 set for
  ~100 frames, despawned at the respawn; bit 18 of obj+0x18c never set. Index `captures/compare/b6-pier-bit18.md`.
- Break index mgr+0x2a0 advances 0 -> 1 -> 2 -> 0 at each respawn at Sebastian (mgr+0x2a4 = 3).
- `--to-freesurf` from a session needs the clock 0x71c07c moving: it holds during a wipe-out (0x54) and while paused,
  and then the tool takes the title/demo route and sends Return x12 ("never reached the boat menu"). Retry after the
  respawn. A reload of the same beach keeps the level-object list and resets the clock and the spawn counters.

## B3 long rides batch 2 (2026-12-14, lease owner live-pier2)

- Rows 21, 22 (lefts) held through stage 5 with spawn x .. spawn + 35 (56..91, 58..93); rows 15 and 5 with row 1's
  window moved by the spawn x (10..47 and -39..-2, `--fb-z-target -24`). Index: `captures/compare/b3-long.md` batch 2.
- Row 22 board-select J drop again: G, J, J (each its own `drive_real.py key` call, 3 s apart) loaded it.
- The recorder prints its stage lines only at the end (stdout buffered to the .out file); watch the .snap size instead.
- The host slept during the run (hours of wall time with the recorder in D state, WSL clock behind): the lease
  expired while the recorder still ran; `renew` still worked. Renew before each row.

## LOOK L1-L4 (2026-12-15, lease owner look-live)

- Outputs: `captures/compare/look-live/` (answers.md, l1..l4 CSVs, PNGs). Its scripts are in `scripts/`
  there and are uncommitted: look.py (per-frame CSV, Down-hold duck dives, flare node, northernlights),
  flareshot.py, ents.py, l3.py, info.py.
- Duck dive 0x47 at row 6: hold Down from a grounded 0x4a. It entered on the next record 5 times out of
  5 and stays as long as Down is held. FeedbackSteer with the window set from the first standing x
  (x-12..x+22) held Mavericks.
- Entity names are not a string at +0x7c. They come from the id at entity+0x78, looked up in the map
  at `*(*0x6a6e08+0x18)` (node +0x10 key, +0xc char*; FUN_0041aa40). See ents.py. The rider entity is
  HERO0 = `*(*0x6ee5d0 + 0x138 + 4*slot)`.
- The lens flare almost never lies inside c > 0.75 in play (row 6 max 0.66; Teahupoo only while
  occluded). To show it, write the node position (local +0x3c and world `*(+0x4c)+0x30`) onto the
  camera axis and force +0x1f8/+0x1fc = 1, +0x2e4 = 0 every frame, then diff on/off blocks.
  4-frame blocks: the X grab lags one block. 8-frame blocks: no lag.
- Do not pipe a stepping script into `head`: SIGPIPE ends it after the first lines. Its `finally` still
  restored the writes and detached.
- RETURN TO BOAT (`coverage_real.py --unpin` then `rtb.py`), then `--to-freesurf --beach NAME`, went
  clean 4/4: rows 5 -> 6 -> 10 -> 9 -> 0.
