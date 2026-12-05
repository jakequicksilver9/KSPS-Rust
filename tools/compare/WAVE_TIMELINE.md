# The wave timeline: clock, life, break stages, render columns

What one game frame does to the wave's own state: the 13 words the snapshot's
`wave` region holds, and the `wave2` words that change from frame to frame.
Read out of `kspsOLD.exe` (PE timestamp `0x3f40da1b`) with capstone, and
checked against `captures/compare/snap/query_*.snap` and `takeoff_*.snap`.
Prose and formulas only; the model is
`tools/compare/checks/timeline/timeline_model.py` and the checker
`timeline_check.py` beside it (section 7).

Every statement is **measured** (read in the binary, and where it says so,
checked against the recordings) unless it is marked *inference*.

Arithmetic: the x87 runs at 24-bit precision, so every `+ - * /` below rounds
to f32, in the order written. `ftol` (`FUN_00607c74`) truncates toward zero.
With that, the model reproduces the recordings bit for bit (section 7).

Names: the 13 `wave` words, in the snapshot's order (SNAPSHOT.md), with the
names this document uses:

| word | address | name here | REAL_TAP.md |
| --- | --- | --- | --- |
| 0 | `0x949840` f32 | `clock` | `rw_clock` |
| 1 | `0x949698` u32 | `wphase` (life phase 0 build, 1 hold, 2 close) | `rw_wphase` |
| 2 | `0x948ec0` f32 | `wk` (progress through the life phase) | `rw_wk` |
| 3 | `0x938758` f32 | `phase` (x phase) | `rw_phase` |
| 4 | `0x938754` f32 | `phase_z` | `rw_phase_z` |
| 5 | `0x948cc8` f32 | `rate` (x phase rate) | `rw_rate` |
| 6 | `0x948cc0` f32 | `vel` (x speed, grid units) | `rw_vel` |
| 7 | `0x952a38` f32 | `life` (clock at which this wave ends) | `rw_life` |
| 8 | `0x952a2c` u32 | `wave` (row of the `.BEACH` wave table) | `rw_wave` |
| 9 | `0x90e3d4` u32 | `stage` (break stage 0..5) | `rw_stage` |
| 10 | `0x90e0b8` f32 | `sk` (progress through the stage) | `rw_stage_k` |
| 11 | `0x684310` u32 | `mode` (break mode 0..5) | `rw_mode` |
| 12 | `0x952a20` u32 | `flip` (break direction) | `rw_flip` |

Modes: 0 Rush, 1 BigRush, 2 Surge, 3 BigSurge, 4 Tongue, 5 BigTongue; mode
`m`'s object is `[0x684508 + 4m]` = `0x92bcd8, 0x90d5f0, 0x92c370, 0x951fd0,
0x951bf8, 0x90e0d0` (WAVE_QUERY.md), and its stage durations are the six
floats at `*(obj+4)`, its stage starts the six floats at `obj+8`.

## 1. Frame order

`FUN_005bb5d0` is the wave tick. The session update calls it at `0x5174c6`,
before the world (players, rider, camera) is updated; the respawn that starts
a new wave comes later in the same frame (section 4). In order:

1. `clock = dt + clock`, `dt = [0x71c078]` (the frame's dt; in a snapshot,
   record N+1's `dt` is the dt of the tick from N to N+1).
2. `[0x952a18] = wrap([0x6840dc] + [0x952a18])` through `FUN_005c4460`
   (`[0x6840dc] = 1`): an auxiliary wrapped counter, not recorded.
3. `FUN_005bf230`: the render column and row tables (section 5). Reads the
   life phase, stage and mode as the *previous* tick left them.
4. `FUN_005beac0`: speeds and phases (section 2).
5. `FUN_005bece0`: life, life phase, stage machine, break schedule (section 3).
6. `FUN_005be9d0`: the lip and foam globals `0x90e3d0, 0x930da8, 0x90ccb4,
   0x92bcc0, 0x951bbc, 0x90e6a0, 0x90e0b0, 0x92bf40, 0x950ec8`, from the z
   fraction `0x93875c`. Not recorded.
7. `FUN_005bffb0`: `0x948dd0[51]`, the breaking line at the 51 render
   columns. Not recorded.
8. `FUN_005bcf70`: `0x952a55` (byte), `0x950ecc`, `0x92c054`. Not recorded.
9. `FUN_005bcfe0`: the per-column intervals at `0x90ccf0`. Not recorded.
10. `FUN_005b64e0` -> `FUN_005b6510` for each player (the wave's per-player
    hooks).
11. If `[0x6841cc]` (0 in the image): `FUN_005bbf80`. Not run.
12. `FUN_005c23e0(0x90e6e8)`: a copy of the break state for its readers:
    `+0 = stage != 0`, `+4 = *cursor` (the current keyframe's chosen mode),
    `+8 = (stage active ? D[5] + S[5] : S[1]) - clock`, `+0xc = stage`,
    `+0x10 = sk` as recomputed below. Not recorded.

Flags the tick reads, all in the image: `0x6841f8, 0x6841f0, 0x6842ac,
0x68427c, 0x6841f4, 0x6842cc, 0x6842dc, 0x6841cc, 0x684294` are 0;
`0x6842d0, 0x6842d4, 0x6842d8` are 1. `0x6842ac` is only ever cleared. No
code path seen sets the others; *inference*: they are debug switches, and the
formulas below are the image's settings. The model (`timeline_model.Image`) reads these
flags from the image and refuses to run if any differs from these values.

Constants: `[0x6841bc] = [0x6841c0] = 5` (build and close lengths),
`[0x6840e8] = 15` (shortest life, and the stage-hold margin).

## 2. Speeds: `FUN_005beac0`

Per-wave constants, set when the wave is built (`FUN_005bbb30`, from the
current WAVEDATA record `R` = wave2 `+0x68dc` and the grid box
`xlo, xhi, zlo, zhi` = wave2 `+0x190`):

```
sx  [0x92bcbc] = (flip ? R[2] : -R[2]) / (xhi - xlo)
sz  [0x92bcb8] = R[3] / (zhi - zlo)
bc0 [0x951bc0] = R[6] * sx        (R[6], R[7]: SpeedX, SpeedZ)
bb8 [0x951bb8] = R[7] * sz
ex  [0x6841d8] = R[8],  ez [0x6841dc] = R[9]
```

Per tick, with `p = wk`:

```
wphase 0:  a = 1 - p
           vel = ((ex*a + 1) * p) * bc0
           vz  = ((a*ez + 1) * p) * bb8
