# The F-turn: states `0x29`, `0x2a` and their pick state `0x30`

Read from `kspsOLD.exe` (the riding handler `FUN_004cf580`, export in
`captures/re/`) and checked on the recordings with
`tools/compare/checks/fturn/check_fturn.py` (model: `fturn_model.py` in the
same directory). Everything here is **measured** (read in the binary, or
reproduced by that checker on the recordings named in section 8) unless it
is marked *inference*.

Summary:
- F held with the stick sends a riding rider through `0x32` -> `0x30` ->
  `0x29` (stick left) or `0x2a` (stick right), all in one frame.
- `0x29` and `0x2a` are **one handler with a side argument**: a turn with
  maneuver 4, plus a spin counter that ends in a crash past 14.45 rad.
- There is **no dwell timer**. The state lasts while F and the stick are
  held, plus one frame: the release of F still counts as "F" for the
  classifier. The 15-frame runs in the coverage recordings are the coverage
  driver's 15-frame key press (PROBES.md, "Situations").
- Exits: `0x32` the frame after F is released, `0x32` when the stick is
  released or reversed, `0xe` (the jump) on the release frame, `0x1d`/`0x3e`
  (mode 5) on J, the spin crash `0x13`/`0x14` -> `0x54`, and the general
  prologue and board-update exits.

## 1. Frame order

As PRIMER.md and RIDER_STEP.md section 1. The step from record N to N+1 uses
record N+1's stick, buttons and `h`, and record N's buttons as the previous
poll (button changes). The F-turn adds nothing to the frame order.

## 2. The handlers

### 2.0 Dispatch, and who owns which handler

The mode-2 handler `FUN_004cf580` dispatches on `state - 2` through the byte
table `0x4d46c8` and the dword table `0x4d45e4` (`0x4cfe6a..0x4cfe81`).
Decoded with a PE reader over `kspsOLD.exe`:

| state | arm | ends at |
|---|---|---|
| `0x30` | `0x4d11a7` | `0x4d12a2` |
| `0x2a` | `0x4d12a2` | `0x4d1427` |
| `0x29` | `0x4d1427` | `0x4d15b0` (tail shared at `0x4d405d`) |
| `0x2c` | `0x4d15b0` | `0x4d16cb` |
| `0x2b` | `0x4d16cb` | `0x4d1817` |

Each of `0x29`, `0x2a`, `0x30` has its own arm; no other state shares one.
`0x29` and `0x2a` are mirror copies (2.3). `0x2b`/`0x2c` (the G+F turn that
`0x31` picks) are a second mirrored pair with the same shape: no sound, no
clip step, event `0x5b` instead of `0x53`; everything else (J targets, crash
codes, bucket sign, turn arguments) is the same. **For the port they join
this family through the same handler**, with those three differences as
flags; lane D's `tools/compare/EXTRA.md` section 3 lists them. They are not
checked here. `0x30` is already ported as one of the pick states in
`engine/ride.rs` (`STATES` includes `0x30`; `pick()` row
`0x30 => (4, 0x3c0, 0x3c4, false, 0x29, 0x2a)`), and that row agrees with
2.2; its animation calls are ported too (CARRIED.md 5).

Other code that tests these states: the board update `FUN_004d78b0`
(`0x4d7afc`, `0x4d7b01`) keeps the F-turn sound playing only in
`0x29`/`0x2a`; the mode-6 handler's helper `FUN_004d6620` (`0x4d6911`,
`0x4d6958`) compares with `0x29` (not read; mode 6 is the air mode, `FUN_004d48d0`).

### 2.1 The prologue exits that apply

The prologue of `FUN_004cf580` runs before every pass (RIDER_STEP.md
section 2). In address order (the jump test, then `FUN_004cf440` at
`0x4cfb05`, `FUN_004cdc80`, the upside-down test, `0x1a04`,
`FUN_004d9790` at `0x4cfe0c`, the `rw_life` test at `0x4cfe29`, then the
dispatch), the parts that can end an F-turn:

1. **The jump test** (`0x4cf6bd..0x4cfab6`, TAKEOFF.md 5.3): on an F
   change with F not held (the release), with `bl`, `b1b`, `cl`, G and J
   not held and `0x15d8 == 0`: state `0xe` (the jump). This is the only
   route from `0x29`/`0x2a` to `0xe`. It needs the markers `0x14`, `0x17`,
   `0x1c` (`cl`), record N's surface point `0xdf4`, the board node and the
   zone (`b1b`: zone 0, 3, 5, `0xb`, `0xc`).
