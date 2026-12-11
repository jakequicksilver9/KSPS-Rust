# CAMERA: the in-ride chase camera (BEACH_CAM), the wipe-out camera, and TEAEVE's wave

Everything here is read from `kspsOLD.exe` or measured on three free-surf recordings
(camera.csv, cams.bin, the snapshot; README in each), all gameplay:

| name | directory, snapshot | what it holds | checker |
| --- | --- | --- | --- |
| camera | `captures/live/camera/sebastian/`, `plan8_camera_seb.snap` | a right, 5000 records, mode 0 only, 5 wipe-outs | `check_camera.py` |
| long | `captures/live/camera-long/sebastian/`, `camera_long_seb_p1.snap` | a right, 4392 records, one ride long enough for `rw_stage` to run 0 -> 5: camera mode 4 | `check_cammodes.py` |
| left | `captures/live/camera-left/teahupoo/run2/`, `camera_left_tea_2.snap` | a **left**, 2130 records, 225 curl records, one wipe-out with the pelvis and WIPEOUT_CAM_2 recorded | `check_cammodes.py` |
| tube | `captures/compare/snap/`: `query_sebastian_1`, `query_trestles_1`, `query_wavehouse_1`, `coverage_sebastian_1_lib`, `coverage_sebastian_3_lib` | rights, 314 mode-7 records drawn by BEACH_CAM; the `view` region holds the drawn view matrix (section 11) | `check_tubecam.py` |

The checkers are under `tools/compare/checks/camera/`. Anything else is marked *inference*.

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
- the update `+0x38`(`h = 0`), which sets the mode again at its top (`FUN_004e1440`), so the
  reset's own update already runs in the break-script mode of that frame.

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
| `C+0x2a0` | camera mode 0..4 (`FUN_004e1440`, section 4.3); 0 and 4 recorded |
| `C+0x2a4..0x2b4` | break-script state copied each update by `FUN_005c23e0`: `+0x2a4` byte = `rw_stage != 0`, `+0x2a8` = `*(*0x938748)`, the break mode of the keyframe under the schedule cursor (WAVE_TIMELINE.md 3), `+0x2ac` time left, `+0x2b0` = `rw_stage` (`0x90e3d4`), `+0x2b4` progress through the stage. Equal to the player's copy `P+0x474..0x484` (field_map `break_active` .. `break_stage_k`) on every updated record (long, left) |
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
   (snap: reset to `T`). In mode 7 and the duck-dive branch the spring is instead reset to
   `T` every frame (`FUN_004df3a0` at `0x4e1f9a`), so `eye = T` (section 11).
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
| state `P+0x2c` is `0x47`/`0x48` (duck dive) with `P+0x1848 > 0.75`, level != 6 | as mode 7 below, then `off.z := -0.25` if above (`0x4e1b80`); the eye is pinned to the target as in mode 7 | none: 0.8 is stored but no spring runs | 4 records, as the state before a tube entry (section 11) |
| `P+0x34 == 7` (the tube) | section 11: the eye `S = ` WAVEDATA slot 120 from the rider toward a point of the barrel's axis, eased `4.5h`; **no spring**: the eye spring is reset to the target every frame (`0x4e1f9a`) | none (`C+0x348` not written) | 314 records, exact (section 11) |
| `FUN_004e15d0`: airborne off the lip (`P+0x45c`, `air_clock/air_time_est < 0.98`) | `T = R - W * d`, `d` = 5 (4 if `P+0x462`, 3 if `DAT_006ecf48 != 0`) | 0.88 | no (`P+0x45c` = 0 on every record) |
| `steer_mode P+0xd14 == 1` | from `P+0x1934`, `DAT_006e7030 * 0.625`, `W * 3.5`, `-1.25`: not worked through | 0.8 | no (`d14` is 0, 4, 5, 8 only) |
| `P+0x460 == 0` (**riding**) | `off = FUN_004e2770(h)` (section 4); `u = off/|off|`; `L = 4h |off| + (1-4h) L` (snap: `|off|`); `T = R + L u` | `col17 * 0.667 * 1.0 * 1.1` if `C+0x2a0 == 0`, else **1.0** (`0x4e2641`) | yes: camera 2849, long 3999 (1199 in mode 4, stored `C+0x348` = 1.0 on all of them), left 1513; exact |
| otherwise | `T = R - 5.8 W` | 0.8 | no |

