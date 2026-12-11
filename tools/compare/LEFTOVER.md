# The leftovers: mode 2's state `0x57` (over the back) and state `0xf` (the kick out of the tube)

Plan 7, task 8 (lane B1). Read from `kspsOLD.exe` (the Ghidra export in
`captures/re/`: `FUN_004cf580` cases `0x57` and `0xf`, `FUN_004c8070`,
`FUN_004c7e90`, `FUN_004b2480`'s force section, `FUN_004d5bc0`,
`FUN_004cdc80`, with their disassembly; constants read from the image) and
checked on the frame-oracle recordings by
`tools/compare/checks/leftover/check_leftover.py` (model:
`leftover_model.py` beside it; free run: `free_run.py`; ablations:
`ablate_leftover.py`; run census: `census_leftover.py`).

Frame order, the general board update and the ids are RIDER_STEP.md's. The
launch `FUN_004af8d0`, the rotation driver and mode 6 are AIR.md's; the
settle `FUN_004d5bc0` is CARRIED.md 1.1's; `0xe` and the prologue's jump
test are TAKEOFF.md's; mode 5's kick into `0xf` is JTURN.md's.

Ids and names as AIR.md: `P` the player, `M = P+0x36c`, `h` the frame's
step, "rows" the body's 3x3 orientation (row 1 up, row 2 forward), `node2`
the board node's world rows. `X = (1,0,0)` (`0x6e6814`, initializer
`0x4a9e10`), `up = (0,1,0)` (`0x6e7030`, initializer `0x4a9e40`),
`Z = (0,0,1)` (`0x6e91e0`, initializer `0x4a9e70`: CAMERA.md 3, whose
camera reads the same `X`, `Z` and the axis `A` = `P+0xe00`).

**Headline** (14 recordings, `check_leftover.py` default list, plan 7's
`plan7_slide_ind_0xf`, `plan7_slide_tre_1`, `plan7_slide_seb_0xf` among them;
every pair
predicts record N+1 from record N plus the step's own inputs, stick, buttons
and h from N+1's header; the ORACLE-FED column names what else comes from
N+1):

| group | pairs | next state | fields exact | pos p95/max | speed p95/max | rows p95/max | ORACLE-FED |
|---|---|---|---|---|---|---|---|
| `0x57` -> `0x12` (exit) | 508 | **508/508** | 100 % | 0 / 2.4e-7 | 4.5e-8 / 1.1e-7 | 4.1e-7 / 4.2e-7 | none |
| `0x57` -> `0x54` (board crash) | 122 | **122/122** | 100 % (base) | - | - | - | query outputs (zone) |
| `0x57` stays | 5481 | **5481/5481** | 100 % | 3.1e-6 / 3.8e-6 | 4.1e-7 / 1.6e-6 | 4.1e-7 / 4.8e-7 | query outputs |
| `0xf` (18 chain to `0x4a`, 15 gate to `0x57`) | 599 | **598/599** | 100.0 % | 1.8e-6 / 1.9e-6 | 1.1e-7 / 1.7e-7 | 1.8e-6 / 2.3e-6 | query outputs |
| first pass of `0x57` | 31 | - | **100 %** | - | - | - | none |
| first pass of `0xf` | 35 | - | **100 %** | - | - | - | none |

Speed is the relative error of |v|; the three errors are over the pairs
whose next state is right. 18 of the 599 `0xf` pairs are clip-end exits.
For them only the exit frame is predicted, scored by hand-over membership
(section 11.1). The one `0xf` miss is the board update's
collision test `FUN_004ab790` (crash `0xc` at `0x4b1137`), which no model
reads (section 13); its five field misses are the same pair. The
first-pass figures need the image's exact level-out constant and the acos
table as the game builds it at 24-bit precision (section 5).
**Free run** (section 11.3): all 508 launches run from their starts with
recorded inputs only, the query outputs aside, leave `0x57` on the recorded
frame for `0x12`/6. The worst error over a run is 3.9e-6 in position, 4.9e-6
in speed and 2.3e-6 in rows.

