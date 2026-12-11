# The limits: bogging, wiping out, the respawn, the duck dive and the tube

This document covers what one game frame does to the rider in the states
around the edges of a ride:

| state | what it is |
|---|---|
| `0x53` | bogged: riding backwards too long |
| `0x54` | wiped out |
| `0x55` | the respawn-clock state (unreachable in this build, *inference*) |
| `0x24` | the zone-exit recovery |
| `0x47` | the duck dive |
| `0x4e`, `0x4c`, `0x4f` | the tube (out of scope for this task; section 2.6 records what was read) |

It also covers the crash that leads into `0x54` and the respawn that leads
out of it into state 4, the paddle (TAKEOFF.md covers paddling and the
take-off).

Read out of `kspsOLD.exe` (PE timestamp `0x3f40da1b`) with capstone, and
checked against `captures/compare/snap/query_sebastian_1.snap` (15360
records) and `query_wavehouse_1.snap` (8582 records), both at a fixed
`h = 1/60`. The end-to-end chains, the respawn and the launch checks also
use `takeoff_sebastian_1.snap` and `takeoff_wavehouse_1.snap`, whose
`timers` region (TAKEOFF.md) records the animation controller.

**The checks are scripts** in `tools/compare/checks/`. Each documents its
inputs and what is oracle-fed at the top:

| script | checks | section |
|---|---|---|
| `limits_model.py` | the model the others share: one frame N -> N+1 | all |
| `check_launch.py` | the crash frame: launches and the codes without one | 3.1 |
| `check_respawn.py` | the respawn position and the exit frame | 4.1, 4.4 |
| `check_duck.py` | the `0x47` momentum, predicted | 2.3 |
| `check_chains.py` | crash -> flight -> landing -> wiped ride -> respawn, end to end; and the section 6 segment table (`--segments`) | 6 |

Run them from that folder, for example
`python check_chains.py --feed-flight-R`. With no file named they read the
four files above from `captures/compare/snap/`.

This document has the same shape and conventions as RIDER_STEP.md:
- `P` is the player object. `M = P+0x36c` is the motion object.
- Body offsets are those of RIDER_STEP.md.
- Every statement is **measured** unless it is marked *inference*.
- Statements about the binary come from reading it; where a statement says
  so, it was also checked against the recordings.

This document does not repeat RIDER_STEP.md. It points to RIDER_STEP.md for:
- the riding states;
- the prologue;
- the crash test `FUN_004b0dd0`, with the backward timer and the respawn
  clock;
- the lip routine;
- the board update's general path.

Field names are those of `field_map.json`. The new ones are in FIELD_MAP.md,
under "The wipe-out words".

Mode handlers, called from the driver `FUN_004d6f30` through the jump table
`0x4d740c` on mode `P+0x34`:

| mode | handler | used for |
|---|---|---|
| 1 | `0x4d9e40` | |
| 2 | `FUN_004cf580` | riding: every state here except `0x54` and the tube states |
| 3 | `FUN_004d6ae0` | wiped out (`0x54`) |
| 4 | `FUN_004cdd00` | paddling (TAKEOFF.md) |
| 5 | `0x4ce8a0` | |
| 6 | `0x4d48d0` | the air mode (`FUN_004d48d0`; erratum: not "upside down") |
| 7 | `FUN_004da5f0` | the tube (`0x4e`, `0x4c`, `0x4f`) |
| 8 | `0x4d61a0` | |

## 1. Frame order: what changes against RIDER_STEP.md section 1

The frame order is RIDER_STEP.md's: input, the wave tick, the state
machine, the body's RK4 (`pos += h * momentum / mass` for the free body),
the board update `FUN_004b2480`, then `FUN_004d7500`. Four things differ in
these states.

1. **Mode 2, the prologue's `0x1a04` test** (`zone_exit_pending`,
   `0x4cfdfc`). It runs before the state dispatch, so a set
   `zone_exit_pending` puts state `0x24` ahead of whatever the state was.
   Measured: when `0x53` drifted in the multi-frame check, this was the
   missing piece. `0x24`'s handler sets lean set `0x14` (`lean_max_deg`
   20, `turn_scale` 5). Then the crash test sends the rider back to `0x53`
   in the same frame (section 2.1).
2. **Mode 3, the mode-3 handler `FUN_004d6ae0`.** It replaces the mode-2
   state machine. It only advances the wipe-out clips (section 3.4); it
   moves nothing.
3. **The wiped branch of the board update** (`0x4b2574`, taken while
   `M+0xa08` (`P+0xd74`) is set), in order:
   1. `FUN_004db7a0(P+0x10)`.
   2. `wipe_timer += h` (`M+0xa3c`, `P+0xda8`).
   3. If `wipe_timer > wipe_limit` (`M+0xa40`, `P+0xdac`) and the mode is
      3, then the respawn, all in the same frame:
      - `FUN_004b0110` (section 4);
      - `FUN_004cbf80(P)`;
      - `FUN_005bdfd0(1)`, single player only.
   4. Dispatch on steer_mode `M+0x9a8` (`P+0xd14`):
      - 6: returns;
      - 2, grounded: `FUN_004b50e0`;
      - 8: the wipe-out flight `FUN_004b58f0` (section 3.2);
      - otherwise: the general path (RIDER_STEP.md section 3), with the
        wiped differences of section 3.3.
4. **`FUN_004d7500`, while wiped and `mode_copy` (`P+0x38`) is 3**, also
   runs the pelvis point `FUN_004d7f70` (section 3.5). The pelvis point
   then sets the rider node's translation.

The step from N to N+1 uses N+1's inputs, `h` and wave globals, as in
RIDER_STEP.md.

## 2. The state handlers

### 2.1 State `0x53`: bogged (mode-2 arm `0x4d45a5`)

**Entry.** The crash test's backward timer `backward_timer` (`M+0xa38`,
`P+0xda4`) passes `0.65 X` (RIDER_STEP.md section 3.2 item 5). Then:
- state := `0x53`;
- `base_state` := the old state;
- `mode_copy` := mode;
- mode := 2.

**Handler**, in order:
1. `base_state` := `0x53`.
2. On entry, the handler plays clip 6 (`ALL_BAS_STUMBLE_BACK`, 1.0 s).
3. If that clip has finished, `FUN_004b0520(9, 0)` crashes with code 9.
   The timer always gets there first: 0.65 s more of the timer is 39
   frames, less than the clip's 60. In the recordings no `0x53` crash came
   from this arm (*inference* from the 40-frame runs below).
4. The frame is done.

The handler **does not call the turn** `FUN_004aefb0`. So steer_mode,
`steer_amount`, `turn_rate` and the lean target keep the values they had
when the rider entered `0x53`. The board update is the general path.

**Exits**, all in the crash test, measured on 19 runs:

| condition | address | next |
|---|---|---|
| `backward_timer > 1.3 X` | `0x4b0f16` | crash, code 9 -> `0x54` |
| the timer decays below `0.65 X` while still in `0x53` | `0x4b10e4..0x4b1103` | `0x4a` (base `0x53`, mode 2) |
| input channels `0xce` and `0xcb` both nonzero (`FUN_004c8c80`) while backwards | write at `0x4b0fff` | `0x30` (base `0x53`), timer := 0 |
| any other crash-test code (zones, marker `0x2f`) | | `0x54` |

Measured runs:
- query_sebastian_1: 10 runs.
  - 8 lasted 40 frames and ended with code 9.
  - 1 lasted 24 frames and ended with code 8 (zone `0xf`).
  - 1 lasted 47 frames and ended with `0x4a` (frame 13038).
- query_wavehouse_1: 1 run of 40 frames, code 9.

The backward timer is **float32**: `t := f32(t + h)`. Measured: float64
arithmetic put the exit one frame late at record 13037, and float32 fixes
it.

**Reads:**
- momentum and the heading `c = M+0xc`;
- `water_velocity`, `zone`, `P+0x15d8`, `backward_timer`;
- input channels `0xce` and `0xcb` (through `FUN_004c8c80`);
- the clip controller (section 3.4).

**Writes:** `state`, `base_state`, `mode`, `mode_copy`, `backward_timer`,
the clip.

### 2.2 State `0x24`: zone-exit recovery (arm `0x4d03e0`)

**Entry.** Only from the prologue (`0x4cfdfc`), when `zone_exit_pending`
(`P+0x1a04`) is set. On entry it:
- plays clip `0x166` (358);
- clears `zone_exit_pending`.

The board update sets `zone_exit_pending` when the tube refusal
`tube_refused` (`P+0x470`) goes from 1 to 0 (RIDER_STEP.md section 4).

**Handler**, in order:
1. `base_state` := `0x24`.
2. Steer cache: `steer_cached` (`P+0x15c8`) and `steer_abs` (`P+0x15cc`).
3. The maneuver/lean set `0x14`, from `M+0xd4`/`M+0xd8`:
   - `lean_max_deg` := 20;
   - `turn_scale` := 5;
   - `maneuver` := `0x14`.
4. The turn:
   `turn(dir = 4 if steer_cached > 0 else 5, steer_abs, h, 4.5)`.
5. If the clip has finished:
   - state := `0x4a`;
   - base := `0x4a`;
   - mode := 2;
   - `P+0x15b0` := 1;
   - clip := `FUN_004db360()`.
6. The frame is done.

**Duration.** The clip sets it: 30 frames on all three runs (two in
query_sebastian_1, entered from `0x4a` and `0x3d`; one in
query_wavehouse_1, entered from `0x1c`). The exit frame needs the animation
controller (section 4.4). The query files have no `timers` region, so the
checks take this exit from the recorded state; Task 2's `timers` region
must be recorded through a `0x24` run to predict it.

**Reads:**
- `stick_x` (through the steer cache);
- `zone_exit_pending`;
- the clip controller.

**Writes:**
- `state` and `base_state`;
- `lean_max_deg`, `turn_scale` and `maneuver`;
- the turn's fields (RIDER_STEP.md section 2): `steer_mode`, `steer_amount`,
  `lean_rate`, `turn_rate`, `turned` and `turned_abs`;
- `P+0x15b0`.

### 2.3 State `0x47`: the duck dive (arm `0x4d0d7c`)

**Entry.** From `0x4a`, when all of these hold (RIDER_STEP.md section 2,
the `0x4a` arm):
- `stick_y > 0.85`;
- the rider is facing the break;
- the duck test passes.

**Handler:**
1. **Tube entry.** If all of these hold:
   - the zone is 9;
   - node2's world `z` ≤ marker `0x28`'s `z`;
   - the facing tests on the node's z-axis `x` and the break flag pass.

   then `FUN_004da400` enters mode 7 (section 2.6).
2. Otherwise:
   - lean set `0x10`, from `M+0xb4`/`M+0xb8`;
   - on entry, clip `0xfb` (or `0x55`) and a sound;
   - if `stick_y ≤ 0.85`: state := `0x4a`, and the frame is done;
   - else, if `stick_x != 0`: lean set 0, then the turn; the frame is done.

