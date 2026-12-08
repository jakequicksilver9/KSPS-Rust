# In the air: mode 6's prologue, the flight arms `0x25`, `0x12`, `0x11`, and mode 6's call of the settle `FUN_004d5bc0`

Plan 6, task 3 (lane A, family `air`). Read from `kspsOLD.exe` (the Ghidra
export in `captures/re/`: `FUN_004d48d0` and the helpers named below, with
their disassembly) and checked on the frame-oracle recordings by
`tools/compare/checks/air/check_air.py` (model: `air_model.py` beside it).
Frame order, the helpers (classify, lean step, the general board update)
and the ids are RIDER_STEP.md's; the entry half (mode 5's arms that pick
`0x25`/`0x12`) is SETTLE.md section 3's and JTURN.md's. The lane-B states
(`0x58`, `0x59`, `0x5e`, `1`, `0xb`, `0xc`) are FLIP.md's: where an arm here
exits into one of them this account names the state and the address only.

Ids: `0xcb` stick_x, `0xcc` stick_y, `0xcd` J, `0xce`/`0xcf` F (RIDER_STEP.md,
"Ids"). `P` = the player; `M` = `P+0x36c` (the board/motion block), so
`M+x` = `P+0x36c+x`. `h` = the frame's step. "rows" = the body's 3x3
orientation, row-major (row 1 up, row 2 forward). `node2` = the board node's
world rows (RIDER_STEP.md).

**Headline** (13 recordings, `check_air.py` default list; every number a
prediction of record N+1 from record N plus the step's own inputs, except
where a column says ORACLE-FED):

| group | pairs | scored | next state | words exact | pos / speed / rows max |
|---|---|---|---|---|---|
| entry (mode 5 -> `0x25`/`0x12`) | 209 | 209 | **209/209** | 100 % | 6e-8 / 1.4e-7 / 1.2e-7 |
| `0x25` | 2466 | 2466 | **2466/2466** | 100 % | 2.4e-7 / 1.0e-7 / 6e-8 |
| `0x12` first pass (after `0x57`) | 494 | 494 | **494/494** | 100 % | 4.8e-7 / 9.6e-8 / 6e-8 |
| `0x12` staying | 4004 | 3204 | **3204/3204** (534 -> `0xb`) | 100 % | 4.8e-7 / 1.1e-7 / 1.2e-7 |
| `0x11` | 2508 | 2188 | **2188/2188** (22 -> `0x4a`, 41 -> `0x54`) | 100 % | ORACLE-FED 3.8e-6 / 2.3e-7 / 5.8e-6 |

Speed is `| |v_pred| - |v_rec| | / |v_rec|`; rows the largest entry
difference. Not scored: runs that start on a recorder-written record (no
clip state: 800 `0x12`, 320 `0x11` pairs). The `0x11` positions, speeds and
rows come after the general board update, which reads record N+1's wave
query (ORACLE-FED, section 13); its next state and words do not need it
except for the 41 crash exits. The `0x25` -> `0xc` exit is not in any
recording with inputs; its timing is the live lane's measurement
(section 3).

## 1. Where the code is

* Mode 6's handler is `FUN_004d48d0` (`0x4d48d0..0x4d5b31`), called by the
  state machine `FUN_004d6f30` when `P+0x34` (mode) is 6. After a prologue
  (section 2) it switches on `state - 1` (`0x4d496f`): byte table
  `0x4d5b5c`, dword table `0x4d5b34`. Arms (measured from the tables):
  `0x58` -> `0x4d4976`, `0x59` -> `0x4d4a1e`, `0x12` -> `0x4d4e4f`,
  `0x25` -> `0x4d528e`, `0xb` -> `0x4d53d3` (`FUN_004d6380`),
  `0xc` -> `0x4d53e7` (`FUN_004d6380`), `1` -> `0x4d53fb` (`FUN_004d6620`),
  `0x11` -> `0x4d540f`, `0x5e` -> `0x4d57e3`. Every other state, **state 2
  included**, goes to the default `0x4d5b17` (no arm).
* Frame order (`FUN_004cc400`, `0x4cc4d8..0x4cc50b`): `FUN_004f1c30(P+0xe2c)`
  unless mode is 4 or 0; the state machine `FUN_004d6f30(h)`; **the
  rotation driver `FUN_004c7e90(P+0x184c, h)` (`0x4cc4f2`)**; the body's RK4
  `FUN_004eff90` (mode != 0; `pos += h mom / m` with no force here); the
  board update `FUN_004d78b0` -> `FUN_004b2480` (section 8). The rotation
  driver is what yaws the board through the air after the `0x12` launch
  (section 6.2); RIDER_STEP.md's frame order does not list it.
* "First pass": an arm compares the base state `P+0x30` with the state; when
  they differ it runs its set-up block, then stores base := state.
* `P+0x1844` ("done"): an arm that sets it ends the state machine's loop for
  this frame; an arm that changes the state without setting it lets the
  loop run the new state's arm in the same frame (RIDER_STEP.md). Every
  exit below says which.

## 2. The prologue (every pass in mode 6, `0x4d48d0..0x4d4958`)