2. `FUN_004cf440` (`0x4cfb05`): trick requests, only with `0x1827` set.
3. `FUN_004cdc80` (`0x4cfd39`): not airborne in zone 7, `0x10`, 8, 2 or
   `0xf`: state `0x57`.
4. Upside down (`0x4cfdd7`): crash or state `0x58`, mode 6.
5. `zone_exit_pending` `0x1a04` (`0x4cfde4`): state `0x24`.
6. `rw_life - rw_clock < 2.5` (`0x4cfe29`, the last test before the
   dispatch): crash `0xc`.

Only 1 is seen from `0x29`/`0x2a` in the recordings (23 pairs).

### 2.2 State `0x30` (`0x4d11a7`): the F pick

`EAX` holds the state on entry to every arm (`0x4cfe6a`).

1. `base_state 0x30 := 0x30`.
2. `stick_x` (`FUN_004c8c80(0xcb)`, the raw value) `== 0`: state `0x4a`
   (`0x4d43f0`), chains.
3. maneuver `0xdd4 := 4` (`M+0xa68`, `0x4d11c7`); lean_max `0x448 :=
   M+0x54` (`lean_max_fturn`, P+0x3c0, 3.0); turn_scale `0x44c := M+0x58`
   (`turn_scale_fturn`, P+0x3c4, 12.0). Measured: 3.0 and 12.0 on every
   F-turn record at Sebastian, Trestles and Wave House.
4. `0x15c8 := clamp(stick_x)` (`FUN_004c8cd0(0xcb)`). The lean step
   `0x15c4` is not written.
5. `bucket(0x15c8)` (`FUN_004cd180`) in -3..-1: clip `0x10a + alt`, clip2
   `0x66 + alt`, state `0x29`. Otherwise clip `0x10b - alt`, clip2
   `0x67 - alt`, state `0x2a`. `alt` is `clip_alt` `0x190c` (0 on every
   record). The clips start with blend 0.175 (`0x3e333333`), not looped
   (`FUN_004ccc70(id, 0.175, 0, 0, 0)`, `FUN_004ccdf0(id2, 0.175, 0, 0)`;
   `0x210`, `0x216`).
6. Done stays 0: the new state's handler runs in the same frame.

### 2.3 States `0x2a` (`0x4d12a2`) and `0x29` (`0x4d1427`): the F-turn

One handler with `side = +1` for `0x2a` (stick right, turn direction 4) and
`side = -1` for `0x29` (stick left, direction 5). Addresses are given as
`0x2a` / `0x29`.

1. **Entry** (`base_state != state`, `0x4d12a2` / `0x4d1427`):
   `fturn_sound 0x15a8 := FUN_0058b220(0x4a, [P+0xe1c], 0.5)` (the value
   held at `P+0xe1c`, loaded at `0x4d12a7`; a sound
   through the object `[0x71c3bc]`); `fturn_spin_latch 0x1a05 := 0`;
   `turned 0xdc4 := 0`; `turned_abs 0xdc0 := 0`.
2. `A := turned_abs` (after the entry reset, so 0 on the entry frame);
   `base_state := state`.
3. **J held** (`FUN_004c8c80(0xcd) != 0`, `0x4d1304` / `0x4d1489`): state
   `0x3e` / `0x1d`, mode 5. Go to 6 (the frame still turns and ends).
4. **Spin crash**: `A > pi * 4.6 = 14.451326` (`[0x6330e4] * [0x6338f4]`,
   `0x4d1314` / `0x4d1499`; the product is formed on the x87 from two f32
   constants and compared with the f32 `A`, so a port that rounds it to f32
   differs only within one ulp of the threshold): `FUN_004b0520(code, 0)` with
   - `0x2a`: `code = 0x13 + (stance != 0)` (`0x4d132b`);
   - `0x29`: `code = 0x14 - (stance != 0)` (`0x4d14b0`);

   `stance` is byte `P+0x1dc` (*inference* for the name). Then
   `FUN_004db4b0()`; if it returns 0, `FUN_00447100(0xe)` on
   `[[0x6a8acc]+0x454]` (not read; no state effect). Done `:= 0`
   (`0x4d14e4`) and return: the crash state `0x54` (mode 3, LIMITS.md 3.1)
   runs in the same frame. Steps 5-8 are skipped.