**Board update** (`0x4b3cdc`). This block is shared by `0x47`, `0x48` and
`0x4e` while grounded. It replaces the force integration. Let `v` be
momentum / m.
- `vx`:
  - if the node's world z-axis `x` is > 0.25, `vx -= 12h`;
  - if it is < -0.25, `vx += 12h`.
- Then clamp `vx`: to ±10 in `0x47`, to ±30 in `0x48`/`0x4e`.
- `vy` is kept.
- `vz` depends on whether the rider is ahead of or behind the break:
  - `dz = min(lerp(wd+0x1d0, wd+0x1dc; (local.x - xlo) / (xhi - xlo)) - local.z, 1.9)`.
  - `wd` is the WAVEDATA record. `xlo`/`xhi` come from the wave's grid box.
  - `local` is this frame's placement point.
  - Ahead or behind is decided by:
    - node world `x` against marker `0x11`'s `x`;
    - the break flag.
  - Ahead: `vz = 6 dz`.
  - Behind: `vz = 3 dz (1 - ratio)`, with
    `ratio = clamp(FUN_004d9ad0(0, 0, 1e6), 0, 0.8)`.
  - `vz` is then multiplied by 0.2 in `0x4e`.
- Then:
  1. `momentum := (vx, vy, vz) m`.
  2. The usual projection onto the surface normal, keeping speed:
     `v' = |v| · normalize(v - (v·n)n)`.

**`FUN_004d9ad0(flag_out, point_out, x)`**, called here as `(0, 0, 1e6)`
(`0x4d9ad0..0x4d9d90`):
1. `x = 1e6` means "the rider": `x :=` the world `x` of node `P+0xe18`
   (matrix `+0x4c`, translation `+0x30`).
2. The span `S = 2.1 · |p(0xc) - p(0x16)|`, with `p(i)` the float that
   `FUN_005c2470(i)` returns (`0x66a020` = 2.1; *inference*: two tuning
   values, not identified).
3. The list: `c = 2` if `[0x90ce5c]` is nonzero, else 1. The list starts at
   `0x90cd2c + 0x80 c`; its count is the dword at `0x90cd5c + 0x80 c`. Each
   entry is `0x18` bytes: two points `(x, y, z)`, the segment's ends
   `a` (`+0`) and `b` (`+0xc`).
4. For each segment in order:
   - if `a.x ≤ x ≤ b.x` (`0x4d9b7f..0x4d9b9b`), with
     `f = (x - a.x) / (b.x - a.x)`, return `-f` if the dword at
     `0x6e9910 + 0x214 · level` is nonzero (`level = [[0x71bff4] + 0x268]`;
     the level table whose `+0x84` section 2.6 reads), else `f - 1`. Both
     are ≤ 0, so the caller's clamp makes `r = 0` inside a segment;
   - else keep `r := min(r, |a.x - x| / S, |x - b.x| / S)`, starting from
     `r = 1`.
5. Return `r` (with the `flag_out`/`point_out` outputs unused here).

So the ratio is the rider's distance along `x` to the nearest end of a
break segment, in units of `S`: 1 far from every segment, 0 inside one. The
caller clamps it to `[0, 0.8]`, so `vz = 3 dz (1 - r)` is `0.6 dz` far from
the segments and grows to `3 dz` at and inside a segment.

**The table at `0x90cd2c` is built at run time.** It lies in the
executable's uninitialised data (`.bss`); the file holds no values for it.
The writes to it are in `FUN_004f7300`, `FUN_004f9880` and `FUN_004f89d0`
(the stores from `0x4fb44a` on) and at `0x5b4460`: the wave's breaking
code. It is not in the snapshot. **Task 2 should record
`0x90cd2c..0x90ce60`** (both lists and their counts) per frame, or at least
whenever it changes; then `check_duck.py` can feed it and the ratio becomes
a prediction.

**Measured by `checks/check_duck.py`**, which predicts with no free
parameter and `r = 0.8` (its value far from every segment):

| file | `0x47 -> 0x47` pairs | within 1e-4 | missed |
|---|---|---|---|
| query_sebastian_1 | 308 | 104 | 204 |
| query_wavehouse_1 | 160 | 66 | 94 |

- `vx` and `vy` are exact on every pair.
- Every pair is on the behind side (`3 dz (1 - r)`). **There are no
  "ahead" pairs** (`6 dz`) in the recordings.
- Each miss is explained by a different `r` alone: the script fits `r` per
  pair, and the fit leaves at most 3.6e-3 (the grid step). The implied `r`
  runs from 0.051 to 0.797, median 0.365. It moves smoothly as the rider
  moves along `x` (for example 0.235 -> 0.130 over 15 frames at Wave House
  k = 6407..6421), as a distance to a segment end would. *Inference:* these
  are the frames near a break segment; this needs the table to confirm.

**Reads:**
- `stick_x`, `stick_y`;
- the node2 world matrix;
- markers `0x11` and `0x28`;
- the grid box;
- WAVEDATA `+0x1d0` and `+0x1dc`;
- the break-segment table;
- `zone`, `break_active` and `break_mode`.

**Writes:**
- `state`, `mode` (on tube entry), the lean set;
- momentum, through the board update.

### 2.4 State `0x55` (arm `0x4d408d`)

**Handler:**
1. If `stick_x != 0`:
   1. steer cache;
   2. `FUN_004d4840(0)` (lean set 0);
   3. `turn(dir by the sign of stick_x, steer_abs, h, 4.5)`.
2. On entry, clip `0xe`.
3. base.
4. The frame is done.

**Exit** (RIDER_STEP.md section 3.2 item 5), at the crash test's respawn
clock `0x4b0e31`, in zones 3 and 5..`0xd`, when `respawn_clock` < 0:
- base := `0x55`;
- state := `0x4a`;
- mode := 2.

The respawn clock is `M+0xa44`, `P+0xdb0`. It is only ever:
- zeroed, by the respawn `FUN_004b0110` and the tube exit `FUN_004b04e0`;
- decremented, by `0x4b0e61`.

**No instruction writes `0x55` as an immediate to the state word.** It never
appears in the recordings. *Inference:* `0x55` cannot be reached in this
build. A rebuild can port the handler and leave it unentered.

### 2.5 State `0x54`: wiped out (mode 3, `FUN_004d6ae0`)

**Entry.** Every crash code leads to `0x54` (section 3.1).

**Handler**, run every frame:
1. state := `0x54`.
2. On entry, play `wipe_clip_0` (`P+0x18e8`), or `wipe_clip_4` in phase 4.
3. Advance the clip chain (section 3.4).
4. The frame is done.

**Exit:**
- The last clip ends, or J is pressed in phases 4/5. Either way
  `FUN_004b04f0` runs:
  - `wipe_limit` := 0;
  - steer_mode := 0;
  - `FUN_005b4190`.
- In the same frame's board update, `wipe_timer > wipe_limit` respawns the
  rider into state 4 (section 4).

Measured: every `0x54` run in both files ends with `0x54 -> 4`. That is 16
in query_sebastian_1 and 9 in query_wavehouse_1. In the takeoff files, the
exit frame follows from the `timers` region on all 44 respawns: the clip-5
track of record N is finished (`FUN_004cd070`) and that of N-1 is not
(`checks/check_respawn.py`).

### 2.6 The tube: states `0x4e`, `0x4c`, `0x4f` (mode 7, `FUN_004da5f0`)