1. `P+0x38` (mode copy) := mode.
2. `FUN_004d6110(1)`: `P+0x100` := `P+0xfc`; `P+0xfc` := 1; on a change it
   calls `FUN_0059b810(3, ..)` (the board's sound/FX channel; not modelled).
3. `P+0x15b0` := 1; `P+0x19c8` (air push request) := 0.
4. If byte `P+0x1827` (trick request pending) is set and `P+0x181c` (the
   request code) == `0x27`: `P+0x19c8` := 1 when `air_clock` (`P+0xd6c`) <
   0.4 (`0x669fec`) and `P+0x461` == 0 and `P+0x45d` == 1 and `P+0x460` ==
   0; then `P+0x1827` := 0 (whether or not `0x19c8` was set).

`0x19c8` is read only by arm `0x12` (section 4, step 2).

## 3. State `0x25`: the hop up (`0x4d528e..0x4d53ce`)

Entered from mode 5 (`0x23`, `0x2f`, `0x1d`, `0x3e`: SETTLE.md 3,
JTURN.md 1-2) in the same frame, so the first pass below runs in the frame
that leaves the face.

Every pass:

1. `P+0x1960` (settle clock) := 0, `P+0x1964` (settle time) := 0.5;
   maneuver `P+0xdd4` := `0x12`; `lean_max` `P+0x448` := `M+0xc4`
   (`P+0x430`); `turn_scale` `P+0x44c` := `M+0xc8` (`P+0x434`).
2. First pass (base != `0x25`): `FUN_004c8f10` (byte `0x15d8`, byte
   `0x1827` := 0; `0x181c`, `0x1814`, `0x1818` := -1); `FUN_004f10a0(P+0xe2c)`
   (not modelled: the trick-score object); clip `0x113` with blend 0.1 through `FUN_004ccc70`;
   `FUN_004ccdf0(0x6d, 0.1, 0, 0)`; **the launch `FUN_004af8d0(0)` on `M`**
   (section 5); `P+0x200` := 0; sound `FUN_0058b230(0x4f, ..)`.
3. base := `0x25`.
4. Clip test `FUN_004cd070` (clip ended: time >= end, and not (flag `0x800`
   and blend > elapsed); section 10). Ended: `FUN_004f48a0(6, 1)` on
   `P+0x1008`; `P+0x1e4` := 0; **state := `0xc`** (`0x4d5356`);
   `P+0x1e0` := 2 `FUN_004b5e80()` (run at 24-bit precision, plan 7 erratum: the game stores 0.12499999 where an f64 chain gives 0.125; = 2 mom_y / 14.4, the time to fall back
   to the launch height); done is not set, so lane B's `0xc` arm
   (`FUN_004d6380`, FLIP.md) runs in the same frame. Not ended: done := 1.
   Either way step 5 runs: on the exit frame the stick block and the air
   turn `FUN_004cdb30` run here (`0x4d5363` -> `0x4d536c`) and then again
   in `0xc`'s arm, so the air turn is applied twice in that frame (the
   checker's model does both).
5. The stick (`0x4d5385..`): if stick_x != 0, `P+0x200` += h, and when it
   passes 0.25 (`0x62e40c`) the rotation driver is cancelled
   (`P+0x1878` := 0, `P+0x184c` := 0). Then, when `P+0x1878` is clear, the
   air turn `FUN_004cdb30(h)` (section 6.1).

How long `0x25` lasts is the clip's length (install data, by id `0x113`):
the exit fires on the first pass whose clip time (the sum of the run's h)
is >= that length. Measured live (LIVE_NOTES.md on `lane/l`, `885715e`,
`air.py`): at h = 1/60 a `0x25` run is 24 records and leaves to `0xc`
(clip end, 115 runs), `1` (a trick key in the air, 15) or `0x54` (1);
with the demo runs (23 records, h summing to 0.3836 s) that puts the
threshold in (0.3833, 0.3836] s. Use the clip length and the >= test, not
a record count. No
recording in the checker's set holds a `0x25` exit with inputs, so the
checker does not score it (section 11).

## 4. State `0x12`: the launch off the lip (`0x4d4e4f..0x4d5289`)

Entered from mode 5 like `0x25`, and from mode 2's `0x57` arm
(`FUN_004cf580` case `0x57`, which calls `FUN_004af8d0` itself and sets
`0x12`/6; RIDER_STEP.md).

Every pass:

1. `P+0x1960` := 0, `P+0x1964` := 1.0; maneuver, `lean_max`, `turn_scale`
   as in `0x25`.
2. If `P+0x19c8` (section 2): byte `P+0x462` (air push) := 1,
   `P+0x1960` := 0.
3. First pass (base != `0x12`): clip `0x10e` with blend 0.1;
   `FUN_004ccdf0(0x68, ..)`; **the launch `FUN_004af8d0(0)`** (`0x4d4ed3`);
   `FUN_004f10a0(P+0xe2c)`; `P+0x1e0` := `M+0xa04` (`P+0xd70`, the launch's
   flight time); `P+0x1e4` := 0; `P+0x200` := 0; if `P+0x460` == 0 and
   `P+0x45f` == 0: **the auto-yaw `FUN_004c8070(P+0x184c, 4, P+0x1e0)`**
   (`0x4d4f3c`, section 6.2); sound `FUN_0058b230(0x29, ..)`;
   `FUN_004c8f10`; if `P+0x461` == 0 a foot splash (`FUN_005b4370` with
   `P+0x6a4` and the bone "BIP01 R FOOT"; not modelled).
4. base := `0x12`.
5. `FUN_004cd150` (the clip is no longer blending in: not (flag `0x800` and
   blend > elapsed)): **state := `0xb`** (`0x4d4fde`), done := 0, so lane
   B's `0xb` arm (`FUN_004d6380`, FLIP.md) runs in the same frame. With
   blend 0.1 that is 0.1 s after the first pass.
6. Otherwise: when zone `M+0xa48` (`P+0xdb4`) is one of 5, `0xc`, `0xb`, 3,
   0 and `Z . row 1` > -0.996 (`0x633908`; Z = `0x6e91e0` = (0,0,1)), the
   body pitches about `row1 x Z` by `pi/180 * (h * 180)` = `h` rad
   (`0x6330e4`, `0x62e41c`); then the stick block of `0x25` step 5; done := 1.

## 5. The launch `FUN_004af8d0(0)` on `M` (`0x4af8d0..0x4b0101`)

1. Clear bytes `M+0xf6, f2, f3, f0, f1` (`P+0x462, 0x45e, 0x45f, 0x45c,
   0x45d`).
2. `v` = node2 row 2 (the board's nose). nose_up := `|(vx, vy, 0)|`'s y >
   0.174 (`0x633634`), or, in zones 0, 5, `0xc`, the normalised
   `(vx, 0, vz)` . `e` > 0.174 (`e` = the jump axis `P+0xe0c`). b7 := zone
   in {5, `0xc`, `0xb`, 3, 0}.
3. By state (`P+0x2c`):
   * `0x58`: lane B (FLIP.md).
   * `0x12`, when (`normal.y` > 0.93 and the tube test `FUN_004b2250`) or
     not (steer_mode in {1, 2} or `P+0x461`): `mom.x -= 0.28 w.x`
     (`0x669f44`; `w` = water velocity `P+0xd54`); `mom.z := 0`;
     `mom.y += 20` (`0x66829c`; 25 in the tube); `mom.y := stat0 * mom.y *
     0.59`; `mom.x *= 0.85`; then the horizontal part is projected off `e`
     keeping its length, and `mom.y` restored. Tube: `mom.z := -4.5` (0
     when a break is active in break mode 4/5), `M+0xf0` := 1. Not tube:
     `M+0xf0`, `M+0xf1` := 1. Either: `M+0xf2` := 1 when `|sp - pos|^2` < 4
     (`0x6682e0`; `sp` = surface point `P+0xdf4`).
   * Otherwise the generic launch (`LAB_004afece`): steer_mode in {1, 2} or
     `P+0x460` -> `mom.y += 12`, `mom.z -= 4.5`, steer_mode := 0,
     `mom.y *= 0.8`. Else, `P+0x461` clear -> `mom += 7.5 row 1` when
     (b7 and not nose_up) or zone in {3, 6, `0xd`}, else `mom.y := 9.5`,
     `mom.z := -1.4`; then `mom.z := min(mom.z, 0)`, `mom.y *= 0.75`. Else
     (`P+0x461`, over the back): `mom.z *= 0.65`, `mom.y +=` the .bss float
     `0x6ecee0` (no writer found; taken 0, section 13), `mom.z += -2.5`
     (`0x6682ec`), `mom.z := min(mom.z, 0)`, `mom.y` clamped to [0.9, 5],
     `mom.x *= 0.6`.
4. `M+0xa00` (`air_clock`, `P+0xd6c`) := 0; `M+0xa04` (`air_time_est`,
   `P+0xd70`) := 2 `FUN_004b5e80()`; steer_mode := 0; `M+0xa50` (`air_spin`,
   `P+0xdbc`) := 0.

`FUN_004b5e80` is `mom_y / (0.72 * 20)` for the body's mass (`-1 / (20
(1/m) * -0.72) * (1/m) * mom_y`): the time to the top of the arc under
gravity 14.4.

`stat_i` = `FUN_004c8d20(i)` = `P+0x19f4 + 4i`, plus `(1 - k_i) * 0.1` when
the byte `P+0x1574` is set (`k` = 0.5, 0.85, 0.39 at `0x669f54..0x669f5c`;
0.1 = `0x669f60`). Two .bss bonus flags (`0x6e28b7..0x6e28bd`) add to stat 0
and 3; they are cheat flags with no writer in play and are taken clear.

## 6. Turning in the air

### 6.1 The stick turn `FUN_004cdb30(h)` -> `FUN_004aefb0`, maneuver `0x12`

`FUN_004cdb30` sets maneuver `0x12` and the mode-6 lean set, classifies the
stick into `0x15c8`/`0x15cc` (`FUN_004cd8a0`), then
`FUN_004aefb0(d, sa, h, 4.5)` with d = 4 (stick right) or 5. In maneuver
`0x12` (`0x4af280..`):

* amount `M+0x9ac` := `sa` (0 while airborne `P+0x454`); lean rate := 4.5;
  steer_mode change resets `turned`. `sa` == 0: steer_mode := 0, turn rate
  `P+0xdd8` := 0, return.
* `a` = `-sa` for d == 4; `st = stat_2`; rate := `st * a * h * 875 + rate`,
  clamped to `+-st * turn_scale * 30`.
* rows := `rot(up, h * rate * pi/180) @ rows` (`FUN_0059a5d0` is row-major;
  the new rows are `R @ M`: each new row mixes the old rows); steer_mode := d; `FUN_004aeed0(rad, 0)` adds the
  angle to `air_spin` `P+0xdbc`, wrapping by pi (each wrap is a half turn
  scored through `FUN_004f4790`).

### 6.2 The rotation driver: `FUN_004c8070` (set-up) and `FUN_004c7e90` (per frame)

The object at `P+0x184c` (`o`): `o[0]` count (`0x184c`), `o[1]` its clock
(`0x1850`), `o[2]` a button clock (`0x1854`), `o[3]` type (`0x1858`),
`o[4]` rate in degrees per second (`0x185c`), `o[5..10]` the duration of
each type 0..5 (`0x1860 + 4t`), the active byte `0x1878`, `o[0xc]` the sign
(`0x187c`), the axis `0x1880`; `o+0x40` = `M`, `o+0x44` = `P`. Types 0..3
are the spins (started by lane B's arms on controls `0xbf`/`0xbc`,
FLIP.md 3.3); 4 is the `0x12` auto-yaw; 5 the `0x57` arm's level-out.
`FUN_004c7e50` (`0x4c7e60..0x4c7e75`) initialises the durations of types
0..3 to 0.4, 0.96, 1.44, 1.92 s.

Spins are live in play: the action map registers actions `0xbc` and
`0xbf` to controls `0x10`/`0x11` ("Spin Left" N, "Spin Right" M):
statically, `FUN_00513730` registers them on device 1 (`PUSH 0xbc` at
`0x51386b`, `PUSH 0xbf` at `0x51389b`); measured live too (LIVE_NOTES.md
on `lane/l`, `885715e`, `bindings.py`). The
recordings agree (`check_air.py --census`): 2090 mode-6 records in `0xb`
and 10 in `0x11` hold a type 0..3 spin running, and 100 spin starts
(`0x1878` 0 -> 1 with type < 4) are recorded.

`FUN_004c8070(o, t, a)`, types 0..3 (`0x4c8070..0x4c8148`): `a` == 0 sets
nothing, except that the prologue (`0x4c8073..0x4c8097`) zeroes the axis
`0x1880` on every call (corrected, plan 7). `0x4c8148` is reached only for
`t >= 6` (`0x4c83ef`), and `0x4c814d` for `t` 4 and 5; `a == 0` does not
run that tail. Else type := t, active := 1, sign := `a / |a|`, clock := 0, rate
:= `(t + 1) * 180 / o[t + 5]` (type t is `t + 1` half turns over its
duration), the axis := sign x world up through `FUN_0059a1c0`, and the
count `o[0]` += 1 (each start adds a repeat). The shared tail `0x4c8148`
then zeroes the button clock `o[2]` (`MOV [ESI+8], 0` at `0x4c8162`; final
review, plan 6).

`FUN_004c8070(o, 4, T)` (`0x4c817f..0x4c83e7`): `v` = node2 row 2, `u` =
row 1. If `v.z` < 0, nothing is set. `d = vx^2 - vy^2 - vz^2` clamped to
[-1, 1]; `theta = acos` of the table entry `trunc((d + 1) * 8192)`
(`0x62e2d0` = -8192, table `0x6d21c8`, EXTRA.md 1.6); sign = -1 when
`(v x (vx, -vy, -vz)) . u` > 0, else +1; `o[9]` := T; rate := `theta / T *
180/pi`, and rate := 0 when T == 0 (`0x4c83c6..0x4c83e0`); type := 4;
axis := sign `u`; count, clock := 0; active := 1. The yaw brings the nose round to the mirror of its launch heading over the
flight time.

`FUN_004c7e90(o, h)` (`0x4c7e90..0x4c8064`), when active:

1. The button clock `o[2]`: for types < 4, when neither `0xbf` nor `0xbc`
   is down and `o[2]` > 0.2, the spin ends (active, count := 0): a spin
   ends on release after the button was held more than 0.2 s. Then `o[2]`
   += h while either is down, else := 0.
2. `dur = o[type + 5]`, `rate = o[4]`; types < 4: `dur /= stat_2`, `rate
   *= stat_2`.
3. When `dur < o[1]`: count -= 1; at 0 a type > 3 rotation, or a spin with
   neither button down, ends; a spin with a button held keeps count 1 and
   goes round again; a type > 3 rotation also ends when the count is still
   non-zero. Then `o[1]` := 0.
4. `o[1] += h`; for types < 4 with count > 1, the step that passes `dur`
   is clamped to end on it (`h' = dur - (o[1] - h)`).
5. `deg = rate * sign * h'`; types < 5 add it (radians) to `air_spin`;
   `FUN_004af740(deg)` yaws the body about world up, and does nothing when
   the wiped byte `M+0xa08` is set (`0x4af749`): the spin is still counted.

Who stops the `0x12` auto-yaw: lane B's `0xb`/`0xc` arm
(`FUN_004d6380`, `0x4d64d1`, FLIP.md 3.3) clears it as soon as stick_x is
off centre while type is 4. The 0.25 s stick counter in `0x25`/`0x12`
(section 3 step 5) cannot do it in `0x12`: `0x200` is reset on the first
pass and `0x12` hands over to `0xb` 0.1 s later.

## 7. State `0x11`: the hop down (`0x4d540f..0x4d57de`)

Entered from lane B's arms (`0xb`/`0xc` on landing, `0x59`; FLIP.md). The
first pass (clip `0x13` when `P+0xd9c & 4` is clear, else `0x14`:
`TEST AL,0x4` at `0x4d544a`; blend
0.1; `FUN_004ccdf0(0, 0.1, ..)`; steer_mode `0xd14` := 0; momentum := `m *
(0,0,0)` (`0x6e9768`); `FUN_004f48a0(5, 1)` when `P+0x460`;
`FUN_0059b810`; sound `0x2a`; `0x1964` := 0.4; `0x1960` := 0) is read but
not scored: it always runs in the frame lane B's arm hands over (section
15).

Every pass:

1. `FUN_004aefb0(4, 0, h, 4.5)`: amount 0, so steer_mode := 0, rate := 0,
   lean rate 4.5, `turned` reset when steer_mode was not 4. `P+0x15b0` := 1.
2. base := `0x11`.
3. If `P+0x1827` and `FUN_004cf440()` (the trick-request check: codes 3, 4,
   6, 7, 8 -> `0x2e` when marker `0x2b`'s z < pos.z and the zone is a face
   zone; 9..`0x10` -> `0x5f`): `P+0x1827` := 1, **state `0x4a`, mode 2**
   (`0x4d5537`), `0x19d0..0x19ec` := 0, `0x1878`, `0x184c` := 0,
   `0x1924`/`0x1920` := -1, `0x45f` := 0; return (done not set; mode 2's
   arm runs). The state `FUN_004cf440` stored (`0x2e`/`0x5f`) is
   overwritten by `0x4a`; `0x1827` := 1 keeps the request pending for mode
   2. In the recordings this exit cannot be told from step 4's by next
   state alone (both land on `0x4a`/2 and run its arm).
4. Else if the clip ended (`FUN_004cd070`, `0x4d559f`): `0x1924`/`0x1920`
   := -1, `0x45f` := 0, the stand clip `FUN_004db360()` with blend 0.3,
   **mode 2, state and base `0x4a`** (`0x4d5732`/`0x4d5739`), `0x1878`,
   `0x184c` := 0, `0x19d0..` := 0, momentum `+= -4.5 m (0,0,1)`
   (`0x633904`). Done is not set: mode 2's `0x4a` arm runs in the same
   frame (to `0x4a`, `0x1c` or `0x3d`; RIDER_STEP.md).
5. Else done := 1, and:
   * a break active (`P+0x474`) in break mode 4/5 (`P+0x478`): if F was
     just released (`FUN_004c8ca0`/`FUN_004c8c80(0xcf)`), the tube test
     `FUN_004b2250` passes and (`P+0x45f` or `FUN_004b5f60`: the board node
     within sqrt(0.4) of the surface point, y ignored when `0x45e`): **the
     tube entry** (`FUN_004f10a0`, `FUN_004c8f10`, `FUN_004cd4a0(0x1934..)`
     at `0x4d5681`, `FUN_004b5ed0`, `FUN_004b5f40`; not modelled here).
     Otherwise the zone test below runs only when `P+0x45e` == 0.
   * zone test: zone 7 or 0 -> `0x1878`, `0x184c` := 0, **state `0x57`,
     mode 2** (`0x4d56b8`), done := 0. Mode 2's `0x57` arm (clip `0x10f`,
     `0x461` := 1; back to `0x12`/6 with a launch when `-Z . normal` > 0.65
     or zone 2/`0xf`/`0x10`, else the settle `FUN_004d5bc0(1, h, 5)`) runs
     in the same frame.
   * zone 7: `FUN_004d5bc0(1, h, 1)` (`0x4d56eb`; section 9) whether or not
     the zone test fired.