wphase 1:  vel = bc0, vz = bb8
wphase 2:  a = 1 - p;  vel = bc0*a;  vz = a*bb8
stage 5:   vel = sx / D[mode][5] + bc0            (replaces the above)
flip:      vel = -vel
fx [0x938764] = frac(dt*vel + fx)                 frac(v) = v - ftol(v), +1 if < 0
fz [0x93875c] = frac(dt*vz + fz)
vz  -> [0x948cc4]
rate    = vel / sx
c       = vz / sz                                  -> wave2 +0, [0x948cac]
phase   = dt*rate + phase
phase_z = dt*c + phase_z
[0x950e28] = [0x952a10] + fx,  [0x950e2c] likewise from fz
```

So during the build (phase 0) the speeds ramp up from 0 with `wk`; in the
hold they are the WAVEDATA speeds; in stage 5 (the break closing) the x speed
gains `sx / D[5]`, which is the `rate` step `-5.5 -> -5.6` seen at stage 5
(section 6.2). `c` is WAVE_QUERY.md's "0x948cac ramp".

## 3. Life and stages: `FUN_005bece0`

### Life

```
lk [0x952a30] = (clock - ls) / (life - ls)        ls = [0x952a34], 0 after a wave start
if lk >= 1: FUN_005be040 (end of life: next wave, section 4)
```

### Life phase

Phase starts `ps[3]` at `0x952a48`, lengths `pd[3]` at `0x952a3c`
(`FUN_005bdf00`, run at each wave start):

```
a = life - clock
d0 = d2 = 5;  d1 = (a - 5) - 5
if d1 < 0:  d0 = d2 = a * 0.5;  d1 = 0
ps = [clock, clock + d0, (clock + d0) + d1];  wphase = 0;  wk = 0
```

Per tick:

```
wk = (clock - ps[wphase]) / pd[wphase]
if wk >= 1:  wphase = (wphase + 1) % 3;  wk = 0      (FUN_005bdfb0)
```

With `life = 1000`: build 0..5, hold 5..995, close 995..1000.

### Stage machine

`D = D[mode]`, `S = S[mode]` (the current mode object's `+4` table and
`+8` starts), `T` the session time remaining (`[0x71c080] - [0x71c07c]`),
`inf = [0x71c084]` (infinite session time):

```
end = ((D[5] + S[5]) - clock) + 15
if D[stage] == 0:  sk = 1, done
else:              sk = (clock - S[stage]) / D[stage];  done = sk >= 1
if done and (inf or not (T <= end) or stage != 0):  advance (FUN_005beec0)
```

The `T <= end` test holds a break in stage 0 when the session would end
before the break (plus 15 s) is over; with infinite time it never holds.

`advance` (`FUN_005beec0`):

```
if stage != 0 or wphase == 1:
    stage = (stage + 1) % 6;  sk = 0
    if stage != 0: return