**Out of scope for this task** (the ledger's ruling). What was read is
recorded here, but none of it is checked, and the checks skip chains that
start in mode 7.

**Entry.** `FUN_004da400`, from `0x47`:
- mode := 7;
- state := `0x4e` if the level table's `+0x84` (`0x6e9994`) is set,
  else `0x4c`.

Measured: `0x4e` at Sebastian, `0x4c` at Wave House.

**`0x4f`** is set at `0x4db297`, the tube trick (`P+0x1974` and
`P+0x1990`). Otherwise the state is `0x4e`. It does not appear in the
recordings.

**Staying in the tube.** The state stays while both hold:
- the zone is 9;
- `FUN_004da5c0` holds.

Otherwise `P+0x19b0 += h`. After 0.5 s, `FUN_004b04e0` and `FUN_004da520`
exit:
- state := `0x4a`;
- mode := 2;
- steer_mode := 0;
- base := the old state;
- the respawn clock := 0.

**Crashes:**
- `tube_balance` (`P+0x197c`, `FUN_004db640`) ≥ 1: crash code `0x11` or
  `0x12`, depending on `P+0x1dc`.
- `tube_balance` ≤ -1: the other of the two codes.
- The normal-`y` thresholds `0x66a044`/`48`/`4c`, against the flags in the
  level table `+0x84`/`+0x88`: `FUN_004b1830(0)`.

Measured:
- Both tube runs end in a crash with code `0x12`.
- `0x4e -> 0x54` at query_sebastian_1 record 7532.
- `0x4c -> 0x54` at query_wavehouse_1 record 6537.

**Not ported:** the mode-7 board motion. The 0x47 block above does not
reproduce it. In `0x4e`, `vx` rises by about 1.46 per frame against the
block's 0.2.

## 3. The wipe-out

### 3.1 The crash `FUN_004b0520(code, flag)` and the crash table

The crash table is at `0x66fa38 + code · 0x4c`. It has 19 dwords per row,
for codes 0..`0x14`, and is shipped constant data in the executable:

| offset | meaning |
|---|---|
| `+0x00..+0x20` | nine clip ids. They go to `wipe_clip_0..8` (`P+0x18e8..0x1908`). |
| `+0x24` | flags1, read by `FUN_004d8db0` |
| `+0x28`, `+0x2c`, `+0x30` | world x/y/z pelvis impulse |
| `+0x34` | `k1`, scales the node-axis impulse terms |
| `+0x38` | flags2, read by the launch `FUN_004b07c0` |
| `+0x3c`, `+0x40`, `+0x44` | world x/y/z launch vector `V0` |
| `+0x48` | `k2`, scales the launch's added term |

The rows the recordings use:

| code | clips 0..8 | flags1 / x,y,z,k1 | flags2 / x,y,z,k2 |
|---|---|---|---|
| 8 | 300 301 302 -1 310 325 123 124 125 | `0x1` / 0 10 -1 0 | `0x3` / 0 8 -4 4 |
| 9 | 328 329 330 -1 309 325 126 127 128 | `0x13` / 0 3 0 0 | `0x3` / 0 6 0 5 |
| `0xc` | 338 339 340 -1 309 325 133 134 135 | `0x15` / 0 7 0 -6 | `0x1` / 0 0 0 0 |
| `0xd` | 341 342 343 -1 314 325 136 -1 -1 | `0x1` / 0 4 -3 0 | `0x1` / 0 |
| `0xe` | 344 345 346 -1 311 322 137 -1 -1 | `0x1` / 0 4 -3 0 | `0x1` / 0 |
| `0xf` | 297 298 299 -1 310 325 -1 -1 -1 | `0x1` / 0 4 -3 0 | `0x1` / 0 |
| `0x12` | 350 351 352 -1 311 322 -1 -1 -1 | `0x5` / 0 4 0 4 | `0x1` / 0 |

Codes 0..7 are the trick crashes. All have flags1 `0x11`, launch `0x3` and
clip 7 set.

Code `0xb` has flags1 `0x21`. Its `0x20` bit skips the launch and starts in
phase 1.

**Which codes come from where** (the code's source, with the recorded
cases):

| code | source | recorded |
|---|---|---|
| 8 | crash test, zone `0xf`/`0x10` | from `0x4a`, `0x3d`, `0x53` |
| 9 | the backward timer (`0x53`) | 9 times |
| `0xc` | crash test zone 0, the wave's end (`rw_life - rw_clock < 2.5`), or behind marker `0x2f`; also state `0x56` (`0x4d00ac`) | from `0x4a`, `0x3d` in zone `0xa` |
| `0xd`, `0xe`, `0xf` | `FUN_004b1830` (zone 1, upside down in zones 1/`0xf`/9/`0x10`) | from `0x1c`, `0x32` in zones 1 and 9 |
| `0x11`, `0x12` | tube balance and tube normal | `0x12` from `0x4e`/`0x4c` |
| `0xb` | the prone tail (EXTRA.md 1; zone 5 or `0xc`) | once, from the paddle (mode 4) in takeoff_sebastian_1 |
| `0x13`, `0x14` | the F-turn spin crash: `0x2a` code `0x13 + (P+0x1dc != 0)` at `0x4d132b`; `0x29` code `0x14 - (P+0x1dc != 0)` at `0x4d14b0` (call `0x4d14c2`); both when `turned_abs > 14.451326` (`[0x6330e4] * [0x6338f4]`, tested at `0x4d1314` / `0x4d1499`); `0x2b`/`0x2c` the same (calls returning to `0x4d1753` / `0x4d163b`) | never |

**Every code leads to state `0x54`, mode 3.** After the wipe-out every code
leads to state 4 (section 4).

**`FUN_004b0520`**, in order:
1. `crash_code` (`M+0xa34`, `P+0xda0`) := code.
2. wiped (`M+0xa08`, `P+0xd74`) := 1.
3. `wipe_limit` := 50.0.
4. Copies `M+0x338` (0x21c bytes) to `P+0x15f4`.
5. Zeroes `P+0x19d0..0x19ec`.
6. `FUN_004d8db0(code)`. (`limits_model.crash` leaves out `FUN_004b0520`'s
   `FUN_004c8f10` call at `0x4b05f9` and `FUN_004d8db0`'s `P+0x1964 := 0.3`;
   the model's behaviour is unchanged.)
7. `FUN_004b07c0`, unless flags1 has `0x20`.
8. Single player only: `0x71c07c += 10` (`FUN_005778c0`). This is the
   session clock's ten-second crash penalty (*inference* from the name of
   the clock; section 4.3).

**`FUN_004d8db0`, the pelvis setup** (`0x4d8db0..0x4d9600`), in order:
- `wipe_code` (`P+0x18cc`) := code.
- `wipe_normal` (`P+0x18b8`) := the surface normal `P+0xd60` (through
  `0x406ba0`).
- `pelvis_point` (`P+0x18a0`) := the world position of the bone
  `BIP01 PELVIS` of the rider node `*(P+8)`.
- The impulse `I`, from flags1 (`+0x24`), with `s = -1` if `P+0x1dc` is
  set, else `+1` (stance, *inference*), and the board node's world axes
  `X`, `Z` (node `P+0xd24`, matrix at `+0x4c`):
  1. flags1 bit 1: `I := (x, y, z)` from `+0x28..+0x30`. Then, if
     `mode_copy` (`P+0x38`) is 6 (the air mode, `FUN_004d48d0`) and `P+0x45c` is 0:
     `I.z := 0` and **the board momentum is multiplied by 0.4**
     (`0x62f8e8`, `0x4d8fcf..0x4d9009`). This is the only write to the
     board momentum here.
  2. One node-axis term, the first that applies, each times `k1` (`+0x34`):
     - bits 2 and 4: `k1 · normalize(s Z + X)`;
     - bits `0x40` and 4: `k1 · normalize(s Z - X)`;
     - bit 2: `k1 · X`;
     - bit 4: `k1 · s Z`.
  3. flags1 bit 8: `+ k1 · normalize(momentum)`.
- `pelvis_velocity` (`P+0x1894`) := `momentum + I` if flags1 has `0x10`,
  else `I`. Then `pelvis_velocity.y := I.y` (`0x4d9522`). **Flags1 `0x10`
  does not change the board momentum**: it carries the board's `x`/`z`
  momentum into the pelvis.
- If `pelvis_velocity · wipe_normal ≤ 0.3` (`0x62fc18`), the normal part is
  raised to 0.3 with `FUN_004b0be0`, the launch's helper.
- state := `0x54`, mode := 3.
- The nine clip ids are copied.
- `settle_time` (`P+0x1964`) := 0.3; `settle_clock` (`P+0x1960`) := 0.
- `wipe_phase` (`P+0x18c8`) := 1 if flags1 has `0x20`, else 0.
- `wipe_zone` (`P+0x18c4`) := zone.
- `pelvis_in_air` (`P+0x1910`) := 1.
- `P+0x1810` := 0.
- `wipe_water_velocity` (`P+0x18ac`) := the water velocity.

**It writes neither steer_mode nor airborne.**

Measured: for code 9 at the crash record (flags1 `0x13`: bits 1, 2 with
`k1 = 0`, and `0x10`),
`pelvis_velocity = (old momentum x, 3, old momentum z)`.

Codes `0x13` and `0x14` have flags1 `0x15` (bits 1, 4, `0x10`) and
`k1 = -3`: `pelvis_velocity = momentum + (0, 4, 0) - 3 s Z`, with `y`
from the impulse. Neither is recorded.

**The launch `FUN_004b07c0`.** It returns at once when `wipe_clip_7`'s
table entry is -1, which is codes `0xd..0x14`. Otherwise, with `m` the mass:
1. `V = V0` (flags2 bit 1: `x̂ V0x + ŷ V0y + ẑ V0z`).
2. Add one term:
   - flags2 bit 2: `+ k2 · (node world z-axis)`;
   - else bit 4: `+ k2 · (node world x-axis)`;
   - else bit 8: `+ k2 · normalize(momentum)`.

   The node is the board node `M+0x9b8`, through its world matrix at
   `node+0x4c`.
3. Set the momentum:
   - flags2 bit `0x10`: `momentum += V m`;
   - else `momentum := V m`.
4. If `momentum.y < 0`: `momentum.y := V.y m`.
5. With `d = n · momentum` and `n` the surface normal (`M+0x9f4`):
   if `d ≤ 0.3 m`, then `momentum := momentum - d n + 0.3 m n`
   (`FUN_004b0be0`).
6. airborne (`M+0xe8`) := 1; steer_mode := 8.

**Measured by `checks/check_launch.py`: exact on all 19 launches** in the
four files (codes 6, 8, 9, `0xc`), max error 4.0e-7. The inputs are:
- record N's momentum and mass;
- record N's node2 rows (the board node's world axes);
- record N+1's surface normal (`P+0xd60`);
- the crash-table row of the code read from record N+1.

**The codes without a launch, `0xd..0x14`.** Steer_mode 8 and airborne 1
are set only by the launch (`0x4b0bc3`); RIDER_STEP.md section 3.2 is
corrected. A code without a launch keeps the steer_mode it had and leaves
airborne alone. Recorded: steer_mode 5 after `0x1c` codes `0xd`/`0xf`, 4
after `0x32` codes `0xe`/`0xf`, and 0 after the tube's `0x12`; airborne 0
in every one.

What follows in the same frame depends on where the code came from:
- **The prologue's upside-down test** (mode 2, `FUN_004b1830`): the crash
  happens before the state machine. The mode-3 handler then runs, and the
  board update takes the wiped general path (section 3.3).
- **The crash test inside the board update** (`FUN_004b0dd0`): after a
  crash the board update returns only if steer_mode is 8 (`0x4b2d56`).
  Without a launch it continues on the general path, now wiped.

`check_launch.py` runs these frames whole with `limits_model.step` from
record N, and predicts the code (`FUN_004b1830`'s rules). Measured:
- the 6 prologue crashes (code `0xd` once, `0xf` five times; query files):
  code, state, steer_mode, airborne exact; position and momentum to
  3.4e-6;
- the crash test's code `0xe` at query_wavehouse_1 k = 2164 (zone 1):
  code, state, steer_mode and airborne exact; momentum misses by 6.3e-2.
  **Not explained.** It is the one board-update crash without a launch in
  the recordings;
- not checked: the tube's `0x12` (two, out of scope) and the paddle's
  `0xb` (mode 4, TAKEOFF.md).

### 3.2 The flight: steer_mode 8, `FUN_004b58f0`

Per frame, after the RK4 position step:
1. The query at the body position (oracle-fed). Its normal `Vn` goes to a
   stack local, not to `surface_normal`, so **`Vn` is not recorded**. Its
   solved point is: `(query_x, Y(query_t), Z(query_t))` from the flight
   query's record in N+1 (`query_x` `P+0x6a4`, `query_t` `P+0x6a8`, and the
   `y`/`z` sections at `P+0x6c0`/`P+0x7c0`: 16 cubic segments on integer
   knots each), not `P+0xcfc`.
2. `momentum.y -= h · 15 · m` (`0x62e338` = 15).
3. `H = pos.y - solved.y`. In zones 1 and 8, `H := 2` and the query's ok
   byte is cleared.
4. `D = pos.y - marker[0x30].y`.
5. **Landing test:** if `momentum.y ≤ 0` and either holds:
   - `H < 0`, `Vn.y > 0`, `Vn · momentum < 0` and the zone is not 1;
   - or `D < 0`;

   then:
   - if `D > 0`, the zone is 7 and `|momentum|² > 0.5`: bounce,
     `momentum -= 1.5 (Vn · momentum) Vn`;
   - else land:
     - steer_mode := 0;
     - airborne := 0;
     - pos := solved, with `y := marker[0x30].y` if `H > 0`.
6. node2's local rows := the body rows turned by the lean about the body's
   `z`-axis (as the general path's node mirror); its translation := pos.
7. `lean := lean (1 - lean_rate h)`. `lean_rate` is `M+0x9b0` (`P+0xd1c`),
   4.5 in every wipe-out recorded. The lean then rotates the node about
   `M+0xf8`.
8. `FUN_004d5bc0(P, 0, h, 1)`: the orientation settle over
   `settle_clock`/`settle_time` (0.3 s). It is why the body orientation keeps
   changing for the first ~18 frames after a crash. **Erratum:** the flight
   settle does match, 823/823 with the binary's slerp (`FUN_0049ef10`;
   CARRIED.md section 1).