The crash exits `0x11` -> `0x54`/3 come from the general board update's
crash test (RIDER_STEP.md, LIMITS.md), not from this arm.

## 8. The board update in these states

`FUN_004b2480` in states `0x58`, `0x12`, `0x25` (the switch at `0x4b2a3a`)
does no wave query: the height above the water is forced to 1.05, so the
board stays airborne (`0x454` := 1) and `M+0x98c` := 0. The force is
gravity, 14.4 m when airborne on entry (else the beach's), and, while
`P+0x462` is set and airborne, `F = (0, -0.8 g m, 15 k)` with `k =
air_clock / air_time_est^2` (0 when that exceeds 1): the push that carries
a request-`0x27` launch out over the face. `mom += h F`; the lean decays
toward 0 at the lean rate; `air_clock` += h; node2 from the body.

State `0x11` (and every other airborne state) takes the general path
(RIDER_STEP.md): a wave query, so its outputs are ORACLE-FED in the
checker (section 13).

## 9. The flight orientation `FUN_004d5bc0`: how mode 6 calls it

The routine itself (clock, target `[t x f', t, f']`, the game's slerp
`FUN_0049ef10` with its dead zone and acos table, the normaliser
`FUN_004d6000` on every return) and the wipe-out flight that LIMITS.md 3.5
and `limits.rs` list as unported are CARRIED.md section 1 (lane C); this
account does not re-derive them.

Mode 6's own call is in arm `0x11` (`0x4d56eb`): `FUN_004d5bc0(1, h, 1)`,
guarded by zone `M+0xa48` (`P+0xdb4`) == 7 (`0x4d56cc`) and reached only
on step 5's branch (clip not ended, no trick request, no tube entry). Zone 7
also fires the zone test, so the call runs after state := `0x57`/2 at
`0x4d56b8` unless a failed tube entry skipped that test (`P+0x45e`); mode 2's
`0x57` arm then runs in the same frame on the same clock. With `up` = 1
the target's up is world up (`0x6e7030`) and the `P+0x1838` restart test is
skipped; `which` = 1 writes the body rows (`FUN_004b0750`) only. The clock
is `P+0x1960`, the time `P+0x1964`: the `0x11` first pass sets them to 0
and 0.4, so the body levels out (nose kept, up to world up) over 0.4 s of
zone-7 frames. Arms `0x25` and `0x12` reset the clock (`0x1960` := 0) and
set the time (0.5, 1.0) every pass but do not call the routine; the time
they leave is what lane B's settles in `0xb`/`0xc`/`1` (`FUN_004d6380`
`0x4d660e`, `FUN_004d6620` `0x4d6acc`, FLIP.md) run against.

