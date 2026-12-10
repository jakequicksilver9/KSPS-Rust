# CAMERA: the in-ride chase camera (BEACH_CAM), the wipe-out camera, and TEAEVE's wave

Everything here is read from `kspsOLD.exe` or measured on the free-surf recording
`captures/live/camera/sebastian/` (camera.csv, cams.bin, plan8_camera_seb.snap) with
`tools/compare/checks/camera/check_camera.py`. Anything else is marked *inference*.

The decompilations of `FUN_004e1620`, `FUN_004e2770`, `FUN_004e0f60`, `FUN_004e35d0`,
`FUN_004e0f40` and `FUN_004ca6e0` are not in `captures/re/` (auto-analysis did not make the
vtable-only entries into functions). They were exported by a private headless Ghidra run of
the same KspExport.java with those entries named; now that this account names them,
`ghidra_export.py --named-only` will add them to `captures/re/`.

## 1. Which camera the player sees

This account models **gameplay**: the player-controlled chase camera in free surf, and the
cameras gameplay hands over to (wipe-out, respawn). The Sebastian recording is free surf with
the default camera, so it is a gameplay reference. The game also builds cinematic and
utility cameras (below); they are labelled and are **not** what the player sees while riding.

`FUN_004ca6e0` builds one camera of each kind per player and stores them in the player
object `P` (`P = *(*0x6ee5d0 + 0x140)`):

| slot | name (string at) | role |
| --- | --- | --- |
| `P+0x1a0c` | BEACH_CAM (`0x676904`), vtable `0x635288` | **gameplay**: the default in-ride chase camera. This account. |
| `P+0x1a10` | AUTO_CAM | not traced (cinematic or utility; not seen in free surf) |
| `P+0x1a14` | BIG_WAVE_CAM | not traced |
| `P+0x1a18` | KSDEBUG_CAM | debug |
| `P+0x1a1c` | LOOK_BACK_CAM | gameplay, while action `0xd5` is held (`FUN_004d6eb0` / `FUN_004d6f00`) |
| `P+0x1a20`, `P+0x1a24` | OLD_SHOULDER_CAM, SHOULDER_CAM | not traced |
| `P+0x1a2c` | FLYBY_CAM | **cinematic** (`FUN_004d9d80`, called by the level loader `FUN_0050e2b0`; *inference*: the level-intro fly-by over the `.BEACH` `flyby_camera_point` lines) |
| `P+0x1a30` | WIPEOUT_CAM (vtable from `FUN_004e4090`) | not reached in the recording |
| `P+0x1a34` | WIPEOUT_CAM_2 (`FUN_004e39f0`, vtable `0x6358e8`, update `FUN_004e3bc0`) | **gameplay**: every wipe-out (section 6) |
| `P+0x1a38` | FOLLOW_CAM | not traced |
| `P+0x1a3c` | FOLLOW_CLOSE_CAM | gameplay alternative: the camera toggle (action `0xd6`) |
| `P+0x1a40` | BUOY_CAM | **cinematic** (not traced) |
| `P+0x1a44` | DUCKDIVE_CAM | gameplay: the duck dive `0x07` (`FUN_004cdd00`, EXTRA.md) |
| `P+0x1a48` | FPS_CAM | gameplay alternative: the toggle when `DAT_006e28b5` is set |
| `P+0x1a4c` | PHOTO_CAM (only built when a flag allows) | **cinematic** |

`.BEACH` files also carry `stationary_camera` and `flyby_camera_point` lines (parser
`FUN_004aa730`): **cinematic** placements, not the player's camera. Which camera the
attract-mode demos use is not traced; nothing in this account comes from a demo.