**The landing, measured** (`checks/check_chains.py`, inside the
end-to-end chains, nothing reloaded since the crash): all 16 landings in the
query files fall on the recorded frame, with steer_mode 0, airborne 0 and
the position exact (error 0). The test is run with `Vn.y > 0` and
`Vn · momentum < 0` assumed true, because `Vn` is not recorded; no landing
came early or late with that assumption. The bounce needs `Vn`, so it is
not modelled. It needs zone 7, and the chains stop before a zone-7 frame
(the zone-7 keel is not ported; 4 of 68 chains stop there), so it is not
tested either.

**The position sum is float32.** `pos := f32(pos + f32(h · f32(momentum /
m)))`. Measured: float64 sums drift to 1.5e-4 over a 66-frame flight.
float32 sums stay within 8.3e-7.

### 3.3 The wiped ride: steer_mode ≠ 8 while wiped

After landing, and after the codes that do not launch, the board update is
RIDER_STEP.md's general path. It has these differences:
- **The lip routine and the crash test are skipped** (both need
  `!wiped`).
- **The turn returns at once** (`FUN_004aefb0` checks wiped). So
  steer_mode, `steer_amount`, `lean_max_deg` and `turn_rate` stay frozen.
  The lean relaxes towards the frozen steer_mode's target. Mode 3 has no
  mode-2 handler, so nothing else writes them.
- **Pump sign 0.**
- **The airborne byte**, as in `ride.rs`:

  | case | airborne | lift |
  |---|---|---|
  | `height < 0.05` (`0x62e5ac`), descending (body velocity `y < 0`) | cleared | `|u.y · g m| u` while `n.y > 0` |
  | `height < 0.05`, otherwise | kept | the same |
  | `height ≥ 0.05`, states 0x58, 0x59, 1, 0x12, 0x25, 0xb, 0xc | set | none |
  | `height ≥ 0.05`, any other state | cleared again | none |

  In every case except the five listed states, the placement point is
  `solved - offset`.

  Measured: query_sebastian_1 record 14405 has `height = 0.0505` one frame
  after a landing. Without the "cleared again" rule its momentum misses by
  1.1.

### 3.4 The clip chain and phases (`FUN_004d6ae0`, `wipe_phase`)

Each frame the handler checks whether the current clip has finished
(`FUN_004cd070`; section 4.4 for the timer). When it has:

| playing | then | phase |
|---|---|---|
| `wipe_clip_0` | the phase-1 capture; play `wipe_clip_1` | 2 |
| `wipe_clip_2` (water entry) | play `wipe_clip_3`, or `wipe_clip_4` if clip 3 is -1 (it is in every row) | 4 |
| `wipe_clip_3` | play `wipe_clip_4` | 4 |
| `wipe_clip_4` (tumble) | play `wipe_clip_5` | 5 |
| `wipe_clip_5` | `FUN_004b04f0`; play `0x143`/`0x146` | (respawn) |

The pelvis point's **water entry** (section 3.5) plays `wipe_clip_2` and
sets phase 3. If `wipe_clip_2` is -1 (code `0xa`), it plays `wipe_clip_4`
and sets phase 4.

**The phase-1 capture** (`0x4d6bb0..0x4d6c8f`, `wipe_clip_0` ended in phase
1; only code `0xb`, flags1 `0x20`, starts there), in order: `wipe_zone` :=
the zone `P+0xdb4`; `wipe_water_velocity` := `P+0xd54`; `wipe_normal` :=
`P+0xd60` (record N's main-query outputs: the handler runs before the
board update); `pelvis_point` := the pelvis bone (as at the crash); then
the launch `FUN_004b07c0` with the crash row (row `0xb`: flags2 `0x1`, `V0`
= (0, 4, 0), `k2` 0, `wipe_clip_7` = 139, so it launches: steer_mode 8,
airborne 1). `pelvis_velocity` is not rewritten: it is the crash's.
Measured (single steps, `engine::step`): the 12 capture frames in
takeoff_sebastian_1, death, fm_coast, nullrider and selftest went from
2.5..6.8 off (capture not ported) to 0.31 at most; the rest is the root
motion (section 3.5).

**Measured phase lengths** (frames at `h = 1/60`; the 25 wipe-outs of both
files):

| phase | clip | frames |
|---|---|---|
| 0 | `wipe_clip_0` (flight to the water or the clip's end) | 6..22, varies |
| 2 | `wipe_clip_1` | 8..25, varies (ends at the water entry) |
| 3 | `wipe_clip_2` | 18 always (18–20 for code `0xe`) |
| 4 | `wipe_clip_4` | 149 always |
| 5 | `wipe_clip_5` | 45 (clip 325) or 51 (clip 322) |

**How long `0x54` lasts:** 219..261 frames (3.65..4.35 s), the sum of the
phases.

Examples, `[(phase, clip), frames]`:
- Code 9 from `0x53`:
  `[(0,6),1] [(0,328),17] [(3,330),18] [(4,309),149] [(5,325),45]`,
  230 frames.
- Code 8 from `0x4a`:
  `[(0,116),1] [(0,300),20] [(2,301),22] [(3,302),18] [(4,310),149] [(5,325),45]`,
  255 frames.

The first single frame still shows the clip of the riding state.

Clip lengths come from the ANMX header (`+0x10`, TAKEOFF.md section 3.2),
through manifest 0 of the `.RPL` names. They match every track end the
`timers` region of takeoff_sebastian_1 and takeoff_wavehouse_1 records for
a clip played in `0x54`:

| clip | manifest 0 name | ANMX `+0x10` | recorded track end | frames | phase |
|---|---|---|---|---|---|
| 325 = `0x145` | `ALL_W_1_L_SWIM` | 0.7333 s | 0.7333 s | 44, so 45 | 5 |
| 322 = `0x142` | `ALL_W_1_R_SWIM` | 0.8333 s | 0.8333 s | 50, so 51 | 5 |
| 330 = `0x14a` | | 0.1667 s | 0.1667 s, blend 0.3 s, flag `0x800` | 18 (the blend) | 3 |
| 301 = `0x12d` | | 0.6333 s | 0.6333 s | | 2 |
| 309/310 (`TUM`) | | 2.4667 s | not recorded | 148 + 1 | 4 |

(An earlier version of this section named 325 `ALL_W_1_BAL_B_DIS` and 322
`L_SWIM` and said their ANMX lengths were not used; both were misreadings
of the manifest index.) So phase 5 is the track's end, and phase 3 is the
0.3 s blend (`+0x58`/`+0x5c` with flag `0x800`) holding the "finished"
test. Phase 4's clips are cut out of the takeoff files (only the last 30
stops of each `0x54` are kept), so its 149 frames rest on the ANMX length
alone. `check_respawn.py` finds every exit frame from the `timers` region
(44 of 44); the engine builds the controller itself (section 3.6) and needs
the region only to seed a run.

### 3.5 The pelvis point `FUN_004d7f70` and the rider node

`FUN_004d7500` calls it while wiped with `mode_copy == 3`. The phase table
is at `0x4d8af4`. Write `tv` = `pelvis_velocity`, `tp` = `pelvis_point`,
`w` = `wipe_water_velocity`, `n` = `wipe_normal`.

**Phases 0 and 2:**
- `tv.y -= 30 h`;
- `tp += h tv`.

**Phase 1:** `FUN_004c8f40` (`0x4d85dc`), and nothing else: `tv`, `tp`
and the query are left alone. It is the function `FUN_004d7500` runs for
the rider node in every frame that is not wiped, i.e. the riding node of
RIDER_STEP.md, in order:
1. if `P+0x15b0` is 0 and the byte `0x669f20` is set (1 in the image;
   the mode-3 handler clears `0x15b0` every frame): `P+0x15e4` := 0;
2. `y` = the world y of the node `*(P+0xe28)`; `P+0x15e4 += y - P+0x15e0`;
   `P+0x15e0 := y`;
3. `|P+0x15e4| < 0.01` (`0x62e2cc`): 0; else it moves `h/2` (`0x62e3b4`)
   toward 0; then clamped to `±0.1` (`0x669f64`);
4. the rider node's local matrix := `B · M`, with `B` the matrix
   `0x6e6668` with translation `(0, FUN_004d7430(), 0)` and `M` the world
   matrix of `*(P+0xe28)` (`FUN_00599f50`, `0x4c90be`); then its world
   matrix (`FUN_004b0750`) and the node update.