Mode 2's `0x57` arm, which `0x11` hands over to on zone 7/0, calls it as
`(1, h, 5)` at `0x4d0ce0` (body, then node2 := body) when it does not
launch back into `0x12`. That call is in `FUN_004cf580`'s case `0x57`
(switch `0x4cfe81`: byte table `0x4d46c8` index `0x55` = 54 -> dword table
`0x4d45e4` -> `0x4d0b8b`; case `0xe` goes to `0x4d04e3`).

Measured here: nothing. Every `0x11` pair that reaches the call goes on
into mode 2's `0x57` arm in the same frame, so the checker scores it on
next state and mode only ("chain", section 15); the model still runs the
call (`air_model.settle`, the game's slerp via `check_extra.slerp_game`)
for the order of writes. The routine's own match is CARRIED.md 1.4's.

## 10. The clip tests

The arms test the rider node's animation channel 0 (`FUN_004cd070`: ended;
`FUN_004cd150`: not blending in). The recordings with the `timers` region
carry the controller (time, end, blend, elapsed, flags); the others do not,
and the checker rebuilds it from the run itself: the clip is set in the
run's first pass (the record whose base differs from its state on the
previous record), its id is in the record (`P+0x210`), its length comes
from the install by id (`examples/air_clips.rs` writes them to the
untracked cache `.superpowers/lane/air_clips.json`; no length is in a
tracked file), blend 0.1 (the constant `0x3dcccccd` each arm pushes), and time = elapsed = the f32 sum of the run's h from the
first-pass record (the controller advances after the state machine, so the
first-pass record already holds h). The rebuild equals the `timers` region
on every record where both exist (section 15). A run that starts on a
recorder-written record has no first pass and is not scored ("no clip
state").

What the port needs: setting a clip makes its time and elapsed 0; the
controller advances them by h after the state machine; `FUN_004cd070` and
`FUN_004cd150` are the two tests above. `0x12` -> `0xb` is then the fixed
0.1 s blend (an exe constant, not an install length); `0x11` -> `0x4a` the
`0x13`/`0x14` clip's end (scored exactly, section 15); `0x25` -> `0xc` the
`0x113` clip's end (live measurement only, section 3).

## 11. Exits

| from | to | where | when | done |
|---|---|---|---|---|
| mode 5 `0x23`, `0x2f`, `0x1d`, `0x3e` | `0x25` / `0x12` | SETTLE.md 3, JTURN.md | the face release tests | no: the first pass runs |
| mode 2 `0x57` | `0x12` | `FUN_004cf580` case `0x57`, `0x4d0ca5` | `-Z . normal` > 0.65 or zone 2/`0xf`/`0x10` | (RIDER_STEP.md) |
| `0x25` | `0xc` (lane B) | `0x4d5356` | clip `0x113` ended (time >= its length; section 3) | no: `FUN_004d6380` same frame |
| `0x12` | `0xb` (lane B) | `0x4d4fde` | clip `0x10e` done blending (0.1 s) | no: `FUN_004d6380` same frame |
| `0x11` | `0x4a`/2 | `0x4d5537` | `0x1827` and `FUN_004cf440` | no |
| `0x11` | `0x4a`/2 | `0x4d5732` | clip `0x13`/`0x14` ended | no: `0x4a` arm -> `0x4a`/`0x1c`/`0x3d` |
| `0x11` | `0x57`/2 | `0x4d56b8` | zone 7 or 0 (not a failed tube entry) | no |
| `0x11` | tube | `FUN_004cd4a0` `0x4d5681` | break 4/5, F released, tube test | (not modelled) |
| `0x11` | `0x54`/3 | board update | the general path's crash test | - |
| `0x58`, `0x59`, `0x5e`, `1`, `0xb`, `0xc` | | FLIP.md | | |

Census (`check_air.py --census`, transitions out of or into these states
with inputs recorded):

| transition | pairs |
|---|---|
| `0x12`/6 -> `0xb`/6 | 694 |
| `0x57`/2 -> `0x12`/6 | 494 |
| `0xb`/6 -> `0x11`/6 | 173 |
| `0x11`/6 -> `0x54`/3 | 81 |
| `0x23`, `0x3e`, `0x1d`, `0x2f` /5 -> `0x25`/6 | 55, 49, 43, 24 |
| `0x23`, `0x1d`, `0x3e`, `0x2f` /5 -> `0x12`/6 | 24, 6, 5, 3 |
| `0x59`/6 -> `0x11`/6 | 50 |
| `0x11`/6 -> `0x1c`, `0x4a`, `0x3d` /2 | 9, 8, 5 |
| `0x4a`/2 -> `0x25`/6, `0x12`/6 | 4, 2 |

All snap recordings, consecutive live pairs with inputs (the checker's
groups score the subset in its 13 default recordings). No `0x25` exit is
recorded with inputs: the coverage bursts end inside the hop. The demo
recordings (no inputs, replay playback) show `0x25` runs of 23 records whose
first record still holds base `0x23` (their h sum to 0.3836 s), leaving to
`0xc` or `1`; with the live runs they bound the clip-time threshold
(section 3); `0x12` lasts 3
to 8 records before `0xb` (or `1`); `0x11` runs last up to 32 records and leave into mode 2's stand/turn
states (inference: the long runs end with clip `0x13`'s end, the short ones
the zone test).
`0x4a`/2 -> `0x25`/`0x12` (6 pairs) runs through mode 2 and mode 5's arms
in one frame and is not in the checker's `entry` group (record N there is
mode 5).

