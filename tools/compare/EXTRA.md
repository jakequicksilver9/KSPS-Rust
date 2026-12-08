# The extra states: the duck dive `0x07`, the late take-off `0x56`, the rail grab `0x2c`

Plan 5, lane D. Read out of `kspsOLD.exe` (the Ghidra export in `captures/re/`, and the
image's constants read by address), then checked on the plan-5 recordings by
`tools/compare/checks/extra/check_extra.py`. Every statement is **measured** (read in the
binary at the address given, or reproduced by that script on the recordings it names)
unless it is marked *inference*. Offsets are into the player `P`; `M = P+0x36c` is the
motion object; the body is `*(P+0x374)` (RIDER_STEP.md's conventions). The step from
record N to N+1 sees N+1's inputs, `h` and wave globals and record N's animation
controller (PRIMER.md; TAKEOFF.md 1).

| state | what it is (clip names from manifest 0 of `REPLAY8.RPL`) | handler | port goes to |
|---|---|---|---|
| `0x07` | the **duck dive** from the prone states (`ALL_BAS_DUCKDIVE_DOWN_1 / IDLE_1 / UP_1`) | mode **4**, the prone handler `FUN_004cdd00`, arm `0x4ce5c7` | `takeoff.rs` (section 1.1) |
| `0x56` | the **late take-off**: the stand-up ends too late, the rider wobbles (`ALL_W_1_TAK_FLAT_WOBBLE`) and wipes out | mode 2, `FUN_004cf580` arm `0x4d0059` | `takeoff.rs` |
| `0x2c` | the **rail grab** to the right (`ALL_BAS_R_GRAB`); `0x2b` is its mirror (`ALL_BAS_L_GRAB`) | mode 2, arms `0x4d15b0` (`0x2c`), `0x4d16cb` (`0x2b`) | the F-turn family (controller's ruling); section 3 lists only the differences from FTURN.md |

The names come from `checks/extra/examples/extra_clips.rs` (build with
`checks/extra/build.sh`), which also prints the lengths used below.

## 1. State `0x07`: the duck dive

### 1.1 Where it lives, and where its port goes

The driver `FUN_004d6f30` dispatches on the mode through the table at `0x4d740c`
(index mode - 1). Read from the image: mode 1 `0x4d7375` (`FUN_004d9e40`), 2 `0x4d737f`
(`FUN_004cf580`), **3 `0x4d73a7` (`FUN_004d6ae0`, the wipe-out)**, **4 `0x4d7389`
(`FUN_004cdd00`, prone)**, 5 `FUN_004ce8a0`, 6 `FUN_004d48d0`, 7 `FUN_004da5f0`,
8 `FUN_004d61a0`. So the arm `0x4ce5c7` belongs to **mode 4**, the prone handler whose
other arms are states 3, 4, 5, 6 (jump table `0x4ce88c`, TAKEOFF.md 2). It is not in the
wipe-out's function and not in mode 3 (the scout's table says mode 3; that erratum is in the lane report).
State 7 never leaves mode 4.

**Placement.** The port belongs in `takeoff.rs`, beside states 4, 5, 6: the same
function's prologue runs before it on every pass, `takeoff.rs` already sets state 7 from
the G branch (it notes `unported:prone state 7`), and the arm needs that module's clip
controller (`Sim::set_clip`, the clip lengths), its clip-end test and the settle.
`limits.rs` holds none of that (there is no `extra.rs`; `0x56` went to `takeoff.rs` too). The board update's state-7 path (1.5) is a
change to `ride.rs`'s general path, which every family shares. The controller rules.

### 1.2 Entry: the G branch of states 5 and 6

The only immediate writes of 7 to the state in the binary are these two (`0x4cdfc4`,
`0x4ce3dc`; a search of every function's disassembly for `mov [reg+0x2c], 7`). In states 5
(`0x4cdf62..0x4cdfc4`) and 6 (`0x4ce3d5..`, the same test), after F
(`FUN_004c8c80(0xba)`) is found not held, the state becomes 7 when all hold, in this
order:

1. `bl`: the body's z (`*(P+0x374)+0x28`) is greater than marker `0x2b`'s z (`FUN_005c2470(0x2b)+8`);
2. G held (`FUN_004c8c80(0xc9)`, snapshot button bit 2);
3. the board's flat forward `fwd` (TAKEOFF.md 2: `(0,0,1)` through the board node's
   world matrix, `y := 0`, normalised) has `fwd.z > 0.707` (`0x633658`);
4. the session gate: not (`[*0x71bff4 + 0xe4] > 1` and `[*0x71bff4 + 0xe0] == 0`).
   *Inference*: open in single player (`takeoff.rs` takes it so).

Then `P+0x2c := 7` and nothing else: no turn, no push, no clip. The pass goes on to the
prone tail (state 5: `0x4cdfcb -> 0x4ce169`; state 6: `0x4ce3e3 -> 0x4ce525`, state 6's
own copy of the same tests, skipped when `DAT_006ecfdc != 0`. TAKEOFF.md 2: upside down
-> crash `0xa`, zone 5 or `0xc` -> crash `0xb`) and sets done. The state-7 arm first runs in the next frame. That frame's
board update already runs in state 7 (1.5).

Measured (`check_extra.py`, row `0x07 entry`): on plan5_duck_sebastian_1 the rule
predicts 7 on 79/79 prone pairs (2 entries); on takeoff_sebastian_1/2, takeoff_wavehouse_1
and takeoff_trestles_1 it predicts no entry on 4582/4582 prone pairs.

### 1.3 The arm `0x4ce5c7`, per pass

**Entry** (`P+0x2c != P+0x30`):

- `prone_g_timer` `P+0x195c := 0`;
- clip `0xf7` (`FUN_004ccc70(0xf7, 0.3, once)`), clip2 `0x51` (blend 0.3);
- the camera `P+0x1a44`: its vtable `+0x310`, then `FUN_004ccc00(P+0x1a44)`. The object
  is built by `FUN_004e6ff0` with vtable `0x636ba8` (`0x4e702e`); slot `+0x310`
  (`0x636eb8`) is `FUN_004e7040`, which clears the bytes `+0x2f8`, `+0x2a0` and `+0x2f9`
  (`0x4e71e3..0x4e71f1`), so the wave-call gate of 1.4 reopens on every entry. `FUN_004ccc00` is the camera
  switch: it makes the object the current camera `P+0x1a08` only when it equals one of
  the six pointers at `P+0x1a0c`, `0x1a3c`, `0x1a38`, `0x1a24`, `0x1a18`, `0x1a48`, then
  hands it to `FUN_00514110` (*inference*: the duck-dive view);
- `pelvis_in_air` byte `P+0x1910 := 0`; `settle_time` `P+0x1964 := 0.5`;
  `settle_clock` `P+0x1960 := 0`;
- single player (`[*0x71bff4 + 0xe4] == 1`): the session clock `0x71c07c := 0x71c07c +
  5.0` (`FUN_005778c0`, `0x633150` = 5): a **five-second penalty**;
- `FUN_0059b810(2, P+0x1594, 0)` on the listener list `0x7495c8` (*inference*: a game
  event for the HUD or sound; no rider field).

**Every pass**: byte `P+0x15d8 := 0`; `base_state` `P+0x30 := 7`; done `P+0x1844 := 1`.
Then, on channel 0's controller as it stands (record N's, or the clip just set):

- **Clip ended** (`FUN_004cd070`, TAKEOFF.md 3.4):
  - clip `0xf7`: clip `0xf8` (blend 0.3, **looped**), clip2 `0x52` (looped);
  - clip `0xf9`: **the exit** (1.4); any other clip: nothing.
- **Not ended**:
  - `prone_g_timer >= 1.0` (`0x669f1c`) and clip `0xf8`: clip `0xf9` (blend 0.3, once),
    clip2 `0x53`;
  - else clip `0xf8`: `prone_g_timer += h` (float);
  - else clip `0xf9`: the **wave call** (1.4) when `FUN_004cd020() > 0.6` (`0x62e478`;
    `FUN_004cd020` is `t / dur` of channel 0, 1 when `dur` is 0 or there is no
    controller), the camera's byte `+0x2a0` is 0 and `FUN_004db4b0` is false (it is true
    only for player 2 of a split screen: `[*0x71bff4 + 0xe0] != 0` and `P+0x1594 == 1`).