`V = P+0xe00` measured `(-0.99912, 0, 0.04187)` on every Sebastian record and `(0.99932, 0,
0.03676)` on every Teahupoo record (field_map `wave_axis_x`/`wave_axis_z`, formerly
`unk_player_0e00`: the flat unit of `M(0x1d) - M(0x17)`, set per beach at session start by
`FUN_004ae080`, SESSION_START.md AXIS; constant through a ride, its x flips with the hand). `W = DAT_006e91e0` (.bss, not in the
snapshot) is `(0, 0, 1)`, written by the static initializer at `0x4a9e70`; the 928 mode-4
records agree to 1e-7 (a consistency check, not an independent test: they are the only
records that read it here). The mode-4 eye rests at bearing -130.2 deg (camera.csv
"rest" -130.6 including the spring).

`col16`, `col17`, `col18`, `col19` are BEACHDATA columns (the level's record at
`0x6e9910 + 532 * level`, `+0x24 / +0x28 / +0x2c / +0x30`); `col7` (`+0x00`) is the hand.
Sebastian: col7 = 1, col16 = 0.9 (scale 0.873), col17 = 1.6 (rate 1.17392, `C+0x348`
measured 1.1739), col18 = 1.5, col19 = -0.93. Teahupoo: col7 = 0, col16 = 1.25 (scale
1.2125), col17 = 2.2 (rate 1.61414, measured), col18 = 1.5, col19 = -0.64.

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

The test is at `0x4e28db..0x4e2906`. In mode 4 `past` is not asked: measured on the long
ride, 7 mode-4 records with the rider in zone 9 behind `M(0x28).z` but at x 27.4..28.1, short
of `mid` = 31.6, take this branch (target to 6.0e-06); with the mode-0 test they would be
default records (chained bearing 3.4 deg off).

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
-x side makes the test pass: `V'.z = -|V.z|`. It reproduces all 216 curl records of the
camera ride and all 118 of the long ride. The rights alone cannot separate it from
`-P+0xe00`; the left separates them (section 8): over the three recordings (216 + 118 + 225 curl
records) only `(1, 0, 0)` passes all; `-P+0xe00` misses 201 of the left's 225, `(-1, 0, 0)`
misses 118 / 201 (long / left), `(0, 0, -1)` misses 178 / 56 on the rights, `(0, 0, 1)` 6 / 2
/ 177 (`check_camera.py`, `check_cammodes.py`). `W'` enters only through `dot(E, W') >= -0.5`,
so the data bound a region, not a value: of these 5 candidates only `(1, 0, 0)` passes all.
The value is the initializer's at `0x4a9e10`; the left confirms it and the hand rule
(negated only on a right) as consistent.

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

### 4.3 The break-script modes (`C+0x2a0` = 1..4): mode 4 measured, 1..3 read only

**Trigger.** `FUN_004e1440` (`0x4e1440..0x4e15c3`, read in the assembly) sets the mode at the
top of every update from the copy `FUN_005c23e0` has just made (section 3): `type` =
`+0x2a8`, the break mode of the keyframe under the schedule cursor (`*(*0x938748)`, 0..5,
WAVE_TIMELINE.md 3 "The break schedule"); `stage` = `+0x2b0` = `rw_stage`; `k` = `+0x2b4` =
`(rw_clock - start[stage]) / duration[stage]` of the installed mode object (`*0x92c368`:
durations at `[+4] + 4 stage`, starts at `+8 + 4 stage`), 1.0 when the duration is 0
(`0x5c244a`). Constants are f32 (`0x62e2b0` 0, `0x62e2a8` 1, `0x62fc18` 0.3, `0x62e3b4` 0.5,
`0x62e47c` 0.2).

| `type` | `stage` (and `k`) -> mode |
| --- | --- |
| 4 or 5 | 1: `k > 0.5` -> 1, else 0; 2 -> 1; 3: `k <= 0.5` -> 1, else 2; 4 -> 2; 5: `k < 0.2` -> 2, else 0 |
| 2 or 3 | 1: `k > 0.3` -> 3, else 0; 2, 3 -> 3; 5: `k < 0.5` -> 3, else 0 |
| 0 or 1 | 1: `k > 0` -> 4, else 0; 2, 3 -> 4; 5: `k < 1` -> 4, else 0 |
| other type, `stage` 0 (`+0x2a4` = 0), or stage 4 with type 0..3 | 0 |

(Stage 3 of type 4/5: `0x4e1563` tests C0|C3, so `k = 0.5` gives 1, not 0 as this account
said before.) `DAT_006ecf44` (mode 0 when non-zero) has no writer: its only reference in the
binary is the read at `0x4e1442`, so it is 0.

So the camera mode follows the break stage: type 0/1 -> mode 4 through stages 1..3 and all of
stage 5 while `k < 1`; type 2/3 -> mode 3; type 4/5 -> modes 1 then 2. Stage 0 (no break running) is
always mode 0, which is why the camera ride never left it (the wave restarts after each
wipe-out).