## 12. Fields read and written

Written by these arms, the launch and the rotation driver (exact in the
checker unless noted): base `0x30`, state `0x2c`, mode `0x34`, mode copy
`0x38`, `0xfc`/`0x100`, `0x15b0`, `0x1960`, `0x1964`, `0x19c8`, `0x1827`,
`0x181c`/`0x1814`/`0x1818`, `0x15d8`, `0x1e0`, `0x1e4`, `0x200`, maneuver
`0xdd4`, `lean_max` `0x448`, `turn_scale` `0x44c`, steer_mode `0xd14`,
amount `0xd18`, lean rate `0xd1c`, turn rate `0xdd8`, `turned` `0xdc4`,
`0x15c8`, `0x15cc`, `air_clock` `0xd6c`, `air_time_est` `0xd70`,
`air_spin` `0xdbc`, airborne `0x454`, lean `0xd20`, launch bytes
`0x45c..0x462`, the rotation object `0x184c..0x1880`, the body (position,
momentum, rows), node2, clip id `0x210`; `0x1924`/`0x1920`, `0x19d0..0x19ec`
(the `0x11` exits); `0x1844` (done).

Read: everything above, plus zone `0xdb4`, the surface normal `0xd60`,
water velocity `0xd54`, the surface point `0xdf4`, the jump axis `0xe0c`,
the tube axis `0xe00`, markers `0x14`, `0x17`, `0x1c`, `0x2b`, the rider
stats `0x19f4..0x1a00`, byte `0x1574`, `0xd9c`, break `0x474`/`0x478`,
`0x1838`, the mass, `M+0xc4`/`M+0xc8`, the buttons (F edge) and stick_x, h.