- Last, always: the settle `FUN_004d5bc0(1, h, 1)` on the body (1.6).

The arm calls no turn and runs no crash test (it returns without the prone tail). The
clip lengths (`.ANMX` header `+0x10`, `extra_clips`): `0xf7` 1.1666667, `0xf8` 1.0
(looped, so `FUN_004cd070` never reports it ended), `0xf9` 0.8666667, `0xff` 7.0.

### 1.4 The two ways out

**The wave call** (`0x4ce77a..0x4ce7bc`): `FUN_004e76b0` on the camera sets its byte
`+0x2a0 := 1` and calls `FUN_005bdfd0(1)` (whose first two calls, `FUN_004ec670` and
`FUN_004ec810`, act on the global object `0x6e3078`, `ECX` loaded at `0x5bdfd0` and
`0x5bdfde`; not read further). With the globals `0x6841f4`, `0x684294`,
`0x6841f0` all 0 that is `FUN_005be040`, the wave restart of LIMITS.md 4.2: when
`0x71c084` is set or `0x71c080 - 0x71c07c >= 0`, `rw_wave := (rw_wave + 1) mod count`
and the wave is rebuilt (`FUN_005bdd10`). **Otherwise (`0x5be040..0x5be060`: finite
session time and `0x71c080 - 0x71c07c < 0`) nothing happens**: the rider stays in state 7
with the camera byte set, `0xf9` plays on, and the rider leaves by the clip-end exit below. The rebuild runs every player's wave-start hook
`FUN_004ae080` (motion-object slot 5, TAKEOFF.md 3.5), which **respawns the rider**
(`FUN_004b0110`, LIMITS.md 4.1: the respawn point, momentum 0, base 0, mode 4, state 5
because the rider is not wiped) and resets the player (`FUN_004cbf80`). The h = 0 update
of the respawn then runs state 5's entry: clip `0xff` (blend 0, looped), base 5. The
state-7 arm finishes its pass (the settle) and the frame ends with the board update in
mode 4, state 5.