next keyframe (FUN_005bd860)
```

So stage 0 is the wait for the next break; it only ends in the hold phase.
Stages 1..5 run their durations; a zero duration lasts one tick (`sk = 1`,
done). After stage 5 the next keyframe is installed.

Durations in the image (`*(obj+4)`; `D[0]` is overwritten by every install):

| mode | table | D[0..5] |
| --- | --- | --- |
| Rush | `0x684358` | 3, 10, 2.5, 0, 0, 10 |
| BigRush | `0x684390` | 3, 12, 2.5, 0, 0, 12 |
| Surge | `0x6843c8` | 3, 10, 2.5, 0, 0, 10 |
| BigSurge | `0x684400` | 3, 10, 2.5, 0, 0, 12 |
| Tongue | `0x684468` | 2, 8, 1, 8, 1, 10 |
| BigTongue | `0x6844d0` | 2, 8, 1, 8, 1, 12 |

### The break schedule

Break records are at `0x90d850 + 0x10c*b` (at most 8, `[0x90e6fc]`): the
keyframe count at `+8`, then keyframes of 32 bytes from `+0xc`: the chosen
mode (u32), the time (f32), six weights (f32), one per mode. They are the
`.BREAK` file of the wave row: `break <Mode> <time> ...` lines merged by time
(`breakfile.rs`). A wave row's break record is wave-table `+0x10`
(wave2 `+0x150` words 2, 7, 12).

**Rolls** (`FUN_005bddf0`, called once per wave start, after the life
phases): for each keyframe of the wave's break record, in keyframe order,
one draw:

```
state = state * 0x41c64e6d + 0x3039          (mod 2^32; state = *[0x6edea8])
r     = ((state >> 16) & 0x7fff) * [0x62e364]   ([0x62e364] = 0x38000100 = f32(1/32767))
sum = 0; for m in 0..5: sum = sum + weight[m]; if sum > r: chosen = m, stop
otherwise chosen = 6 ("no break")
```

`chosen` is written to the keyframe's `+0`. The comparison is `fcom` with
the C0/C3 mask, so equality does not win: a keyframe whose weights sum to
exactly 1 still rolls 6 on the one draw `r = 1.0` (32767). The scale is
f32(1/32767), not 1/32768 (`breakfile.rs`'s `Lcg::next_unit`). Then the
cursor (`0x938748`) is set to keyframe 0 and the first install runs.

The seed is not recoverable. The respawn reseeds the generator right after
its wave start (`0x4da11b..0x4da12f`: `*[0x6edea8] = FUN_004a33d0()`, the low
dword of `QueryPerformanceCounter`), and so do `0x50e66a`, `0x514446` and
`0x5169e6`; about a hundred other sites step the same generator in between.
So the rolls at a wave start depend on the counter at the previous respawn
and on everything that drew since. This document's checks therefore take the
roll outcomes from the recordings (ORACLE-FED, section 7).

**Policy for the engine (play).** Keep the generator and the roll exactly
as above, so the outcome probabilities are the original's, and seed it the
way the original does: from a high-resolution clock at session start and
again after each respawn's wave start. A replay or test then stores the
seed(s) it used. What that costs: no session of the engine will roll the
same breaks as any session of the original (the original never repeats
either); reproducing a recorded original session needs its outcomes fed in,
as the checker does. Draws other systems take from the shared generator do
not change the probabilities, only which outcome a seed gives, so the engine
need not route them through the same generator.

**Install** of the keyframe under the cursor:

```
FUN_005bd8a0 (skip):  while chosen == 6: cursor += 1      -- no bound check
mode = chosen
FUN_005bd8d0 (install), d = time - clock:
    D[mode][0] = d               if d != 0
               = (inf ? 0 : T) + 1   otherwise
    S[0] = 0 + clock;  S[i] = D[i-1] + S[i-1]   (i = 1..5)
    stage = 0;  sk = 0
```

`FUN_005bd860` (next keyframe) is `cursor += 1; mode = chosen; skip; install`.

So stage 0 waits from now until the keyframe's time, then stages 1..5 run the
mode's durations. The skip has no bound: past the record's last keyframe it
reads the slots after it, which in every recorded session were zero, "Rush
at time 0" (measured for these sessions only; whether a reload clears them
is section 8). *Inference*: past slot 7 it would read the next record's
header; no recording reaches it, because of what happens next.

### The negative `sk` (REAL_TAP.md "not understood")

Measured in `query_sebastian_1.snap` (records 12382..12443, worked in 6.3):
at the wave start every keyframe of Sebastian A rolled 6, so the skip walked
the cursor into a zero slot: Rush at time 0. At clock 0, `d = 0 - 0 = 0`, so
`D[0] = 0 + 1 = 1` (infinite time). One second later, in the build phase,
stage 0 is done but `wphase != 1`, so `advance` falls through to the next
keyframe: another zero slot, `d = 0 - 1.0167 = -1.0167`. Now

```
sk = (clock - 1.0167) / -1.0167
```

goes negative and falls at about 1 per second for the rest of the life; it
never reaches 1, so the wave never breaks again. REAL_TAP.md's "-10 at clock
11.5, -232 at 238" is `(11.5 - 1.0167) / -1.0167 = -10.3` and
`(238 - 1.0167) / -1.0167 = -233`.

The Wavehouse (`INDOOR.BEACH`) does this on every wave: its `.BREAK` files
have no break lines, so the cursor starts on a zero slot (`query_wavehouse_*`:
stage 0, `D[0] = -1.0167`, `sk` negative throughout, section 6.4).

### `life = 1000`

`FUN_005bdd10` loads `life` from the wave table (`0x90e420 + 20w`, `+4`),
which `FUN_005bda70` fills from the `.BEACH` row's last column. Every row of
`SEBASTIAN.BEACH`, `TRESTLES.BEACH` and `INDOOR.BEACH` says 1000. A life
shorter than `[0x6840e8] = 15` is raised to 15 and stored back. A free-surf
ride ends long before clock 1000 (a wave ends at the respawn, section 4), so
the life end in the tick is never reached in the recordings.

## 4. Wave start and the per-respawn advance

`FUN_005bdd10` (wave start), for `w = wave`:

```
life = table[w].life; if life < 15: life = 15, stored back
lk = 0;  ls = 0
clock = 0                                  (FUN_005bafc0)
life phases (FUN_005bdf00)                 -> wphase 0, wk 0, ps, pd
rolls (FUN_005bddf0); cursor = keyframe 0; skip; install(time - clock)
wave build (FUN_005bb870): slot, x knots, row cubics, markers, the mode
    curves and their column distributions (FUN_005bd140, section 5.3),
    the speeds constants (FUN_005bbb30)