## 1. Where the code is

Mode 2's handler `FUN_004cf580` runs its prologue (`0x4cf580..0x4cfe81`),
then its switch at `0x4cfe81`: byte table `0x4d46c8[state - 2]`, dword table
`0x4d45e4`.

* `0x57` -> byte 54 -> `0x4d0b8b` (arm `0x4d0b8b..0x4d0d0b`).
* `0xf` -> byte 3 -> `0x4d0993` (arm `0x4d0993..0x4d0b86`).
* `0xe` -> byte 2 -> `0x4d04e3` (TAKEOFF.md's).

The common tail `LAB_004d411f` sets done (`P+0x1844`) := 1 and returns;
`0x4d30ce` is the epilogue. The state machine `FUN_004d6f30` calls the mode
handler again while done is clear, and before each call it sets the extra
force `M+0x1c` and the thrust to 0 (RIDER_STEP.md).

The engine today has neither arm. `step.rs` `step_with_timers` returns
`now.clone()` for an unported state (`step.rs:89`). `ride.rs:848` ends the
chain with `unported:chain to 0x57` when the gate fires.
`takeoff.rs:910` and `takeoff.rs:1146` end it with `unported:0xe -> 0xf`.
`ride.rs:1909` returns the bare `f0` for state `0xf`, and `ride.rs:1942`
notes `unported:zone-7 keel` for `0x57`/zone 7.

## 2. Entry

### 2.1 Into `0x57`

There are three writers of state `0x57` in the image:

| site | where | condition | then |
|---|---|---|---|
| `0x4cdcd2` in `FUN_004cdc80`, called at `0x4cfd39` | mode 2's prologue | grounded, zone in {7, 0x10, 8, 2, 0xf}, and not (break active with break mode 4/5 and state `0xe`) | state `0x57`, `0x15d8` := 0, `0x1827` := 0, `FUN_004c8f00` (`0x1814`, `0x1818` := -1), mode 2. The return value is ignored in mode 2: the prologue goes on (2.3) and the switch runs the `0x57` arm's first pass **in the same frame**. |
| the same `FUN_004cdc80`, called at `0x4ce93f` | mode 5's prologue `FUN_004ce8a0` | as above | JTURN.md / SETTLE.md's |
| `0x4d56b8` | mode 6, state `0x11` | zone 7 or 0 (AIR.md 7) | `0x1878`, `0x184c` := 0, mode 2, done := 0: mode 2 runs in the same frame. |

On the recordings, 31 runs are entered live: 14 from `0xf` (plan 7's
files), 7 from `0x4a`, 4 from `0x59`, 3 from `0x1c`, 2 from `0x32`, 1 from
`0x3d`. The other 600 runs are coverage cells seeded from recorder-written
records that already carry base `0x57` (`census_leftover.py`).

From `0xf` the gate decides it: every `0xf` whose first record has zone 7
is gated to `0x57` in the next frame (15 of 15). The next frame's prologue
sees the grounded rider in zone 7 and the gate fires. 14 of them are in
`0x57` on the next record; the 15th (`plan7_slide_seb_0xf`) is gated too
(N+1's base is `0x57`) but crashes in the same frame (code `0xc`, section
13). Its stick and buttons are 0, so it is not an "Up held" case. A `0xf` in zone 5 stays until
its clip ends (4.2).

### 2.2 Into `0xf`

| site | where | then |
|---|---|---|
| mode 2's prologue, the jump test at `0x4cf957`: `0xe` and not in the tube (`FUN_004b2250` false) | TAKEOFF.md 5; `takeoff.rs:910` (`jump_test`) | impulse `-2 Z mass`, steer_mode 0, `0x1924` := -1. The prologue goes on to the switch: **the first pass runs in the same frame**. `0x4cf957` comes before the gate at `0x4cfd39`, so a rider in a gate zone goes on to `0x57` in that same frame and `0xf`'s first pass does not run. |
| `0xe`'s arm (case `0xe`, `0x4d04e3`) | TAKEOFF.md; `takeoff.rs:1146` (`jump_state`; done set at `:1138`) | state `0xf` plus the impulse, done := 1: the first pass runs **next frame**. |
| mode 5's kick, `0x4cec53` and `0x4ced15` in `FUN_004ce8a0` | JTURN.md; `jturn.rs:351` | state `0xf`, mode 2, the impulse, done. |

The first-pass group of the checker counts a record N+1 as a first pass
only when its base is already `0xf`. The `0xe` arm's exits (first pass one
frame later) are therefore not first passes.