Measured (`check_cammodes.py`): `FUN_004e1440` on record N's player copy `P+0x474..0x484`
reproduces the recorded `C+0x2a0` on every updated record of the long ride (0: 2957, 4: 1199)
and the left (0: 1808), and the camera's copy equals the player's on all of them. The long
ride's type is 0: stage 1 at rec 3192 (`k` 0.0016) -> 4; stage 2 at 3792 -> 4; stage 3 at
3942 (`k` 1.0, a zero-length stage) -> 4; stage 4 at 3943 -> **0** for one record; stage 5 at
3944 -> 4 to the end. The left's type is 4: stage 1 from rec 1572 with `k` 0.0021 rising
0.00208 a record (an 8.0 s stage), so mode 0 until `k > 0.5`; the rider wiped out at rec
1729 (`k` 0.327) and BEACH_CAM did not run again until the respawn, after which the stage was
0. Modes 1..3 are therefore in no recording (LIVE_REQUEST 1).

**Mode 4** differs from mode 0 in exactly two places, both measured on the long ride:

1. the riding rate is 1.0 instead of `col17 * 0.7337` (section 3; stored `C+0x348` = 1.0 on
   all 1199 mode-4 records);
2. the curl branch is taken when `tubeish`, without `past` (4.1; 7 records).

Otherwise mode 4 runs the default branch (4.2) unchanged (`0x4e2b48`: modes 0 and 4 go to
`0x4e32bc`). Chained on its own state with the mode from record N, the eye's bearing error on
the 1199 mode-4 records is at most 0.001 deg (dist_h, dy 0.000). Controls: with the mode
forced to 0 it reaches 18.2 deg and 0.57 in dist_h; with the mode used for the rate only,
13.9 deg; for the curl only, 5.9 deg.

**Modes 1, 2, 3** (`0x4e2bc7..0x4e324d` and `0x4e324d..0x4e32bc`), read in the assembly, not
recorded. Mode 1 still takes the curl branch of 4.1 when `tubeish and past`; modes 2 and 3
never do. Otherwise (pseudo-code, `R` rider, `V = P+0xe00`, `M(k)` markers, `hand`, `s`, `m`,
`yaw` as in 4.2):

```
A, B = M(0x18), M(0x19)  type 2                (mode 3)
       M(0x1b), M(0x1a)  type 5                (modes 1, 2)
       M(0x1a), M(0x17)  types 3, 4            (mode 3 / modes 1, 2)
d1   = dot(B - A, R - A)  type 2;   dot(A - B, R - A)  otherwise
gap  = |A.x - B.x| + (5 if dot(R - B, A - B) < 0 else -3)       (DAT_0066a15c, DAT_0066a160)
f4   = hand * |dot(B - M(0x0c), V)|
near = |B.x - R.x| < gap
special = tubeish and (mode 1 and near  or  mode 2/3 and d1 < 0)
```

Special (`0x4e2f01`), a curl variant:

```
axis = FUN_0059a1c0(board node P+0xd24 matrix, W = DAT_006e91e0)   (row 2, JTURN.md 2)
c    = dot(axis, V)
T    = FUN_004e08f0(P, rider node, wave record 0x92c8c8 + 0x248 * FUN_005c2550())  (tube vector)
if dot(T, axis) > 0: T = -T
snap: off = 2 T                       (C+0x334 untouched)
else: L' = (1 - 5h) C+0x334 + 2 * 5h;  C+0x334 = L'                (DAT_0062e410, DAT_0066a154)
      off = L' * (8h T + (1 - 8h) u)                               (double 8.0 at 0x6355b8)
if dot(off, E/|E|) < -0.5  or  |c| < 0.707:  off.z = -4            (DAT_00633658)
return off   (C+0x328 = off; the update then eases its length again, section 3)
```

Not special (`0x4e324d`):

```
edge = M(0x0c).x + hand |M(0x19).x - M(0x14).x|
if edge*hand > R.x*hand:  s *= col18;  yaw = 2 col19 (R.x - (M(0x0c).x + f4))
else:                     yaw = 2 (R.x - (M(0x0c).x + (2 gap + |f4| + 13) hand))   (DAT_0066a170)
m = 1.45;  then the clamp and the offset of 4.2 (yaw in degrees)
```

Both use rate 1.0 in the update. Which markers are near the break point (`M(0x17..0x1b)`,
`M(0x0c)`, `M(0x14)`) is not traced here; the port reads them from `wave2` like the others.

