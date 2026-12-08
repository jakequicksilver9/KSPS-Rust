# Probe recordings of the real rider (Sebastian)

Purpose-built recordings for fitting the rebuild's physics, made with
`probe_real.py` (scripted keys) and `tap_real.py` (telemetry, every optional
column) together through `record_probe.sh`. Summaries come from
`probe_summary.py`. Everything is under `captures/compare/` (gitignored):

| probe | files `real_sebastian_probe_*` | rows | trials |
| --- | --- | --- | --- |
| coast | `coast.csv`, `_keys.csv`, `_marks.csv` | 7,780 | 10 rides |
| held turn | `turn.csv`, `_keys`, `_marks`, `_snaps/` (first 8 trials photographed) | 60,921 | 96 asked, 95 usable |
| launch, climbing the face | `launch.csv`, `_keys`, `_marks` | 11,816 | 16 (stopped early, see below) |
| launch, along the top | `launch_lip.csv`, `_keys`, `_marks` | 26,944 | 36 |
| limits | `limits.csv`, `_keys`, `_marks` | 13,283 | 12 |

`_marks.csv` holds each trial's start/end (engine frame, game clock, what was
asked, the rider's state there): cut the tap's CSV into trials by `frame`.
All times are **game** seconds (the tap's `t`). Default surfer (Kelly
Slater), default board, free surf, infinite time. Positions are the wave
grid's frame: the face rises with +z, x runs along the crest. "Measured"
below is read straight off the CSVs; *inference* is marked.

A general caution first, **measured**: `airborne` = 1 is not only a jump. Of
the 80 times it went 0→1 across every live Sebastian recording, 76 were the
wipe-out itself (state 0x54), 3 were 0x58 and only **1** was a launch (0x12).
Filter on state, not on `airborne`, when looking for airs.

## Coast: stand up, then no input (10 rides)

F only to stand up (no paddling, no arrows), then nothing.

- Every ride stood up in the same place: x 13.9–14.8, z 2.1–3.5 (zone 6, once
  0xe), yaw −1.571 (nose toward −z, shoreward), speed ~7.7.
- **Yaw never changes** with no input: −1.57 on every row until the
  wipe-out.
- He drifts **+x at a steady 2.7–2.8 units/s** (x 14.7 → 42 in 10 s) while z
  swings up and down the face with a period of ~4.5–5 s: z +5.5 (zone 3) →
  −5.9 (zone e) → +5.4 → … (ride 0: 1 s z 5.5, 3 s −5.6, 6 s 5.3, 8 s −5.7).
  Speed (position derivative) med 5.8–6.8, max 10.0–10.8.
- **Every ride ended the same way**: state 0x54 after 9.4–10.5 s (all 10), at
  x 40.4–43.4, z 1.4–3.3, zone 9, y ≈ 0.2. (One ride passed through 0x24 for
  0.5 s first.) After 0x54 the body moves at a constant (5.5, 5.0) u/s in
  (x, z) for ~4 s, then he respawns prone (0x04) at x ≈ 7–8, z ≈ −8.6, zone
  e, 3.9–4.3 s after the wipe-out.
- *Inference*: zone 9 at x ≈ 40+ is where an unsteered rider is killed; the
  steady +x drift is the wave/water carrying him (not checked in the engine).

## Held turn (95 trials)

From straight riding (controller aligned along ±x within 0.15 rad for ≥0.3 s,
then 0.25 s with no key), hold Left or Right for 0.25 / 0.5 / 1 / 2 s, then
1.5 s with no key. 12 trials per (key, hold) cell, half each way along x;
start speeds 0.3–16 u/s. Per-trial table: `probe_summary.py turn`
(`captures/compare/probe_turn_summary.txt`).

- **Sign**: Left raises yaw, Right lowers it, in all 95 (as REAL_TAP.md).
- **Yaw change over the hold** (median): Left +0.39 / +1.19 / +2.95 / +5.98
  rad, Right −0.45 / −1.27 / −2.89 / −6.12 rad for 0.25 / 0.5 / 1 / 2 s.
- **Rate profile**, yaw rate in the key's sense by time since the stick
  first read ±1 (pooled, median): 0.00 s 0.28, 0.05 s 0.45, 0.10 s 0.86,
  0.15 s 1.91, **0.20 s 2.96**, then 2.9–3.3 to 0.5 s and **3.14–3.16 from
  0.5 s to 1.2 s** (n ≈ 100 per bin). So a ramp of ~0.2 s (which includes
  the 0–2 frame injector latency) to a plateau of ≈ π rad/s (180°/s).
  Per-frame values at the plateau scatter (p10 ~2, p90 ~3.6–5.8); exactly
  π to 0.02 on 27% of held rows.
- **Speed barely matters** to the plateau: rows > 0.4 s into the hold,
  binned by speed: 0.1–4.1 u/s median 2.45 rad/s, 4.1–6.1 / 6.1–9.1 /
  9.1–18.3 all **3.14**.
- **Release stops the yaw at once**: median yaw rate 0.00 from the first
  row after release (n ≈ 190 per 0.05 s bin), and the yaw change in the 1.5 s
  after release is median ±0.05 rad. No overshoot or coast-on.
- **Speed through the turn** (position derivative, before → end of hold,
  median): 0.25 s ×1.08–1.19, 0.5 s ×0.87–1.05, 1 s ×0.55–0.78, 2 s
  ×0.56–0.66. Long turns cost speed.