On the recordings `0xf` leaves for `0x4a` when the clip ends (16 runs, plus
2 to `0x1c`: the chain goes on through `0x4a`), for `0x57` through the gate
(15, zone 7: 14 runs into `0x57`, and one gated frame that ends in `0x54`,
the collision crash of section 13); 2 runs are cut at the file end.

### 2.3 The rest of the prologue on these states

Every pass, for both states, in order:

1. `0x15b0` := 1; `0x45f`, `0x460`, `0x461` := 0.
2. The jump test runs on an F release. Its exclusions are states 2 and
   `0x57`, so `0xf` can jump (TAKEOFF.md 5.3). It is not modelled here
   (section 13).
3. The gate of 2.1. It does nothing new in `0x57`; in `0xf` it can move the
   rider into `0x57`.
4. The upside-down test (`0x4cfd4e`): node2's up and the normal both point
   down. In zones 1, `0xf`, 9 and `0x10` the rider crashes (`FUN_004b1830`'s
   code). Otherwise states other than `0xe`, `0x57` and 2 go to `0x58`/mode 6
   (`0xf` included).
5. `0x1a04` set -> `0x24`.
6. Wave life < 2.5 -> crash `0xc` (`FUN_005c25b0`; not modelled, the wave
   region is not recorded).
7. `0x1848` := 0 when stick_y < -0.85, else `+= h`.

## 3. State `0x57`: over the back (`0x4d0b8b..0x4d0d0b`)

### 3.1 First pass (base != `0x57`)

* `FUN_004f4300(P+0x1008, ..)`: an event.
* Clip `0x10f` through `FUN_004ccc70(0x10f, 0.3, 1, 0, 0)`.
* `FUN_004ccdf0(0x69, 0.3, 1, 0)`: the second channel's clip, `P+0x216`
  := `0x69`.
* `FUN_004aefb0(4, 0, h, 4.5)`, the turn helper (AIR.md 6.1); then
  steer_mode `0xd14` := 0.
* `FUN_00417480` gives `-Z`. Then `FUN_004c8070(P+0x184c, 5, 1.0, -Z, 1.5)`:
  the level-out rotation (section 5).
* Settle clock `0x1960` := 0, settle time `0x1964` := 1.0.

### 3.2 Every pass

1. base := `0x57`.
2. Exit test (`0x4d0c42`): `-(Z . normal) > 0.65` (`0x633020`), normal =
   `P+0xd60`, or zone `P+0xdb4` in {2, `0xf`, `0x10`} (`0x4d0c8f..0x4d0c9c`).
   Both read what the previous frame's board update stored, which is record
   N's. On a pass: state `0x12`, mode 6, `0x461` := 1 (`0x4d0cb3`), and the
   launch `FUN_004af8d0` (`0x4d0cba`, AIR.md 5).
3. done := 1.
4. `FUN_004d5bc0(1, h, 1 | 4)`: the settle toward level (CARRIED.md 1.1).
   Bit 4 then copies the body matrix into the board node `[P+0xe18]` through
   `FUN_0048f4b0` (`0x4d5fd9`). The copy is measured: without it the speed
   p95 of the stay pairs is 1e-2, not 4e-7 (section 11.2).
5. The node refresh: `FUN_00406490` and the vtable `+0x1c` call.

The arm runs after an exit too: the launch happens, then done, then the
settle. The settle runs on the launched body.

### 3.3 Exits