Measured on plan5_duck_sebastian_1 (frame 1647306 -> 1647307): the call fires on the
first pass with `t / dur > 0.6` (record N's controller at 0.5333 / 0.8667 = 0.615; the
record before was 0.596); record N+1 is state 5, base 5, clip `0xff` at `t = h`,
momentum about `(0.19, 0, -0.05)`, position at the respawn point: x/z from
`limits_model.respawn_point` of record N+1's wave agree to 9.5e-7. **Only state, clip and
x/z are checked.** `rw_wave + 1` is taken from record N+1, not predicted; momentum, y and
the rows are not modelled. The rows do change on this frame (N+1 against N: 1.38e-3,
`check_extra.py` row `0x07 wave-call respawn motion`). The arm's settle runs after the
respawn on the respawned body, and `FUN_004b0110`/`FUN_004cbf80` write neither
`settle_clock` nor `settle_time`, so it runs with the duck's 0.5 / 0.5 (`u` = 1); then the
frame's board update runs in mode 4, state 5. *Inference*, not checked: a port that sends
the frame down the wipe-out's `next_wave` and rerun path must still apply that settle to
the respawned body before the board update. This is the same frame
as a wipe-out's respawn (LIMITS.md 4, TAKEOFF.md 3.5), and the port should send it down
the same path (`Session`'s `next_wave` and rerun).

**The clip-end exit** (`0x4ce6c3..0x4ce709`), when `0xf9` ends without a respawn
(player 2, `FUN_004db4b0` true, or the session time up so that the wave call set the
camera byte but the restart did nothing): the camera's byte `+0x2f8 := 1`; `state := 5`, `base_state := 5`; clip `0xff`
(blend 0.3, **once**: not looped, unlike state 5's own entry), clip2 `0x59`; done `:= 0`.
The settle still runs; then the driver loops and **state 5 runs in the same frame**
without its entry (base is already 5): F -> the take-off, the G branch -> 7 again, the
stick turn, `stick_y` -> 6, the prone tail. Not seen in the recordings (LIVE_REQUEST 2).

### 1.5 The board update in state 7 (`FUN_004b2480`)

State 7 changes six places of the general path (RIDER_STEP.md 3):

1. The query is z-only: `on_water := !airborne && state != 7` (`0x4b2adb..0x4b2aee`;
   already in `ride.rs`).
2. No lip routine and no crash test (`0x4b2cc8`: `state == 7` jumps to `0x4b2d8e`).
3. Gravity 0 (`0x4b2848`, after the airborne test; already in `ride.rs`), so the lift
   is 0 too.
4. **The momentum** (`0x4b3297`/`0x4b3328`, tested *before* the mode-4 branch at
   `0x4b347c`): with `f` = `forward_local` `M+0xf8` (`P+0x464`, `(0,0,1)` in every
   record, not rotated) and `h`:
   ```
   mom += 4 h f                      (0x6682bc = 4)
   d = mom . f
   if d > 4: mom += (4 - d) f        (0x6682b8 = 4: the part along f is capped at 4)
   ```
   and the keel and drag factors `L74`, `L60` are set to 0. So the body swims toward
   world +z, and its z momentum is cut to 4 at once.
5. **No force integration** (`0x4b4094`: `state == 7` jumps to `0x4b40d9`): the
   force (push, boundary push) is computed but never added.
6. **No projection, arena clamp or orientation rebuild**: the block at `0x4b40d9` runs
   only when `!airborne && state != 7` (`0x4b40e1`, `0x4b40f2`); state 7 instead clears
   `M+0x98c` (`0x4b4b1f`). The placement point is still the general path's
   `solved - offset` (`0x4b30cc`; state 7 is not one of the states that stay airborne
   at `0x4b300c`, so it is always taken), but then
   **its y may not exceed the RK4 y** (`0x4b4b2e..0x4b4b4e`: in state 7, when the point's
   y `[esp+0x48]` is above the RK4 y `[esp+0xd0]`, it takes the RK4 y):
   `pos.y := min(rk4.y, solved.y - offset.y)`. The z-only query returns the request's x
   and z, so x and z are the RK4's (measured below to 1.9e-6). The body never ends the
   frame above the surface point: a falling surface pulls it down, a rising one leaves it
   under water.

The lean step, the node mirror and the airborne bookkeeping after it are the general
path's.

Measured (`check_extra.py`, row `0x07 motion`, 300 pairs of plan5_duck_sebastian_1, both
entry frames included):

- momentum: exact (max 0) from record N's momentum and `forward_local` and N+1's `h`;
- position x/z from `pos_N + h mom_N / m`: max 1.9e-6;
- position y from the same (N only, no surface): p95 3.3e-3, max 5.7e-3; with record N+1's
  solved y (ORACLE-FED, standing in for the port's z-only query): max 1.4e-8.

### 1.6 The settle on the body

`FUN_004d5bc0(1, h, 1)` (`up` = 1: the world up; `which` = 1: the body, `0x669f48` = 1):
`settle_clock := min(settle_clock + h, settle_time)`; target rows `[t × f', t, f']`
with `t = (0,1,0)` and `f'` the body's row 2 less its up part; the rows become the slerp
from the body's rows toward the target at `settle_clock / settle_time` (LIMITS.md 3.5's
routine). Nothing rotates the body after it in state 7 (1.5 item 6), so it alone sets
record N+1's rows.

Two details of the slerp `FUN_0049ef10` differ from `limits.rs`'s `slerp`. Only the
first is shown by the recordings:

- when the quaternion dot exceeds 0.999999 (`0x632f84`, compared before the sign flip),
  it returns the start unchanged. The game sums the dot on the x87 stack (order 0, 3, 2, 1,
  `0x49efb2..0x49efcc`) and compares it before storing. **Erratum:** an f64 dot is wrong;
  the whole f32 chain gives 298/298, and the renormalisation is `FUN_004d6000`, not the
  slerp (CARRIED.md section 1, `FUN_0049ef10`). Without
  the dead zone 279 of 298 frames miss by more than 1e-5 (p95 2.26e-3, review
  recomputation);
- the angle is not `acos(d)` but the table `0x6d21c8` built by `FUN_004a35a0`:
  `table[i] = acos(i / 8192 - 1)` (`0x633004` = 1/8192, `i = 0..0x4000`), read at
  `i = trunc((|d| + 1) · 8192)`; below 1e-7 (`0x632f80`) the start is returned too.
  **Read, not discriminated by the recordings**: a plain `acos` gives the same figures on
  the duck file, because the renormalisation hides the table's error at small angles.
  **Corrected (plan 7, LEFTOVER.md 5):** the table is not `f32(acos(i/8192 - 1))`.
  `FUN_004a35a0` calls the CRT acos with the FPU at 24 bits (`FUN_0060d9d5`):
  `(1+x)(1-x)` and the square root round to f32 before `FPATAN`; 1237 of 16385
  entries differ by one ulp. Discriminated by the level-out duration: 66/66
  exact with the 24-bit entries, 59/66 without.

Measured (`check_extra.py`, `body rows (settle)`, the 298 pairs with state 7 at N): p95
6.2e-8, max 1.3e-3, 1 frame over 1e-5 (`body rows > 1e-5`); holding the rows instead gives
max 1.75e-3. With an f32 dot, frames 1647152 and 1647154 both miss; with the f64 dot one
of them remains (superseded: the whole f32 chain gives 298/298, CARRIED.md section 1).
Both were dead-zone decisions: the dot there is 0.99999903..0.99999906,
within the precision of the threshold. The rows then converge to a tilt of about 1.5e-3 rad
from the world up, not to it.

### 1.7 Outside the rider

- **The session clock.** Besides the +5 s on entry, `FUN_00517340` (`0x5174a7..0x5174be`)
  passes `0` as the advance flag of `FUN_00577840` while the player is in mode 3 or state
  7 (single player, `[*0x71bff4 + 0xe4] == 1`): the session clock `0x71c07c` stands still
  during the duck dive. It is not in the snapshot.
- **Port rules on `Timeline::remaining`** (`[0x71c080] - [0x71c07c]`, timeline.rs): in
  single player and with finite time, the entry pass subtracts 5 from `remaining`; while
  the rider is in state 7 (or mode 3) the session's clock advance leaves `remaining`
  unchanged. The port does not advance `remaining` yet; when it does, these two rules go
  with it. Until then the restart gate of 1.4 sees whatever `remaining` holds.
- The driver's camera keys (KP9/KP7, `0x4d6ff8..0x4d705e`) and `FUN_004d6eb0` do nothing
  in state 7.

### 1.8 Timeline (measured, plan5_duck_sebastian_1, `h` = 1/60)

| records | state | clip | what ends it |
|---|---|---|---|
| 1 | 7 (base 5) | the prone clip | the entry pass |
| 71 | 7 | `0xf7` | `0xf7` ends (1.1667 s, seen one record late) |
| 62 | 7 | `0xf8` | `prone_g_timer >= 1.0` |
| 32 | 7 | `0xf9` | the wave call at `t / dur > 0.6` |
| - | 5 | `0xff` | (the respawned rider) |

The second entry of the file runs the same 1 + 71 + 62 records and the file ends in `0xf9`.

## 2. State `0x56`: the late take-off

### 2.1 Entry

Only from the stand-up `0x2` (`0x4cffe5` is the one immediate write of `0x56` to the
state; `0x4cffb9..0x4cfff3`, TAKEOFF.md 5.2), when its clip has ended
and `takeoff_late` `P+0x16c` is set: the take-off class is recomputed,
`trunc(3 · ratio)` (`0x62e2fc` = 3; `FUN_004cdc10`, TAKEOFF.md 2.1), and if it is still
`>= 5` (`0x669fa0`): `state := 0x56` and **done := 0**: the driver loops and the mode-2
handler runs again in the same frame, prologue included, now in state `0x56`. The
stand-up pass has already run its turn and set the push; the new pass starts with the push
zeroed by the driver. Otherwise the stand-up goes on to `0x4a` as in TAKEOFF.md.

Note for the port: `takeoff.rs` sets done before this test and keeps it set when it
writes `0x56`; the binary clears it (`0x4cffec`). The `0x56` entry pass must run in the
same frame.

Measured (`check_extra.py`, row `0x56 entry`): on the 89 stand-up clip ends of the four
take-off files the rule predicts `0x4a` every time and the game went to `0x4a` every time.
No recording reaches `0x56` (LIVE_REQUEST 1).

### 2.2 The arm `0x4d0059`

- Entry (`P+0x30 != state`): clip `0x151` (blend 0.3, once), clip2 `0x84` (blend 0.3);
  `base_state := 0x56`.
- Every pass: done `:= 1`; then, if the clip has ended (`FUN_004cd070`): the crash
  `FUN_004b0520(0xc, 0)` (through `M`), the sound `0xa` unless player 2, done `:= 0`
  (`0x4d14e4`): the driver loops into mode 3 and the wipe-out runs in the same frame
  (LIMITS.md 3: code `0xc`, crash-table row `0xc`).

No turn, no push, no input read: the rider rides the mode-2 general path with push 0
and the steer state the stand-up left (its `turn(4, 0, h, 4.5)` set steer_mode 0).
`0x151` lasts 0.8333334 s (`extra_clips`), so `0x56` lasts about 50 frames at 60 Hz plus
the one-record lag of the clip-end test (*inference* from TAKEOFF.md 1 item 2; not
measured).

The mode-2 prologue (RIDER_STEP.md 2) runs on every pass of `0x56` as of any other
mode-2 state: the zone-`0x57` entry, the upside-down crash or `0x58`, `zone_exit_pending`
-> `0x24`, the jump test (whose state exclusions are only 2 and `0x57`, so an F release
during `0x56` can start a jump), the wave-end crash. The board update's crash test runs
too (zone 0 or behind marker `0x2f` -> `0xc`).

## 3. States `0x2c` and `0x2b`: the rail grab, as differences from the F-turn

**Ruling:** the port of `0x2b`/`0x2c` goes to the F-turn family (lane A). This section
gives only what differs from lane A's account of `0x29`/`0x2a` (FTURN.md 2.3, steps 1-8);
everything not listed here is the same, including the prologue exits (FTURN.md 2.1).
Addresses are given `0x2c` / `0x2b`. Read from `captures/re/disasm/FUN_004cf580.asm`.

| | F-turn `0x2a` / `0x29` (FTURN.md) | rail grab `0x2c` / `0x2b` | address (`0x2c` / `0x2b`) |
|---|---|---|---|
| arm | `0x4d12a2` / `0x4d1427` | `0x4d15b0` / `0x4d16cb` | |
| written by | `0x30` (`0x4d1252`, `0x4d1296`) | `0x31` only (from `0x32` with class 5: G held with an F edge, or with the stick and F held; already a row of `ride.rs`'s `pick`): the stick's bucket negative (`0x4d1122..0x4d112f`) -> `0x2b` (`0x4d119b`), otherwise `0x2c` (`0x4d115d`) | `0x4d10c4` (the `0x31` arm) |
| entry clip (set by the pick) | `0x10b - alt` / `0x10a + alt` | `0xc + alt` / `0xd - alt` (`alt = P+0x190c`), blend 0.175 (`0x3e333333`), looped; clip2 0 | `0x4d10c4..0x4d115d` |
| maneuver set by the pick | 4 | 5 (`lean_max := P+0x3c8`, `turn_scale := P+0x3cc`) | `0x31` arm |
| step 1, entry | sound `0x15a8 := FUN_0058b220(0x4a, ...)`, latch, `0xdc4`, `0xdc0` | **no sound**: latch `0x1a05`, `0xdc4`, `0xdc0` only | `0x4d15b7` / `0x4d16d2` |
| step 3, J | `0x3e` / `0x1d`, mode 5 | same targets | `0x4d15f3` / `0x4d170e` |
| step 4, spin crash | `0x13 + stance` / `0x14 - stance`, sound `0xe`, done 0 | same codes and threshold | `0x4d1636` / `0x4d174e`; done 0 at `0x4d1659` / `0x4d1771` |
| step 5, bucket | `<= 0` / `>= 0` -> `0x32`, else classify | same | `JLE 0x4d1675` / `JGE 0x4d178d`; `0x32` at `0x4d1686` / `0x4d179e` |
| step 6, clip swap on clip end | start clip -> `0x10d - alt` / `0x10c + alt` | **none**: the pick's looped clip stays | |
| step 7, first award event | `FUN_004c8ec0(0x53)` | `FUN_004c8ec0(0x5b)` | `0x4d16b6` / `0x4d17c6` |
| step 7, later awards | `FUN_004f46a0(P+0x1008, 10, ftol(A/pi), 0)` | same; `0x2c` jumps into `0x2a`'s code, `0x2b` has its own copy | `0x4d16b0 -> 0x4d13d8` / `0x4d17d8..0x4d17f2` |
| step 8, turn | `turn(4 / 5, 0x15cc, h, 4.5)` | same directions; `0x2c` jumps into `0x2a`'s tail, `0x2b` pushes 4.5 (`0x40900000`) and jumps to `0x4d4078` | `0x4d16a2 / 0x4d16c6 -> 0x4d13f7` / `0x4d180b`, `0x4d1812` |
| board update | sound kept only in `0x29`/`0x2a` (`FUN_004d78b0`) | no sound to keep; push 0; maneuver 5, which the turn and the keel treat as 4: `k = 1.35`, exempt from the `turned_abs > 8.2` cap, `l74 = 0.22` (`ride.rs` already groups 4 and 5). The cap exemption is not exercised: `turned_abs` peaks at 7.27 | |

So one helper with `side` and a `grab` flag (no sound, no clip swap, event `0x5b`) serves
all four states. The J exit (`0x4d1601` / `0x4d171c`) jumps past the bucket test to the
award, as in the F-turn.

Measured (`check_extra.py`, plan5_spin_sebastian_1, 6 entries, 300 records in `0x2c`):
next state 299/299 (4 exits to `0x32`, 1 crash `0xc` from the board's crash test, the
rest stay); `turned_abs`, `steer_cached` and the latch 299/299 (4 first awards with
`trick_event_last = 0x5b`, 211 later awards); with the board update fed record N+1's
query outputs (ORACLE-FED, as LIMITS.md's checkers): position max 1.7e-6, speed max
1.6e-7 on 298 pairs. Not reached: J, the spin crash (`turned_abs` peaked at 7.27), the
classifier's change, and `0x2b` (LIVE_REQUEST 3). These rows check lane A's shape on
`0x2c`; FTURN.md's own checker does not cover `0x2b`/`0x2c` (FTURN.md 9).

## 4. Fields read and written

| field | `0x07` | `0x56` | `0x2c`/`0x2b` |
|---|---|---|---|
| state `0x2c`, base `0x30`, done `0x1844` | r/w | r/w | r/w |
| mode `0x34` | - | - (crash: 3) | w (J: 5) |
| clip `0x210`, controller channel 0 | r/w (`0xf7`, `0xf8`, `0xf9`, exit `0xff`) | r/w (`0x151`) | - |
| `prone_g_timer` `0x195c` | r/w | - | - |
| `settle_clock` `0x1960`, `settle_time` `0x1964` | w on entry, r/w by the settle | - | - |
| `pelvis_in_air` `0x1910`, `0x15d8` | w (0) | - | - |
| body orientation | r/w (settle) | - | via the turn |
| body momentum / position | board update (1.5) | general path | general path |
| `turned_abs` `0xdc0`, `turned` `0xdc4` | - | - | r/w (entry 0; the turn adds) |
| `fturn_spin_latch` `0x1a05` (lane A's name), `trick_event_*` `0x1818`/`0x1824` | - | - | r/w |
| `steer_cached` `0x15c8`, `steer_abs` `0x15cc` | - | - | r/w |
| classifier fields `0x15b8..0x15d4`, maneuver, lean_max, turn_scale | - | - | r/w |
| stance `0x1dc`, `takeoff_late` `0x16c` | - | `0x16c` r (entry) | stance r (crash code) |
| camera `0x1a44` (+`0x2a0`, `+0x2f8`), session clock `0x71c07c` | r/w (not in the snapshot) | - | - |

## 5. Reads outside the snapshot, and play

None of the three needs a new ORACLE-FED read in the port:

- The clip ends read the controller: `World::timers` in replay, the port's own controller
  in play, as `takeoff.rs` does for states 4 and 2. Lengths from the data (`extra_clips`).
- The state-7 y bound needs the z-only query's solved y: `main_query` already solves it
  (`on_water = false` in state 7); in replay its outputs are the oracle's as for every
  general-path frame.
- **The wave call's two conditions are not in the snapshot**: the camera byte `+0x2a0`
  and the session clock. Play-time rule:
  - the call fires on the first pass with `t / dur > 0.6` of `0xf9`, once per duck dive
    (measured in the binary: the entry's `FUN_004e7040` clears the byte, 1.3);
  - the call then asks for the restart. The port calls `Timeline::next_wave`, whose
    `life_end` applies the game's gate (`infinite || remaining >= 0`, `0x5be040..0x5be060`).
    When the restart happens, the frame goes down the session's respawn path (respawn,
    rerun), as after a wipe-out, plus the settle of 1.4. When it does not, the rider stays
    in 7 and leaves by the clip-end exit of 1.4 when `0xf9` ends;
  - the +5 s penalty and the clock freeze are rules on `remaining` (1.7).
  Replay uses the same rule.
- The respawn position needs record N+1's wave (marker `0x33`, WAVEDATA): the restarted
  wave's, as in LIMITS.md 4.1.

## 6. Verification

`python tools/compare/checks/extra/check_extra.py [files] [--cache DIR]` (default: every
`plan5_*.snap`). Detail and misses go to `.superpowers/lane/check_extra.md`.

| figure | value | from N | from N+1 | recordings |
|---|---|---|---|---|
| `0x07` entry next state | 79/79 (2 entries); 4582/4582 no entry | body z, node2 rows, F not held | buttons, marker `0x2b` | plan5_duck_sebastian_1; takeoff_sebastian_1/2, takeoff_wavehouse_1, takeoff_trestles_1 |
| `0x07` next state, clip, timer | 299/299 | state, base, clip, timer, controller | `h` | plan5_duck_sebastian_1 |
| `0x07` momentum | exact | momentum, `forward_local` | `h` | same |
| `0x07` position x/z | max 1.9e-6 | position, momentum, mass | `h` | same |
| `0x07` position y | p95 3.3e-3 (max 5.7e-3); 1.4e-8 with N+1's solved y (ORACLE-FED) | position, momentum | `h` (solved y) | same |
| `0x07` body rows (settle) | p95 6.2e-8, max 1.3e-3, 1 of 298 over 1e-5 (f64 dot; superseded, f32 chain 298/298, CARRIED.md section 1) | rows, settle clock/time, base | `h` | same |
| `0x07` wave-call respawn x/z | 9.5e-7 (1 call; state, clip, x/z only) | controller (`t / dur`) | wave (marker `0x33`, WAVEDATA, box) and `rw_wave + 1` (the restart's own output) | same |
| `0x56` entry | 89/89 to `0x4a`, none to `0x56` | controller, `takeoff_late`, surface point, node z | marker `0x11` | the four take-off files |
| `0x2c` next state | 299/299 | state, base, `turned_abs`, `steer_cached`, classifier fields, stance | buttons, stick; board crash test fed N+1's query (ORACLE-FED) | plan5_spin_sebastian_1 |
| `0x2c` fields (`turned_abs`, `steer_cached`, latch) | 299/299 | the same | stick, `h` | same |
| `0x2c` position / speed | max 1.7e-6 / 1.6e-7 (ORACLE-FED query outputs) | body, turn state | query outputs, `h` | same |

Clip lengths: `extra_clips` on the install (`0xf7` 0x3f955556, `0xf8` 0x3f800000, `0xf9`
0x3f5dddde, `0xff` 0x40e00000, `0x151` 0x3f555556, `0xc`/`0xd` 0x3f800000).

## 7. Not settled

- `0x56` is not recorded: its arm is read, its entry checked only on the negative side.
- The duck dive's clip-end exit (1.4) is not recorded.
- `0x2c`'s J exit, spin crash and class change, and all of `0x2b`, are read, not recorded.
- `FUN_005bdfd0`'s first two calls (`FUN_004ec670`, `FUN_004ec810`, on the global
  `0x6e3078`) are not read.
- The respawned body after the wave call: momentum, y and rows are not modelled (1.4).
- The slerp's dead-zone boundary (1.6) was thought to be decided at x87 precision (an f64 dot
  still misses one frame of 298); the whole f32 chain gives 298/298 (CARRIED.md section 1).
- The acos table (1.6) is read, not discriminated by the recordings.