Names for these go in `field_map.d/air.json`.

## 13. Reads outside record N and their play-time rules

* **State `0x11`'s board update (ORACLE-FED).** The general path's wave
  query outputs come from record N+1 (as every checker feeds
  `limits_model.board_general`); position, momentum, rows and the `0x54`
  crash exits in `0x11` depend on them. Play time: the port's own wave
  query, as for every grounded state.
* **The clip controller.** From record N's `timers` region or rebuilt from
  records <= N of the same run (section 10); neither reads N+1. Play time:
  the port's animation controller (clip lengths from the install).
* **.bss `0x6ecee0`** (the over-the-back launch's `mom.y` add): no writer
  found in the binary; taken 0. The 494 recorded over-the-back launches all
  hit the [0.9, 5] clamp, so they neither confirm nor refute it; the live
  lane read it 0 on all 102 rows it logged in `0x57` and `0x12` with
  `P+0x461` 0 and 1 (`air.py --ecsv`, lane L, relayed by the controller).
  Play time: 0.
* **Controls `0xbf`/`0xbc`** (the rotation driver's button clock): corrected
  (plan 7): they are buttons bits 4 and 5 of the record (LEFTOVER.md
  errata; `air_model.autorot_step` wrongly treats them as unrecorded); the
  checker here takes them 0 (only types 0..3
  depend on them, and no spin starts in the arms scored here). Play time:
  the control map, `0xbc`/`0xbf` = Spin Left/Right (controls `0x10`/`0x11`,
  section 6.2).
* **Cheat flags `0x6e28b7..0x6e28bd`**: taken clear. Play time: clear.

## 14. What the port must do

* Add the rotation driver to the frame between the state machine and the
  body's RK4.
* Mode 6's prologue on every pass; the `0x25`/`0x12` first pass runs in the
  frame that leaves the face (mode 5's arm falls through into it).
* The launch's branches by state, steer_mode, `0x461`, zone and nose (the
  `0x12` branch's projection off the jump axis keeps the horizontal speed).
* The `0x25` -> `0xc` (clip `0x113`'s end) and `0x12` -> `0xb` (the 0.1 s
  blend) exits are clip-timed (section 10) and hand over to lane B in the
  same frame; on `0x25`'s exit frame the air turn runs in both arms.
* `0x11` -> `0x4a` is clip-timed too (clip `0x13`/`0x14`'s end, picked by
  `P+0xd9c & 4`) and adds -4.5 m to `mom.z` before mode 2's `0x4a` arm runs
  in the same frame.
* The board update in `0x58`/`0x12`/`0x25` does no wave query (height 1.05);
  `0x11` uses the general path.
* `0x11`'s zone-7 settle is `FUN_004d5bc0(1, h, 1)`: the arm calls lane C's
  port, `self.flight_settle(true)` (`limits.rs`, `pub(super) fn
  flight_settle(&mut self, up: bool)`; CARRIED.md 1), after the zone test, on the
  clock `0x1960`/`0x1964` the first pass set (0, 0.4); mode 2's `0x57` arm
  then runs on the same clock in the same frame.
* The rotation driver yaws about world up and skips the yaw (not the
  spin count) when wiped; spins 0..3 are live (Spin Left/Right). The
  `0x12` auto-yaw is cancelled by lane B's arm at `0x4d64d1` on any stick
  input, not by the 0.25 s counter.

## 15. Verification

`python tools/compare/checks/air/check_air.py` (default: 13 recordings;
detail in `.superpowers/lane/air_detail.txt`). Groups: `entry` (mode 5 ->
`0x25`/`0x12`: SETTLE.md's arm, then the first pass and the launch),
`0x25`, `0x12 first` (after `0x57`), `0x12 stay`, `0x11` (every pass after
the first). A pair whose frame goes on into another family's arm (lane B,
mode 2) is scored on next state and mode only ("chain").

Result (13 recordings): the headline table above, and

* every word in the checker's list (base, maneuver, lean set, mode copy,
  `0xfc`, `0x15b0`, the settle clock/time, `0x1e0`, `0x1e4`, `0x200`, the
  turn words, `air_clock`, `air_time_est`, `air_spin`, airborne, lean,
  `0x1878`, `0x19c8`, `0x45c..0x45e`, `0x462`, `0x181c`, the rotation's
  type, rate, type-4 duration, sign, clock) exact on every scored pair (f32
  to 1e-5 relative; airborne, lean and `air_clock` only where the board
  update is not ORACLE-FED);
* the clip controller rebuilt from history equals the `timers` region on
  90/90 records (the takeoff recordings carry both);
* over-the-back launches (`P+0x461`, every `0x57` -> `0x12` first pass): 494,
  and `mom.y` lands outside [0.9, 5] before the clamp in all 494, so the
  recordings do not pin `0x6ecee0` (section 13);
* markers `0x14`, `0x17`, `0x1c`, `0x2b` are borrowed from a same-beach
  recording for the coverage files without `wave2` (settle_model's rule).

The crash exits `0x11` -> `0x54`/3 include the crash's own writes that
`limits_model.crash` leaves out: `FUN_004b0520` calls `FUN_004c8f10` at
`0x4b05f9` (`0x181c` := -1 ...) and `FUN_004d8db0` at `0x4b060b`
(`0x1960` := 0, `0x1964` := 0.3, LIMITS.md 3).

Worked example (symbolic; recording values stay out of this file): a
mode-5 `0x23` record N whose frame releases into `0x25`. SETTLE.md's arm
sets `0x25`/6 without done; the loop runs mode 6: the prologue (mode copy
6, `0xfc` 1), arm `0x25`'s first pass (`0x1964` 0.5, clip `0x113` at time
0, `FUN_004c8f10`, the generic launch: zone and nose pick `+7.5 row 1` or
`(9.5, -1.4)`, then `mom.z <= 0`, `mom.y *= 0.75`; `air_clock` 0,
`air_time_est` `2 mom_y / 14.4`, `air_spin` 0), done (clip not ended);
the stick block; the rotation driver (inactive); `pos += h mom / m`; the
board update's air branch (`mom.y -= h g m` with the beach's gravity,
since the board was not airborne on entry; airborne := 1; `air_clock` =
h). Record N+1 holds `0x25`/6 with base `0x25`, and every one of those words; the checker
compares each.

## 16. Not settled

* The `0x11` first pass (entered from lane B's arms in the same frame) and
  the tube entry (`FUN_004cd4a0`) are read, not scored.
* The `0x25` -> `0xc` exit is measured live only (section 3).
* `FUN_004f10a0`, `FUN_0059b810`, `FUN_0058b230`, the foot splash: scoring,
  sound and FX, not in the records.

LIVE_REQUEST: a recording with the `timers` region and inputs across
`0x25` runs to their exit (into `0xc`, `1`, `0x54`), so the checker can
score the `0x25` -> `0xc` frame (the doubled air turn included). Output: a
`.snap` like the takeoff recordings.