-- tail at 0x5bdd80, shared with FUN_005bdfd0(0):
each player's vtable +0x50 (players [0x6ee5d0]+0x140, +0x144)
if [0x6e8d60]: FUN_004ab480;  FUN_005b4ca0
clear the first dword of 51 records of 0x24 bytes at 0x90ceb0
FUN_005bf230, FUN_005bffb0                 (render tables for the new wave)
FUN_004f7220 (this = 0x6e2b50);  jmp FUN_00570f00
```

`FUN_004ab480`, `FUN_005b4ca0`, `FUN_004f7220` and `FUN_00570f00` were not
traced (`FUN_00570f00` bumps the counter `0x71bfec` and copies `[0x71c074]` to
`0x71b7f8`; *inference*: frame-timing bookkeeping). None of them writes a
timeline word.

`FUN_005be040` (end of a wave): unless `inf`, it computes
`T = [0x71c080] - [0x71c07c]` and returns doing nothing only when `T < 0`
(`0x5be055`: `fcomp 0.0; test ah, 5; jnp ret`; `T == 0` and an unordered `T`
both go on). Then `wave = (wave + 1) % [0x952a28]` (the row count, 3),
`FUN_005bdd10`, and `[0x684060] = 1`.

It is reached from the tick (life end) and from `FUN_005bdfd0(1)`, which the
respawn (`0x4da110`) calls, and `0x4b2603`, `0x4e76b9`, `0x4ee061`.
`FUN_005bdfd0(arg)` first calls `FUN_004ec670` on `0x6e3078` and, if that
returns 0, `FUN_004ec810`; returns if any of `0x6841f4, 0x684294, 0x6841f0`
is set; then with `arg = 1`, or `life - clock < 15`, goes to `FUN_005be040`.
With `arg = 0` and `life - clock >= 15` (or unordered) it re-lays the life
phases (`FUN_005bdf00`) from the current clock and runs the wave start's tail
at `0x5bdd80` (player hooks, render tables, ...) without a new wave, rolls or
install. So **each respawn advances `wave` by one, cyclically, and starts that
wave from clock 0**: measured, every `clock -> 0` in the recordings comes
with `wave + 1 mod 3`, `wphase 0`, a fresh install, and (where the WAVEDATA
record differs) new speeds.

The respawn's moment is an input to the timeline (it comes from the rider).
It happens after the tick in the frame, so the record that shows `clock = 0`
had one ordinary tick first, then the wave start.

## 5. The render columns: `FUN_005bf230`

The column half of `FUN_005bf230` writes the 51 x positions at `0x951088`
(wave2 `+8`, 50 recorded; the 51st is `xhi`). They concentrate columns where
the wave is breaking and around the rider. The row half (`0x6842dc` clear)
writes the static row table (wave2 `+0xd4`, struct `0x951bd4`: knots
`0x951b78`, widths `0x90ce70`, masses `0x684178`) and does not change per
tick.

### 5.1 Distributions

A distribution is `n` knots `x[]`, widths `w[i] = x[i+1] - x[i]` and masses
`v[i]` for the `n-1` segments (the scratch allocator `FUN_005bff10` lays out
`x, w, v` back to back). Helpers:

- `FUN_005bfa60` shift: `x' = s*x + o`, `w' = s*w`.
- `FUN_005bfef0` mass: sequential f32 sum of `v`.
- `FUN_005bfb00` clip to `[lo, hi]`: drop segments outside, cut the boundary
  segments with `v' = (w'/w) * v`. When every knot is below `lo` the loop
  reads `x[n]`, which is `w[0]`: if `w[0] > lo` and `x[n-1] < lo` the result
  is the single knot `lo`, otherwise empty (happens at Trestles with `wk = 0`).
- `FUN_005bfc30` / `FUN_005bfce0`: add a segment `[lo, x0]` / `[x_last, hi]`
  of mass `m`.
- `FUN_005bfda0` / `FUN_005bfe60`: clip off a sliver `e = (x_last - x0) * 1e-4`
  at the left / right end and give it mass `m`.
- `FUN_005bef10(A, B, mode, t)` merge: the union of the knots (an equal knot
  counted once). For each new segment of width `w`, A's share
  `ma = (ainv*w)*av` and B's `mb = (w*binv)*bv`, where `av`, `ainv = 1/w_A`
  are the A segment covering it (0 outside A), likewise B. Mode 0:
  `v = (1-t)*ma + mb*t`; mode 2: `v = ma*bv`. The result is trimmed to the
  first..last segment with `v > 0`.
- `FUN_005bf930(S, m)` sample: `m+1` positions that split S's mass into `m`
  equal parts. `tot` = mass, `out[0] = x0`, `A = 1, dens = 1, rem = 0`; `m-1`
  times: while `A > rem`, refill from the next segment
  (`a = (a - rem) / dens; rem = w; dens = (rem*tot)/(m*v); a = a*dens;
  X = cx + a; cx = next knot`), then emit `X`, `X += dens`, `A += dens`.
  `out[m] = x_last`.

### 5.2 The column table

```
W = xhi - xlo;  base = x knots (0x949848), widths 0x92c618, masses 0x684134
e = base
wphase 0, wk < 1:   s = shift(base, -(W*(1-wk)));  S1 = mass(s);  clip(s, xlo, xhi);  S2 = mass(s)
                    m = ((1-wk)*0.2)*S1;  b = s + [x_last, xhi] of mass m
                    e = squeeze_left(b, (S1 - S2) - m)