- **Nose vs path** at release (in the turn's sense, median): +19° after
  0.25 s, +33° after 0.5 s (the nose leads the path); about −4..−8° after
  1–2 s (path has caught up).
- **States**: under Left the standing rows are 0x1c (9,179) and 0x32
  (2,485); under Right 0x3d (8,408) and 0x32 (2,874); 0x1c/0x3d and 0x32
  alternate every few frames through a held turn. With no key: 0x4a (18,471),
  0x32 (1,614), 0x53 (465).
- Wipe-outs during a trial: 13 of 95 (mostly 1 s holds, which turn him ~170°
  into the flat or over the top).

## Launch: what makes him leave the water

### Climbing the face (16 trials; the run was stopped there)

Turn up the face at 25/45/65/85° off the crest line from z ≈ 5.8 or ≈ 3.6,
then let go / keep steering / hold Up / hold Down.

- **No launch in 16 of 16.** He reaches the top of the face — zone 5 (or b),
  z 5.96–7.93, y 2.47–3.50 — with upward momentum up to vy +9.5, and there
  **stops**: vy falls to ~0 within ~0.1 s and he sits at y ≈ 3.4, zone 5,
  for 0.5–1.5 s (trial 1: y 3.3–3.5 from t 0.84 to 2.3 s), then slides back
  down the face (vz to −14) and usually bogs (0x53) and wipes out in the flat
  (zone e). Up/Down held made no visible difference.
- Speed at the aim point 2.1–13.7 u/s; neither speed nor angle produced air.

### Running along the top (36 trials)

Climb to zone 5 / z > 7.2, then hold a heading along the crest with a 0.1 /
0.3 / 0.5 rad up-tilt (or let go after 0.4 s), up to 7 s.

- **No launch in 36 of 36** (no 0x57/0x12/0x0b/0x01; zone 7 never reached).
- Not understood, **measured**: aimed +x (18 trials) he did *not* progress
  along the top: from x 3–10 at the top he ended at x 2–9, bogged (0x53) in
  16 of 18. Aimed −x (18 trials, nose yaw 2.4–2.9) he ended at **+x** 38–52
  in 16 of 18, 7 wiping out at x ≈ 52. Either he is carried +x along the top
  regardless of heading, or the yaw read near the top does not mean what it
  does on the face; this was not resolved.

### The launches that did happen (2, both measured)

Both came from riding **into zone 7 near the top at the +x end**:

- turn probe, t 1104.2 (trial 57's tail, Right held): running along the top
  (zone 5, y 3.8, z 6.0) at x 33.3 he entered **zone 7**; that frame
  0x3d → **0x57** (vy +0.7 → +2.1, then falling to −9.4 over 0.3 s), then
  **0x12** with `airborne` 1 at x 34.2, y 3.4, z 4.1, then **0x0b** (zone 8,
  then e) falling to the water, stick Right held throughout.
- limits, trial 2 (heading +x): 0x57 at 3.2 s, x 35, z 6.5, zone 7 → 0x12 at
  3.4 s (x 37, z 3.6) → 0x0b at 3.5 s → riding again at 4.1 s (x 37, z −3.1,
  zone 9) → 0x54 at 6.0 s (x 52).

Zones 7, 1, 8 and 0x10 appear in every live recording only at x ≈ 33–37,
z 3–6 (18, 18, 3 and 2 rows). *Inference*: zone 7 at the +x end of the top is
the lip / breaking section at Sebastian, and entering it is what launches
him (0x57 is the take-off, 0x12 the air, 0x0b the fall/landing); climbing
the face elsewhere does not. Not tested: what happens with more speed into
zone 7, or with a trick button held.

## Limits: riding out of the face (12 trials, 3 each way)

Hold a heading of −z (toward shore), +z (over the back), +x, −x for up to
25 s, steering only while standing.

- **Front (−z, toward the flat), 3/3**: he does not get out into the flat.
  z min −6.3..−9.0; instead he is carried +x like the coast (x 2–5 → 32–48)
  and dies at **x 32–48, zone 9/f**: 0x54 at 9.1, 12.8, 13.2 s (two pass
  through 0x24 at x 33–38 first). Respawn 0x04 at x 7, z −8.6.
- **Back (+z, over the top), 3/3**: climbs to z 7.0–7.7 (zone b/5) and
  **never gets over**: 0x53 (bogged) at 1.3–1.4 s back down at z 2.2–2.6
  (zone e), 0x54 at 1.9–2.0 s at z −3.8..−4.7. Respawn at 5.7–5.9 s.
- **Right (+x), 3/3**: reaches x 35–38 by 3.2–3.9 s. Once launched (zone 7,
  above); twice bogged (0x53) at x 37–38, zone 9, then 0x54 at x 35–36
  0.7 s later. Wipe-out x 35–52, zone 9.
- **Left (−x), 3/3**: no wipe-out in 25 s. He is **slowed to a crawl**
  (speed median 1.5–1.8 u/s) and stops at x −8.8, −10.4, −11.2, sitting at
  the top (zones 5/b alternating, z 6.3–8.3) while held into −x.
- *Inference*: the −x end is a soft wall (the rider is slowed to a stop
  around x −9..−11), the +x end (zone 9 past x ≈ 33–40) and the flat are
  where the game kills him, and there is no way over the back.

## Census

Every action key in every situation, recorded with the rider held at each
frame (`coverage_real.py`; snapshots `captures/compare/snap/coverage_*.snap`,
trials in `coverage_*.cells.json`), plus every earlier snapshot; tables in
`captures/compare/census.md` (`census.py`, 26 files). Default surfer and
board, free surf. Measured unless marked *inference*.

### How the matrix was run (measured)

- **The step is pinned.** The rider's RK4 step `h` (`body+0x80`) is the
  frame's wall-clock elapsed time, clamped to 0.1 s at `0x5100e4..0x510112`
  and handed down by argument; `0x4a3390` copies it to `0x6e222c`, whose
  address occurs once in the whole file (`kspsOLD.exe`, raw byte search),
  in the write at `0x4a33a5` (capstone); no pointer to it in `.data`. Writing 1/60 into `0x6e222c` at
  each stop changed nothing (`body+0x80` 0.020..0.033 over 120 frames, 0/120
  equal to 1/60): the write is overwritten before the rider runs. Instead
  `coverage_real.HPin` patches the clamp in memory (both clamp loads read
  `0x62f94c` = 1/60, the `jne` at `0x51010c` NOPed): `body+0x80` = 1/60 on
  299/300 held frames in the test (one 0) and on 55,800/55,800 rider records
  of `coverage_trestles_1`. The clamped elapsed also feeds the session
  update's other callees (`0x4b68a0` on `0x6e2a68`, the state handlers at
  `0x516840`, `0x514770`, ...) and the 64-bit tick counter `0x6e2238`
  (`elapsed × 10000`, read at `0x51bbb2`, `0x57b198`, `0x57d924`), so the pin
  fixes all of those at 1/60 too, not only the body. Restored on detach,
  including a detach by SIGINT/SIGTERM or at exit (the pin is a gamectl
  detach hook, run while the game is still held); a pin left by a killed run
  is undone by `gamectl.py --recover`, `coverage_real.py --unpin`, or the next
  run's `HPin`, which restores the originals first (`test_hpin.py`, offline,
  against a fake `/proc/<pid>/mem`).
- **Placement.** `place()` writes back, at a stop, the player object
  (`0x1a54` bytes), the body (`0xc0`), both node matrices and the 13 wave
  globals from a record of the same session. Proof (`--prove`): a standing
  frame N and N+1 recorded, 45 frames ridden, N written back, one step: node
  and body position equal to N+1 exactly (|d| = 0) in 5/5 trials (states 2,
  2, 56, 2, 4a). Player words that still differ on that frame: 42-43 words
  inside the wave-query records `0x488..0xadb` (scratch the query rewrites)
  and `0x11ec`. Not reproduced by the regions: the stand-up (state 2): written
  back mid-stand-up, the game went to 4a on the next frame where it had stayed
  in 2; with all globals restored as well the first frame matched but the 2 →
  4a switch came at a different frame in the two runs. So state 2's timer lives
  in neither the regions nor the image's globals (*inference*: a heap object,
  e.g. the animation). 320 Sebastian trials (`coverage_sebastian_1`,
  `start_state` 2 in the cells file) started there before this was found; the
  later runs exclude state 2 as a start. Also measured: two placements of the
  same standing frame minutes apart differ by ~0.01 on the first frame (the
  wave stage `0x90e0b8` moves on with state outside the 13 globals), so in
  standing situations trials of different keys are not exact repeats of each
  other; prone, airborne and zone-7 trials are (identical frames for keys with
  no effect).
- **Situations** (`coverage_real.situations`): lying = prone state 4/5,
  paddling = state 6 or Up held ≥ 20 frames, standing = not 4/5/6/2/0x54 and
  not airborne; slow < 4, fast > 10 units/s (body velocity); mid-turn = Left
  or Right held ≥ 18 frames; climbing = velocity z > 2 and z > 2; zone7_top =
  zone 7; air = airborne byte and not 0x54 (rising/falling by velocity y);
  tube = zone 1 while standing (so not in 54, 2 or airborne). Library
  frames come from a random-arrow ride of the same session, and the rare ones from a hunt (placed standing frames steered on
  yaw toward +x, 60 attempts). Each trial: place, hold the modifier, press the
  key for 15 frames, record 30 frames.

### Trials per cell

