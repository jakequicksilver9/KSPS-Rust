# WIPEBODY: the rider's body in a wipe-out and what the wipe-out camera reads

Everything here is read from `kspsOLD.exe` (decompilation and disassembly in `captures/re/`)
or measured on the recordings by `tools/compare/checks/wipebody/check_wipebody.py` (a
detached Cargo probe on `ksps-formats`, `checks/wipebody/probe/`). Anything else is marked
*inference*. Nothing is FITTED: every constant is read from the binary or the shipped ANMX
files.

Recordings used (all with a `view` region):

| group | files | wipe-outs | animation controller |
| --- | --- | --- | --- |
| T | `captures/live/camera/sebastian/plan8_camera_seb.snap` | 5 whole | recorded (`timers`) |
| R | `query_sebastian_1`, `query_sebastian_long_1`, `query_trestles_1`, `query_wavehouse_1`, `query_wavehouse_2` | 50 whole | built by rule (section 2.4) |
| P | `takeoff_sebastian_1/2`, `takeoff_trestles_1`, `takeoff_wavehouse_1` | 93 partial (the last 30 stops of each) | recorded; look test only |

The `plan5_*` files hold one short mode-3 run and are left out.

## 1. Answers

1. **What sinks is the clip, not the node.** In phases 4/5 the rider node (`P+8`, whose
   translation is the pelvis point `P+0x18a0`) is pinned at the floor `P+0x18d0` (node y -
   floor = 0.000 on all 10730 records), about 1.1 below the water at it (p50). The
   `BIP01 PELVIS` bone hangs off it through the clip: bone = node + R * the clip's `PELVIS`
   position, **with the clip's root translation dropped**. The tumble clips (`0x135`,
   `0x136`, `0x137`) carry the pelvis 1.8 to 6 below the node (bone y - node y p50 -4.59).
   That bone is what WIPEOUT_CAM_2 looks at: on 13376 phase-4/5 records the view's look
   direction passes through it to 0.034 deg at most; through the rider node, 50 to 82 deg
   off (section 2).
   The ported engine poses the bone (`limits.rs` `Sim::pelvis_bone`, `pub(super)`), but
   only inside the step, for the water-entry test, and not for the 5 clips whose root node
   translates. It is not exposed to the viewer. Its pelvis point is 0.62 too high in phase
   3, and through the floor 0.61 too high in all of phases 4/5 (section 3).
2. **`FUN_005c25d0` at the eye is the ported surface query** (`surface::solve`) at the
   camera's previous eye: in phases 4/5 cold (`+0x51c` is cleared every update), not on
   the water (so verified), no row window. It gives the camera's target height to 0.001
   on all 12947 targets. The drawn surface's highest crossing, which the viewer uses, is
   off by p90 1.58, max 2.95 (section 4).
3. **What the viewer needs** (section 5): the bone, posed from the session's rider and
   controller; the query instead of the drawn surface; the lowest-so-far clamp in every
   phase, which replaces the viewer's "water held from the first frame under water"; and
   the direction measured from the camera's own previous eye. With these the chained eye
   follows the recorded eye to 1e-4 (T) and p90 0.005 (R). The viewer model as of
   `ab01fea` is 2.4 to 6.5 off.

## 2. The pelvis bone `BIP01 PELVIS`

### 2.1 Where the camera reads it

`FUN_004e3bc0` (WIPEOUT_CAM_2's update) finds `BIP01_PELVIS` (`FUN_0059e450` with the name
at `0x676930`, then `FUN_0056f750`) and takes the translation of its world matrix
`[bone+0x4c]+0x30` (`0x4e3c9e`). When the stance byte `P+0x1dc` is set and `bone+0x5c` is
0..2, it reads `[bone+0x50]` instead (stance read at `0x4e3c79`). Stance is 0 in every recording, so that
branch is not exercised. The look point is that translation: after the spring, `FUN_0059ad80`
is called with it (`0x4e404b`).