wphase 2, wk > 0:   the mirror: shift by W*wk, [xlo, x0] of mass (0.2*wk)*S1, squeeze_right
stage 1:  e = merge(e, dist[mode], 0, sk)
stage 2..4: e = dist[mode]
stage 5:  e = merge(e, dist[mode], 0, 1 - sk)
rider:    xb = body x clamped to [xlo+0.1, xhi-0.1]; flip: xb = (xlo+xhi) - xb
          h = (W*0.1)*0.5   (0.1 = [0x684174])
          F = knots [x0, max(x0+0.1, xb-h), min(x_last-0.1, h+xb), x_last],
              masses [1, 2, 1]   (2 = [0x684170])
          e = merge(e, F, 2, 0)
out = sample(e, 50);  flip: out[i] = (xlo+xhi) - out[50-i]
```

The base masses (`0x684134`) are `1,1,1,1,1,1,1,2,2,1.5,3,2,1,1,1,2`. The body
is the active player's body (`+0x20`, x). In the build phase the column
density sweeps in from the side, in stages 1 and 5 it blends to and from the
mode's distribution, and the rider's neighbourhood gets twice the columns.

Inputs from the previous tick: `wphase, wk, stage, sk, mode` are read before
steps 4 and 5 run. At a wave start the table is recomputed after the start
(`FUN_005bdd10`), so the record showing `clock = 0` has the table of the new
state (`wphase 0, wk 0, stage 0`) and the respawned body's x.

### 5.3 The mode distributions: `FUN_005bd2e0`

Built at the wave build by `FUN_005bd140`, one per mode, stored at the mode
object `+0x20` (`n, x*, w*, v*`; the arrays lie inside the object). For mode
`m`: walk `x` from `xlo` while `x <= xhi`:

```
xq = flip ? (xhi+xlo) - x : x
L  = breaking line at xq for mode m in stage 2, wphase 1, ripple off (FUN_005be2b0,
     which mirrors again): the mode's slot 1, clamped to [xlo, xhi],
     then ((L - xlo)/W)*W + xlo