Measured (takeoff_sebastian_1, the one phase-1 run with a `timers`
region, 34 single steps): with `M` the board node (`node2`), `B`'s rows
`[-z, y, x]` (as `ride.rs` builds the riding node) and the lift of
`FUN_004d7430` (`+0x6c` plus clip `0x161`'s root y), the rider node is
recorded to 2e-6 once the root motion below is added; `P+0x15e0` and
`P+0x15e4` to 2.4e-7. `ride.rs`'s FITTED `RIDER_NODE_UP` (0.61922) is the
riding clips' `+0x6c`: with it instead of the lift the node drifts 0.0155
per frame (0.53 after 34 frames), because `0x161`'s root moves. Without a
`timers` region the lift is not known in phase 1 (the oracle read of
`anim_offset` is the pelvis point's height over the solved point, which
phase 1 does not touch).

**Phase 3**, with record N's `n` and `w`:
1. `tv += h (2.5 (w - tv) - 60 (ŷ - n.y n))`.
2. `tv -= (tv · n) n`.
3. `tp += h tv`.
4. `tp` := the query-solved point.

**Phases 4 and 5:**
1. `w.y := 0`.
2. `tv += 7.5 h (w - tv)`.
3. `tp += h tv`.
4. `tp.y` := the solved `y` (+ up · `FUN_004d7430()`, WIPEBODY.md 3.2).
5. `tp.y := min(tp.y, pelvis_floor)` (`P+0x18d0`). The floor follows the
   point down.

**The query** (`0x4d8287..0x4d8633`): `FUN_005c25d0` at `tp` with the
record `P+0x15f4`, the normal, zone and water-velocity outputs into
`wipe_normal`, `wipe_zone`, `wipe_water_velocity`; warm from `P+0x1810`
(`d1 = d2 = |tp - last| + 1`, the last point the function-static
`0x6ecc60..68`), not on the water, verify in phases 1/3/4/5. **The row
window** (args 5..7 = 1, `0x31`, `0x32`) when `wipe_zone` (before the
call) is 9 or 1 and the phase is 0 or 2: the solver's interval
`[t_lo, t_hi]` is then the row parameters of marker records `0x31` and
`0x32` (`0x95226c + 32 i`, `0x5c0d9b..0x5c0dbb`) instead of the first and
last row knot. Recorded `[1, 5.5]` (Sebastian, Trestles, the Wave House).
Measured, single steps with the ported solve on every `wave2` recording:
606 windowed queries; 601 give record N+1's record point with the whole
interval (to 2.1e-4), 3 do not (query_trestles_1 records 4048 and 6380,
query_wavehouse_1 record 3999: the unwindowed solve stops at t 5.51..5.54,
past the window, where the recorded t is 3.59..3.94, inside it); with the
window (ported, `surface::solve_in`) all three match. Off the
grid box the query writes no record and returns `(x, 0, z)`
(`surface::solve`'s gate); record N+1's copy of the record is then stale.

**Water entry and bounce** (`0x4d8661..0x4d8946`). `hgt = bone.y - solved.y`
(2 in zones 1 and 8, and 7 for code `0xd`; the warm byte is cleared
there), `dd = bone.y - marker[0x30].y`. The test needs `pelvis_in_air`
set and `tv.y < 0`, then (`hgt < 0`, `n.y > 0`, `n · tv < 0`, zone not 1)
or `dd < 0`. When it holds:
- **bounce** if `dd > 0`, zone 7 and `|tv|² > 0.5`: `tv -= 1.5 (n · tv) n`,
  `tp :=` the solved point (all three components); `pelvis_in_air` stays
  set; the sound `FUN_005b41b0`;
- else **entry**: `wipe_clip_2 == -1`: floor := `tp.y`, play `wipe_clip_4`,
  phase 4; else play `wipe_clip_2`, phase 3; the splash `FUN_005b4220`;
  `pelvis_in_air` := 0; `FUN_004d7ca0` (sounds; for codes `0xd..0x12` it
  steps the rider generator `*(0x6ed9b8)` once, `x * 0x41c64e6d +
  0x3039`, to pick a sound; ported on the word a session holds,
  `tube::hold_generator`); and the solved y := marker `0x30`'s y when
  `hgt > 0`.

Measured: the bounce is recorded once (query_wavehouse_2 record 751, code
`0xc`, zone 7, `tv.y` -3.16 -> +9.36); the flight's bounce (section 3.2)
never. With the bone unknown (a blend whose fading clip a single step does
not have) record N+1 decides the branch (ORACLE-FED `pelvis_bone`: the
entry clears `pelvis_in_air`, the bounce keeps it and changes `tv`) and,
with a controller, which side of the water the bone was on (record N+1's
`tp.y` less this step's lift is marker `0x30`'s y or the solved y). The
rider node does not stand in for the bone: on the 4 entries of clip `0x158`
in plan8_camera_seb the node is above the water and the diving pelvis below
it, and the node's side put the point on marker `0x30`, 0.48..0.73 low.

**Without `wave2`** (the query read from record N+1, `pelvis_query`): off
the grid box the solved point is the gate's `(x, 0, z)`, computed, not
record N+1's stale record copy. coverage_sebastian_2's trials put the
pelvis point there: 2971 of its 6000 `0x54` pairs were off by more than 1
(p95 332) because the step read the stale record; now 6 are off by more
than 0.02: 5 entries at 0.050, where marker `0x30` rebuilt from the setup
(no `wave2`) sits 0.05 below the game's, and record 19635 at 2.72, a
point 0.1 inside the grid's `z` edge whose recorded `z` jumps 2.7 in one
step (not explained).

**J skips** (phases 4 and 5): a J press (edge of `0xcd`) calls
`FUN_004b04f0` early.

**The pelvis bone** (`0x4d8211`, the crash's starting point and the water
entry's height). `FUN_0056f750` finds `BIP01 PELVIS` in the rider's
skeleton; its world matrix is at `[bone+0x4c]+0x30`. The skeleton's root
is the identity, so:

```
bone = node_t + p.x r0 + p.y r1 + p.z r2
p    = lerp(p_fading, p_current, elapsed / blend)   (p_current alone when not blending)
```

with `node_t`, `r0..r2` the rider node's translation and rows at the start
of the frame, and `p_*` the `BIP01 PELVIS` position stream of the ANMX
clip sampled at the controller's time (the fading clip's time while a
blend runs). Measured: the crash's point is exact (0.000) when the
controller is not blending; the water-entry test made from the computed
bone agrees with the recording on 877 of 879 single steps. The engine
falls back to record N+1's `pelvis_point` (ORACLE-FED, labelled), or with
no oracle to the rider node, when the pose is unknown: a blend whose fading
clip is not known, or a clip whose ANMX root node is not the identity
(`0x14b`, `0x14e`, `0x15a`, `0x161`, `0x162`; the root's pose is not
modelled).

**The settle** `FUN_004d5bc0(up, h, which)` (`0x4d8a28`, `which` = 2, the
rider node; `up` = phase 4 or 5, or byte `P+0x462`):
1. clock `P+0x1960 += h`, clamped to `P+0x1964`;
2. `t` = world up when `up`, else `normalize(P+0xd60)`;
3. `f` = row 2; `f' = normalize(f - t (f·t))`; target rows `[t × f', t, f']`;
4. the rows := `slerp(quat(R), quat(target), clock / time)`;
5. when not `up` and `t · P+0x1838 < 0.991445`, clock := `h`.

Measured on the rider node's rows: p50 4.8e-7, max 2.8e-3. The flight's
call (`0x4b5d27`, `which` = 1, the body) did not match with the slerp used
here (p50 1.8e-3, the recorded rows stay constant). **Erratum:** with the
binary's slerp (`FUN_0049ef10`) it matches, 823/823 within 1e-6 (CARRIED.md
section 1); the engine's ORACLE-FED `flight_orientation` is no longer needed
for it.

At the end, `FUN_004b4d60` sets **the rider node's translation** to `tp`.
Measured: the node translation equals `pelvis_point` exactly while wiped,
except while a clip whose root node translates plays.

**The root motion.** The recorded rider node carries, on top of what the
player update set, `R (root(t1) - root(t0))`: the channel-0 clip's root
node position at the pose time after the world update's advance (`t1`)
less that before it (`t0`, 0 for a clip set this frame), turned by the
node's rows `R`; the blend does not scale it. The next frame's player
update overwrites the node again, so it lasts one record. Measured: clip
`0x15a` (water entry of codes `0xd`/`0xe`): `-0.31 r1` on the first two
phase-3 records of each of the 4 entries in plan8_camera_seb (to 1e-4;
`root(1/60) = -0.31`, `root(2/60) = -0.62` after), and on every `0x15a`
entry of the other recordings (0.310 off without it); clip `0x161` (phase
1) and `0x162` (phase 2) of code `0xb` in takeoff_sebastian_1, 0.0155 a
frame. Where the world update applies it is not read (*inference*: the
controller's advance `0x40bd20`). Without a `timers` region the second
frame's controller is not known and the 0.31 stays on it.

Chained (play, no record N+1) from the code-`0xb` crash of
takeoff_sebastian_1: the capture comes on the recorded frame and the
respawn within 5; the phase-1 node follows the session's own board, which
drifts from the recorded body (0.38 after 34 frames, from 7e-4 on the
first chained step; single steps are exact): the wiped ride's general
path, not the wipe arms (not chased here).

Measured, against record N+1, single steps over every pair of each phase in
query_sebastian_1:
- `tv` to 9e-7;
- phases 0/2 `tp` exact;
- phase-3 `tp.x`/`tp.z` to 4e-6, before the solve.

**Body, node and orientation, summarised:**

| | flight (sm 8) | wiped ride (sm ≠ 8) |
|---|---|---|
| body position | RK4 (float32), landing snap | general path placement |
| body momentum | `-15 h m` on `y` | general path |
| body orientation | `FUN_004d5bc0` settle, ~18 frames, then constant | general path rebuild |
| node2 (board) | rows := body rows, translation := pos | node mirror |
| rider node | translation := pelvis point | translation := pelvis point |
| lean | `lean (1 - lean_rate h)` | general path, towards the frozen target |

### 3.6 The clip calls: `FUN_004ccc70(id, blend, looped, a4, reverse)`

Every clip the limits play goes through `FUN_004ccc70`, which rebuilds the
channel-0 controller (section 4.4):
- flags `0x1211`, `+ 4` when looped (loop count `-1` at `+0x64`), `+ 0x800`
  when `blend > 0.01`, `+ 2` when reversed;
- byte `+0x214` := 1 when not reversed; byte `+0x215` := "no blend";
- time := 0; end := the clip's ANMX length; blend duration := `blend`,
  elapsed := 0;
- `+0x6c` := the ANMX header's `+0xc` (`FUN_0040b280`, `0x40b4e8`). It
  differs per clip (0.6192, 0.62, 0.0929, 0 among the recorded ones), and
  matches every recorded controller of the takeoff files.

A looped clip never finishes. The arguments, read from each call site:

| call site | clip | blend | looped |
|---|---|---|---|
| `0x53` arm, `0x4d45a5` | clip 6 | 0.3 | yes |
| `0x24` entry, `0x4d03e0` | `0x166` | 0.3 | no |
| `0x24` exit, `0x4d04bb` | the stand clip (`FUN_004db360`) | 0.3 | yes |
| `0x47` arm, `0x4d0e86` | `0xfb` | 0.3 | yes |
| `0x55` arm, `0x4d4105` | `0xe` | 0.3 | yes |
| wipe entry, `0x4d6b79` | `wipe_clip_0` (`wipe_clip_4` in phase 4) | 0.3 | no |
| `wipe_clip_0` ended, `0x4d6ca3` | `wipe_clip_1` (phase 2) | 0.3 | **yes** |
| `wipe_clip_2` ended | `wipe_clip_3`, else `wipe_clip_4`; floor := `tp.y` | 0.3 | no |
| `wipe_clip_3` ended | `wipe_clip_4`; floor := `tp.y` | 0.3 | no |
| `wipe_clip_4` ended | `wipe_clip_5` | 0.3 | no |
| `wipe_clip_5` ended | `0x143`/`0x146` | 0.3 | yes |
| pelvis water entry, `0x4d8894` | `wipe_clip_2` (phase 3), or `wipe_clip_4` (phase 4) | 0.3 | no |

`wipe_clip_1` is looped, so phase 2 ends only at the water entry. The
recorded controllers agree: wipe clips `0x1a11` (blend, not looped),
`0x12d` and `0x162` `0x1a15` (looped).

**The respawn seed.** A run seeded on the respawn record has no previous
controller to keep: it is built as TAKEOFF.md section 3.6 says (the get-up
clip from `P+0x18d4`, `0x144` if 0; no blend; time `h`).

## 4. The respawn

### 4.1 `FUN_004b0110`: where it puts the rider

Verified by `checks/check_respawn.py` on all 69 respawns: 16 in
query_sebastian_1, 9 in query_wavehouse_1, and 44 in the two takeoff files.
The largest error in `x`/`z` is 9.5e-7.

1. `zone` (`M+0xa48`) := 4.
2. Position:
   1. `FUN_005157f0` returns marker `0x33`, or `0x34` in some two-player
      cases, plus
      `(-3.5 · (flag ? wd.f10 : -wd.f10), 0, 3.5 · wd.f14)`.
      - `wd` is the WAVEDATA record. `+0x10` and `+0x14` are the wave's
        `x` and `z` velocities.
      - `flag` is the break side (*inference*: `breaks_right`, 1 on both
        beaches).
   2. `x += flag ? -5 : +5`. Player 2 in split screen gets ±20 more
      (`FUN_004db4b0`).
   3. The placement clamp keeps the point 5 inside the grid box.
3. `momentum := 0`.
4. `R := Ry(sign · 3.14159)` applied to the matrix at `0x6e6668`: the angle
   is 3.14159 (`[0x633638]`), not π. The turn is skipped when the base state
   is 7 (`0x4b01e4`).
5. `FUN_004cbf10`:
   - base := 0;
   - if the state is not 4 or 5: mode := 4, `mode_copy` := 0, and
     state := (wiped ? 4 : 5). This is 4 here.
6. The node is set from the body, with no offset.
7. Resets:
   - `backward_timer`, `wipe_timer`, `respawn_clock` := 0;
   - `lean_integral` := 1;
   - `zone_exit_pending` := 0;
   - `M+0x104`, airborne `M+0xe8`, `airborne_prev` `M+0xe9`, the query ok
     bytes `M+0x98c/d/e`, `M+0x108` and `M+0xf6` := 0;
   - `fallback_counter` := -1;
   - `M+0x9ac`, steer_mode, `M+0x9b4` and `lean_rate` := 0;
   - wiped := 0.

Then:
- `FUN_004cbf80(P)` resets the player:
  - `P+0x184..0x1c8`, `0x15e8`;
  - `0x182c` and `0x1838` := up;
  - `0x1910..0x1912` := 1;
  - clip `0x144`;
  - `wipe_phase` := 0;
  - `P+0x1d8` := 0.001;
  - `sm_clock` and `P+0x208` := 0.
- Measured: the respawn record's body velocity (`B+0x14`) and step length
  (`B+0x80`) are 0 on all 146 respawns of the query and takeoff files,
  though `FUN_004b0110` writes neither. *Inference*: the wave restart
  `FUN_005bdfd0(1)` resets the body; the write is not located. So record
  N+1's `h` is 0 on a respawn pair, and the frame ran with the step length
  of the frames around it.
- The board update goes on to the steer_mode dispatch, now with steer_mode
  0 and mode 4. *Inference:* that explains the nonzero momentum in the
  respawn record (Sebastian `(2.064, 0, 0.064)`). One general-path step from
  zero momentum in mode 4 gives a vector parallel in `x` but 10 times
  smaller. That is not resolved here; it belongs to the paddle (TAKEOFF.md).

**Example**, query_sebastian_1, respawn record frame 33357 (k = 954):
- Inputs:
  - marker `0x33` = (31.347946, 0.2910696, 5.5386863);
  - `wd.f10` = 5.5, `wd.f14` = -5.0, flag 1;
  - grid box `z` from -13.5499573 (+5 gives -8.5499573).
- Computed:
  - `x = 31.347946 - 3.5 · 5.5 - 5 = 7.097946`;
  - `z = 5.5386863 + 3.5 · (-5) = -11.961314`, clamped to -8.549957.
- Recorded: (7.097946, 0.00416, -8.549957). The `y` is the solved surface.
- The recorded `R` is ≈ `Ry(π)` (rows `(-1,0,0)`, `(0,0.99997,-0.0083)`,
  `(0,-0.0083,-0.99997)`).

**Example**, Wave House (takeoff_wavehouse_1, every respawn, e.g. k = 4753,
frame 15768):
- Inputs:
  - marker `0x33` = (66.421593, -0.455642, 8.707668);
  - `wd.f10` = 10, `wd.f14` = -7, flag 1;
  - grid box `x` -31.6136..114.3538, `z` -24.0388..27.1573.
- Computed:
  - `x = 66.421593 - 3.5 · 10 - 5 = 26.421593`, inside the box;
  - `z = 8.707668 + 3.5 · (-7) = -15.792332`, inside the box.
- Recorded: (26.421593, ·, -15.792332), exact. The same in
  query_wavehouse_1.

### 4.2 Which wave it starts: `FUN_005bdfd0(1)`

The wave restarts if either holds:
- `0x71c084` is set;
- `0x71c080 (limit) - 0x71c07c (clock) ≥ 0`.

Then:
- `rw_wave` (`0x952a2c`) := (`rw_wave` + 1) mod `0x952a28` (the wave count);
- rebuild, `FUN_005bdd10`;
- `FUN_005b5be0`.

Measured: in the respawn record, the wave index goes 2 -> 0 (the count is
3) and `rw_clock` resets to 0.

### 4.3 The second clock

The crash's `0x71c07c += 10` is a session time penalty: ten seconds per
crash. It is not gated by the `0x20` test: it comes after that test
(`0x4b061c`) and after the launch (`0x4b0628`), at `0x4b06f5`.

*Inference:* once the penalty pushes `0x71c07c` past `0x71c080`, the wave
stops restarting. This is the session's time limit. It is not exercised in
the recordings.

### 4.4 What times the delay: the animation controller

The wipe-out lasts until `wipe_clip_5` ends. Every clip test is
`FUN_004cd070`, which reads **the animation controller of channel 0 of the
rider node**:

```
controller = *( *(P+0x08) + 0xdc + 4·channel ),  channel 0   (FUN_00422af0)
```

It is active when bit 4 of byte `+4` is set. Its fields:

| offset | meaning |
|---|---|
| `+0x48` | time |
| `+0x50` | end |
| `+0x58` | blend duration (0.3, from `FUN_004ccc70`) |
| `+0x5c` | blend elapsed |
| `+0x60` | flags: bit 2 = loop count at `+0x64`, bit 1 = reverse, bit `0x800` = blend check |

**Finished** means `time ≥ end` and `blend elapsed ≥ blend duration`.

The clip table is `*(0x669f24) + clip · 8`. Manifest 0 of the `.RPL` files
gives the clip ids' names.

So the delay between the crash and the respawn lives in this heap object.
Path: `*(P+0x08)` -> `+0xdc` -> `+0x48`/`+0x50`/`+0x58`/`+0x5c`.
It is not in the player object. TAKEOFF.md's `timers` region records it
(commit `fbce45e`).

Measured on the takeoff files: the "finished" test on record N's track,
with the current clip (`P+0x210`) equal to `wipe_clip_5`, gives the
`0x54 -> 4` frame on 44 of 44 respawns. The track ends of section 3.4 come
from the same region.

## 5. Reads outside the snapshot (ORACLE-FED)

These are in addition to RIDER_STEP.md section 4.

| read | where | used by | status |
|---|---|---|---|
| crash table | `0x66fa38 + code·0x4c` | crash, launch, clips | shipped constant (section 3.1) |
| animation controller ch. 0 | `*(*(P+8)+0xdc)` `+0x48..0x64` | every clip-finished test: `0x53`, `0x24`, `0x54` phases, respawn | `timers` region (takeoff files); the query files lack it |
| clip table | `*(0x669f24) + clip·8` | clip length | shipped ANMX through the `.RPL` manifest |
| `BIP01 PELVIS` bone world position | the rider node's skeleton | `pelvis_point` at the crash, the water entry | computed from the ANMX pelvis stream (section 3.5); oracle (record N+1's `pelvis_point`) when the pose is unknown |
| board node world matrix | `node2 + 0x4c` | launch, `0x47` facing tests | as RIDER_STEP.md (equals node2 local in these files) |
| break-segment table | `0x90cd2c + 0x80 c`, stride `0x18`, count `0x90cd5c + 0x80 c`, selector `0x90ce5c` | `FUN_004d9ad0`: the `0x47` `vz` ratio | `.bss`, built at run time by the wave's breaking code (section 2.3); not in the snapshot. **Task 2 should record `0x90cd2c..0x90ce60`** |
| `FUN_005c2470(0xc)`, `(0x16)` | | `FUN_004d9ad0`'s span `S` | not read |
| flight query record | `P+0x6a4`, `0x6a8`, `0x6c0`, `0x7c0` | the flight's solved point | in the snapshot |
| WAVEDATA `+0x10`, `+0x14`, `+0x1d0`, `+0x1dc` | `wavedata` region | respawn position, `0x47` `vz` | in the snapshot |
| marker `0x11`, `0x28`, `0x30`, `0x33`/`0x34` | `wave` markers | `0x47`, flight landing, pelvis, respawn | in the snapshot |
| respawn base matrix | `0x6e6668` | respawn `R` | constant (*inference*; `R` measured `≈ Ry(π)`) |
| level table `+0x84`, `+0x88` | `0x6e9994` | `0x4e` vs `0x4c`, tube normal thresholds | per level |
| session clock / limit / flag | `0x71c07c`, `0x71c080`, `0x71c084` | wave restart, crash penalty | not in the snapshot |
| wave index / count | `0x952a2c`, `0x952a28` | wave restart | `rw_wave` in the snapshot; count not |
| `FUN_004d7430` | | pelvis `y` offset in phases 3/4/5, the phase-1 node's lift | read (WIPEBODY.md 3.2); without a `timers` region record N+1's pelvis height over this step's solved height (ORACLE-FED `anim_offset`) |
| `FUN_004d5bc0` | | orientation settle | ported for the rider node (section 3.5); the flight's body settle is the oracle |
| two-player offsets | `FUN_004db4b0`, marker `0x34` | respawn | single player only here |

## 6. Verification and worked examples

All the checks below are the scripts in `tools/compare/checks/` (see the
table at the top). `limits_model.py` is the model they share.

**What is fed and what is predicted.** The same rule as RIDER_STEP.md
section 6. Each step N -> N+1 uses:
- record N+1's stick, `h` and wave globals (markers, grid box, WAVEDATA);
- record N+1's oracle-fed query outputs:
  - solved point `P+0xcfc`, `n` `P+0xd60`, `w` `P+0xd54`, zone `P+0xdb4`,
    surface point `P+0xdf4`, `s2` `P+0xd08`;
  - `tube_refused` `P+0x470`;
  - `break_45` and `break_active` (`P+0x474`, `P+0x478`);
  - during the flight, the flight query's record instead of `P+0xcfc`
    (section 3.2);
- record N's normal and node2 rows, for the prologue's upside-down test;
- record N's animation controller (the `timers` region, where the file has
  it) and the current clip id (`P+0x210`, low 16 bits), for the clip-timed
  exits (`0x54 -> 4`, `0x24 -> 0x4a`; `FUN_004cd070` on record N's track).
  The query files have no `timers` region; there these exits are taken
  from the recorded state and counted as `exit:oracle`;
- the beach constants from BEACHDATA.DAT in SYSTEM.ST2:

  | beach | `D` | `K` | pump | `g` | `S` | snap | breaks right |
  |---|---|---|---|---|---|---|---|
  | `SEBASTIAN` | .25 | 7.2 | .5 | 61 | .65 | .6 | 1 |
  | `INDOOR` (Wave House) | .4 | 7 | .4 | 54 | .72 | .6 | 1 |

`limits_model.py` ports:
- the prologue's upside-down crash (`FUN_004b1830`'s codes) and the
  `0x1a04` test;