### 2.2 The formula

```
bone = node + p.x * r0 + p.y * r1 + p.z * r2
p    = PELVIS position of the pose, local to the rider node; node 0's (the root's)
       translation is NOT added
```

`node` and `r0..r2` are the rider node's translation and rows (the snapshot's `node`
region). The ANMX chain is root (node 0, unnamed) -> `PELVIS` in every clip the wipe-out
plays (`probe --tree`). No clip's root rotates: 0 of 885 clips have a root rotation key off
(1, 0, 0, 0) (`probe --roots`). The root translates in 5 clips: `0x14b`, `0x14e`, `0x15a`,
`0x161`, `0x162`, the ones LIMITS.md 3.5 lists as "root not the identity". `0x15a` is the
water-entry clip (phase 3) of the wipe-outs that start with clip `0x158`. Its root goes to
y = -0.62 after 0.033 s.

Measured on the non-blending `0x15a` records (T): look error 0.000 deg with the root's
translation dropped, p50 2.63, max 3.57 with it added. The root's translation goes to the
rider node instead, in phase 3 (section 3.2).

Scope: the drop is **measured on `0x15a` only** (12 non-blending records), the one
root-moving clip a recorded wipe-out plays. For `0x14b`, `0x14e`, `0x161`, `0x162` it is
*inference* (same skeleton code path, none recorded with a view on it).

### 2.3 Which record, and blends

The view of record N looks at the bone posed from **record N**: record N's node and rows,
record N's clip (`P+0x210`) at record N's controller time (after the world update's
advance). Posed from record N-1 it is 1.1 deg off (p50). So in frame N the order is
player update, controller advance, skeleton pose, camera update.

While a blend runs (controller flag `0x800`, `elapsed < blend`), each node's local
transform is blended from the previous pose: positions lerped, rotations nlerped, weight
`elapsed / blend`. The previous pose keeps playing. **It can itself be a blend**: the crash
blends the wipe clip in over the riding pose, and the water entry can start another blend
before that one ends (`[0 0x158 blend x5] [3 0x15a blend x17]`). A single fading clip, as in
the engine (`Track::prev`), leaves 0.5 deg there. The probe nests them (`Src::Blend`).

The time a clip is sampled at: the controller's time, wrapped for a looped clip, held at
the end otherwise (`limits.rs` `pose_time`).

### 2.4 Without the `timers` region (group R)

The controller is built by rule (LIMITS.md 3.6): each clip set in the wipe-out starts at
the set with blend 0.3 and is advanced once by `h` in the same frame. `wipe_clip_1` (phase 2)
loops. Riding clips before the crash are taken as looped at an unknown phase; only the
phase-0 blends read them. Phases 4/5 come out exact (look max 0.034 deg). The blends of phases 0..3 are 1.1 deg
off (p90) and 16 deg at most, all from the riding pose the crash blends out of.

## 3. The rider node while wiped

LIMITS.md 3.5 has the pelvis point `FUN_004d7f70`. Two things it left open, measured here:

### 3.1 Phases 4/5: pinned at the floor

`tp.y := min(solved y + FUN_004d7430(), floor)` and the floor follows it down. The floor is
set to `tp.y` when `wipe_clip_2`/`_3` ends (the phase-3 -> 4 change), where the lift of
section 3.2 is 0. In phases 4/5 the lift is `+0x6c` (0.62) while the tumble and swim clips
play (their roots are still), so `solved y + lift` stays above the floor and the node stays
at the floor: node y - floor = 0.000 on every phase-4/5 record (T and R, 10730). Node y - water at the node: p50 -1.09, p90 0.06, max 0.62. **The
node never sinks after phase 3.** The bone does: bone y - node y p50 -4.59, p90 -1.75.

### 3.2 Phase 3: `FUN_004d7430` is the root's motion