The other branch (`C+0x318` set by `FUN_004e1000`: another object within 200 units, through
`DAT_006e8d60`), in modes 0 and 4 only, and only when `dot(V, C+0x31c) > -2.0`
(`0x62e2a4`, `0x4e2b8b`): `s *= 1.2`, `m = 1.4`, `yaw = 55 hand` (the eye swings to the
front side). *Inference*: a multi-surfer case; not in any recording.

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
5 wipe-outs on the camera ride, 1 on the left). The manager draws WIPEOUT_CAM_2 on every
mode-3 record of the left (camera.csv `mgr_name`, 322 records; the recording's README); `P+0x1a08` reads BEACH_CAM
throughout (section 1).

Its update `FUN_004e3bc0` looks at the pelvis bone (`BIP01_PELVIS`) and places the eye.
**WIPEBODY.md 5 is the complete account** (it corrects the first version of this section:
the direction is measured from the camera's previous eye, the lowest-y clamp runs in both
branches, the rate under water is `1.2 * 1.5`). In short:

- `wipe_phase` (`P+0x18c8`) not 4/5: `dir = flat(eye' - pelvis)` normalised (`eye'` the
  camera's previous eye); target x/z = the held eye, or pelvis + 3.0 `dir` when the pelvis
  is nearer than 3.0; y = water at `eye'` + 1. Rate 1.2.
- `wipe_phase` 4 or 5 (under water): target = pelvis + 3.5 `dir` (`dir` as last set), y =
  water at `eye'` - 0.8. Rate 1.8. **The eye goes under water and looks down at the sinking
  pelvis.**
- both: `y = min(y, +0x2e0)`, `+0x2e0 := y`.

Measured: the view's x/z leaves the crash eye exactly one record after `wipe_phase` becomes
4/5 in all 5 wipe-outs of the camera ride (`check_camera.py`, "wipe") and in the left's
(phase 4 at 1786, view at 1787; `check_cammodes.py`). On the left (`check_cammodes.py`, which
also runs WIPEBODY's probe on this file):

| figure | inputs | value |
| --- | --- | --- |
| `+0x2f4` vs `flat(view eye N-1 - recorded pelvis N)` normalised, phases 0..3 | N-1 eye, N pelvis | max 6.6e-06 (56 records) |
| `+0x2f4` held through phases 4/5; `+0x2e0` never rises | | 0.0; 0 rises |
| WIPEBODY's posed bone vs the recorded pelvis (camera.csv `pelvis_*`), 4/5 / 0..3 | node, rows, clip, controller of N | max 8.3e-05 / 0.034 (blends) |
| look through the bone, 4/5 / 0..3 | same | max 0.034 / 0.226 deg |
| target y (the ported query at `eye'`), x/z, 4/5 | eye M-1; bone, wave of M | max 0.000, 0.001 |
| chained eye from the crash, 4/5 | N only | max 0.000 (194 records) |

So WIPEBODY.md's model holds on a left unchanged: nothing in `FUN_004e3bc0` reads the hand,
and the recorded pelvis confirms the bone formula directly (WIPEBODY.md measured it only
through the look angle).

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
the wave flag `0x952a20` (0 on every record of the left, 1 at Sebastian). Column 7 = 0 at
G-Land, Mundaka, Pipeline, Teahupoo and their variants. Measured on the left (Teahupoo run2,
`check_cammodes.py`; one step from record N-1's camera state, and chained from the first
respawn on its own state):

| branch | read | records | one-step target err | chained bearing err | real bearing p10/50/90 |
| --- | --- | --- | --- | --- | --- |
| default | `yaw = -35`, `w = (sin 35, 0, -cos 35)`, rest **-55 deg**, the x-mirror of the right's -125; clamp `[-55, 45]` | 1288 | 9.1e-06 | max 0.001 deg | -64.9 / -55.8 / -39.7 |
| curl | `R.x < mid`; `W' = (1, 0, 0)` not negated (`0x4e2922`), so the z-flip test is `E.x >= -0.5`; eye to `6 V'` on the +x side | 225 | 8.0e-06 | max 0.000 deg | -34.3 / -11.0 / -1.8 |
| prone | `2.7 V - 3.3 W`: `V.x` flips, so the target bearing is -49.9 (right: -130.2; arithmetic on the recorded `V`) | 293 one-step (+ 2 respawn); 295 chained | 9.2e-06 | max 0.078 deg | -48.2 / -46.4 / -46.2 |

All three are mirrors of the right up to the beach's own `|V.z|`, scale and rate: the curl
eye's target rests at bearing -2.4 (right: -177.6; on the left `6 V'.z` = -0.22 is
raised to the -0.25 cap, on the right -0.251 is not; arithmetic on the recorded `V`). The chain over all 1808 BEACH_CAM records: max 0.078
deg, dist_h 0.007, dy 0.004 (the prone records after the respawn, as on the right).

## 9. Verification, unknowns, live requests

`python tools/compare/checks/camera/check_camera.py` (camera ride; detail in
`.superpowers/lane/camera.txt`) and `python tools/compare/checks/camera/check_cammodes.py`
(long and left rides; detail in `.superpowers/lane/cammodes.txt`; `--no-probe` skips the
WIPEBODY probe):

| figure | inputs from record N | inputs from N-1 | from N+1 | value |
| --- | --- | --- | --- | --- |
| one-step target error, default / prone / curl (camera) | rider node, h, P+0x34, zone, node2 z, markers, P+0xe00 | BEACH_CAM state (cams.bin) | none | 8.6e-06 / 9.0e-06 / 8.2e-06 |
| one-step eye error, same | same | same | none | 4.9e-06 / 1.8e-06 / 8.6e-06 |
| respawn eye error | same, reset + update | same | none | 0.051 (the reset's unrecorded rider) |
| chained eye bearing error, riding (2359) / vx > 18 (174) / curl (216) / ry > 1.5 (873) | same | own state, snapped at each respawn | none | 0.001 / 0.000 / 0.001 / 0.001 deg; dist_h, dy 0.000 |
| chained, all updated records | same | own | none | 99 % 0.054 deg, max 0.411 (prone after a respawn) |
| viewer's chase_cam model, chained (2-D ease_dir, no length ease, no curl branch, late `D`) | same | own | none | max 40.6 deg; vx > 18 max 28.8 |
| the game's ease without the curl branch / with late `D` only | same | own | none | max 40.7 / 1.6 deg |
| wipe-out: view leaves the crash eye | P+0x18c8 | | none | 1 record after phase 4/5, 5 of 5 (+ 1 of 1 left) |
| camera mode `C+0x2a0` from `FUN_004e1440` (long / left) | player `P+0x474..0x484` | | none | 0 of 4156 / 0 of 1808 off |
| one-step target error, long (mode 0 and 4) / left | as above + the mode | BEACH_CAM state | none | max 8.7e-06 / 9.2e-06 |
| chained bearing error, long: mode-4 default (1192) / mode-4 curl (7) / all (3301) | as above + the mode | own, from the respawn at 1091 | none | 0.001 / 0.000 / 0.064 deg |
| same, controls: mode forced 0 / mode in the rate only / in the curl test only | same | own | none | 18.2 / 13.9 / 5.9 deg |
| stored rate `C+0x348` (long / left riding updates) | the mode | | none | 0 of 3999 / 0 of 1513 off |
| chained bearing error, left: all (1808) / riding (1431) / curl (225) | as above | own, from the respawn at 71 | none | 0.078 / 0.001 / 0.000 deg |
| `DAT_006e6814` candidates over 559 curl records (3 rides) | | | none | only `(1, 0, 0)` passes all |
| left wipe-out (section 6 table) | see there | | none | chained eye 0.000; bone vs pelvis 8.3e-05 |

The two .bss vectors the snapshot lacks come from their static initializers:
`DAT_006e6814 = (1, 0, 0)` (`0x4a9e10`) and `DAT_006e91e0 = (0, 0, 1)` (`0x4a9e70`). With
the left recording, of 5 candidates for `DAT_006e6814` only `(1, 0, 0)` passes all curl records
(4.1); the data bound a region, the value is the initializer's. `DAT_006e91e0` is
still only a consistency check (the prone targets on both hands agree with it to 9.2e-06).

Not exercised by any recording: the break-script modes 1..3 (4.3), `C+0x318`, the air,
the duck-dive branch beyond the 4 records before tube entries (section 11), the tube on a left, steer_mode-1 and `P+0x460` branches, FOLLOW_CLOSE / FPS /
LOOK_BACK.

LIVE_REQUEST (for the controller):
1. Modes 1 and 2: Teahupoo free surf (break type 4 there) ridden through stage 1 past
   `k = 0.5`: no wipe-out for about 4 s (half the 8.0 s stage 1 measured on run2) after
   `0x90e3d4` goes 0 -> 1, then
   as long as possible (stage 2 -> mode 1, stage 4 -> mode 2). Keep the rider out of the
   barrel for some of it (the non-special path) and in zone 9 for some (the special path).
   Same capture as `camera-long` (`--long`, cams.bin, camera.csv). Output shape: the same.
   Mode 3 needs a beach whose schedule picks type 2 or 3: the per-keyframe type is the
   player's `P+0x478` (`break_mode`); a beach list with the types seen would pick it.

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

## 11. The tube camera (mode 7)

Gameplay, free surf, the default camera. Read in the assembly of `FUN_004e1620`
(`0x4e16bf..0x4e16cb`, `0x4e1c47..0x4e1f9a`, `0x4e1fcd..0x4e20cd`, `0x4e268b..0x4e270a`),
`FUN_004e08f0` (`0x4e08f0..0x4e0bbf`), `FUN_004df250`, `FUN_0059a160`, `FUN_004df3a0`;
measured by `check_tubecam.py` on the 314 tube records of five free-surf snapshots (the
`tube` row of the table at the top), whose `view` region is the drawn view matrix (eye
`-t R^T`, look = column 2; SNAPSHOT.md). No demo or replay frame is used.

### 11.1 Which camera

BEACH_CAM stays the drawn camera: nothing switches cameras at a tube entry, and on every
used tube record `P+0x1a08` is BEACH_CAM and the view follows the branch below to 2.2e-05.
The tube is a branch of BEACH_CAM's update, chosen by `P+0x34 == 7` (`sete` at `0x4e16cb`,
tested at `0x4e1c47`) after the prone branch (mode 4) and the duck-dive state test, before
the air, steer-mode and riding branches. So in the tube neither the curl branch (4.1) nor
the default (4.2) runs, `FUN_004e2770` is not called, and the break-script camera mode
`C+0x2a0` (4.3) has no effect.

### 11.2 The tube point, `FUN_004e08f0(P, &c, node, S)`

`node` is the followed rider node `C+0x1f8` (translation `N`, row 0 of its matrix); `S` is
WAVEDATA slot 120 (`0x92c8c8 + 0x248 b`, `b = FUN_005c2550()`). The function also reads
slots 115, 116, 118, 119 (`0x92c8b4`, `0x92c8b8`, `0x92c8c0`, `0x92c8c4`), the grid's
x bounds `xlo = 0x6840b4`, `xhi = 0x6840b8` (wave2 `grid_box`; the static bytes there, -2 and
2, are overwritten when a wave loads) and the hand (BEACHDATA column 7, `0x4e09bf`).

```
ahead = N.x <= (N + row0).x               (FUN_0059a160 of (1, 0, 0): row0.x >= 0)
x     = ahead ? N.x + S : N.x - S
right (col7 != 0):
  x <= xlo:  P = (xlo, s115, s116)
  else:      t = min((x - xlo) / (xhi - xlo), 1);  P = (x, lerp(s115, s118, t), lerp(s116, s119, t))
left (col7 == 0):
  x >= xhi:  P = (xhi, s118, s119)
  else:      t = min((xhi - x) / (xhi - xlo), 1);  P = (x, lerp(s118, s115, t), lerp(s119, s116, t))
lerp(a, b, t) = (1 - t) a + t b            (FUN_004df250)
c = unit(N - P)                            (unnormalised if |N - P|^2 <= 1e-10)
```

So `P` is a point of the barrel's axis: `S` ahead of the rider in x (on the side row 0 of
the rider node points to), at a height and depth that slide linearly along the grid's x
from (slot 115, slot 116) to (slot 118, slot 119). The function's return value, from
`FUN_004d9940` (the depth routine, clamped to [0, 1]), is discarded by the camera
(`fstp st(0)` at `0x4e1c96`): **the camera does not read the tube depth `d`.** Recorded
values (wave2): `S` = 2.0 at Sebastian, Trestles and Indoor; slots 115/116 -> 118/119 are
(1.0, 6.0) -> (1.0, 4.0), (0.5, 2.3) -> (0.5, 2.3), (0.0, 5.0) -> (-0.5, 6.0). Slot 117 is not
read.

### 11.3 The eye (`0x4e1c53..0x4e1f9a`)

```
v   = -c                                        (toward P; 0x4e1ca3..0x4e1cbc)
W'  = right ? -DAT_006e6814 : DAT_006e6814       ((-1,0,0) on a right, (1,0,0) on a left)
if dot(E, W') >= -0.5:  v.z = -|v.z|            (DAT_006322bc; E = C+0x338 * C+0x344, last frame's eye - rider)
off = S * (snap ? v : 4.5h v + (1 - 4.5h) u)    (u = C+0x328; 4.5h: double at 0x635280; 1 - 4.5h: DAT_00633620)
C+0x328 = off / |off|
L   = snap ? |off| : 4.5h |off| + (1 - 4.5h) |E|   (blended with C+0x344, not with C+0x334) -> C+0x334
T   = R + L C+0x328
eye = T                                          (FUN_004df3a0(T) on the eye spring, 0x4e1f9a, every frame)
```

There is no beach scale (`col16`), no z cap (the curl branch and the duck branch have one)
and **no spring**: `FUN_004df3a0` sets the spring's `y1 = y2 = T` and its difference terms
to 0 every frame, and `C+0x348` (the rate) is not written. The only smoothing is the
`4.5h` ease of the direction and the length (time constant about 0.22 s at 60 Hz).

### 11.4 The look (`0x4e1fcd..0x4e270a`)

`E = eye - R`; the look offset's target is `K = (0, 0.3 E.y, 0.3 E.z)` (`DAT_0066a134`),
through its own spring `C+0x2e8` (`FUN_004df3e0(K, h, 0.7, 1e6)`, `0x4e2697`; snap: reset).
The camera sits at the eye and looks at `R + K'` (`FUN_004b4d30`, `FUN_0059ad80`), up = +y.
So the rider is **not** at the view centre in the tube: the aim point is pulled 30 % of the
way toward the eye's own height and depth, and the view looks more along the barrel than
at the rider (measured: 6.6 deg p50, 19.9 deg max between the look and the rider). `K` eases
back to 0 at the same rate once the rider leaves mode 7 and the duck branch.

The field of view does not change: the recorded projection is `m00 = 1.3764`,
`m11 = 1.8352` on every tube record and on riding records (no zoom, no widening).

### 11.5 What the player sees, entry and exit

At rest (`|E| -> S = 2`) the eye is 2 units from the rider, on the side row 0 of the rider
node points to, drawn toward the barrel's axis in height and depth, looking back at the
rider with the barrel around him. On the five recorded runs (all rights, all with row 0
x > 0) the last eye offsets are at bearings -46..+24 deg, `|E|` 2.00..2.06, height -1.04..+0.54:
on the +x side of the rider, the opposite side from the curl branch's eye (`6 V'` on -x,
bearing -170..-180).

- **Entry.** No snap. The direction eases from the riding branch's `u` and the length from
  the last `|E|` at `4.5h` a frame; the eye has no spring lag. Trestles (entry from riding
  state `0x32`): the eye swings from `|E|` 5.2 at bearing -162 round the -z side to the +x
  side (bearing -46, `|E|` 2.05) in about 0.8 s. Sebastian and Indoor enter from the duck-dive branch (`0x47`), which already aims
  at the same tube point (below), so the eye is already pinned and near.
- **Exit.** Every recorded run ends in a wipe-out: WIPEOUT_CAM_2 takes over from the tube
  eye (section 6). A clean exit (mode 2 through `FUN_004da520`, TUBE.md 2.3) is asm-only:
  the riding branch resumes with `u` = the last tube unit, `L` = `C+0x334`, and the eye
  spring starting at rest on the tube eye (difference terms 0), so the eye eases to the
  curl or default target through the `4h` ease and the beach-rate spring (sections 3, 4).
- **The duck-dive branch** (state `0x47`/`0x48`, `P+0x1848 > 0.75`, level != 6;
  `0x4e18db..0x4e1c42`) is the same computation with one difference: after the blend,
  `off.z := -0.25` if above (`0x4e1b80..0x4e1b95`). It also pins the eye (it jumps to
  `0x4e1f6b`). Its rate store 0.8 (`0x4e1c38`) is never used.

Dependencies: the branch reads the rider node (translation, row 0 x), the hand, `xlo`/`xhi`,
WAVEDATA slots 115..120, `h` and its own state. It reads **no** tube depth, balance
(`P+0x10`), stance byte (`P+0x1dc`), break-script mode or beach camera column.

**Left breaks** (asm-only, no left tube is recorded): the flip test's `W'` is `(1, 0, 0)`
(the flip when `E.x >= -0.5`), and the tube point's clamp sits at `xhi` instead of `xlo`
with `t` measured from `xhi`. The side of the eye still follows row 0 x of the rider node.
*Inference*: on a left the rider faces -x in the barrel and the eye goes to -x, the mirror.
**Goofy**: *inference*: nothing in the branch reads the stance; the eye follows the node's
row 0 wherever the goofy pose puts it.

### 11.6 Verification

`python tools/compare/checks/camera/check_tubecam.py` (detail in `.superpowers/lane/tubecam.txt`):

| figure | inputs from record N | from N-1 | from N+1 | value |
| --- | --- | --- | --- | --- |
| one-step eye error, 313 records (309 tube-to-tube, 4 entries from the duck branch) | rider node translation and row 0 x, `h`, grid box x, WAVEDATA 115..120, col7 | view eye and rider node (BEACH_CAM state: `u`, `E`) | none | p50 5.6e-06, max 2.2e-05 |
| control: `v.z = -\|v.z\|` always | same | same | none | 105 of 313 off, max 0.164 |
| control: no flip | same | same | none | 0 of 313 off: the flip was taken on 32 records but `v.z` was already negative there, so the data bound the test, not the operation |
| control: `P` at slots 118/119 (no lerp) | same | same | none | 255 of 313 off, max 0.053 |
| control: `P` on the other side of the rider | same | same | none | 313 of 313 off, max 0.55 |
| chained eye, own state from the first scorable record of each run | same | at the start only | none | eye max 2.7e-05, bearing max 0.001 deg |
| look: view column 2 vs `unit(R + K' - eye)`, `K` spring chained from rest 90 records before | rider node, view eye (`E`), state, `P+0x1848` | own | none | max 0.001 deg (vs the rider: p50 6.6, max 19.9 deg) |
| projection in mode 7 and riding | view region | | none | `m00` 1.3764, `m11` 1.8352 on all |
| viewer (`chase_cam.rs`, no tube branch), chained from the recorded state before each run | as above + markers, zone, board node z, `P+0xe00` | at the start only | none | bearing p50 132.8, max 179.7 deg; `\|E\|` p50 3.37, max 5.57; eye position max 9.24; look max 173.4 deg; branch: curl 301, default 13 |

Not scored: the Trestles entry record (its previous record ran the riding branch, whose `u`
is the spring's target, not in the view). Sebastian `_lib` files have no `wave2`: their grid
box and WAVEDATA come from `query_sebastian_1` (equal on all nine Sebastian files with
`wave2` and on all three of the beach's waves). Excluded, with the reason measured:
`coverage_wavehouse_1` and `coverage_wavehouse_1_lib` were drawn by FOLLOW_CLOSE_CAM
(`P+0x1a08` on all 2848 tube records: the camera toggle, action `0xd6`, section 1);
`coverage_sebastian_1` (932 tube records, mostly coverage-written cells) has `P+0x1a08` =
BEACH_CAM but a view that does not follow this branch (eye about 3.6 from the rider, error
0.3); the drawn camera is the manager's (`*(DAT_0071bff4 + 0xb4)`), which the snapshot does
not record (*inference*: a camera the coverage driver's inputs selected).

### 11.7 What the viewer does differently

`crates/ksps-viewer/src/chase_cam.rs` (as of `dca2c91`) has no mode-7 or duck-dive branch:
`BeachCam::update` sends every mode but 4 to `want_offset`, so in the tube the curl branch
runs (301 of 314 records: zone 9, board node beyond marker `0x28`, rider past `mid`) or the
default (13): the eye goes 6 units along `V'` (bearing about -178 on a right) or 5.8 `s` at
-125, behind the rider, through the eye spring at the beach's `col17` rate, looking straight
at the rider. The real eye is 2 units on the opposite side, pinned to its target, looking
back past the rider. That swap of sides (bearing error p50 133 deg) is the "barrel camera
from the demo" the owner sees. It is not demo data: no demo, attract or cinematic table
or path feeds the chase camera (the only demo hook, `main.rs` `orbit`, uses the riding
default branch for a playing demo's rider).

Port rule, in viewer terms (`chase_cam.rs`):

1. In `BeachCam::update`, after the prone branch and before `want_offset`: if the state is
   `0x47`/`0x48` with `P+0x1848 > 0.75` (level != 6) or `inp.mode == 7`, run 11.2/11.3
   (`off.z := min(off.z, -0.25)` for the duck branch only), set `u`, `L` (blended with
   `|self.e|`), `target = rider + L u`, `self.spring.reset(target)`, `eye = target`.
2. Add the look-offset spring (`C+0x2e8`): target `(0, 0.3 e.y, 0.3 e.z)` in those two
   branches and 0 otherwise, `Spring::step` at rate 0.7 (reset on snap), and return
   `rider + K'` as the look point from `ChaseCam::frame` instead of `inp.rider`.
3. `CamInputs` gains the rider node's row 0 x (`RiderState::rot[0][0]`), the state
   `P+0x2c`, `P+0x1848`, the level-6 test, and the wave's `xlo`, `xhi` and WAVEDATA slots
   115..120 (byte offsets `0x1cc..0x1e0` of the record).
4. Leave the curl and default branches as they are; they are right outside the tube.

### 11.8 Live request

LIVE_REQUEST (for the controller): free surf on a **left** barrel beach (Teahupoo or
Pipeline, column 7 = 0), regular stance, then one goofy rider, default camera (no toggle):
at least three tube entries each, one ridden out cleanly (zone leaves 9 or the board node
falls behind marker `0x28`). Per frame: the snapshot's `player`, `node`, `node2`, `view`,
`wave2` regions, plus BEACH_CAM `C+0x2a0..0x350` (cams.bin, as `camera-long`) and the
manager's camera pointer `*(*0x71bff4 + 0xb4)`. Output shape: a `.snap` plus `cams.bin` and
`camera.csv` as in `captures/live/camera-long/`. It settles the left mirror, the goofy side
and the clean exit (11.5).