- the `0x53`/`0x24`/`0x47` handlers and the turn;
- the general path with section 3.3's wiped differences, and the crash
  test with its codes;
- the crash, the launch, the flight with its landing;
- the clip-timed exits from the `timers` region;
- the respawn.

### End-to-end chains

`python check_chains.py --feed-flight-R`. Each chain starts at one record:
the entry of a `0x53` run that ends in a crash, or else the record before a
crash; in the takeoff files, whose `0x54` runs are cut, also the first
record of each cut run. From there it carries everything from its own
prediction:
- state, mode, steer_mode, airborne, `airborne_prev`, wiped;
- position, momentum, `R`, lean, `lean_integral`;
- node2's rows and translation;
- `backward_timer`, `wipe_timer`, `wipe_limit`, the turn's fields, the
  crash code and the crash-table clips.

It runs crash -> flight -> landing -> wiped ride -> respawn, scores every
frame including the transition frames, and stops after the respawn frame,
at a frame gap, or before a zone-7 frame. The respawn frame's momentum and
`R` are not scored (the momentum is one paddle step, TAKEOFF.md and
Task 2).

`--feed-flight-R`: in the launch frame and during the flight, `R` is
scored and then replaced by record N+1's, standing in for the unported
settle `FUN_004d5bc0` (section 3.2 item 8). Nothing else is fed.