8 keys × 5 modifiers (none, Left, Right, Up, Down) per situation, 5 trials
per cell, both directions of travel (nose ±x) where the library had both.
"Reached" = the placed frame was still in the situation (lying + Up counts as
paddling, so those 40 lying trials, 8 cells, never count as reached).
"Reached" is generous by construction: `trial()` hands `situations()` a held
count of 99 frames for every arrow in the modifier, so a placed prone frame
with Up held counts as paddling and a placed standing frame with Left or
Right held counts as mid-turn on the first frame, whether or not the rider
had been paddling or turning before the placement.

| situation | Sebastian | Trestles | Wave House (INDOOR) |
| --- | --- | --- | --- |
| lying | 200 (160), −x only, all from state 4 | 200 (152), −x only | 200 (152), −x only |
| paddling | 200 (176), −x only | 200 (192) | 200 (192) |
| standing slow | 200 (200), 120 from state 2 | 200 (200) | 200 (152) |
| standing fast | 200 (168) | 200 (192) | 200 (168) |
| mid-turn | 200 (200), 120 from state 2 | 200 (200) | 200 (200) |
| climbing | 200 (200), 80 from state 2 | 200 (184) | 200 (200) |
| zone 7 near the top | 200 (200), +x only | 200 (160) | 200 (200), +x only |
| airborne rising | 200 (200) | 200 (200) | 200 (200) |
| airborne falling | 200 (120) | 200 (160) | 200 (160) |
| tube (zone 1) | 200 (0): one library frame (state 59, airborne byte 0); placed, it went to 54 | **not reached**: zone 1 only in 54 | **not reached**: zone 1 only in 54 |

Totals: 6,000 trials (Sebastian 2,400 = 1,200 + 800 + 400 incl. the
superseded lying/paddling run, Trestles 1,800, Wave House 1,800).

**The tube.** Zone 1 does occur in the recordings, but never while riding:
`coverage_trestles_1` has 1,680 zone-1 rider records, all state 54;
`coverage_wavehouse_1` 744, all 54; `coverage_sebastian_2` 2,280 in 59
(airborne byte 1) and 800 in 54 (the libraries likewise: 54, plus at
Sebastian 38 frames of 59 with the airborne byte 1 and one with 0). So zone 1 is seen only during a wipe-out (54) or the
airborne 58 → 59, both of which `situations()` excludes from "tube". The one
Sebastian library frame counted as tube was state 59 with the airborne byte
0; written back, it went to 54 on the placed frame, so none of its 200
trials was in the tube. *Inference*: zone 1 is where the lip comes down;
riding into it standing (a tube ride) was never produced by the random
library ride or the hunt.

**Cells not reached**: the tube on all three beaches (above); **Bells**
(not unlocked: the beach map's lock test was found, `0x46be32..0x46be44` reads a per-entry
byte at `map+0x2d8+24*i`, but the map object was not located in the heap in
the time given, and the profile was not edited); **a left-breaking beach**
(not identified: Sebastian, Trestles and Wave House all carry the wave flag
`0x952a20` = 1 and a negative `rw_vel`, and at both Sebastian and Trestles
zone 7 lies at the +x end and the rider drifts +x, so none is the mirror of
another in game coordinates; the HUD arrow at Trestles points left —
*inference* only). Lying at Sebastian started only from state 4.

### States seen

42 state ids (census.md "States"). Live (Sebastian, Trestles, Wave House):
4 lying after a respawn (zone e), 5 lying in the wave, 6 paddling, 2 the
stand-up (median dwell 82 frames), 4a riding straight, 1c / 3d turning
left / right, alternating with 32 every 1-2 frames, 47 → 4e (Down held), 53
bogged, 54 wiped out (median dwell 222 frames, then 4), 24, e, 11 (after a
landing), 23 / 1d / 3e / 2f (J), 29 / 2a (F while turning), 25 (airborne after
23/1d/3e/2f), 57 take-off in zone 7 → 12 airborne → b falling → 11, 58 → 59
(airborne, zone 1/b; 13 entries, held up to minutes in the coverage
placements). Only in the demos (no live key produced them): 1, a, c, 14, 17,
18, 35, 38, 39, 3c, 42, 43, 46; 4c and 4f are in the demos and at Wave House.

### What each action key does (measured from the transitions)

Counts are presses by outcome within the 30 recorded frames (census.md "Keys")
or trials per start state (`coverage_*.cells.json`); the transition table
counts transitions, so the two differ where a press ends in a chain.

- **F**: from 6 (paddling) → 2 → 4a, the stand-up (100 presses); from 4 (the
  respawn) mostly nothing in 30 frames (155 presses) or → 6 (55, with Up
  held), and → 2 on 7 presses and → 5 on 7 (the transition table has 4 → 2
  five times: F ×4, F+Up ×1); while turning, 32 → 29 (F+Left) and 32 → 2a
  (F+Right), also 4a → 29 / 2a; 4a → e (19). From 4c (Wave House) → 4f
  (10/11, like M and N below).
- **J**: 4a → 23, 1c → 1d, 3d → 3e; then 1d / 3e ↔ 2f while J and the turn
  are held, 2f → 23; 23 / 2f → 25 (airborne, 58 + 24 times) or 23 → 12
  (31) once J is let go; 23 → 4a under Up (32). From 2 (the stand-up,
  Sebastian placements) J ends it, 2 → 4a, on 19/40 trials against 2-5/40 for
  every other key (those starts are suspect: state 2 is not reproduced by
  placement, see above).
  *Inference*: J is the jump (ollie); 25 is its air.
- **G, N, M** have a state of their own from **4c** (Wave House, the only
  beach with 4c starts; 11 trials per key): G → 4e 11/11, N → 4f 11/11,
  M → 4f 11/11 (and F → 4f 10/11), where C, J, KP7 and KP9 give no change or
  54 (C 6 / 5, J 9 / 2, KP7 7 / 4, KP9 8 / 3). The census transitions agree:
  4c → 4e ×11, all with G held; 4c → 4f ×43 (demo ×8, F ×11, N ×12, M ×12,
  with any arrows); one placement from 32 that went to 4c under the other
  keys went to 4e under G.
  *Inference*: 4c (reached through Down, 47 → 4c) is a stance from which G, N
  and M start tricks 4e / 4f.