| to | where | cause | pairs |
|---|---|---|---|
| `0x12`/6 | `0x4d0cb3` | the tilt, every one: record N's zone is 5, 7 or 8, never 2/`0xf`/`0x10`. The test first holds on each run's last record (508/508, `census_leftover.py`) | 508 |
| `0x54`/3 | the board update's crash test (`limits_model.crash_test`), same frame | zone 1 from the query; crash codes `0xe` (81 pairs), `0xf` (41 pairs) | 122 |
| `0x58`/6, crash, `0x24` | prologue (2.3) | not seen on the recordings | 0 |

## 4. State `0xf`: the kick out of the tube (`0x4d0993..0x4d0b86`)

### 4.1 First pass (base != `0xf`)

* Clip `0x15` (blend 0.3, not looped); `FUN_004ccdf0(0, 0.3, 0, 0)` sets
  `P+0x216` := 0.
* `f` = node2's forward (row 2). If `Z . f > -0.5` (`0x6322bc`): `x' = X` if
  `f . X > 0`, else `-X`; `T = normalize(x' - Z)` (normalized when its
  length squared > 1e-10); then `FUN_004c8070(P+0x184c, 5, 0.8, T, 1.0)`.
  When the nose points back (`Z . f <= -0.5`) there is no level-out.

### 4.2 Every pass