| file | chains | frames | discrete mismatches | pos max | mom max | `R` max (not flight) |
|---|---|---|---|---|---|---|
| query_sebastian_1 | 15 | 3845 | 0 | 1.3e-4 | 1.5e-4 | 1.3e-3 |
| query_wavehouse_1 | 8 | 1663 | 0 | 1.0e-2 (\*) | 6.3e-2 (\*) | 3.1e-2 (\*) |
| takeoff_sebastian_1 | 21 | 656 | 0 | 3.7e-6 | 1.8e-5 | 4.4e-6 |
| takeoff_wavehouse_1 | 24 | 688 | 0 | 5.2e-6 | 2.7e-5 | 1.0e-5 |
| all | 68 | 6852 | 0 | | | |

- "Discrete" is state, mode, steer_mode, airborne, wiped and
  `airborne_prev`, on every frame.
- The events: 19 crash-test crashes with a launch (codes 8, 9, `0xc`),
  6 prologue crashes (`0xd`, `0xf`), 1 crash-test crash without a launch
  (`0xe`), 16 landings, 62 respawns. Every chain that reaches a respawn
  respawns on the recorded frame: 42 exits from the `timers` region (the
  takeoff files, all on time), 22 from the recorded state (the query
  files). `wipe_timer` is exact throughout.
- (\*) The chain through query_wavehouse_1 k = 2164, the crash test's code
  `0xe` without a launch (section 3.1); it carries that frame's error to
  its respawn. The file's other 6 chains stay within 5.7e-6 (pos), 1.0e-4
  (mom) and 1.4e-4 (`R`).