crossing if this is not the first step and L left base segment seg
seg  = the base segment holding L (binary search, X[mid] >= L -> left)
step = (mass(base) * w[seg]) / (v[seg] * 200)        (200 = [0x684334])
on a crossing: knot at x with mass = steps since the last knot
x = step + x;  count += 1
end: knot xhi with the remaining count
```

The density is "200 steps per unit of base mass, measured where the break
line lands", so columns crowd where the mode's breaking line is.

Slot 1 at stage 2 is, for Rush, BigRush, Surge, BigSurge, WAVE_QUERY.md's
slot 2 with `s = 1`: `t = clamp((x - origin) + 0*span, 0, span)`,
`curve(t) + x - t`. For Tongue and BigTongue it is the second shape (`+0x25c`
knots, cubic coefficients `+0x28c, +0x2a4, +0x2bc, +0x2d4`) at `x`.

**The cached span.** Slot 2's span is read through a static pointer that the
first caller of each function body sets: `0xcd468c` in `0x5c6df0` (Rush and
BigRush) and `0xcd4694` in `0x5c6c40` (Surge .. BigTongue). In the
recordings it points at Rush's `+0x1d4` and Surge's `+0x1d4`. Only that
reproduces the recorded BigRush and BigSurge distributions exactly; each
object's own span differs on modes 1 and 3. This confirms the caching quirk
that `surface.rs` notes beside `slot2`, which uses the object's own span.

## 6. Worked examples

All from `timeline_check.py --example K FILE` (the tick from record `K-1`
to `K`); every value below is what both the model and the record show.
Sebastian: `xlo, xhi = -38.00038, 77.38179`; WAVEDATA 9 gives
`sx = 0.1040022, sz = 0.1202577, bc0 = 0.5720121, bb8 = -0.6012886,
ex = 0.5, ez = 2.9`; flip 1; `dt = 0.016666668` throughout.

### 6.1 Building (`query_sebastian_1`, record 1001)

Before: `clock 0.76666659, wphase 0, wk 0.15333332, phase -1518.7393,
phase_z -1741.2517, stage 0, sk 0.019166665, mode Rush, life 1000, wave 0`.
Hidden: `ps = [0, 5, 995]`, `pd = [5, 990, 5]`; cursor on keyframe 0 of
Sebastian A `[40, 70, 120, 160]` (Rush rolled), so `D = [40, 10, 2.5, 0, 0,
10]`, `S = [0, 40, 50, 52.5, 52.5, 52.5]`.

```
clock = 0.016666668 + 0.76666659            = 0.78333324
a = 1 - 0.15333332 = 0.84666668
vel = ((0.5*a + 1) * 0.15333332) * 0.5720121, negated = -0.12483846
rate = vel / sx                              = -1.2003444
c = vz / sz                                  = -2.6490889
phase = dt*rate + phase                      = -1518.7593
wk = (0.78333324 - 0) / 5                    = 0.15666665
sk = (0.78333324 - 0) / 40                   = 0.019583331
```

Note `vel`, `rate` use the *old* `wk` (speeds run before the life phase is
updated). Render columns `[0, 1, 25, 48, 49] = -38.00038, -26.231812,
77.37416, 77.38118, 77.38148`: the build sweep has piled the columns at the
right edge.

### 6.2 Stage 5 (`query_sebastian_long_1`, record 7288)

Before: `clock 52.54937, wphase 1, wk 0.04802966, stage 5, sk 0, mode Rush,
rate -5.5, vel -0.5720121`, same `D`, `S` as 6.1 (stage 5 starts at 52.5).

```
clock = 52.566036
vel = sx / D[5] + bc0 = 0.1040022/10 + 0.5720121, negated = -0.58241236
rate = vel / sx                                       = -5.6000004
wk = (52.566036 - 5) / 990                            = 0.0480465
sk = (52.566036 - 52.5) / 10                          = 0.0066036223
```

Columns `[0, 1, 25, 48, 49] = -38.00038, -31.795776, 26.787304, 72.09681,
74.739304`: merged with the Rush distribution with weight `1 - sk`.

### 6.3 The negative `sk` begins (`query_sebastian_1`, record 12443)

Before (record 12442): `clock 0.9999997, wphase 0, wk 0.19999994, stage 0,
sk 0.9999997, mode Rush`. This life's rolls were all 6, so the cursor is on
a zero slot (Rush, time 0): `D[0] = 1`, `S = [0, 1, 11, 13.5, 13.5, 13.5]`.

```
clock = 1.0166664
sk = (1.0166664 - 0) / 1 >= 1, done; T test passes (infinite time)
advance: stage 0 and wphase 0 -> next keyframe: cursor + 1, a zero slot
install: d = 0 - 1.0166664;  D[0] = -1.0166664
         S = [1.0166664, 0, 10, 12.5, 12.5, 12.5];  stage 0;  sk 0