`FUN_004d7430` (called at `0x4d89a9`, returning to `0x4d89ae`, in phases 3/4/5 only) scans the controller channels 9..0
for one that is playing and has `+0x6c > 0` and passes `FUN_0040c990(*(P+8))`. Playing
means: looped with laps left (`+0x60 & 4`, `+0x64` -1 or > 0), else time < end (time > 0
when reversed, `+0x60 & 2`) (`0x4d7462..0x4d7490`). It returns `+0x6c` plus the y that
`FUN_0040c910` writes into a copy of `DAT_006e9768..70` (`.bss`). Measured on the phase-3
records of T, with record M-1's controller (the one frame M's player update reads), that y
is **the clip's root node y at the controller's time**:

```
lift = +0x6c + root_y(t)   while the clip plays,   0 after (time >= end, blend or not)
tp.y = solved y + lift
```

| clips | the rule | n |
| --- | --- | --- |
| `0x12e` (root still): lift 0.6192 while time < end, 0 for the blend's last 10 frames | to 0.000 | 17 |
| `0x15a` (root goes to -0.62): lift `0.62 + root y`, 0 after 0.033 s | to 0.000 | 76 |

So the root's translation, dropped from the skeleton (section 2.2), moves the node instead,
offset by `+0x6c` (the ANMX header's `+0xc`). The blend's hold does not count: phase 3 lasts
the 0.3 s blend, and `0x12e`'s 0.133 s run out before it ends. The last phase-3 frame, whose
`tp.y` becomes the floor, has lift 0 for `0x12e` and `0.62 - 0.62 = 0` for `0x15a`.

Two limits on this. The lift is added along `DAT_006e7030..38` (`0x4d89ae..0x4d89d3`), taken here as
the world up (0, 1, 0): *inference* (`.bss`, not read; the measured lift is all in y and x/z
match, which is consistent with it). And the root-y term is only separable from "0" on the
few `0x15a` records before its root reaches -0.62 (t < 0.033 s, about 4 records of the 76);
on the rest `+0x6c + root y` and 0 coincide.

### 3.3 The engine

`limits.rs` `anim_offset` adds the controller's `+0x6c` while `Track::finished()` is false
(which holds through the blend) and `+0x6c > 0`, and never the root's y. So it is 0.62 high
at the end of every phase 3 recorded: `0x12e` after its time runs out, `0x15a` throughout. Measured with `probe --engine` (`engine::step`, no
oracle, on T):

| | phase 3 node y | phases 4/5 node y |
| --- | --- | --- |
| one step from record N | +0.620 (p50; max 0.694) | 0.000 (reads record N's floor) |
| chained from the crash (`step_with_timers`, own controller) | +0.632 | **+0.612** (737 + 241 records) |

x/z are exact. In play the session's rider node therefore sits 0.61 above the real one for
the whole time under water. Without `timers` the step reads the offset from record N+1
(ORACLE-FED, exact), which is why the query files did not show it.

## 4. The water height `FUN_005c25d0` at the eye

`FUN_004e3bc0` fills a query block (`0x4e3cfd..0x4e3e0b`):

| block / argument | value |
| --- | --- |
| point (`+0..+8`) | the camera's own matrix translation `[C+0x4c]+0x30`, i.e. **the eye of the previous update** (`FUN_00406ba0`, `0x4e3d34`) |
| `+0xc` normal out | `C+0x520` |
| `+0x14` zone out | `C+0x52c` (initialised from `P+0xdb4` by `FUN_004e3a60`) |
| `+0x18` record | `C+0x300` |
| `+0x1c`, `+0x20` | `|eye - last query point| + 1` twice when `C+0x51c` is set, else 1, 0; the last point is the function-static `DAT_006ece84..8c` |
| arg 2 (warm) | `C+0x51c` |
| arg 3 (on the water) | 0 |
| arg 4 (verify flag `0x10`) | 0 (the solver verifies anyway when not on the water) |
| arg 5..7 (row window) | 1, `0x31`, `0x32` when the zone `C+0x52c` is 9 or 1 and not phase 4/5 |

`C+0x51c := 1` after the call, and `:= 0` again in the phase-4/5 branch (`0x4e3f96`). So
**under water every query is cold**. Outside the grid box (`DAT_006840b4..c0` = -2, 2, -2,
2 in grid units) the height is `FUN_005b71b0`, which returns 0.0. The output is the block's
`y` (`+4`).

The port: `surface::solve(setup, &Globals::from_wave(setup, wave_N), &Request { point:
eye_{N-1}, warm: false, on_water: false, verify: false, d1: 1.0, d2: 0.0, prev: None,
iter_cap: record N's wave2 cap })`, `point[1]`, 0 off the grid. The wave is record N's
(it ticks before the camera). Measured against the recovered targets: y error max 0.000
(T, 989), 0.001 (R, 9686 in 4/5; 2272 in 0-3). In phases 0..3 the cold query also matches,
although the game's is warm there. The row window (zone 9/1) is not modelled and did not
show.

The drawn surface (the viewer's `engine_mode::surface_height`: the highest crossing of
the cross-section at the eye's x) is p50 0.002, p90 1.58, max 2.95 off. It is high
wherever the section folds over the eye's z (the lip above the eye): the query finds the
crossing its iteration starts from, not the highest.

## 5. WIPEOUT_CAM_2, complete (corrects CAMERA.md 6)

Per update, with `e'` the camera's previous eye, `B` the bone (section 2), `W` the query at
`e'` (section 4):

- phase not 4/5 (`0x4e3e4e`): `dir := flat(e' - B)` normalised (**from the previous eye,
  not the held eye**); target x/z = held eye `+0x2e8/+0x2f0`, or `B + 3.0 dir` when
  `|flat(e' - B)| < 3.0`; target y = `W + 1.0`; rate 1.2 (`DAT_0066a18c`).
- phase 4/5 (`0x4e3f66`): target = `B + 3.5 dir` with `dir` as last set; y = `W - 0.8`;
  rate `1.2 * 1.5` (`DAT_0062f8b0`).
- then in **both** branches (`0x4e3fcf..0x4e3ff2`): `y := min(y, +0x2e0)`, `+0x2e0 :=` that y.
  `+0x2e0` starts at the crash eye's y (`FUN_004e3a60`). So under water the eye goes to the
  lowest `W - 0.8` seen so far and never rises.
- spring `FUN_004df3e0(target, h, rate, 1e6)` (CAMERA.md 5); the eye looks at `B`.

Measured, the chain on its own state from the crash (inputs from record N only, spring reset
at record a-1's eye): |eye - recorded eye| in phases 4/5 max 0.0001 (T, 994), p90 0.005, max
0.22 (R, 9736; the max comes from phase-0..3 blends of the rule-built controller, which set
`dir`). With the drawn surface instead of the query: p90 1.58, max 2.49 (R). The viewer as of
`ab01fea` (rider node, drawn surface, water held from the first frame under water, no clamp,
dir from the held eye): p50 2.39, max 2.55 (T); p50 0.58, max 6.54 (R).

### What the viewer needs, from the session

| input | where |
| --- | --- |
| node translation, rows | `session.rider().pos`, `.rot` |
| clip, controller | `raw_player[0x210..0x212]`; `session.timers()` -> `limits::Track::read` (with the engine's `prev` fading clip) |
| `PELVIS` and root streams | the clip's ANMX (`takeoff::load_clip_pelvis` drops the 5 root-moving clips; with the root's translation dropped `0x15a` poses like the rest, measured; the other four by *inference*) |
| phase | `raw_player[0x18c8]` |
| water at the eye | `surface::solve` as above, with `session.setup()`, `session.wave()` |
| camera state | its own: held eye, `+0x2e0`, `dir`, spring, previous eye |

Engine fixes it rests on (not made here; nothing under `crates/` is this lane's): the
phase-3 lift (section 3.3), and, for blends in phases 0..3, nested fading.

### The viewer's rig and the root's motion (double-count check)

The viewer runs its rig with `root_motion` on in engine mode (`engine_mode.rs:65`), and
`anim.rs:313/332` then give the rig's parentless bone its clip track's translation. The
risk: once the engine's lift (section 3.3) carries the root's y into the node, a rig that
also took node 0's translation would count `0x15a`'s -0.62 twice. Read in the viewer code:
a rig bone takes a clip node only by name (`set_clip`, `anim.rs:265`: `clip.find(animid)`),
and `bindings` (`anim.rs:128..131`) drops an empty `animid`. ANMX node 0 has an empty name
in every clip the wipe-out plays (`probe --tree` on `0x12e`, `0x136`, `0x15a`: node `""`).
So no rig bone binds node 0, and its translation never reaches the figure: **no double
count**. What `root_motion` moves is the parentless rig bone's own track (the bone bound by
name, *inference*: `PELVIS`), which is the `p` of section 2.2, as the game does. Not checked
against the shipped `.ENT` files' `animid` values (game data, not read here).

## 6. Verification

`python tools/compare/checks/wipebody/check_wipebody.py` (prints under 40 lines; full output
`.superpowers/lane/wipebody.txt`, per-record detail `.superpowers/lane/wipebody/<file>.csv`).
`probe --engine <snap>` gives section 3.3; `probe --roots`, `--tree <clip>` the ANMX facts.

| figure | inputs from N (and earlier) | from N+1 | value |
| --- | --- | --- | --- |
| look through the bone, 4/5, T / R / P | node, rows, clip, controller of N (P: blends whose source predates a gap skipped) | none | max 0.034 / 0.034 / 0.028 deg |
| look through the rider node, 4/5, T | node of N | none | p50 54.8, max 61.1 deg |
| root-moving clip `0x15a`, dropped / applied | same | none | 0.000 / p50 2.63 deg |
| target y, query at eye M-1, 4/5, T / R | eye of M-1, bone and wave of M, own `+0x2e0` | eye M+1 only to recover the target (the checked value) | max 0.000 / 0.001 |
| target x/z, 4/5, T / R | same | same | max 0.001 / 0.002 |
| chained eye, 4/5, T / R | N only, own state from the crash | none | max 0.0001 / p90 0.005 |
| phase-3 lift, `+0x6c + root y` while the clip plays | controller and clip of M-1 | none | max 0.000 (93) |
| same, the engine's `anim_offset` rule | same | none | p50 0.620 (93) |
| engine node y, chained, 4/5 | own state from the crash | none | +0.612 |

The recovered target is exact algebra on the spring: `x[M] = (e[M+1] - (1+p^2) e[M] + p^2
e[M-1]) / k + e[M-1]`, with `p`, `k` from call M+1's `h` and rate. It reads record M+1's
eye as the value checked, never as an input.

## 7. Not settled

- The stance branch (`P+0x1dc` set: the bone's `+0x50` matrix) and left-breaking beaches:
  no recording.
- `FUN_004d7430`'s rule is measured on the two phase-3 clips recorded with a controller
  (`0x12e`, `0x15a`); `FUN_0040c990` and `FUN_0040c910`'s own tests (which channel, which
  track) passed on both and are not separated. Other states that call it (`FUN_004c8f40`,
  phase 1) are not checked.
- The camera query's row window (zone 9/1 in phases 0..3) and its warm start: the cold port
  matched every recorded target, so neither was exercised in a way that shows.
- LIVE_REQUEST (to settle the stance branch): a goofy-stance rider (`P+0x1dc` = 1) in a free
  surf, wiped out twice, recorded with the `timers` region as `plan8_camera_seb`. Output: the
  same snapshot.