5. Otherwise, with `b = bucket(0x15c8)` (**record N's cached stick**, unless
   `0x30` wrote it in this frame):
   - `b * side <= 0` (stick released, or the other way): state `0x32`;
   - else **classify** (`FUN_004cd8c0`, RIDER_STEP.md section 2, Helpers);
     if `class_changed 0x15c0`: state `0x32`. **On this exit classify has
     already reset the turn parameters** (`0x4cdaf9..0x4cdb1b`): maneuver
     `0xdd4 := 0`, lean_max `0x448 := M+0x34` (45), turn_scale
     `0x44c := M+0x38` (4). Step 8's turn and the board update's lean of
     this same frame use those values, not the F-turn's (2.4, 2.5). This is
     the exit after an F release, 118 of the 147 recorded exits.
6. **Clip** (`0x4d1368` / `0x4d1518`): if the clip has ended
   (`FUN_004cd070`, TAKEOFF.md 3.4) and the clip is the start clip of 2.2
   (`0x10b - alt` / `0x10a + alt`): clip `0x10d - alt` / `0x10c + alt`,
   blend 0.3, looped (`FUN_004ccc70(id, 0.3, 1, 0, 0)`).
7. **Spin score** (`0x4d13a5` / `0x4d1552`): if `A > pi * 0.33333 =
   1.0471871` (`[0x6338f0]`):
   - latch clear: `fturn_spin_latch := 1`; `FUN_004c8ec0(0x53)`: if
     `0x1814 != 0x53`, `FUN_004f3fc0(0x53)`, `0x1824 := 1`,
     `0x1818 := 0x53`;
   - latch set: `FUN_004f46a0(P+0x1008, 10, ftol(A / pi), 0)`, which sets
     a count to `ftol(A / pi)` on the entries of the object at `P+0x1008`
     (*inference*: the trick score's half-turn count).
8. **Turn**: steer cache `FUN_004cd8a0` (`0x15c8 := clamp(stick_x)`,
   `0x15cc := |0x15c8|`), then `turn(4 / 5, 0x15cc, h, 4.5)`
   (`FUN_004aefb0`, `0x4d1416` / `0x4d407c`), done `0x1844 := 1`. The turn
   reads maneuver and turn_scale as they are now: the F-turn's (4, 12) when
   the state stays, classify's (0, 4) on the class-change exit of step 5.

The two copies differ only in: the bucket sign of step 5, the turn direction
of 8, the J target of 3, the crash code of 4 and the clip ids of 6. The port
should be one function with `side`.

### 2.4 The turn with maneuver 4

`FUN_004aefb0` as RIDER_STEP.md section 2 (Helpers), with `e0 = 12`, on
every F-turn frame **except the class-change exit frame** (2.3 step 5),
where maneuver is 0 and `e0 = M+0x38` (4): there `k` comes from the speed
(1 or 1.5) and the "`|turned| > 8.2` -> rate 100" cap applies again
(`0x4af5e9..0x4af5f1`). On the F-turn's own frames:
- `k = 1.35` (maneuver 4), whatever the speed.
- **Ramp** while `|turn_rate| < 50`: `rate += 300 * amount * h` (negated
  for direction 4), clamped to `±21 * 1.35 * 12 = ±340.2`. From rest that is
  5 deg/s per frame at 60 Hz, ten frames to reach 50.
- **Snap** once `|rate| >= 50`: `rate := 2000 * 12 * B * 1.35 * amount /
  60` (negated for direction 4), `B` the beach's snap (0.6 at Sebastian, so
  324 deg/s at full stick); zones 5, `0xb`, `0xc` turn the angle a further
  x1.3. Entering from `0x1c`/`0x3d` (rate already 120 or 180) snaps on the
  first frame.
- Maneuver 4 is exempt from the "`|turned| > 8.2` -> rate 100" cap, so the
  turn keeps its rate. *Inference* from the formula: at 324 deg/s the spin
  crash of 2.3 step 4 comes after 14.45 / 5.65 = 2.56 s (1.97 s in zones 5,
  `0xb`, `0xc`). No recording reaches it: the largest `turned_abs` in an
  F-turn record is 1.84.

### 2.5 What the board update does differently

The general path (RIDER_STEP.md section 3), with:
- the keel factor `l74 = 0.22` for maneuver 4 (3.2);
- the lean target `steer_amount * lean_max = 3` degrees (3.5), so the lean
  stays small;