- **C, KP7, KP9**: no state of their own in any situation on the three
  beaches within 30 frames. In every other start state (4, 4a, 1c, 3d, 32,
  6, 5, 47, 4e, 57, 12, b, 59, 54; 32 apart from that one trial) G, N and M
  also give only what C gives:
  the turn and riding outcomes (e.g. 3d → 32, 1c → 32, no change), and in the
  prone, airborne and zone-7 trials their 30 frames are identical to C's (the
  1c / 3d cells show KP7, KP9, M, N with 2-5 more "no change" than C and G;
  *inference*: the spread of standing placements, which do not repeat).
  *Inference*: the remaining tricks need a state the placements did not give
  (the demos' trick states 14, 17, 35, ... were not reached), or a longer
  hold.
- **Left / Right**: 4a → 1c / 3d (743 / 388 presses), the turn.
- **Up**: 4 → 6 and 5 → 6 (paddle); standing, no state of its own.
- **Down**: 4a → 47 → 4e or 4c; 4e then → 54 (21) or 4c (12).
- **Zone 7** at the top: 57 → 12 (the launch) on every trial at Sebastian
  whatever the key; at Wave House 57 → 54 on 60 % and 57 → 12 on 40 %.
- Airborne (12, b, 59): no key changed the state within 30 frames.

## The real game against itself

`repeat_real.py` (Sebastian, h pinned, fixed step on): stand the rider up,
wait for steady riding (state 4a), save the condition (regions as
`place()`, plus with `--data` the image's writable globals `.data`/`.data1`,
6.8 MB), then for each of 2 runs write it back and play the same key script
for 20 s. Logs `captures/compare/repeat_*.log`, runs
`captures/compare/repeat_*/run*.snap`. Distances are node positions.

| script | condition | first frame vs the saved next frame | parts by 0.01 | 0.1 | 1 | 5 | states first differ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 20 s coast (no keys) | regions + `.data` | positions and state equal; player 42 / 12 words, globals 3,522 / 2,918 words differ (run 0 / 1) | 11.27 s | 11.27 s | 11.27 s | 11.27 s | 11.27 s |
| 20 s steered (Left 0.5 s / none 0.67 s / Right 0.5 s / none 0.67 s) | regions + `.data` | positions and state equal; player 42 / 36, globals 2,765 / 2,255 | 17.82 s | 17.82 s | 17.82 s | 17.82 s | 17.82 s |
| ride into a wipe-out (Right 1.5 s, then Up) | regions + `.data` | positions and state equal; player 42 / 36, globals 3,215 / 2,397 | never in 20 s | never | never | never | never |
| 20 s coast | regions only | run 0 positions equal (player 42 words differ); run 1 off by 0.013 (player 221, body 13, node 7, node2 10, wave 1 words) | 0.00 s | 0.97 s | 9.88 s | 11.50 s | 8.93 s |

"Positions and state equal" means node position, body position and the state
id, |d| = 0 against the saved next frame; it does not mean the frame repeats.
Counts are from the logs (`repeat_coast.log`, `repeat_steer.log`,
`repeat_wipe.log`, `repeat_coast_regions.log`).

- **The brief's step was not met.** The brief asked, where the first frame
  after the write does not repeat, to list the differing words and extend
  Task 3's region table until it does. That was not done (ruling: the region
  table stays as it is; this section records the gap instead). Repeatability
  came only from writing back the whole of `.data`/`.data1` (6.8 MB) on top of
  the regions. With the regions alone the first frame of the second run was
  already 0.013 off with 221 player words differing. And even with `.data`
  restored the first frame is not the saved one beyond positions and state:
  42 player words differ in run 0 and 12 / 36 / 36 in run 1 (coast / steer /
  wipe-out; all of them inside the wave-query records `0x4dc..0xadb`, the
  scratch seen in the placement proof), and 2,255..3,522 words of the
  restored globals differ from the saved next frame's. Among them are text strings at
  `0x7bb478`: `ALL_W_1_F_TUM` vs `KS_BASS_STAND_3` (coast run 0) and
  `TRY PADDLING FORWARD` vs `160` (wipe-out), and more animation names at
  `0x79a798` (`BOARD` vs `KS_BASS_STAND_3`) and `0x7b5f38`
  (`ALL_LIE_PADDEL_1B` vs `160`). *Inference*: those are written each frame
  from heap objects (animation, HUD) the regions and `.data` do not hold.
- With `.data` restored the two runs stayed **identical in state and within
  0.002 in position until a respawn that came at different frames**. Coast:
  both runs wiped out at frame 568 (9.47 s) and moved together through the
  wipe-out (≤ 0.0016 apart); run 1 respawned (54 → 4, at x 7.1, z −8.7) at
  frame 676, run 0 at 824: the jump is the respawn teleport, so all four
  thresholds part at once, at the first respawn. Steered: both wiped out at
  frame 462 and respawned together at 684 (the first respawn matched), wiped
  out again together at 978, and parted at the second respawn: run 1 at 1069
  (17.82 s) while run 0 was still in 54. The wipe-out script wiped out at 221
  and 860 and respawned at 455 and 949 in both runs: never parted in 20 s.
  *Inference*: the respawn delay is timed by something neither the regions
  nor `.data` hold (wall clock, or a heap timer); with matched respawns the
  runs stay together.
- Regions only (run 0 written back at once, run 1 20 s after the save): the
  wave stage `0x90e0b8` has moved on by run 1, its first frame is already
  0.013 off and the runs drift apart steadily: 0.1 by 1 s, 1 by 10 s.
- Restoring the globals from a condition saved by an *earlier* attach (the
  game ran unheld in between) hung the game (no frame after the write; it had
  to be restarted), so `--data` refuses `--condition`.

**Yardstick** (finish line 2): from a condition restored with the regions
*and* the whole of `.data` (not with the regions alone), the real game
repeats itself in state and within 0.002 in position until a respawn falls on
different frames in the two runs: at the first respawn in the coast (11.27 s),
at the second in the steered ride (17.82 s; the first, at 11.4 s, matched),
and never in 20 s in the wipe-out run, whose two respawns coincided. With only
the rider and the 13 wave globals restored it parts by 0.1 in ~1 s and by 1
in ~10 s.

## Not done / still unknown

- The planned launch matrix (4 angles × 4 input modes × 2 approaches × 2
  directions × 2 reps = 112) was stopped after 16 trials once it was clear
  climbing never launches; the lip probe replaced it.
- Launch conditions are from 2 events only; speed/angle into zone 7 and
  button-held variants are untested.
- The top-of-face behaviour in the lip probe (aimed −x, carried to +x;
  aimed +x, no progress) is unexplained.
- Held-turn speeds are mostly 6–15 u/s; few clean trials below 4 u/s.
- Goofy stance and other surfers: not tested. Other beaches: Trestles and
  Wave House in the census only (above); Bells and the rest locked.

## Free run, plan 2

`freerun` (`crates/ksps-formats/examples/freerun.rs`, logic in
`engine/freerun.rs`): from each record in state 0x4a the rebuild is seeded
once, then carries its own prediction forward through consecutive records that
stay in 0x4a/0x1c/0x3d/0x32, driven by each next record's inputs, `h`, wave
globals and the previous record's buttons, with the ported query (no oracle).
Output `captures/compare/freerun.md` (gitignored). Body position, rebuild vs
real; runs that never part count at their length (censored).

| recordings | runs | length p50 | reached 0.01 | 0.1 | 1 | 5 |
| --- | --- | --- | --- | --- | --- | --- |
| 5 `query_*` files (Sebastian 2, Trestles, Wave House 2) | 79 | 3.97 s | 8 | 6 | 2 | 2 |
| `query_sebastian_long_1` alone | 8 | 24.92 s | 5 (p50 12.83 s) | 5 (18.08 s) | 2 | 2 |

- The median run never parts: the rebuild stays within 0.01 of the real body
  for the whole of a typical 3-5 s run. Where it does part, in the longest
  recording (Sebastian, 25 s runs), the median is 12.83 s to 0.01 and 18.08 s
  to 0.1, against the real game's own 11.27 s (coast) and 17.82 s (steered)
  to every distance.
- What ends runs: the real rider leaves the ported states (75 of 79), the
  rebuilt rider leaves them first (2), the recording ends (2). No run was cut
  by a skipped pair or a missing setup.
- `fm_ride.snap` has no `wave2` region and is skipped.

## Free run, plan 3

`freerun` steps every state `step::ported` knows (riding, limits, take-off),
carries the rebuild's own animation controller forward (`step_with_timers`,
oracle `None`), crosses a real `0x54 -> 4` respawn pair as one ordinary step
(the respawn's `h = 0` replaced by record N's), and seeds three ways: at a
`0x4a` record (plan 2), at the state-4 record right after a respawn pair
(`Respawn`), and at the first `0x54` record of a wipe-out (`Wipe`).
When the seed record has no `timers` region (every `query_*` file) the
controller is built by rule: TAKEOFF.md 3.5/3.6 for a respawn (the get-up
clip `0x144` after wipe clip `0x142`, else `0x147`, `t = h`); for a wipe
seeded on the crash record, nothing (its mode-3 entry has not run, so the
first step sets wipe clip 0). Every limits clip call builds the controller
with its own blend, loop flag and root (LIMITS.md 3.6). Output
`captures/compare/freerun3.md` (gitignored). 9 files (4 `takeoff_*`, 5
`query_*`), 331 runs.

