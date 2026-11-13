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

## Not done / still unknown

- The planned launch matrix (4 angles × 4 input modes × 2 approaches × 2
  directions × 2 reps = 112) was stopped after 16 trials once it was clear
  climbing never launches; the lip probe replaced it.
- Launch conditions are from 2 events only; speed/angle into zone 7 and
  button-held variants are untested.
- The top-of-face behaviour in the lip probe (aimed −x, carried to +x;
  aimed +x, no progress) is unexplained.
- Held-turn speeds are mostly 6–15 u/s; few clean trials below 4 u/s.
- Goofy stance, other surfers and other beaches: not tested.