- Without `--feed-flight-R` the orientation after the landing inherits the
  settle's error: `R` during the flight is off by up to 0.60, and the
  wiped ride after it by up to 0.42 in momentum (query_sebastian_1
  k = 1590). The position stays within 1.1e-2. **The settle was the one
  piece the chains needed that was not ported** (erratum: it matches, 823/823,
  with the binary's slerp `FUN_0049ef10`, CARRIED.md section 1).
- The flight's `R` against the recording, with the feed, is one settle step
  each: max 8.0e-2 (query_sebastian_1 k = 13232, two frames after a
  launch).

### Segments (the section 6 table of the first version)

`python check_chains.py FILE --segments STATES [--sm LIST] --cap N`: chains
that start at any record in the set, carry as above, and stop when the
recorded state leaves the set or after the cap. The frame that leaves is
scored for its state only.

| run | chains | frames | discrete mismatches | pos max | mom max | R max | lean max |
|---|---|---|---|---|---|---|---|
| `0x53`, Sebastian, cap 30 | 19 | 391 | 0 | 2.0e-6 | 1.9e-5 | 2.7e-6 | 2.7e-8 |
| `0x53`, Wave House, cap 30 | 2 | 40 | 0 | 1.3e-6 | 3.0e-5 | 2.6e-6 | 8.6e-10 |
| `0x53`+`0x24`, Sebastian, cap 60 | 12 | 451 | 0 | 2.0e-6 | 2.5e-5 | 3.5e-6 | 2.7e-8 |
| `0x53`+`0x24`, Wave House, cap 60 | 2 | 70 | 0 | 4.3e-6 | 3.0e-5 | 7.8e-6 | 8.6e-10 |
| `0x54` sm 0 (wiped ride), Sebastian, cap 300 | 25 | 2687 | 0 | 2.9e-6 | 5.5e-5 | 5.5e-6 | 4.0e-8 |
| `0x54` sm 0, Wave House, cap 300 | 4 | 796 | 0 | 4.4e-6 | 3.8e-5 | 5.3e-6 | 1.7e-10 |
| `0x54` sm 8 (flight), Sebastian | 13 | 590 | 0 | 4.2e-7 | 8.7e-7 | **0.60** (‡) | 6.9e-8 |
| `0x54` sm 8, Wave House | 3 | 175 | 0 | 8.3e-7 | 8.2e-7 | **0.053** (‡) | 2.8e-8 |

- The exits `0x24 -> 0x4a` and `0x54 -> 4` in these (query) files are
  `exit:oracle`: the query files have no `timers` region.
- (‡) The flight orientation settle `FUN_004d5bc0` is not ported here (erratum: it matches, 823/823, with `FUN_0049ef10`; CARRIED.md section 1).

`0x53`'s own exits, in the order of RIDER_STEP.md's crash test, are all
predicted:
- the code-9 crash at 1.3 s (8 of 8);
- the code-8 crash (1 of 1);
- the decay to `0x4a` (1 of 1).

The error does not grow along the chains. It stays at float32 level after
66 frames of flight and 300 frames of wiped riding.

### Single-frame checks

- **The crash frame**, `python check_launch.py`: 19 of 19 launches to
  4.0e-7; the 6 prologue crashes without a launch exact in code and the
  discrete fields, position and momentum to 3.4e-6; the board crash `0xe`
  at query_wavehouse_1 k = 2164 misses by 6.3e-2 (section 3.1).
- **The respawn**, `python check_respawn.py`: 69 of 69 respawns (25 in the
  query files, 44 in the takeoff files) to 9.5e-7; record N's wave gives
  the same as N+1's. The exit frame agrees with the `timers` region on 44
  of 44 (section 4.4).
- **The duck dive**, `python check_duck.py`: section 2.3.
- **The pelvis phases**: single step, section 3.5 (not a script).

**Not covered:**
- the tube states `0x4e`, `0x4c`, `0x4f` (out of scope; section 2.6);
- `0x55` and `0x4f`: not in the recordings;
- the paddle's crash `0xb` (mode 4) and the air mode 6: TAKEOFF.md.

### Worked examples

`m = 1` and `h = 0.016666668` throughout. Vectors are row vectors and `R`
is given row by row, as in RIDER_STEP.md. "model" is the scratch model fed
as above. The error is the largest of position, momentum, `R` and lean.

**Example 1: `0x53 -> 0x53`, query_sebastian_1 frames 35792 -> 35793 ->
35794** (k = 3389, 3390).

Inputs at N (frame 35792):
- state `0x53`, base `0x32`, mode 2, zone 9;
- steer_mode 5, `steer_amount` 1, `turn_rate` 180, `turned` 0.6283186
  (frozen: no turn in `0x53`);
- `lean_max_deg` 52, `turn_scale` 6, maneuver 1, `lean_rate` 4.5;
- `lean_integral` 7.5420747, `backward_timer` 0.65000004,
  `fallback_counter` -1, `airborne_prev` 0.

Body and node at N:
- `pos = (35.7595634, -0.5811623, 1.4912572)`;
- `momentum = (1.9607813, 0.3778619, -12.3772364)`;
- `R0 = (0.8353658, -0.0083878, 0.5496305)`;
- `R1 = (0.0023996, 0.9999297, 0.0116127)`;
- `R2 = (-0.5496892, -0.008382, 0.8353271)`;
- `lean = -0.6373039`;
- node `u = (-0.4951398, 0.8086374, -0.3177139)`,
  translation `(35.6498642, -0.4828458, 1.6594838)`.

N+1 inputs: stick (-1, -1), `h` as above, zone 9.

N+1 oracle:
- solved `(35.6823044, -0.5726318, 1.4521824)`;
- `n = (0, 0.9992932, 0.0375915)`;
- `w = (5.5000005, -0.1507055, 4.003305)`;
- surface point `(35.6823044, 2.6581717, 6.9117432)`;
- `s2 = (35.5173988, -0.5806964, 1.7026278)`.

Markers and box (Sebastian):
- `0x2f` = (52.2234344, -0.5461365, 3.533334);
- `0x28` = (41.02705, -0.2021542, 2.4150405);
- box x -38.0003815..77.3817902, z -13.5499573..19.7119465.

Result, frame 35793:

| | model | recorded |
|---|---|---|
| state | `0x53` | `0x53` |
| `backward_timer` | 0.6666667 (= f32(0.65000004 + h); `w·c > 0`, backwards) | 0.6666667 |
| pos | (35.7922422, -0.5709554, 1.285117) | (35.792244, -0.5709555, 1.285117) |
| momentum | (1.8417999, 0.4671858, -12.4191789) | (1.8417999, 0.4671858, -12.419178) |
| lean | -0.65757394 | -0.6575739 |
| `lean_integral` | 7.5798907 | 7.5798907 |
| `R2` | (-0.5497428, -0.0194839, 0.8351067) | (-0.5497453, -0.0194838, 0.8351051) |

The error is 2.4e-6.

The next step is carried from the step above, not reloaded. The N+1 oracle
for frame 35794:
- solved `(35.7129936, -0.5642433, 1.2452728)`;
- `n = (0, 0.9990761, 0.0429769)`;
- `w = (5.5000005, -0.1764742, 4.100801)`.

Result, frame 35794:

| | model | recorded |
|---|---|---|
| pos | (35.8229427, -0.5603465, 1.0782517) | (35.8229408, -0.5603465, 1.0782517) |
| momentum | (1.720206, 0.5358287, -12.456302) | (1.7202059, 0.5358286, -12.4563026) |
| lean | -0.6763238 | -0.6763238 |
| `backward_timer` | 0.68333334 | 0.68333334 |

The error is 2.6e-6.

**Example 2: `0x24 -> 0x24`, frames 33880 -> 33881 -> 33882** (k = 1477,
1478).

Inputs at N (frame 33880):
- state `0x24`, zone 9, maneuver `0x14`;
- `lean_max_deg` 20, `turn_scale` 5 (the set `0x14`);
- stick (0, 0), so `steer_cached` 0 and the turn gives steer_mode 0 with
  amount 0;
- `lean_integral` 6.7479444, lean -0.0220247.

Body and node at N:
- `pos = (36.9028969, -0.4109626, 3.421591)`;
- `momentum = (4.609107, 0.4598914, 1.7054983)`;
- `R0 = (0.9662103, 0.0338467, 0.2555229)`;
- `R1 = (0.0391989, 0.9605149, -0.2754533)`;
- `R2 = (-0.2547568, 0.276162, 0.9267327)`;
- `u = (0.0179106, 0.9595366, -0.2810138)`.

N+1 oracle:
- solved `(36.9287605, -0.3496237, 3.6357892)`;
- `n = (0, 0.9645228, -0.2639994)`;
- `w = (5.5000005, 1.169101, 4.2713146)`;
- surface point `(36.9287605, 2.1003995, 7.2559872)`;
- `s2 = (36.8523369, -0.2650089, 3.913245)`.

Result, frame 33881:

| | model | recorded |
|---|---|---|
| state | `0x24` | `0x24` |
| pos | (36.9797119, -0.4048561, 3.4504426) | (36.9797134, -0.4048561, 3.4504426) |
| momentum | (4.536461, 0.4170697, 1.5237655) | (4.5364618, 0.4170697, 1.5237657) |
| lean | -0.02037287 | -0.02037287 (= lean (1 - 4.5 h)) |

The error is 2.9e-6.

Frame 33882, carried, with N+1 oracle solved
`(37.0043678, -0.3434328, 3.6613791)`, `n = (0, 0.9636593, -0.2671345)` and
`w = (5.5000005, 1.2094076, 4.3628097)`:

| | model | recorded |
|---|---|---|
| pos | (37.0553217, -0.3993753, 3.4762463) | (37.0553207, -0.3993753, 3.4762464) |
| momentum | (4.4752481, 0.372561, 1.3439745) | (4.4752483, 0.3725611, 1.3439746) |

The error is 1.8e-6.

**Example 3: the launch, `0x53 -> 0x54`, query_sebastian_1 k = 723,
code 9.**

Inputs:
- Row 9: flags2 `0x3`, `V0 = (0, 6, 0)`, `k2 = 5`.
- So `V = (0, 6, 0) + 5 · (node z-axis)`, and `momentum := V`.
- `y ≥ 0` keeps `V.y`.
- Then `n · momentum` is tested against 0.3.

Result: (1.929205, 5.879961, 4.611264), recorded the same to 6e-8.
steer_mode 8, airborne 1.

The other 18 launches agree to 4.0e-7 (`check_launch.py`). Some use row 8 (flags2 `0x3`,
`V0 = (0, 8, -4)`, `k2 = 4`), at k = 1518 from `0x4a` and k = 5544.

**Example 4: the flight, `0x54` sm 8, frames 33933 -> 33934 -> 33935**
(k = 1530, 1531), zone 16, code 8.

Inputs at N:
- `pos = (39.8127899, 0.7615899, 2.3593466)`;
- `momentum = (-1.0148519, 5.4406471, -0.1355817)`;
- lean -0.000382191, `lean_rate` 4.5;
- `wipe_timer` 0.18333334, `wipe_limit` 50, airborne 1.

Step 1:
- `pos += h momentum` (float32) gives (39.7958755, 0.8522673, 2.3570869).
- `momentum.y -= 15 h` gives 5.1906471.
- `momentum.y > 0`, so there is no landing.
- `lean := -0.000382191 · (1 - 0.075) = -0.00035352662`.

| | model | recorded |
|---|---|---|
| pos | (39.7958755, 0.8522673, 2.3570869) | (39.7958755, 0.8522673, 2.3570869) |
| momentum | (-1.0148519, 5.1906471, -0.1355817) | the same |
| lean | -0.00035352663 | -0.00035352662 |

The error is 3e-8.

Step 2, carried:

| | model | recorded |
|---|---|---|
| pos | (39.7789612, 0.9387781, 2.3548272) | the same |
| momentum.y | 4.9406471 | the same |
| lean | -0.00032701212 | -0.00032701212 |

The error is 3e-8.

`R` is constant in these two frames: the settle has ended.

**Example 5: the wiped ride, `0x54` sm 0, frames 33182 -> 33183 -> 33184**
(k = 779, 780), zone 14.

Inputs at N:
- wiped 1, mode 3, steer_mode 0, `steer_amount` 1 (frozen);
- `lean_max_deg` 52, `turn_rate` -5 (frozen);
- `lean_integral` 10.486571, lean 0.0119086;
- `backward_timer` 1.3166661 (frozen: the crash test is skipped);
- stick (1, 0), which is ignored: there is no mode-2 handler.

Body and node at N:
- `pos = (25.4514179, -0.3584541, -0.9525727)`;
- `momentum = (3.2388687, -0.2771263, 7.3356733)`;
- `R0 = (0.9223872, 0.0072923, -0.3861977)`;
- `R1 = (0.0057132, 0.9994549, 0.0325172)`;
- `R2 = (0.3862242, -0.0321999, 0.9218428)`;
- `u = (0.0166968, 0.9994709, 0.0279159)`.

N+1 oracle:
- solved `(25.5826454, -0.369391, -0.6459379)`;
- `n = (0, 0.9992542, 0.0386161)`;
- `w = (5.5000005, -0.1837141, 4.7539048)`;
- surface point `(25.5826454, 3.1735067, 6.8418946)`;
- `s2 = (25.6985111, -0.3793674, -0.3693981)`.

Result, frame 33183:

| | model | recorded |
|---|---|---|
| pos | (25.5054006, -0.3629511, -0.8303065) | (25.5053997, -0.362951, -0.8303065) |
| momentum | (3.2844856, -0.2836853, 7.3408248) | (3.2844853, -0.2836853, 7.3408246) |
| lean | 0.01101541 (target 0, steer_mode 0) | 0.01101541 |
| `lean_integral` | 10.524387 (`+ 52° · 1 · h / 0.4`) | 10.524386 |

The error is 1.5e-6.

Frame 33184, carried:

| | model | recorded |
|---|---|---|
| pos | (25.5601415, -0.3676369, -0.707958) | (25.5601406, -0.3676369, -0.707958) |
| momentum | (3.3272657, -0.2908607, 7.3474552) | (3.3272655, -0.2908607, 7.3474545) |

The error is 1.4e-6.

**Example 6: the duck dive, `0x47 -> 0x47`, frames 32891 -> 32892 ->
32893** (k = 488, 489), zone 6.

Inputs at N:
- `momentum = (-2.6713524, 0.0842627, 0.8349867)`;
- the node's z-axis is `(-0.9281996, -0.0229072, -0.3713768)`, so `x <
  -0.25`;
- node `x` 12.84 < marker `0x11` `x` 37.37, so the rider is behind;
- stick (0, 1).

Placement and `vz`:
- N+1 placement `local = (12.9839115, -0.4237522, 3.7378607)`.
- Box `x` -38.0003815..77.3817902, so `frac = 0.4418732`.
- `wd+0x1d0 = 6`, `wd+0x1dc = 4`, so the lerp is 5.1162535.
- `dz = min(5.1162535 - 3.7378607, 1.9) = 1.3783929`.
- `vz = 3 · 1.3783929 · (1 - 0.8) = 0.8270357`. `r = 0.8`, its clamp:
  this pair is one of those `check_duck.py` predicts with no free
  parameter.

Velocity and projection:
- `vx = -2.6713524 + 12 h = -2.4713524`;
- `vy = 0.0842627`;
- projected onto `n = (0, 0.9949697, -0.1001765)` at constant speed:
  (-2.4713526, 0.0832784, 0.8271349).
- Recorded: (-2.4713526, 0.0832784, 0.827135). The error is 1.5e-7.

The next step, with `momentum(N)` carried from the step above:
- predicted (-2.2713527, 0.0824926, 0.8192964);
- recorded (-2.2713528, 0.0824925, 0.8192962).

The error is 1.8e-7.

**Example 7: the pelvis point**, query_sebastian_1. Each phase is checked
over two frames, single step.

- **Phase 0**, frame 34994:
  - `tv = (-4.29048, 3, -2.4515355)`, `tp = (5.0807114, 0.1450632, 3.0032477)`.
  - `tv.y -= 30 h` gives 2.5.
  - `tp += h tv` gives (5.0092034, 0.1867299, 2.9623888).
  - Recorded: the same. `tv` is exact, error 2.6e-8.
- **Phase 3**, frame 35015:
  - `tv = (-3.1169536, 0.0105444, -1.5056529)`;
  - `w = (5.5, 0, 5)`;
  - `n = (0, 0.9999737, 0.0072571)`.
  - The spring gives `tv = (-2.7579138, 0.0089072, -1.2273354)`.
  - Recorded: (-2.7579138, 0.0089072, -1.2273355).
  - `tp` before the solve is (3.5727517, ·, 2.1573336). Recorded `x`/`z`:
    3.5727518, 2.1573339.
- **Phase 4**, frame 35033:
  - `tv = (2.716327, -0.0050126, 2.942231)`.
  - `tv += 7.5 h ((5.5, 0, 5) - tv)` gives (3.0642862, -0.004386, 3.1994521).
  - Recorded: (3.0642862, -0.004386, 3.1994522).
  - `tp.y` stays at the floor -0.3483948.

**Example 8: the respawn.** See section 4.1, frame 33357.

## 7. Not settled

- **`FUN_004d5bc0` on the body** in the flight (`which` = 1): settled.
  The flight settle does match, 823/823 with the binary's slerp
  (`FUN_0049ef10`; CARRIED.md section 1); the port that did not match used
  a different slerp.
- **Phase 4's 149 frames** rest on the `TUM` ANMX length alone; no `timers`
  recording covers them.
- **The fading clip** of the first blend of a run seeded without a
  controller: the pelvis bone needs it, so those steps fall back to the
  oracle.
- **The tube's board motion** (mode 7): out of scope.
- **The zone-7 keel and orientation skip** (as in `ride.rs`).
- **`FUN_004d9ad0`'s ratio**: the break-segment table is built at run time
  and not recorded. 298 of 468 `0x47` pairs need an `r` below 0.8.
- **The crash test's code `0xe` without a launch** at query_wavehouse_1
  k = 2164: momentum off by 6.3e-2 in the crash frame. The prologue's
  crashes without a launch are exact.
- **The bounce** in the flight: ported with the ported query's normal;
  never recorded (no frame of any recording takes it). Without `wave2`
  its normal `Vn` is not recorded and the bounce is noted unported.
- **The row window** of the pelvis query: ported (`surface::solve_in`,
  the marker rows as the static `[1, 5.5]`); every windowed query of
  query_trestles_1 and query_wavehouse_1 gives record N+1's record point,
  the 3 the whole interval missed included.
- **The root motion** (section 3.5) and the phase-1 node are the step's
  rider node (`Sim::rider_node`, taken first by `ride.rs` `finish`). Only
  the root's y is carried (the clip pose gives no x/z root); every recorded
  root motion is along the root's y (`r1`).
- **The J skip** (phases 4/5) is not modelled. No respawn in the takeoff
  files came before its clip finished.
- **The momentum in the respawn record.** It is one mode-4 step after the
  respawn, and belongs to Task 2 (TAKEOFF.md).
- **`0x55`** appears unreachable; **`0x4f`** is not recorded.