| seed | files | runs | length p50 | parts by 0.01, p50 per file | by 5, p50 per file | respawns crossed |
| --- | --- | --- | --- | --- | --- | --- |
| 0x4a | 5 `query_*` | 14 | 26-123 s | 22.6, 16.4, 4.2, 6.8, 8.7 s | 25.8, 17.9, 4.9, 14.8, 12.4 s | 22 |
| 0x4a | 4 `takeoff_*` | 94 | 0.32-0.45 s | censored | censored | 0 |
| respawn | 5 `query_*` | 13 | 30-127 s | 12.8, 15.1, 9.9, 11.0, 9.9 s | 26.6, 34.4, 26.7, 12.8, 10.7 s | 20 |
| respawn | 4 `takeoff_*` | 96 | 4.5-5.0 s | censored | censored | 0 |
| wipe | 5 `query_*` | 16 | 23-130 s | 3.9, 1.2, 1.0, 3.9, 3.7 s | 3.9, 40.8, 12.6, 3.9, 8.7 s | 24 |
| wipe | 4 `takeoff_*` | 98 | 5.0-5.5 s | censored | censored | 96 |

(Files in the order Sebastian 1, Sebastian long, Trestles, Wave House 1,
Wave House 2.)

**Respawns crossed.** The rebuild now gets through a wipe-out on its own:
162 real respawn pairs were crossed with the rebuild in state 4 after.
Offset = the rebuild's `0x54 -> 4` frame minus the real one, for each run's
first respawn:

| seed | files | first respawns | on the frame | other offsets (frames) |
| --- | --- | --- | --- | --- |
| wipe, at the crash | 5 `query_*` | 16 | 10 | +1 ×2, +2 ×2, +3, +5 |
| wipe, 30 records before the respawn (recorded controller) | 4 `takeoff_*` | 96 | 96 | |
| 0x4a | 5 `query_*` | 14 | 7 | -38, -1 ×2, +1, +18, +41, +571 |
| respawn | 5 `query_*` | 8 | 5 | -1 ×2, +41 |

The `takeoff_*` wipe seeds start in phase 5 (the files keep only the last 30
records of each `0x54`), so they test the last clip and the respawn, not the
chain. The `query_*` crashes test all of it: 10 of 16 exact, the other six
1-5 frames late. In those six the rebuild is still in phase 0 when the real
rider enters phase 3, so the computed water entry (the pelvis bone's height
against the surface) fires late; the cause is not found (the one-step entry
test agrees on 877 of 879 pairs, LIMITS.md 3.5). Respawns later in a run
come after a whole ride the rebuild has drifted through, so their offsets
(spread over -221..+571 frames) measure the ride's divergence, not the
wipe-out. The `takeoff_*` runs seeded at `0x4a` or at a respawn never reach
a crash: each file has a frame gap before every wipe-out.

- The respawn-seeded runs used to part at about 2.4 s on every `query_*`
  file. That was the respawn seed, not the get-up or the paddle: the
  controller was built from the last wiped record's `0x18d4`, which still
  holds the previous wipe-out's get-up clip (the respawn frame rewrites it),
  so a `0x147` get-up got `0x144`'s 2.6 s and state 4 outlasted its 141
  frames. With the TAKEOFF.md 3.5 rule they part at 10-15 s per file to
  0.01, the same order as the `0x4a` seeds and the yardstick (11.27 s coast,
  17.82 s steered).
- Before this wave, 0 of 84 respawn pairs were crossed: without a recorded
  controller no clip ever finished, and the rebuild sat in the wipe-out until
  the 50 s limit.
- What ends runs (331): skipped pair 152 (frame gaps and pauses in the
  `takeoff_*` files), the real rider enters an unported state 139 (mostly
  0x29 and 0x2a, the F-turn riding states: handlers `0x4d1427` / `0x4d12a2`, written only by `0x30` at `0x4d1296` / `0x4d1252`), the rebuild enters an
  unported state 21 (the `chain to` notes), recording ended 19.
- Oracle or unported paths touched, runs / steps: flight orientation
  (FUN_004d5bc0 on the body) 44 / 5477; pelvis query row window 33 / 1504;
  pelvis bone with no pose 37 / 1449 (the fading clip of a seed's first
  blend is unknown, or the clip's root node is not the identity: `0x14b`,
  `0x14e`, `0x15a`, `0x161`, `0x162`); 0x47 ratio 20 / 1410; zone-7 keel
  27 / 455; wipe phase 1 (FUN_004c8f40) 16 / 748; 0xe settle and collision
  test 8 / 250; chains to 0x29 / 0x2a / 0x2f / 0x57 / 0x58 / 0xf 21 / 21.
  Every one keeps the record-state value or skips the step's effect, so they
  are the likely sources of the parting; none stops a run by itself except
  the chains (RebuildLeft).

## Playing the engine

`target\release\ksps-viewer.exe BEACHES/SEBASTIA.ST2` (also `TRESTLES.ST2`,
`INDOOR.ST2`, the Wave House) drives the rider from `engine::Session`:
the ported timeline, step and respawn, with the wave drawn through the ported
breaking line. `KSPS_OLD_RIDER=1` restores the old rider model. `KSPS_SEED=n`
fixes the seed, `KSPS_INPUT_REPLAY=<csv>` scripts the inputs (columns
`ticks,stick_x,stick_y,buttons`, `stick_y` -1 for up), and `KSPS_CAPTURE*`
captures frames. The overlay shows the state, the clip, the inputs and the
session notes; F1 shows the control table.