```

Record 12443 shows `sk 0` and those starts; from the next tick on,
`sk = (clock - 1.0166664) / -1.0166664` is negative and falls.

### 6.4 Wavehouse (`query_wavehouse_1`, record 3000)

`INDOOR.BEACH` row 2, no keyframes. WAVEDATA 12: `sx = 0.06850846,
sz = 0.07813091, bc0 = 0.6850846, bb8 = -0.5469164, ez = 3`, grid
`[-31.61356, 114.35382]`. Before: `clock 9.5500259, wphase 1, stage 0,
sk -8.3934708, D[0] = -1.0166664, S[0] = 1.0166664`. After:

```
clock = 9.5666924
vel = -bc0 = -0.6850846;  rate = -10;  c = -7
sk = (9.5666924 - 1.0166664) / -1.0166664 = -8.4098635
```

### 6.5 Full inputs

The examples' "hidden" values are not in the recording; the checker derives
them from the record (section 7, "Starting from a record"). Running
`--example` prints every input: the 13 words and `c` before, the dt, the
hidden state, the wave constants, the grid, the body x, and the model's
output next to the record's for every word, the stage starts and the columns.

## 7. Verification

`tools/compare/checks/timeline/timeline_check.py FILE.snap ...` (standard
library only; reads the `.BEACH`/`.BREAK` files from the install with
`tools/st2.py` and four tables from `kspsOLD.exe`). Two checks per file:

- **single**: for every consecutive pair, the state rebuilt from record N
  alone, one tick, compared with N+1.
- **free**: each run of consecutive records started from its first record,
  then ticked with nothing reloaded to its end, through every wave start.

Compared: the 13 words, `c`, the current mode's six stage starts, the 50
render columns (`--no-render` skips them), and at each wave build all six
mode distributions (knots, widths and masses, exactly).

**ORACLE-FED: the rolls.** The roll outcomes cannot be computed offline
(section 3, "Rolls"), so `File.roll` in the checker reads them back from the
recording. At each install (a record where the current mode or its first
two stage starts change, or a wave starts) it takes two facts: **which
keyframe was installed** (the cursor: the keyframe whose time gives the
recorded `S[0]`, `S[1]`) and **the mode installed**. It answers every roll
the skip reads before that keyframe with 6 and that keyframe's with the
mode. "Bit-exact, nothing reloaded" means: given those two facts at each
install, plus `dt`, the respawn moments and the body x, the model carries
every other word from the run's first record to its end. Every outcome fed
in is checked to be one that some draw 0..32767 gives under the keyframe's
`.BREAK` weights (none was impossible), and for break record 0 against the
rolled modes the recording holds: break record 0 (`0x90d850`) lies inside
the BigRush window from `+0x260`, so its count (`+0x268`) and keyframes
`j < 4` (chosen `+0x26c + 0x20j`, time `+0x270`, weights `+0x274`) are
recorded. The checker also requires that record's count, times and weights
to equal the parsed row-0 `.BREAK`, and the wave table's break records
(wave2 `+0x150`) to be the `.BEACH` rows (0, 1, 2 in every file).

Results (max |diff| over everything compared; 0 means bit-exact):

| file | single: pairs | free: runs / ticks / wave starts | max diff |
| --- | --- | --- | --- |
| query_sebastian_1 | 15359 | 1 / 15359 / 16 | 0 |
| query_sebastian_long_1 | 11019 | 1 / 11019 / 3 | 0 |
| query_trestles_1 | 13801 | 1 / 13801 / 15 | 0 |
| query_wavehouse_1 | 8581 | 1 / 8581 / 9 | 0 |
| query_wavehouse_2 | 5999 | 1 / 5999 / 7 | 0 |
| takeoff_sebastian_1 | 7437 | 20 / 7437 / 19 | 0 |
| takeoff_sebastian_2 | 8145 | 34 / 8145 / 26 | 0 |
| takeoff_trestles_1 | 8150 | 31 / 8150 / 26 | 0 |
| takeoff_wavehouse_1 | 8146 | 29 / 8146 / 25 | 0 |

(The takeoff recordings have frame gaps; each gap starts a new run.)

### Starting from a record

The recording holds the 13 words, `c` and the mode objects (starts, and the
distributions), but not: `ls` (0: no life has ended), the life phase starts
and lengths (laid at clock 0 for `life`: `[0, 5, 995]`, `[5, 990, 5]`),
the keyframe cursor and `D[mode][0]` (the keyframe whose time gives the
recorded `S[0], S[1]`: `D[0] = time - S[0]`, or 1 when that is 0; zero
slots all match alike, and a zero slot installed after clock 0 inside the
build phase is the second one, so the cursor is one past the first), the
fractions `fx, fz` (0; they reach no recorded word), and `T`, `inf`
(*inference*: infinite in free surf; consistent with every time-0 install
giving `D[0] = 1`, not `T + 1`).

### Reads from outside the tick's own state

- `dt` (`[0x71c078]`).
- The moment of each respawn (`FUN_005bdfd0(1)` from the rider).
- The roll outcomes (ORACLE-FED, above): the installed keyframe and mode at
  each install.
- The active player's body x (render columns only).
- `T` and `inf` (`0x71c07c`, `0x71c080`, `0x71c084`).
- Data: the WAVEDATA record, the grid box, the x knots, the mode curves
  (wave2), the `.BEACH` lives and `.BREAK` times, the image's duration
  tables and column masses.

### wave2 words that change, and which are the tick's

Measured over `query_sebastian_1` and `query_trestles_1`, words that differ
between consecutive records:

| wave2 | changes | writer |
| --- | --- | --- |
| `+0` `c` | most ticks | the tick (section 2) |
| `+8..+0xcc` render columns (49; column 0 is `xlo`) | every tick | the tick (section 5) |
| mode `+8..+0x1c` (stage starts), `+0x5708` (current mode pointer) | at installs | the tick (section 3) |
| `slot`, `row_cubics`, `markers`, `slot_ptr`, BigSurge `+0x2a4..` | at wave starts | the wave build |
| Rush `+0x270..` (`0x92bf48..`) | most ticks | not the tick: `FUN_005c32a0` (from `0x514834`) and `FUN_005b7200`/`FUN_005b7360` (from `FUN_005b6a20`) |
| Surge `+0x298..` (`0x92c608..`) | most ticks | not the tick (written outside `FUN_005bb5d0`; writer not traced) |
| BigRush `+0x25c` (`0x90d84c`) | often | not the tick: `FUN_005b2790` in the session update after the tick (`0x5174d4`) |
| BigRush `+0x26c..` | at wave starts | the rolls (break record 0, `0x90d858..`) |
| Tongue `+8..` | at installs (Trestles) | the tick (stage starts) |
| `request` | most ticks | the wave query's request, not the tick |

## 8. Not established

- Life phase 2 (close), the life end in the tick, finite session time, flip 0,
  merge mode 1 and the `0x6842dc` row path are read from code only: no
  recording reaches them (lives are 1000 s; every recorded beach has flip 1).
- Whether `[0x71c084]` (infinite time) is set in free surf: `FUN_00577760`
  sets it when the session limit is <= 0. Consistent with the recordings, but
  only a live read can confirm it.
- What the skip does past slot 7 of a break record (*inference*: reads the
  next record).
- The RNG's seed and its other consumers: the rolls are taken from the
  recordings, so the timeline is deterministic only given them.
- The keyframe slots past a break record's count. The records are a static
  array of 8 (`0x90d850`, stride `0x10c`; constructed by `0x41a040`, filled
  at `0x5ba011`) and were zero in every recorded session, which is what makes
  the skip land on "Rush at time 0". Nothing seen shows a beach reload
  clearing the slots past the new count, so a session that loads a beach
  with more keyframes and then one with fewer might leave old keyframes
  there. Not reachable offline.

## 8a. What Task 3's tick must produce for the rider

The rider step (the wave query `FUN_005c25d0`/`FUN_005c22b0` and their direct
calls, the ride/limits/takeoff code) against the tick's other writes.
"Referenced" means an instruction with that absolute address anywhere in
`.text`; reads through a pointer would not show.

- The wave words and `c`: yes. WAVE_QUERY.md lists the query reading
  `wphase, wk, phase, phase_z, rate, vel, wave, stage, sk, mode, flip` and
  `c` (`0x948cac`); `clock` and `life` feed the next tick; the rider's own
  break test (below) reads the stage machine.
- Step 3, render columns `0x951088`: read by the query's record writer
  `FUN_005c1c60` (`0x5c1d06`) for record `+0x14`, the column index of the
  query x. No rider-step document or engine code reads `+0x14`; produce the
  table only if the record must match.
- Step 6, `FUN_005be9d0` lip/foam (`0x90e3d0, 0x930da8, 0x90ccb4, 0x92bcc0,
  0x951bbc, 0x90e6a0, 0x90e0b0, 0x92bf40, 0x950ec8`): referenced only inside
  `FUN_005be9d0`; nothing in the rider reads them. Not needed.
- Step 7, `FUN_005bffb0` (`0x948dd0[51]`): read by `FUN_005bcfe0` (step 9)
  and the wave build `FUN_005bc3e0`, not by the query's tree. Not needed.
- Step 8, `FUN_005bcf70` (`0x952a55, 0x950ecc, 0x92c054`): referenced only
  inside `FUN_005bcf70`. Not needed.
- Step 9, `FUN_005bcfe0` (`0x90ccf0..`): read by the wave build
  (`FUN_005bcb20`) and itself. Not needed.
- Step 10, per-player hooks `FUN_005b6510`: gated by `[0x9529d0]` (set by
  the wave build); their state `0x938768 + 12i`, `0x951b48 + 12i` is read
  only by the wave's render-side functions (`FUN_005b5550` from
  `FUN_005b2790`, `FUN_005b58c0`, `FUN_005b5cd0`). Not needed.
- Step 12, `FUN_005c23e0(0x90e6e8)`: the copy at `0x90e6e8` is read only by
  wave-side functions (`FUN_005bc3e0`, `FUN_005bcf70`, `FUN_005bd140`,
  `FUN_005baea0`, `FUN_005bb650`). The rider calls `FUN_005c23e0` itself into
  its own buffer: the zone-16 veto `FUN_004b23a0` (`0x4b253a`, `M+0x108..`),
  and `0x454c43`, `0x4e16f1`. So Task 3 needs `FUN_005c23e0` as a function of
  the break state (stage, `sk`, cursor's chosen mode, `D`, `S`, clock), not
  the `0x90e6e8` copy.
- Step 2, `0x952a18`: read by `FUN_005c44c0` (callers `0x5c2d20`,
  `0x5c47c0`, `0x5c49d0`, `0x5c4b10`), outside the query's direct tree;
  *inference*: a render-side counter.
- The fractions and their sums (`0x938764`, `0x93875c`, `0x950e28`,
  `0x950e2c`, `vz` `0x948cc4`): read by `FUN_005be9d0`, `FUN_005c0030`,
  `FUN_005b6710` and by `FUN_005bae00`/`FUN_005baea0` (from `0x4ed290`,
  `0x4ed3e0`), none in the query's tree.

## 9. Corrections to other files

- `breakfile.rs` `Lcg::next_unit`: the image's constant is f32(1/32767)
  (`0x38000100`), not 1/32768.
- `surface.rs` `slot2`: the cached span is confirmed (section 5.3); the
  object's own span is wrong for BigRush and BigSurge.
- REAL_TAP.md `rw_stage`: the negative `rw_stage_k` is section 3's zero-slot
  install; `rw_life` 1000 is the `.BEACH` column.