- except on the class-change exit frame (2.3 step 5): maneuver 0 (no keel
  reduction) and lean_max 45, so the lean starts toward the riding target
  in that frame;
- the sound: `FUN_004d78b0` (`0x4d7aef..0x4d7b36`) stops `fturn_sound`
  (`FUN_0058b1b0(handle, 0.3)`) and resets it when the state is not
  `0x29`/`0x2a` or the sound has ended. Measured: `0x15a8 >= 0` on all 257
  F-turn records of `takeoff_sebastian_1` and negative on the other 7200.
- the crash test (RIDER_STEP.md 3.1, item 5) runs as for any riding state.

## 3. Entries (who sets the states)

| writer | address | condition | recorded |
|---|---|---|---|
| `0x32` re-pick | `0x4d0fc5` | class 4: F changed, or F held with `stick_x != 0` (and not G, J, C, `0x1913` by priority) | `0x32` -> `0x29`/`0x2a` 125; `0x4a` -> `0x32` -> `0x30` -> `0x29`/`0x2a` 33 |
| crash test, backward timer | `0x4b0fff` | the timer passes 0.65 s, F and `stick_x` nonzero: `0x30`, base `0x53`, timer 0 (LIMITS.md 2.1) | `0x53` -> `0x30` 2 |
| `0xe` (jump) handler | `0x4d0601` | stick timer `0x1954 > 0.15`, stick held, F held: class `:= 4`, state `0x30` (TAKEOFF.md 5.4) | none |
| `0x30` | `0x4d1252`, `0x4d1296` | the only writers of `0x2a`, `0x29` | |

The `0x4a` entry is the already-ported chain of RIDER_STEP.md section 2:
`0x4a` with the stick goes to `0x32`, whose class 4 picks `0x30`.

**F released with the stick held is also an entry**: the release is an F
change, so the classifier gives class 4 for that one frame. Frame 896376 ->
896377 of `takeoff_sebastian_1` is one: `0x4a` -> `0x2a` on the release,
then `0x32` on the next frame (both predicted by the checker).

**The `0x53` -> `0x30` route exits at once.** Neither the crash test nor
`0x30` writes the class, so the F-turn's classify sees class 4 as a change
from the class the rider had before and sends the state to `0x32` in the
same frame (measured, 2 of 2: `0x30` -> `0x32`).

## 4. Exits

| exit | where | condition | recorded |
|---|---|---|---|
| `0x32` | 2.3 step 5 | class changed: the frame after F is released (class 1 with the stick) | 118 |
| `0x32` | 2.3 step 5 | record N's cached stick is 0 or of the other side | 6 |
| `0xe` | prologue, 2.1 | the release frame, when the jump test passes | 23 |
| `0x3e` / `0x1d`, mode 5 | 2.3 step 3 | J held | 0 |
| `0x54` (codes `0x13`/`0x14`) | 2.3 step 4 | `turned_abs > 14.451326` | 0 |
| `0x57`, `0x58`, `0x24`, crash | prologue, 2.1 | as RIDER_STEP.md section 2 | 0 |
| `0x54`, `0x53` (`-> 0x30`) | board update | crash test (zones, backward timer, marker `0x2f`) | 0 |

After `0x32`: `0x32` re-picks by class next frame (`0x2d`/`0x1c`/`0x3d`
with the stick). Read, not checked: with F still held and the stick
released, the class stays 4 (no F change, no stick) and `0x30` sends the
state to `0x4a`.

## 5. The "15-frame dwell"

There is no timer in the three handlers. Measured over 172 runs of
`0x29`/`0x2a` records: 123 last exactly (records with F held) + 1 and 31
end on the release frame in `0xe`. The commonest run lengths are 15 (98), 14
(16), 16 (14): the coverage driver presses the key for 15 frames.

## 6. Fields read and written