Controls (the real game's key set 0 and a pad):

| bit | PlayStation | Start.exe slot | key | pad |
|---|---|---|---|---|
| stick | stick | Speed Up / Stall / Turn L / R | arrows | left stick, d-pad |
| 0 | Triangle | Floater (stand-up while paddling) | KP8 | Y |
| 1 | Cross | Jump | KP2, Enter | A |
| 2 | Circle | Grab Turns | KP6, Esc | B |
| 3 | Square | Carve/Snaps | KP4 | X |
| 4 | L1 | Spin Left | Delete | LB |
| 5 | R1 | Spin Right | PageDown | RB |

Up paddles. Hold Triangle while paddling to stand up. The right stick swings
the chase camera.

### What plays

Paddle (6), lie still (5), stand-up (2), standing (0x4a), riding (0x1c, 0x3d,
0x32), the F-release jump (0xe), bogging (0x53), duck dive (0x47), the
wipe-out (0x54) and the respawn get-up (4), with the wave restarting at each
respawn. The pick states `0x32` chains into (0x2d, 0x33, 0x26, 0x27, 0x30,
0x31) are stepped too: a frame can end in 0x30. The chase camera follows the
board, and eases onto the rider node during a wipe-out (the rider ends 10 to
60 units from the board).

The beaches with a session. The timeline port was checked on the three
recorded ones (SEBASTIAN, TRESTLES, INDOOR, the Wave House); the others play
with "timeline unchecked on this beach" in the overlay. Each of these soaks
6000 ticks clean (seed 1, both policies: no panic, no NaN, no state held
past 120 ticks): PIPELINE, JAWS, KIRRA, KIRRA2, MUNDAKA, MUNDAKA2,
MAVERICKS, TEAHUPOO, BELLS, ANTARCTICA, COSMOS. `random_play_stays_finite_and_respawns`
runs PIPELINE with the three recorded beaches; the viewer test
`load_marks_unchecked_beaches` checks it is marked unchecked.

### What respawns as unported

A state the step does not port holds the rider, notes
`not ported: state 0xNN`, and the session respawns him after 2 s
(`UNPORTED_RESPAWN_TICKS` = 120 ticks, always exactly 120 in the soak).
Soak: `cargo run --release -p ksps-formats --example soak -- <Game/Data>
<BEACH> --seed n --policy random|surfer`, 36000 ticks (10 min) per run, 3 seeds
x 2 input policies per beach (18 runs, 648000 ticks). No panic, no NaN, no
state held past 120 ticks. Unported entries (episodes / ticks) summed over the
six runs of each beach:

| state | Sebastian | Trestles | Wave House | reading |
|---|---|---|---|---|
| 0x23 | 153 / 18317 | 79 / 9480 | 81 / 9720 | Crouching |
| 0x3e | 64 / 7616 | 30 / 3600 | 30 / 3600 | Turning(Left) |
| 0x1d | 67 / 8040 | 25 / 3000 | 31 / 3720 | Turning(Left) |
| 0x07 | 31 / 3720 | 23 / 2760 | 19 / 2280 | prone state 7 |
| 0x2c | 26 / 3120 | 15 / 1800 | 20 / 2400 | |
| 0x2a | 23 / 2760 | 12 / 1440 | 10 / 1200 | TailSlide(Left); by the binary the stick-right F-turn |
| 0x2b | 17 / 2040 | 6 / 720 | 8 / 960 | |
| 0x29 | 12 / 1440 | 12 / 1440 | 17 / 2040 | TailSlide(Right); by the binary the stick-left F-turn (`0x30` picks it when bucket(stick) < 0, `0x4d1205..0x4d1296`; turn direction 5) |
| 0x30 | 4 / 480 | 6 / 720 | 8 / 960 | |
| 0x2f | 5 / 600 | 1 / 120 | 2 / 240 | Turning(Left) |
| 0x56 | 0 | 365 / 43648 | 291 / 34758 | |
| 0x57, 0x58, 0xf | 0x58 1 / 120, 0xf 1 / 120 | 0x57 2, 0x58 4, 0xf 1 | 0x57 1, 0x58 5 | |
| total | 22% of ticks | 32% | 29% | |

Random play spends about a quarter to a third of its time held in an unported
state, mostly 0x23 and 0x3e/0x1d (the chains out of riding), 0x29/0x2a/0x30
(the tail-slide and snap states) and, with the paddle-biased policy on
Trestles and the Wave House, 0x56. A player who rides and carves meets them
less often. Each shows as `NOT PORTED` in the overlay.

Wipe-outs end 28 to 60 units from the board in the soak, so the camera
follows the rider through 0x54 (eased, with a faster spring); the rider is
small on screen at that distance.

### Known limits

- Beaches whose `.BEACH` ids do not load (CORTESBANK, GLAND, JEFFERSONBAY,
  CURRENSPOINT, BELLSNIGHT, GLAND2, JAWSBIG, MAVBIG, TEANIGHT, TEAEVE,
  OPENSEA) have no session; the viewer falls back to the old model and says
  so on stderr.
- The board is drawn at the body; the game draws it at the board node, which
  may differ by an offset.
- The rider is always Kelly Slater (surfer 3, `KS_` stand clips), even when
  the beach's demo casts another surfer.
- The wave shows a faceted fold while it builds (the breaking line sampled at
  72 columns).
- Key set 1, Cash In Combo (KP0) and the pause key are not mapped.

## Plan 5 join: hand-overs and the 10-minute soak

Commit base `1b1127d` (all four plan-5 ports landed: fturn 0x29/0x2a/0x2b/0x2c,
jturn 0x1d/0x3e/0x2f/0x23, the duck dive 0x07 and the late take-off 0x56).

### Hand-overs (`cross_family_chains`)

`python tools/compare/checks/chains_plan5.py` runs the `handover` example
(the engine's `step`, as `stepcheck` scores it) over `snap/*.snap`,
`plan5_*.snap` and `repeat_*` (68 recordings, 376597 scored pairs, 42874 state
changes) and keeps the state changes that cross a family boundary and touch a
plan-5 state. Next state predicted from record N plus the step's inputs
(measured):

| kind | pairs | next state agrees |
|---|---|---|
| exit (plan 5 -> another plan-5 group, ride, limits, takeoff) | 329 | 329 (100 %) |
| entry (ride, limits, takeoff -> plan 5) | 599 | 599 (100 %) |
| mode 6 (jturn -> 0x25 / 0x12, not ported; not gated) | 253 | 253 named (100 %) |
| plan 5 -> any other unported state | 0 | - |

Gate 928 / 928 = 100 %. ORACLE-FED: 690 of the 928 gated pairs come from
records with no `wave2`, so their step reads the query outputs (zone
included) from record N+1; the 238 that took no oracle read also agree. Other
oracle reads in these pairs: `jump_settle` 29, `flight_orientation` 6,
`pelvis_bone` 2. The 4 `0x56 -> 0x54` pairs are all from `plan5_extra_1`, a
FORCED 0x56 entry (the live tool wrote the state); no natural `0x56` exit and
no `0x07` exit is recorded in a scored pair. Mode-6 hand-overs: the engine
names 0x25/0x12 in the same step every time; their position and speed are
not scored (p95 0.26 units, 70 % speed: mode 6 does not run).

### Soak

`cargo run --release -p ksps-formats --example soak -- <Game/Data> <BEACH>
--ticks 36000 --seed n --policy random|surfer`, seeds 1-3, both policies, 18
runs of 10 minutes (648000 ticks). No panic, no NaN, no unported state held
past 120 ticks (then the session respawns him).

| beach | ticks | NaN | unported % (all) | random | surfer | unported states, episodes / ticks |
|---|---|---|---|---|---|---|
| SEBASTIAN | 216000 | 0 | 14.0 | 11.7 | 16.3 | 0x25 165 / 19687, 0x12 79 / 9480, 0x58 4 / 480, 0xf 3 / 360, 0x57 2 / 240 |
| TRESTLES | 216000 | 0 | 9.6 | 8.6 | 10.6 | 0x25 96 / 11520, 0x12 60 / 7200, 0x58 14 / 1680, 0x57 2 / 240 |
| INDOOR | 216000 | 0 | 8.8 | 8.1 | 9.6 | 0x25 104 / 12480, 0x12 42 / 5040, 0x58 10 / 1200, 0x57 2 / 240, 0xf 1 / 120 |

INDOOR is the Wave House. Against the plan-4 soak (22 % / 32 % / 29 %) every
plan-5 state now steps; what remains held is mode 6 (0x25, 0x12: 91 to 96 %
of the unported ticks on each beach) plus a few 0x58, 0x57, 0xf entries.
Target < 10 %: Trestles (9.6 %; 10.6 % with the surfer policy) and the Wave House
(8.8 %) pass over their six runs; Sebastian does not (14.0 %,
16.3 % with the surfer policy), and all of its excess is 0x25/0x12. Without
mode 6 the share is 0.5 % (Sebastian), 0.9 % (Trestles), 0.7 % (Wave House).
Mean stay per entry in the soak: 0x07 166 ticks, 0x56 51, 0x23 44, 0x2c 43,
0x2b 38, 0x29 33, 0x2a 29, 0x1d 5, 0x3e 5, 0x2f 1.

## Plan 6 join: mode 6 hand-overs, the 10-minute soak, the spin keys

Commit base `aa55caa` (lanes A, B and C landed: flight 0x25/0x12/0x11 with
the spin controller, flip 0x58/0x59/0xb/0xc/1 with ride.rs's clean-landing
stub, the carried items). The landing tests (task B4) are not ported.

### Hand-overs (`cross_family_chains`)

`python tools/compare/checks/chains_plan6.py` runs the `handover` example
over `snap/*.snap`, `plan5_*.snap`, `plan6_*.snap` and `repeat_*` (117
recordings, 53698 state changes) and keeps every state change with record N
or N+1 in mode 6 (or an air state on either side). Next state predicted from
record N plus the step's inputs (measured):

| kind | pairs | next state agrees |
|---|---|---|
| entry (mode 5 / ride -> 0x25, 0x12, 0x58) | 785 | 785 (100 %) |
| within mode 6 (0x25 -> 0xc / 1, 0x12 -> 0xb / 1, 0x58 -> 0x59, 0xb / 0xc / 0x59 -> 0x11, 0xb / 0xc <-> 1) | 1810 | 1782 (98.45 %) |
| exit (0x11 -> ride / limits, air -> 0x54) | 419 | 372 (88.78 %) |
| exit into an unported state (-> 0x57) | 19 | 19 (100 %) |
| from an unported N (0x57 -> 0x12, mode 2; not gated) | 502 | 0 |
| FORCED (`plan6_force5e`, `plan5_extra_1`; not gated) | 8 | 0 |

Gate 2958 / 3033 = **97.53 %, below the 99 % target (exit 1)**. Every miss
needs a piece no lane has ported (FLIP.md 10, 11):
- landing test (LANDING.md, task B4), 47: touchdowns that crash, `0x1`,
  `0xb`, `0xc`, `0x25` -> `0x54`; ride.rs's stub lands them clean, so the
  engine stays airborne or goes on to `0x11`.
- trick inputs `FUN_004f1c30` (they set `0x1827`) and state 1's clip logic,
  28: `0xb` / `0xc` / `0x12` -> `1` (the engine never enters state 1
  without the trick flag) and `1` -> `0xb` (the trick's end).
Without those 75 the rest agree, 2958 / 2958. Every flight -> flip
hand-over across the A/B file boundary (`0x25` -> `0xc` 189, `0x12` ->
`0xb` 806, `0xb` / `0xc` / `0x59` -> `0x11` 520) agrees. The 502
`0x57 -> 0x12` pairs are one looping sequence in `coverage_sebastian_2`
(0x57, mode 2, re-launching every ~30 frames); 0x57 is not ported.
ORACLE-FED: 1095 of the gated pairs took a record-N+1 read, nearly all the
query outputs of records with no `wave2` (1062); `clip_blend_done` 687 (the
0x12 blend without a `timers` region), `query2_point` 364, `pelvis_bone`
110, `clip_finished` 103.

### Soak

`soak <Game/Data> <BEACH> --ticks 36000 --seed n --policy random|surfer`,
seeds 1-3, both policies, 18 runs of 10 minutes (648000 ticks); full output
in `captures/compare/soak-plan6.md` (untracked). No panic, no NaN, no
unported state held past 120 ticks.

| beach | ticks | NaN | unported % (all) | random | surfer | plan 5 | unported states, episodes / ticks |
|---|---|---|---|---|---|---|---|
| SEBASTIAN | 216000 | 0 | 0.78 | 1.00 | 0.56 | 14.0 | 0x57 10 / 1200, 0xf 4 / 480 |
| TRESTLES | 216000 | 0 | 1.33 | 1.22 | 1.44 | 9.6 | 0x57 22 / 2640, 0xf 2 / 240 |
| INDOOR | 216000 | 0 | 1.39 | 1.56 | 1.22 | 8.8 | 0x57 22 / 2640, 0xf 3 / 360 |

Target < 3 % met on every beach. Mode 6 now steps throughout; what remains
held is `0x57` (mode 2; AIR.md 6.2 names its arm's level-out; recorded entries from `0xb`, `0xc`,
`0x11`, `0x59`) and `0xf`. Air states' entries / ticks over the six runs
(Sebastian; the other beaches alike): `0x25` 159 / 3816 (24 ticks each, the
hop clip), `0x12` 69 / 414, `0xc` 159 / 3985, `0xb` 69 / 4366, `0x11` 222 /
6475, `0x58` 7 / 7, `0x59` 7 / 358; state 1 is never entered (the trick
inputs are not ported). ride.rs's clean-landing stub ran 228 / 208 / 189
times (Sebastian / Trestles / Wave House).

### Spin keys under the auto-yaw (`spin_keys_start_no_spin_under_auto_yaw`)

Session test in `engine/air/tests.rs`, from LIVE_NOTES.md (N/M): Spin Left
/ Right (`air::BTN_SPIN_LEFT` / `BTN_SPIN_RIGHT`) pressed and released
in turn
1. in `0x12` with the launch's type-4 auto-yaw running: `0x184c` stays 0,
   `0x1858` stays 4, `0x1878` stays set, and the button clock `0x1854`
   grows while a key is held and resets to 0 when none is;
2. in `0x25` with that controller carried in (FORCED: the rider re-seeded as
   `0x25`, base `0x25`): no spin starts;
3. in `0x25` from a session's J release (no controller): no spin starts and
   `0x1854` stays 0.
Passes: neither flight arm calls `spin_start`.

Finding (not fixed, `#[ignore]`d test
`spin_keys_start_no_spin_in_0xb_under_auto_yaw`): in `0xb` (after the same
`0x12` launch, auto-yaw active) the first N press starts a spin, `0x184c`
0 -> 1, type 0. Code path: `air/flip.rs` `air_after_jump` ->
`air_controls` -> `spin_start(0, ±1)` on the press edge (FLIP.md 3.3 step
5, `0x4d64e6` / `0x4d6539`). LIVE_NOTES.md says N/M start no spin in
`0xb` / `0xc` either, while AIR.md 6.2's census counts 100 recorded spin
starts (`0x1878` 0 -> 1, type < 4). The account and the live note
disagree; FLIP.md 3.3 also says "neither control is bound on the PC",
which AIR.md 6.2 and LIVE_NOTES.md contradict.

## Plan 7 join: every state change, the 10-minute soak, free runs, the played row

Commit base `8ad5409` (all plan-7 ports landed: the trick input and state 1,
`0x57` / `0xf`, the air fixes, the face and lip tricks). Lane outputs in
`.superpowers/lane/` of the join worktree; soak in
`captures/compare/soak-plan7.md` (untracked).

### The played row in the check tools (AIRFIX.md (e))

`stepcheck` and `handover` now load the step's tables from the played row,
not the recorded row word, wherever they differ
(`crates/ksps-formats/examples/common/played_row.rs`: per row word, every
25th record with a solved query is queried cold on each row's tables; a
word maps to another row only when that row reproduces strictly more
recorded surface points, ties keep the word). Reads record N's own fields
only. `--row-word` restores the old rule. Overrides are listed in the
scoreboard's Files section: 28 of the 46 `plan6_land_*` / `plan7_*` files
(all eight AIRFIX.md (e) files, 10 of 12 `plan7_face_*`, `plan7_land_seb_12b`
/ `_12scan`, 8 of 12 `plan7_spinkeys_*`), and over all recordings three
more, `plan6_hunt58_tre_1..3` (`_2` is split: rows 1 and 2 reproduce 4 and 6 of
11 samples, a mixed file the rule maps to row 2); none of the baseline set
(`snap/*`, `repeat_*`): its scoreboard is byte-identical to
`scoreboard-base-plan7b.md` in every table (scorediff: 34 rows, 0
regressions).

Re-scored over all 152 recordings (measured; recorded word -> played row):

| state | frames | next-state | pos p95 | speed p95 | verdict |
|---|---|---|---|---|---|
| 1 | 904 | 98.8 -> **100.0** (Sebastian 97.7 -> 100.0) | 0 | 0 | fail -> pass |
| 0x14 | 882 | 100.0 | 0.1281 -> 0 | 0.0027 -> 0 | fail -> pass |
| 0x35 | 637 | 100.0 | 0.0639 -> 0 | 0.0015 -> 0 | fail -> pass |
| 0x38, 0x3c | 153, 120 | 100.0 | 0.039 / 0.047 -> 0 | -> 0 | fail -> pass |
| 0x17..0x1b, 0x39..0x3b, 0x43, 0x44, 0x46 | 3504 | 100.0 | 0.03-0.13 | up to 0.06 | fail |
| 0x57 | 6994 | 100.0 | 0.6192 | 0 | fail (accepted: INDOOR rider node) |
| 0xf | 1023 | 99.9 | 0 | 0 | pass |

The face rows still failing come from one file: scored alone, every other
`plan7_face_*` file has no failing face row. In `plan7_face_seb_lip` the
first start's 23 trials (records 0-1862) are exact; from record 1863 (the
second and third starts) the recorded surface point matches no row's
tables (y off by 0.1-0.35, linear in the row): the write-back left that
file's wave state unlike any row, so no table choice can fix it.
`plan7_face_tre_away` / `_tre_highmarker` fail only `0x54` pos (0.6192, the
rider-node offset).

### Hand-overs (`cross_family_chains`)

`python tools/compare/checks/chains_plan7.py` runs `handover` over all
recordings (129 files that have state changes, 56123 lines) and gates every
recorded state change, any family (measured; next state from record N plus
the step's inputs):

| | pairs | next state agrees |
|---|---|---|
| all gated | 55960 | 55917 (**99.92 %**; recorded word's tables: 99.90 %) |
| state 1 entry / exit | 38 / 38 | 38 / 38 |
| 0x57 / 0xf entry / within / exit | 91 / 22 / 675 | 91 / 22 / 674 |
| face entry / within / exit | 102 / 37 / 40 | 102 / 37 / 40 |
| from an unported N (tube 0x4c / 0x4e / 0x4f, 0x48, FORCED 0x5e; not gated) | 121 | 0 |
| FORCED files (not gated) | 42 | 34 |

Gate >= 99.5 %: PASS. The 43 misses: 40 enter a state no port runs (the
tube 0x4e / 0x4c from 0x47, 0x4a, 0x32: 33; 0x48 from 0x4a, the D,D rule
deferred by ruling: 6; 0x4c 1 more), and 3 crashes the engine does not
make: `plan7_slide_seb_0xf` 6798 `0xf -> 0x54` and 7056 `0xe -> 0x54` (the
collision test `FUN_004ab790`, unported; the step notes it), and
`query_sebastian_long_1` 6424 `0x1c -> 0x54` (*inference*: the same
collision test). ORACLE-FED: 31006 gated pairs took a record-N+1 read,
nearly all the query outputs of records with no `wave2` (30646);
`clip_blend_done` 687, `clip_finished` 589, `pelvis_bone` 585,
`pelvis_query` 82, `duck_ratio` 77, `flight_query` 20.

### Soak

`soak <Game/Data> <BEACH> --ticks 36000 --seed 1..3 --policy random|surfer`,
18 runs of 10 minutes. No panic, no NaN.

| beach | ticks | NaN | unported % | plan 6 | state 1 | 0xf | 0x57 | 0x1a / 0x3b (face) |
|---|---|---|---|---|---|---|---|---|
| SEBASTIAN | 216000 | 0 | **0.00** | 0.78 | 19 / 291 | 5 / 96 | 9 / 153 | 23 / 1911, 32 / 2420 |
| TRESTLES | 216000 | 0 | **0.00** | 1.33 | 7 / 136 | 1 / 31 | 24 / 488 | 33 / 2741, 31 / 2363 |
| INDOOR | 216000 | 0 | **0.00** | 1.39 | 8 / 186 | 1 / 31 | 18 / 291 | 23 / 1858, 20 / 1489 |

(entries / ticks). Target < 0.3 %: met, but only because play never
reaches the tube. The column is not missing: the tube entry
(`engine/limits.rs`, duck dive, `FUN_004da400`) reads BEACHDATA column 40
with `float(40)`, and column 40 is an integer column (`%d`,
`beachdata::INT_COLUMNS`), so the read is always `None` and the step notes
`unported:tube entry (no BEACHDATA column 40)` (86 / 27 / 47 ticks)
instead of entering mode 7. The recorded tube states (0x4c, 0x4e, 0x4f)
therefore never appear, and the final review traces 33 of the 43 chain
misses to it. The read is left as is on purpose: fixing it alone would
send play into the unported tube states; it is carried with mode 7. Paths still
noted unported in play: `FUN_004ab790` (collision), the `0x47` ratio held,
the pelvis bone and row window, wipe phase 1.

### Free runs from each trial's start

`trialrun <snap>... --game <dir>` (new example): every run of at least 10
consecutive records in the 46 `plan6_land_*` / `plan7_*` files is seeded
in a `Session` from its first record on the played row's tables
(`with_table_row`) and ticked with the recorded inputs only.

| | trials | agrees |
|---|---|---|
| whole state sequence | 793 | 729 |
| touchdowns (rec 330, engine 328): same record | 330 | 320 |
| + same outcome, grade / crash code | 330 | 320 |
| state 1 entries + exits | 34 | 34 (0 extra) |
| 0x57 / 0xf entries + exits | 126 | 105 (21 extra in the engine) |
| face entries + exits | 179 | 179 (16 extra) |

Every `plan6_land_*` trial (112) agrees whole, touchdowns 105 / 105 on
record, outcome and grade (`_trick_cup`, `_trick12_gdown`: 34 / 34 state-1
events). The 64 trials that differ, by cause:
- 23 `plan7_face_seb_row1574`: the engine enters `0x5f` (+17 / +25) or
  `0x53` (+58 / +59) where the game stays in `0x4a`; the `0x5f` unlock
  test `FUN_00561e60` is unported and taken as true (carried from the L3
  review). All 16 extra face events are these.
- 13 (`plan7_slide_seb_0xf` 5, `plan7_spinkeys_seb_bj2` 4, `_bl2` 4): the
  `0x57 -> 0x12` launch one record early (+128 against +129); one-step
  chains on the same pairs agree, so the engine carries something the game
  writes differently in the trial (*inference*: the stats-bonus meter
  `0x1570` / `0x1574`, no writer ported, B2 carried item).
- 11: the tube (`0x4e`) or `0x48` entered by the game, not ported.
- 6 `plan7_face_seb_lip` (second and third starts): no row's tables
  reproduce the recording (above).
- 4 `plan7_slide_ind_0xf`: the take-off's recorded body jump in `0xe` (B2
  carried item) makes the `0x57` launch late; touchdowns 3 records late.
- 3 `plan7_face_tre_away` (+29): the game goes `0x4a -> 0x24`, the engine
  stays; not analysed.
- 4 `plan7_slide_seb_0xf`: the `0xf -> 0x54` and `0xe -> 0x54` collision
  crashes (`FUN_004ab790`), and two touchdowns one record early.