**Switching** (`FUN_004ccc00(cam)`, `0x4ccc00`): it always hands `cam` to the camera manager
(`FUN_00514110(P+0x1594, cam)`; the manager's camera for the player is
`*(DAT_0071bff4 + 0xb4 + 4*player)`), but writes `P+0x1a08` and calls the activation slot
`+0x314` **only** for the chase-type cameras `0x1a0c, 0x1a3c, 0x1a38, 0x1a24, 0x1a18, 0x1a48`.
So `P+0x1a08` is "the chase camera to come back to", not "the camera being drawn": during a
wipe-out it still holds BEACH_CAM while the manager draws WIPEOUT_CAM_2. (The recording's
README and LIVE_NOTES read `P+0x1a08`; see the report's errata.)

The toggle (`FUN_004d6f30`, action `0xd6`, latch `P+0x204`, blocked in modes 6, 3, 1, 8 and
in state 7): BEACH_CAM -> FPS_CAM if `DAT_006e28b5`, else FOLLOW_CLOSE_CAM; FOLLOW_CLOSE_CAM
-> BEACH_CAM; FPS_CAM -> FOLLOW_CLOSE_CAM.

## 2. Activation and reset

Activation (`+0x314` = `FUN_004e35d0`) jumps to the reset `+0x310` = `FUN_004e0f60`:

- `DAT_006e2434` (the eye height) := `DAT_0066a108` = **1.0**;
- other cameras' globals: `0x6e2438 := -5.38`, `0x6e2430 / 0x66a100` := `+-DAT_0066a104 /
  +-0.496` by the beach's hand (not read by BEACH_CAM);
- `+0x2a0` (camera mode) := 0; `+0x34c` (the snap byte) := 1;
- the update `+0x38`(`h = 0`).

With the snap byte set, the update (sections 3, 4) skips every ease, writes the length
unblended, and resets both springs to their targets (`FUN_004df3a0`, `0x4e1f94`,
`0x4e20c8`). The byte is cleared at the end of every update.

Measured: on each of the 6 respawn records the spring holds `y1 = y2` and a zero difference
term on x, with a small difference on y/z: the reset and the normal update both ran in that
frame, the reset before the rider's last placement (its target is not in any record; the eye
differs from the model by at most 0.051, `check_camera.py`, "prone+respawn").

## 3. The update, `FUN_004e1620` (vtable slot `+0x38`, argument `h`)

Fields of BEACH_CAM (`C`); all measured in cams.bin except where marked:

| field | meaning |
| --- | --- |
| `C+0x0c..0x48` | the camera matrix; translation `+0x3c` = the eye (= the view eye) |
| `C+0x1f4` | the player `P`; `C+0x1f8` the followed object (its matrix `+0x4c`, translation `+0x30`) = the rider node: equal to camera.csv's rider on every record |
| `C+0x2a0` | camera mode 0..4 (`FUN_004e1440`, section 4.3) |
| `C+0x2a4..0x2b4` | break-script state copied each update by `FUN_005c23e0`: `+0x2a4` byte = segment index != 0, `+0x2a8` = `*DAT_00938748` (meaning not traced), `+0x2ac` time left, `+0x2b0` = `DAT_0090e3d4` (segment index), `+0x2b4` progress |
| `C+0x2b8..0x2e4` | the eye spring (12 floats, section 5) |
| `C+0x2e8..0x314` | the look-offset spring |
| `C+0x318`, `+0x31c..0x324` | "other object near" flag and vector (`FUN_004e1000`) |
| `C+0x328` | the unit offset `u` (eye target minus rider, normalised) |
| `C+0x334` | its length `L` |
| `C+0x338`, `+0x344` | unit and length of (eye after the spring minus rider) = `E` |
| `C+0x348` | the spring rate used this frame |
| `C+0x34c` | the snap byte |

The rider position `R` is `C+0x1f8`'s translation **as recorded in the same record**: the
camera runs after the rider's step (measured: target = R + L u to 1e-5 on every updated
record). `h` was 1/60 on every record; whether the camera gets the player's clamped step or
`G_DT` is not distinguished by this recording (*inference*: the same, both 1/60 here).

Order of one update:

1. `FUN_005c23e0(C+0x2a4)` (break-script state), `FUN_004e1440()` (camera mode, 4.3).
2. Choose the eye target `T` and the spring rate by the rider's mode `P+0x34` (branches
   below).
3. Eye spring: `eye = FUN_004df3e0(T, h, rate * DAT_0066a150 (1.0), 1e6)` on `C+0x2b8`
   (snap: reset to `T`).
4. `E = eye - R`; `C+0x338 = E/|E|`, `C+0x344 = |E|`.
5. Look offset `K`: 0, or `(0, E.y*0.3, E.z*0.3)` (`DAT_0066a134`) in mode 7 and the
   duck-dive branch; `K = FUN_004df3e0(K, h, 0.7, 1e6)` on `C+0x2e8`.
6. The matrix looks from `eye` at `R + K` (`FUN_004b4d30`, `0x4e26e9`). Measured: the rider
   is at the view centre on every riding record (camera.csv `rider_in_view_x/y` = 0).
7. `C+0x34c := 0`.

Branches of step 2 (`R` = rider, `W = DAT_006e91e0`, `height = DAT_006e2434`):

| condition (in order) | target | rate | seen in the recording |
| --- | --- | --- | --- |
| `P+0x34 == 4` (prone, paddling, respawn) | `off = 2.7 V - 3.3 W` with `V = P+0xe00`, then `off.y := height`; `u = off/|off|`, `L = |off|` (no ease); `T = R + L u` | 0.8 | yes, 928 records, exact |
| state `P+0x2c` is `0x47`/`0x48` (duck dive) with `P+0x1848 > 0.75`, level != 6 | as mode 7 below with the eye kept below: `off.z := -0.25` if above | 0.8 | no |
| `P+0x34 == 7` (the tube) | from `FUN_004e08f0` (the tube's own vector from the wave) and the wave vector `DAT_006e6814`, blended `4.5h` with the stored offset, its length blended `4.5h` with `C+0x344` (read, not worked through) | 0.8 | no |
| `FUN_004e15d0`: airborne off the lip (`P+0x45c`, `air_clock/air_time_est < 0.98`) | `T = R - W * d`, `d` = 5 (4 if `P+0x462`, 3 if `DAT_006ecf48 != 0`) | 0.88 | no (`P+0x45c` = 0 on every record) |
| `steer_mode P+0xd14 == 1` | from `P+0x1934`, `DAT_006e7030 * 0.625`, `W * 3.5`, `-1.25`: not worked through | 0.8 | no (`d14` is 0, 4, 5, 8 only) |
| `P+0x460 == 0` (**riding**) | `off = FUN_004e2770(h)` (section 4); `u = off/|off|`; `L = 4h |off| + (1-4h) L` (snap: `|off|`); `T = R + L u` | `col17 * 0.667 * 1.0 * 1.1` if `C+0x2a0 == 0`, else 1.0 | yes, 2849 records, exact |
| otherwise | `T = R - 5.8 W` | 0.8 | no |

`V = P+0xe00` measured `(-0.99912, 0, 0.04187)` on every record (field_map:
`unk_player_0e00`, constant in live recordings). `W = DAT_006e91e0` (.bss, not in the
snapshot) is `(0, 0, 1)`, written by the static initializer at `0x4a9e70`; the 928 mode-4
records agree to 1e-7 (a consistency check, not an independent test: they are the only
records that read it here). The mode-4 eye rests at bearing -130.2 deg (camera.csv
"rest" -130.6 including the spring).

`col16`, `col17`, `col18`, `col19` are BEACHDATA columns (the level's record at
`0x6e9910 + 532 * level`, `+0x24 / +0x28 / +0x2c / +0x30`); `col7` (`+0x00`) is the hand.
Sebastian: col7 = 1, col16 = 0.9 (scale 0.873), col17 = 1.6 (rate 1.17392, `C+0x348`
measured 1.1739).

## 4. The wanted offset, `FUN_004e2770` (slot `+0x324`, arguments `out, h`)

Inputs: `R`, the marker points `M(k) = 0x952270 + 32k` (snapshot `wave2 + 0x4d7c + 32k`,
constant through a ride), the hand from col7, scale `s = col16 * 0.97` (`DAT_0062f8cc`),
`V = P+0xe00`, the stored `u` (`C+0x328`), `E` (`C+0x338 * C+0x344`).

```
right = (col7 != 0);  hand = right ? -1 : +1;  r = right ? 1 : 0
yaw   = hand * -35            (DAT_006355c0; +35 on a right)
mid   = (M(0x25).x + M(0x24).x) / 2
tubeish = P+0xdb4 (zone) == 9  and  node2.z > M(0x28).z   (FUN_004da5c0: *(P+0xe18) matrix z)
past    = right ? R.x > mid : R.x < mid
```

### 4.1 The curl branch (`0x4e290c`): `C+0x2a0` not 2/3 and (`tubeish and past`, or mode 4 and `tubeish`)

```
V' = V
W' = right ? -DAT_006e6814 : DAT_006e6814
if dot(E, W') >= -0.5:  V'.z = -|V'.z|                      (DAT_006322bc)
v  = snap ? V' : 4.5h V' + (1 - 4.5h) u                      (DAT_00633620)
off = 6 v                                                     (DAT_0062e420; no beach scale)
if off.z > -0.25: off.z = -0.25                               (DAT_0063366c)
C+0x328 = off; return off
```

This is the **high-speed tail near the curl**: on Sebastian the rider is in zone 9 past
x = 31.6 when he outruns the break, and the eye swings to `V` (the -x side, about 6 units
back, no beach scale), bearing -170..-180. Measured: 216 records take this branch, the
target matches to 8.2e-06, and the chained eye's bearing to 0.001 deg (it is what the viewer
lacks: its bearing error there reaches 28.6 deg).

`DAT_006e6814` (.bss, not in the snapshot) is `(1, 0, 0)`, written by the static
initializer at `0x4a9e10`, its only writer (LEFTOVER.md and `takeoff.rs` read it live as
(1, 0, 0)). On a right `W' = (-1, 0, 0)`, so `dot(E, W') = -E.x`, and the eye being on the
-x side makes the test pass: `V'.z = -|V.z|`. It reproduces all 216 curl records. The
recording cannot separate this from other values: `-P+0xe00` also passes all 216 (as a
control, `(0,0,+1)` misses 6 and `(0,0,-1)` misses 178), so the value is the binary's, not a
fit.

### 4.2 The default branch (`C+0x2a0 == 0`, `C+0x318 == 0`, not the curl): the recording's 2633 riding records

```
yaw = clamp(yaw, -(45 + 10(1-r)) m, (45 + 10 r) m)       (DAT_0066a114, DAT_0066a118; m = 1 here)
w   = (-sin yaw, 0, -cos yaw)
v   = snap ? w : 4h w + (1 - 4h) u                        (DAT_0062e328)
off = (5.8 v.x s, height s, 5.8 v.z s)                    (DAT_006355b0 = 5.8; DAT_0066a16c = 1)
```

Note what is blended: the **unit 3-D** offset `u` of last frame (whose y is `height/L`, about
0.17), not a 2-D direction; the result is not renormalised before scaling; the length is
then eased again by the update (`L`, section 3). On a right this rests at bearing -125
(`-90 - yaw`); the travel-dependent swing (-157..-100 by direction of travel) is the spring's
lag, not the yaw. Measured exact (target 8.6e-06, chained bearing 0.001 deg).

### 4.3 The break-script modes (`C+0x2a0` = 1..4): gameplay, **not in the recording**

`FUN_004e1440` sets the mode from the break-script state each update:

| `+0x2a8` (`*DAT_00938748`) | index `+0x2b0` and progress `p` = `+0x2b4` -> mode |
| --- | --- |
| 4 or 5 | 1: `p > 0.5` -> 1, else 0; 2 -> 1; 3: `p < 0.5` -> 1, `p = 0.5` -> 0, `p > 0.5` -> 2; 4 -> 2; 5: `p < 0.2` -> 2, else 0 |
| 2 or 3 | 1: `p > 0.3` -> 3, else 0; 2, 3 -> 3; 5: `p < 0.5` -> 3, else 0 |
| 0 or 1 | 1: `p > 0` -> 4, else 0; 2, 3 -> 4; 5: `p < 1` -> 4, else 0 |
| other, or index 0, or `DAT_006ecf44 != 0` | 0 |

What `*DAT_00938748` means in the break script is not traced (it takes 0 and 4 in the
recording).

In the camera recording the segment index stayed 0 on all 5000 records (`C+0x2a4` = 0; the
wave restarts after each wipe-out). It does **not** stay 0 in free surf: the snapshot `wave`
word 9 (`0x90e3d4`) goes 1..5 after 3302..8387 records in `fm_ride`, `query_sebastian_long_1`
and `query_trestles_1` (measured, `rw` word scan). So modes 1..4 are part of gameplay on a
long ride and must be ported; they are read here and not yet verified.

Modes 1, 2, 3 (`0x4e2bc7`), from the decompilation and the end of the assembly
(`0x4e324d..0x4e32b4`):

```
A, B = M(0x18), M(0x19) if type == 2; M(0x1b), M(0x1a) if type == 5; else M(0x1a), M(0x17)
gap  = |A.x - B.x| + (5 if dot(R - B, A - B) < 0 else -3)     (DAT_0066a15c, DAT_0066a160)
f4   = |dot(B - M(0x0c), ...)| * hand                         (not worked through)
special (curl) case when tubeish and (mode 1 and |B.x - R.x| < gap, or mode 2/3 and a dot < 0):
     offset toward FUN_004e08f0's tube vector, blended 8h, length eased 5h toward 2.0,
     z := -4 when it points back at the eye or the tube axis is steep (|dot| < 0.707)
otherwise:
     edge = M(0x0c).x + (right ? -1 : 1) |M(0x19).x - M(0x14).x|
     if edge*hand <= R.x*hand:  yaw = 2 (R.x - (M(0x0c).x + (2 gap + |f4| + 13) hand))
     else:                      s *= col18;  yaw = 2 col19 (R.x - (M(0x0c).x + f4))
     clamp multiplier m = 1.45
```

The other branch (`C+0x318` set by `FUN_004e1000`: another object within 200 units, through
`DAT_006e8d60`): `s *= 1.2`, `m = 1.4`, `yaw = 55 hand` (the eye swings to the front side).
*Inference*: a multi-surfer case; not in the recording.

## 5. The spring, `FUN_004df3e0(x, h, rate, 1e6)`

Twelve floats per spring, interleaved per axis: `y1, y2` at `+0, +4` (x), `+8, +0xc` (y),
`+0x10, +0x14` (z); `D, Dp` at `+0x18, +0x1c` (x), `+0x20, +0x24`, `+0x28, +0x2c`.

```
dt = clamp(h, 0.014, 0.1)                              (DAT_006348e8, DAT_0062e344)
p  = 0.36787945 ^ (6.9282 rate dt)                      (DAT_006348e0, DAT_006348dc)
c  = cos(4 rate dt)                                     (FUN_004a3580: sin to arg 2, cos to arg 3)
k  = 1 - 2 p c + p^2
out = k D + (1 + p^2) y1 - p^2 y2                       (0x4df4c4..0x4df4e8: D is read before it is replaced)
Dp = D;  D = x - y1;  y2 = y1;  y1 = out
```

`Dp` is written and never read. The difference term is `D` from the **previous** call
(`x[n-1] - y[n-2]`), not one call older.

## 6. The wipe-out camera, WIPEOUT_CAM_2 (gameplay)

At the crash, `FUN_004b0520` (and the board-side `FUN_004b0c10`) hand the manager
WIPEOUT_CAM_2 (`P+0x1a34`) unless the manager already holds it or KSDEBUG_CAM, copy the
current camera's matrix into it and initialise it (`FUN_004e3a60`): the held eye
`+0x2e8..0x2f0` = the current eye, `+0x2e0` = its y, its spring reset there, its direction
`+0x2f4..0x2fc` = (eye - rider node) with y zeroed, normalised. BEACH_CAM is not updated
again until the respawn (measured: no BEACH_CAM update on any mode-3 record after the first,
5 wipe-outs).

Its update `FUN_004e3bc0` looks at the pelvis bone (`BIP01_PELVIS`) and places the eye:

- `wipe_phase` (`P+0x18c8`) not 4/5: target x/z = the held eye; y = min(water height at the
  eye (`FUN_005c25d0`) + 1, the lowest y so far, `+0x2e0`); the direction to the pelvis is
  re-measured each frame (y zeroed) and, if the pelvis is within 3.0 (`DAT_0066a198`)
  horizontally, the target is pushed out to 3.0. Rate 1.2 (`DAT_0066a18c`).
- `wipe_phase` 4 or 5 (under water): target = pelvis + 3.5 (`DAT_0066a188`) * the last
  direction, y = water height at the eye - 0.8 (`DAT_0066a194`): **the eye goes under water
  and looks down at the sinking pelvis**. Rate 1.8.

Measured (`check_camera.py`, "wipe"): the view's x/z leaves the crash eye exactly one record
after `wipe_phase` becomes 4/5 in all 5 wipe-outs (the airborne one included: phase at
2140, view at 2141), and stays 193..232 records until the respawn. This accounts for the recorded
"bearing about -175, eye 0.6..0.96 below the rider node, pitch -40..-50": the bearing is the
direction frozen at the phase change, the depth is the water surface minus 0.8, the pitch is
the pelvis below. Not reproduced numerically: the pelvis bone and the water height at the eye
are not in the snapshot (LIVE_REQUEST).

## 7. The eye behind the crest

BEACH_CAM has no collision or occlusion test against the wave: in the riding branches
(default and curl) nothing queries the surface (the markers are static grid points; only the
tube and duck-dive branches call `FUN_004e08f0`, which reads the wave's tube record). When the rider
climbs the lip the eye stays at rider + offset through the spring's lag, below and behind,
and can end up behind the face. Measured: on the 873 riding records with the rider node above
y = 1.5 the chained model's eye matches the recorded eye (bearing 0.001 deg, dist_h and dy
0.000) with no extra rule.

## 8. Left-breaking waves

The hand is BEACHDATA column 7 of the level (`*(0x6e9910 + 532 level)`, `0x4e280d`), not
the wave flag `0x952a20`. Column 7 = 0 at G-Land, Mundaka, Pipeline, Teahupoo and their
variants.

- Default branch: `yaw = -35`, `w = (sin 35, 0, -cos 35)`, eye at bearing **-55 deg**, the
  exact x-mirror of the right's -125; the clamp bounds mirror too (`[-55, 45]`). Read in the
  code; not recorded on a left.
- Curl branch: the comparisons flip (`R.x < mid`) and `W'` is **not** negated
  (`0x4e2922` negates only on a right), so `W' = (1, 0, 0)` and the z-flip test becomes
  `E.x >= -0.5`. `V = P+0xe00` and the markers are the left beach's own. Whether the result
  is the mirror of the right depends on those values, which no left recording holds
  (LIVE_REQUEST).
- Prone: `2.7 V - 3.3 W` with `W = (0,0,1)`: a mirror only if `V.x` flips on a left
  (*inference*).

## 9. Verification, unknowns, live requests

`python tools/compare/checks/camera/check_camera.py` (detail in `.superpowers/lane/camera.txt`):

| figure | inputs from record N | inputs from N-1 | from N+1 | value |
| --- | --- | --- | --- | --- |
| one-step target error, default / prone / curl | rider node, h, P+0x34, zone, node2 z, markers, P+0xe00 | BEACH_CAM state (cams.bin) | none | 8.6e-06 / 9.0e-06 / 8.2e-06 |
| one-step eye error, same | same | same | none | 4.9e-06 / 1.8e-06 / 8.6e-06 |
| respawn eye error | same, reset + update | same | none | 0.051 (the reset's unrecorded rider) |
| chained eye bearing error, riding (2359) / vx > 18 (174) / curl (216) / ry > 1.5 (873) | same | own state, snapped at each respawn | none | 0.001 / 0.000 / 0.001 / 0.001 deg; dist_h, dy 0.000 |
| chained, all updated records | same | own | none | 99 % 0.054 deg, max 0.411 (prone after a respawn) |
| viewer's chase_cam model, chained (2-D ease_dir, no length ease, no curl branch, late `D`) | same | own | none | max 40.6 deg; vx > 18 max 28.8 |
| the game's ease without the curl branch / with late `D` only | same | own | none | max 40.7 / 1.6 deg |
| wipe-out: view leaves the crash eye | P+0x18c8 | | none | 1 record after phase 4/5, 5 of 5 |

The two .bss vectors the snapshot lacks come from their static initializers:
`DAT_006e6814 = (1, 0, 0)` (`0x4a9e10`) and `DAT_006e91e0 = (0, 0, 1)` (`0x4a9e70`). The
data agree with both but cannot single them out (section 4.1); the agreement is a consistency
check, not a proof of the values.

Not exercised by any recording: the break-script modes 1..4 (4.3), `C+0x318`, the air,
tube (mode 7), duck-dive, steer_mode-1 and `P+0x460` branches, FOLLOW_CLOSE / FPS /
LOOK_BACK, left beaches.

LIVE_REQUEST (for the controller):
1. Sebastian free surf, a ride long enough that `0x90e3d4` goes non-zero (no wipe-out for
   about 3300..8400 frames, or until it changes): per record cams.bin as now plus BEACH_CAM
   `+0x2a0..+0x2b4`, `*0x938748`, `0x90e3d4`. Output shape: the same camera.csv +
   cams.bin.
2. A left (Teahupoo or Pipeline) free-surf ride with the same capture, including `P+0xe00`,
   through at least one curl approach and one wipe-out.
3. For the wipe-out camera: per record during mode 3, the manager camera pointer
   `*(DAT_0071bff4 + 0xb4)`, WIPEOUT_CAM_2 (`P+0x1a34`) `+0x2e0..+0x300` and its matrix, and
   the pelvis bone's world translation.

## 10. TEAEVE: where its wave comes from

`TEA EVE.BEACH` (stash TEAEVE.ST2) names the grid `teaeve` on all three `wave` lines, and no
stash holds `TEAEVE.WAVE`; TEAEVE.ST2 holds `TEA EVE.WAVE` (with the space), as OPENSEA.ST2
holds `OPEN SEA.WAVE`.

The loader resolves it by a **fallback to the beach's own name**, read in the binary:

- The `wave` line (`FUN_004aa730`) registers the grid name with `FUN_005bda70` ->
  `FUN_005bdaf0` (table `0x950f90 + 16 i`, at most 3).
- `FUN_005bb1e0(i)` loads grid `i`: it builds `<name> + ".wave"` (the suffix at `0x682f1c`,
  `0x5bb26f`) and `FUN_0050df30() + ".wave"` (`0x5bb288`), and looks the first up with
  `FUN_004a5640` (`0x5bb2bd`); **only if that fails** it looks up the second (`0x5bb2d4`). If both fail the
  grid table `0x930db0 + 0x2808 i` is zeroed (no wave).
- `FUN_0050df30` returns the string at `0x6e9860 + 532 * level` (`0x50df67`), which the
  BEACHDATA parser `FUN_004ad6a0` fills from **column 1** (`sscanf` argument order at
  `0x4ad8b2..0x4ad8c0`: column 0 -> `0x6e9840`, 1 -> `0x6e9860`, 2 -> `0x6e9880`, 3..6 ->
  `0x6e9890..0x6e98f0`, 32 bytes each except column 2's 16).
- Column 1 of the TEAEVE row is `TEA EVE`, so TEAEVE loads `TEA EVE.WAVE`. A beach with no
  `wave` line at all (OPEN SEA) gets one `default` registration (`FUN_005bb0f0`), misses
  `default.wave`, and falls back to `OPEN SEA.WAVE` the same way.

Measured: `TEA EVE.WAVE` is byte-identical to `TEAHUPOO.WAVE` and `TEANIGHT.WAVE` (13270
bytes). Every other beach's `wave` names resolve directly (BEACHDATA and stash listing,
this lane's scratch scan).

Port rule: look up `<wave column>.WAVE`; if absent, `<BEACHDATA column 1>.WAVE`; if absent,
no wave.