base := `0xf`. If `FUN_004cd070` (the clip has finished): `FUN_004c8f00`,
state := `0x4a`, and return with done clear. The chain then runs `0x4a`
(ride.rs's) in the same frame, so record N+1 holds whatever `0x4a` made of
it. Otherwise done := 1 (`0x4d411f`). On the first pass the clip was set
this frame, so it has not finished.

## 5. The level-out: `FUN_004c8070(o, 5, a, T, k)` (`0x4c83ec..0x4c86d3`) and the driver

Type 5 of the rotation object `o = P+0x184c` (AIR.md 6.2). The set-up:

1. The node is `[M+0x9b8]+0x4c = P+0xd24`, the same object as node2.
2. `f_h` = node2's forward with its `up` component removed. It is
   normalized when its length squared > 1e-10.
3. `c = T . f_h`, clamped to [-1, 1]. `theta = acos-table[trunc((c + 1) 8192)]`
   (table `0x6d21c8`).
4. axis := node2's up row `u`; sign = +1 if `(f_h x T) . u <= 0`, else -1;
   axis *= sign.
5. `o[10]` (`0x1874`, the duration) := `f32(|theta| K) k`, with `K` the
   f32 at `0x633878`, bits `0x3df47645` = 0.119366206. That is **not**
   `f32(0.11936621)` (0.119366214, one ulp up). The argument `a` is not
   read by type 5.
6. Rate `o[4]` (`0x185c`) := `theta / o[10] * 180/pi`. That is `480/k`
   degrees per second: 320 for `0x57`, 480 for `0xf`.
7. Type 5, count 0, clock 0, button clock 0, active 1; then
   `FUN_004af740(0)`.

The driver `FUN_004c7e90` runs every frame in modes 2 and 6. It yaws the
body about world up by `rate sign h` degrees. Type 5 does not add to the
air spin (that is for `typ < 5` only). The rotation ends once the clock
passes the duration.

The driver's held-key test reads the spin keys. They are on the recordings
as buttons bits 4 and 5 (`0x30`, the engine's `BTN_SPIN_LEFT/RIGHT`); the
button clock `0x1854` is exact only when they are read from there.

The x87 runs at 24-bit precision, so every step rounds to f32
(`leftover_model.level_setup`).

**The acos table** `0x6d21c8` is built by `FUN_004a35a0` (`0x4a35b4..0x4a35db`):
`x = (i - 0x2000) * 2^-13` (`0x633004`), then the CRT acos `FUN_006087f0` ->
`FUN_0060880d`. That routine calls `FUN_0060d9d5`, which keeps the caller's
precision bits (`0x300`) of the control word. With the FPU at 24 bits:

* `(1 + x)(1 - x)` rounds to f32 (`0x608828..0x608830`);
* `FSQRT` rounds to f32;
* `FPATAN` gives `atan2(sqrt, x)`, stored as f32 (`0x4a35cd`).

1237 of the 16385 entries are then one ulp off `f32(acos(x))`. The
first-pass duration is exact on all 66 live first passes only with these
entries and the exact `K` (`leftover_model.acos_entry`). With
`f32(acos(x))` and `f32(0.11936621)`, 59 of 66 were one ulp off.

## 6. The board update in these states (`FUN_004b2480`)

Gravity, the query, the lip routine and the crash test are the general
update's (RIDER_STEP.md, LIMITS). Then the force section:

### 6.1 State `0xf` (`0x4b3268` -> `0x4b3c35`)

`f = F0 + boundary push + M+0x1c` (0 here), then the lip clamp (`f.z := 0`
after the lip routine acted, if `f.z > 0`), then the scale
`FUN_004c8d20(1) * beach scale` (`0x4b3c81`). There is no keel, drag, pump
or forward assist. The boundary push is added first (`0x4b3119`).

### 6.2 State `0x57`, or zone 7 (`0x4b34b2`/`0x4b34c1` -> `0x4b363e`; path `0x4b386e` when state != `0x11`)

* `wa = 0.6 w` (`0x62e478`), with `w` the water velocity. The drag velocity
  is `vr := wa`, not `v - w`.
* `keel := -keel_k (wa - c (wa . c))`, with `c` the board's side axis.
* `g' = (0, Gy, 0) - u (u_y Gy)`, with `Gy = -g m` and `u` node2's up
  (`0x4b3900..0x4b39c3`). If `g'.z > 0`: `f -= 2 g'`.
* The body's `mom.z := min(mom.z, 0)` (`0x4b39c7`).
* `l60 = l74 = 1`, then clamped to `0.95 / (k h)` as usual.
* Then the usual sum: `f + keel l74 - drag vr l60 - pump sign(stick_y) c`.
  The forward assist follows (zones 4/`0xe` in modes 2/5: `+5 Z`; else
  body up `> 0.966`: `+Z`), then the lip clamp and the scale
  `FUN_004c8d20(1)`.

### 6.3 State `0x11` in zone 7 (`0x4b366b`)

Read, not checked (no pairs): the keel is projected on `A` (`P+0xe00`),
`vr = A (wa . A)`, `f -= g'` once, and `mom := A (A . mom)`.

### 6.4 The scale

`FUN_004c8d20(1)` includes the `0x1574` bonus. It shows in
`takeoff_sebastian_1`: without the bonus, the speed error of one `0x57` run
there is 1.8e-3; with it, 1.6e-6 (`check_leftover.py`). The engine's
`ride.rs:1993` omits the bonus (Errata).

### 6.5 The orientation rebuild

In state `0x57`, state 7 or zone 7, the body rows are not written
(`0x4b4a31`). `ride.rs` already does this.

## 7. Fields read and written

| field | `0x57` | `0xf` |
|---|---|---|
| state `0x2c`, base `0x30`, mode `0x34` | r/w | r/w |
| clip `0x210`, clip2 `0x216` | first pass: `0x10f`, `0x69` | first pass: `0x15`, 0 |
| steer_mode `0xd14` | first pass := 0 | (0 from the entry) |
| rotation object `0x184c..0x1878` | first pass: type 5 | first pass: type 5 (not when the nose points back) |
| settle `0x1960`, `0x1964` | first pass := 0, 1.0; settle every pass | - |
| body rows, node2 rows | settle, then node2 := body | driver |
| `0x461` | := 1 on the exit | - |
| `0x1814`, `0x1818` | -1 at the gate | -1 on the clip-end exit |
| normal `0xd60`, zone `0xdb4` | read by the exit test | - |
| `0x1848`, `0x15b0`, `0x45f..0x461` | prologue | prologue |
| momentum, position | board update 6.2, launch | board update 6.1 |

The fragment `field_map.d/leftover.json` adds `clip2_id` (`0x216`) and
upgrades `spin_dur_5` (`0x1874`) to measured.

## 8. Reads outside record N and their play-time rules

| read | where | in the checker | at play time |
|---|---|---|---|
| the query outputs (solved point, normal, water velocity, zone, surface point, s2, tube_refused, break flags) | the general board update, both states | ORACLE-FED from N+1 (stay, crash, `0xf` pairs) | the engine's own query (`wave2`); ride.rs's existing rule |
| `0x57`'s exit test | normal and zone | record N's, which the previous frame's board update stored | the engine's own state: **no new ORACLE-FED read** |
| `0xf`'s clip test `FUN_004cd070` on clip `0x15` | 4.2 | record N's `timers` | the engine's `Track` from `set_clip` with the install's clip length. ORACLE-FED `clip_finished` only when the timers region is absent. |
| the spin keys | the driver, 5 | N+1's buttons, bits 4 and 5 | the played buttons |

## 9. Why `0x57` is at 90 % next-state today

`step.rs` `step_with_timers` returns `now.clone()` for an unported state
(`step.rs:89`). Every pair that stays in `0x57` then "predicts" `0x57` and
scores; every pair that leaves misses. On the eleven pre-plan-7 files the
census has 617 runs and 5921 records in `0x57`, each run with one exit
except 1 run cut at the file end: 616 exits. The score is about
(5921 - 616) / 5921 = 89.6 %. The dispatch's 90 % on 6520 steps is the
same ratio over its own file set. With plan 7's files: 631 runs, 630
exits, 6112 records, 89.7 %.

`0xf` scores higher on the same account: its runs are longer, each with
one exit.

None of the positions, momenta or rows of these pairs are predicted today.
The next-state figure hides that.

## 10. What the port must do

**Proposed file: a new family file `engine/leftover.rs`** with
`STATES = [0x57, 0xf]`, a `FAMILY` row in `step.rs` `FAMILIES`, the two
arms as chain handlers, and the type-5 set-up `level_out(T, k)`. Neither
arm belongs to an existing family. ride.rs runs mode 2's prologue and
already owns most of its states; the arms reuse air's launch and the
settle. A separate file keeps ride.rs's size down and the family seam
clean. The ruling is the port dispatch's. Needed edits elsewhere:

1. `ride.rs:848`: after the gate, **go on** with the prologue and the
   switch instead of returning `unported:chain to 0x57`. The first pass runs
   in the same frame (2.1). The gate also writes `0x15d8` := 0 and `0x1827`
   := 0 and calls `FUN_004c8f00` (`0x1814`, `0x1818` := -1)
   (`0x4cdcd2..0x4cdcec`); `ride.rs:845-847` writes only state and mode.
2. `ride.rs` forces:
   * the `0xf` branch (6.1) in place of `return f0` at `ride.rs:1909`;
   * the `0x57`/zone-7 branch (6.2) at `ride.rs:1942`;
   * the scale with the `0x1574` bonus (6.4). The air file already has it
     (`air/flight.rs` `stat`).
3. `takeoff.rs:910` and `takeoff.rs:1146`: drop the `unported` endings.
   At `910` (`jump_test`, the prologue site `0x4cf957`) the chain goes on
   through the rest of the prologue, the gate included, into the switch:
   `0xf`'s first pass runs in the same frame, or `0x57`'s if the gate
   fired. At `1146` (`jump_state`, `0xe`'s arm) done is already set
   (`:1138`): the first pass runs next frame.
4. `air/flight.rs` (lane C's): make the launch `air_launch` visible to the
   family. Compute the flight time in f32 at each step (Errata).
5. The settle: `limits.rs` `settle(up = true, ..)`, then copy the body
   rows into node2 (bit 4).
6. The driver must read the spin keys from the buttons (bits 4, 5) if
   air's does not already.
7. `0xf`'s clip-end exit hands over to `0x4a` (ride.rs) in the same frame:
   return with done clear.

## 11. Verification

### 11.1 The checker (`check_leftover.py`)

Headline at the top. The run statuses:

* `full`: 508 pairs, the `0x57` exits; no ORACLE-FED read. The exit frame
  runs the launch and air's `board_air`, with no query.
* `board-oracle`: 5481 stay pairs, 122 crash pairs and 581 `0xf` pairs.
* `chain`: 18 pairs, the `0xf` clip ends. They are scored on the hand-over
  only: N+1 must be in mode 2 and in one of 11 states the `0x4a` chain can
  reach (`leftover_model.HANDOVER`). What is predicted is the exit frame,
  not N+1's state, and no field or error is scored. On the recordings
  N+1 holds `0x4a` (16) or `0x1c` (2).

The first-pass groups score clip, clip2, steer_mode, the settle words and
the rotation object after one driver tick, on live entries only.

### 11.2 Ablations (`ablate_leftover.py`)

Coverage, bog30, take-off and plan 7's files; 5298 `0x57` stay pairs and
566 `0xf` pairs. Each value is the speed error p95.

| variant | `0x57` stay | `0xf` |
|---|---|---|
| base | 4.1e-7 | 1.1e-7 |
| no `2 g'` term | 8.8e-3 | - |
| `1 g'` in place of `2 g'` | 4.3e-3 | - |
| no `mom.z` clamp | 4.1e-7 (not exercised) | - |
| drag on `v - w` | 5.0e-2 | - |
| keel on `v - w` | 5.1e-1 | - |
| no settle copy into node2 | 9.8e-3 | - |
| `0xf` with the generic forces | - | 2.5e-2 |

### 11.3 Free run (`free_run.py`)

Each `0x57` run starts from one seed record and carries the model's own
state from frame to frame. The seed is the run's first record, or the
record before it for a mode-2 gate entry (24 runs, 14 of them from `0xf`
records; the first pass included). Per frame, the inputs are the recorded stick, buttons, h and
static markers, plus the query outputs inside the board update.

| result | count |
|---|---|
| runs to `0x12` | 508 |
| exits on the recorded frame and state | 508/508 |
| runs to `0x54` | 122 |
| `0x54` exits on the recorded frame and state | 122/122 |
| runs cut at the file end | 1 |

A run needs the record after it; a run to `0x12` also needs the one after
that, on which the `0x12` first pass is scored. The census counts the
same 1 cut run.
| `0x12` first pass after the exit (air_model, carried state): next state | 508/508 |

The errors over 4994 run frames of the runs to `0x12` (p95 / max):
position 2.7e-6 / 3.9e-6, speed 3.5e-6 / 4.9e-6, rows 8.9e-7 / 2.3e-6.

**Fields the free run cannot reproduce: the wave query's outputs** (solved
point, normal, water velocity, zone, surface point, s2). They come from
the recording at the model's frame, not from a query at the model's own
position. The exit test reads the normal and zone they set, so **the exit
frame is ORACLE-FED in the free run**.

Inference: the request point depends on the model's position, which is
reproduced to 4e-6. A true query should therefore give the same outputs.
The true test is B2's Session run. 18 of the 31 live runs are in files
with their own `wave2` (query, take-off and plan 7's), which the engine's
own query needs.

The fields that miss in the `0x12` first pass after the exit are air_model's
own, not this family's:

* air_T: 508 (AIR's flight time works in f64);
* the button clock: 68, and the spin: 85 (air_model ignores the spin keys).

## 12. Reproduce

Run from the worktree root, with `KSPS_CAPTURES` set. The cache goes to
`.superpowers/lane/cache`.

| figure | inputs from N | inputs from N+1 | script |
|---|---|---|---|
| `0x57` exit 508/508, fields 100 % | the whole record (state, base, normal, zone, body, node2, momentum, stats, rotation object, settle words) | stick, buttons, h | `check_leftover.py` |
| `0x57` stay 5481/5481, crash 122/122, errors | as above | stick, buttons, h; the query outputs (ORACLE-FED) | `check_leftover.py` |
| `0xf` 598/599, 100.0 % | as above, plus `timers` (clip test) | stick, buttons, h; the query outputs (ORACLE-FED) | `check_leftover.py` |
| first passes 100 % / 100 % | node2 rows, body, base | h, buttons | `check_leftover.py` |
| exits all by tilt; runs, records, the zone-7 discriminator of `0xf` | the recorded states, normal, zone | - | `census_leftover.py`, `check_leftover.py` detail |
| ablation table | as the checker | as the checker | `ablate_leftover.py` |
| free run 508/508 and its errors | the seed record only | every frame's stick, buttons, h; the query outputs (ORACLE-FED) | `free_run.py` |
| 90 % today | the record counts | - | `census_leftover.py` (the arithmetic of section 9) |

## 13. Not settled

* **The collision crash** `FUN_004ab790` (TAKEOFF.md 12; crash `0xc` at
  `0x4b1137`): one `0xf` pair in `plan7_slide_seb_0xf`. There the gate sends
  the rider into `0x57`, the arm runs (N+1's base is `0x57`), and the board
  update's crash test ends in `0x54`/3 with code `0xc`. Neither the zone-0
  case nor the behind-marker test fires there (the rider is well ahead of
  marker `0x2f` along `A`), and the wave's life is far above 2.5 s. That leaves the
  collision test, which reads the scene's objects (`*0x6e8d60`); no model
  reads them. Inference, not checked against the objects.
* **`.bss 0x6ecee0`**: one read (`0x4aff00`, in the launch) and no writer.
  It is taken as 0. The recordings do not pin it: every launch clamps
  mom.y.
* The `mom.z` clamp (6.2) is read from the code but never active on the
  recordings.
* The `0x11` zone-7 branch (6.3) is unchecked.
* The wave-life crash (2.3 item 6) and `0xf`'s jump test (2.3 item 2) are
  not modelled. No pair needed them.
* The 0x57 entries from `0x59` (4 runs): the writing site is one of 2.1's,
  not traced per run.
* The upside-down test's `0x58` branch also skips states `0x35` and `0x14`
  (`bVar12`); it does not touch these two states.

## Errata for other docs

* `ride.rs:1993`: the forces' scale lacks the `0x1574` bonus. The game
  calls `FUN_004c8d20(1)` at `0x4b3c81`, as `air/flight.rs` `stat` does.
  Measured on `takeoff_sebastian_1` (the one file of the set with the bonus
  set).
* `ride.rs:1909`: the `0xf` branch returns `f0`. `0x4b3268 -> 0x4b3c35`
  adds the boundary push and `M+0x1c`, then applies the lip clamp and the
  scale.
* AIR.md / `check_air.py`: the flight time `FUN_004b5e80` runs at 24-bit
  precision. The game stores 0.12499999 where an f64 chain gives 0.125.
* `air_model.autorot_step` treats the spin keys as unrecorded. They are
  buttons bits 4 and 5.
* `limits_model.board_general` writes the body rows in `0x57`/zone 7. The
  game does not (`0x4b4a31`).
* field_map `spin_dur_5`: also set by `0xf`'s first pass, with `k = 1.0`.
* EXTRA.md 1.6 and `limits.rs` `acos_table` (line 507): the table is not
  `f32(acos(i/8192 - 1))`. `FUN_004a35a0` calls the CRT acos with the FPU
  at 24 bits (`FUN_0060d9d5` keeps the precision bits): `(1+x)(1-x)` and
  the square root round to f32 before `FPATAN`. 1237 of 16385 entries
  differ by one ulp. This is discriminated by the level-out duration: 66/66
  first passes exact with the 24-bit entries, against 59/66 one ulp off
  without them (section 5).
* Any port of `FUN_004c8070` type 5: the constant at `0x633878` is the f32
  bits `0x3df47645` (0.119366206), not `0.11936621f` (section 5).
* LIVE_NOTES (L1): the route to `0x57` from `0xf` is the zone on `0xf`'s
  first record, not the time spent in `0xe` (2.1). This agrees with the L1
  review's item 1.