| state | reads | writes |
|---|---|---|
| `0x30` | `stick_x`, `M+0x54`, `M+0x58`, `0x190c` | `0x30`, `0xdd4`, `0x448`, `0x44c`, `0x15c8`, clip `0x210` (and the controller), clip2 `0x216`, `0x2c` |
| `0x29`/`0x2a` | `0x2c`, `0x30`, `0xdc0`, J, `0x1dc` (crash), `0x15c8` (record N's), classify's reads, `0x210`, `0x190c`, the controller (`FUN_004cd070`), `0x1a05`, `0x1814`, `0xe1c`, `stick_x`, `h`, turn's reads (`0xd14`, `0xdd8`, `0xdc4`, `0x44c`, `0xdd4`, zone, momentum, mass, beach snap `0x66a274`) | entry: `0x15a8`, `0x1a05`, `0xdc4`, `0xdc0`; `0x30`; `0x2c`, `0x34` (J); the crash's writes (LIMITS.md 3.1); classify's writes; clip `0x210`; `0x1a05`, `0x1818`, `0x1824`, the object at `P+0x1008`; `0x15c8`, `0x15cc`; turn's writes (`0xd18`, `0xd1c`, `0xd14`, `0xdd8`, `0xdc0`, `0xdc4`, body orientation); `0x1844` |
| board update | as RIDER_STEP.md section 3 | as section 3, and `0x15a8` |

New field names (fragment `field_map.d/fturn.json`): `lean_max_fturn`
(P+0x3c0), `turn_scale_fturn` (P+0x3c4), `stance` (P+0x1dc),
`fturn_sound` (P+0x15a8), `fturn_spin_latch` (P+0x1a05).

## 7. Reads outside the snapshot (ORACLE-FED) and play-time rules

The handlers of 2.2 and 2.3 read nothing from record N+1 except the step's
own inputs (stick, buttons, `h`). The reads that are not plain record-N
fields:

| read | checker (this account) | play-time rule (the port) |
|---|---|---|
| the wave query's outputs in the board update (solved point, normal, water velocity, zone, surface point, `s2`) | ORACLE-FED from record N+1 (limits_model) | the ported query (WAVE_QUERY.md) |
| jump test `cl`: markers `0x14`, `0x17`, `0x1c` | from record N's `wave2`; ORACLE-FED (record N+1 is `0xe` or not) on the coverage files, which have no `wave2`: 18 pairs, all of them `0xe` | the wave timeline's markers (WAVE_TIMELINE.md) |
| `FUN_004cd070` (clip ended) for the looped clip | record N's `timers` track; not predicted on files without `timers` (1905 pairs) | the ported animation controller (TAKEOFF.md 3.6). The clip id has no effect on the state |
| `FUN_004db4b0` in the spin crash | not modelled | none needed: it only gates `FUN_00447100(0xe)` |
| `FUN_004f46a0`, `FUN_004f3fc0` (the object at `P+0x1008`) | not modelled | score only; no effect on the state |

So in play nothing stalls an F-turn: every exit depends on inputs, record-N
state and the wave the port already computes.

## 8. Verification and worked examples

**Recordings** (`captures/compare/snap/`): `coverage_sebastian_1`,
`coverage_trestles_1`, `coverage_wavehouse_1` (no `wave2`, no `timers`),
`takeoff_sebastian_1`, `takeoff_sebastian_2`, `takeoff_trestles_1`,
`takeoff_wavehouse_1` (with `wave2` and `timers`). The demo files hold
F-turn records too, but they are flagged (not scored) and their handler
fields do not move (`turned_abs` 0 throughout): the demo does not run these
handlers.

**Script**: `python tools/compare/checks/fturn/check_fturn.py` (about 2
minutes; detail in `.superpowers/lane/fturn_detail.txt`).

**What is predicted and what is fed.** Each pair N -> N+1 (consecutive, no
skip flags, mode 2 in N) uses record N, record N+1's stick, buttons and
`h`, and record N's buttons. Rows: `0x29`, `0x2a`, `0x30` are pairs with
that state in N; `entry` are pairs with `0x4a`, `0x32` or `0x53` in N where
the model or the recording has `0x29`, `0x2a` or `0x30` in N+1.

| row | pairs | next state | handler fields exact | position p95 (ORACLE-FED) | speed p95 (ORACLE-FED) | RK4-only position p95 |
|---|---|---|---|---|---|---|
| `0x29` | 1191 | 1191 (100 %) | 1183 / 1183 | 1.44e-6 | 1.13e-7 | 2.68e-2 |
| `0x2a` | 1251 | 1251 (100 %) | 1236 / 1236 | 1.52e-6 | 1.15e-7 | 2.84e-2 |
| `0x30` | 2 | 2 | 2 / 2 | 4.9e-7 | 2.8e-8 | 9.2e-4 |
| entry | 160 | 160 (100 %) | 160 / 160 | 1.13e-6 | 9.8e-8 | 3.11e-2 |

- Handler fields: `base_state`, maneuver, lean_max, turn_scale, `0x15c8`,
  `0x15cc`, class, class_changed, steer_mode, turn_rate, turned,
  turned_abs, `0x1a05`, `0x1824`, `0x1818`, and on files with `timers` the
  clip ids `0x210`, `0x216`; relative tolerance 1e-4. Pairs that leave for
  another family's handler (`0xe`) are scored on the next state only.
- Position and speed are over the pairs with `wave2` (228, 286, 2, 42);
  they use record N+1's query outputs. The RK4-only column is record N only
  (`pos + h * momentum / mass`): it is the part the query does not supply,
  and it is above 0.02, so the port's position depends on the ported query.
- Lean (the board update's lean step, from record N's lean and the turn's
  steer_mode, amount and lean_max): max error 1.7e-9 over all scored pairs.
- Next-state on the coverage files uses the ORACLE-FED `cl` on 18 pairs
  (the `0xe` exits). Without them, 1185 / 1185 (`0x29`) and 1239 / 1239
  (`0x2a`) come from record N and the step's inputs, with two qualifications:
  - on the `wave2` pairs the board update runs, and its crash test reads
    record N+1's zone and water velocity (ORACLE-FED). It can change the
    state: both `0x53` -> `0x30` entries depend on it (the backward test
    `w . c > 0`);
  - on the coverage files (1905 pairs, no `wave2`) the board update is not
    run, so its exits (crash test, backward timer) are **assumed absent,
    not predicted**. None is recorded from these states there.
- **Multi-frame**: 172 chains, 2428 steps with the handler fields carried
  from the previous prediction (body, node, zone and wave reloaded): next
  state 2428 / 2428, fields exact on all 2405 steps that stay in the
  family.
- Exits seen: class change (F released) 118, stick 6, jump 23; the spin
  latch fired 81 times; the looped clip 4 times.

**Worked example** (`takeoff_sebastian_1`, frame 899913 -> 899914, Sebastian,
`h = 1/60`). Record N: state `0x4a`, class 1, steer_mode 0, turn_rate 0.
Inputs N+1: `stick_x = +1`, F held, F not held in N.
1. `0x4a`: the stick is set -> `0x32`.
2. `0x32`: classify gives 4 (F changed); class changed -> maneuver 0. ->
   `0x30`.
3. `0x30`: maneuver 4, lean_max 3, turn_scale 12, `0x15c8 = 1`, bucket 3
   -> `0x2a`, clip `0x10b`.
4. `0x2a`: entry (base `0x30`); `A = 0`; no J; bucket(1) = 3 > 0;
   classify gives 4 again, unchanged; `A <= pi/3`; turn(4, 1, h, 4.5):
   steer_mode was 0, ramp `rate = -300 * 1 * h = -5`, angle
   `h * 5 * pi/180 = 1.454e-3`, so `turned_abs = 1.454e-3`.
5. Board update: lean `= (3 * pi/180 - 0) * 4.5 * h = 3.93e-3`.

Predicted and recorded agree in every listed field (turn_rate -5,
turned_abs 0.00145, lean 0.00393); position error 2.6e-7 with the
query fed.

**Headline lines (inputs from N, inputs from N+1, script):**
- next state `0x29`/`0x2a`/`0x30`/entry: record N fields, body, node2,
  `wave2` markers; N+1's stick, buttons, `h`; ORACLE-FED: on 18 coverage
  pairs N+1's state for `cl`, and on the `wave2` pairs N+1's zone and water
  velocity in the board update's crash test (the 2 `0x53` -> `0x30` entries
  need it); on the coverage files the board update's exits are assumed
  absent; `check_fturn.py`.
- handler fields: record N; N+1's stick, buttons, `h`; `check_fturn.py`.
- position, speed: record N; N+1's stick, buttons, `h` and N+1's query
  outputs (ORACLE-FED); `check_fturn.py`.
- RK4-only position: record N and N+1's `h`; `check_fturn.py`.

## 9. Not covered

- Never recorded, read only: the J exit to `0x1d`/`0x3e`, the spin crash
  (codes `0x13`/`0x14`), the `0xe` -> `0x30` entry, the prologue exits other
  than the jump, and board-update crashes from an F-turn.
- `alt` (`0x190c`) is 0 on every record, so the mirrored clip ids are read,
  not seen.
- `FUN_004db4b0`, `FUN_00447100`, `FUN_004f46a0`, `FUN_004f3fc0`,
  `FUN_0058b220` were not read beyond their call sites.
- `0x2b`/`0x2c` (G+F) are the same shape (2.0) and are not checked.
