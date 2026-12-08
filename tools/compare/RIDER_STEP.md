# The rider update: standing, turning, coasting

What one game frame does to the rider in the four states `fm_ride` lives in:
`0x4a` (stand / coast), `0x1c` and `0x3d` (turning one way or the other) and
`0x32` (the re-pick). Read out of `kspsOLD.exe` (PE timestamp `0x3f40da1b`)
with capstone, and checked against `captures/compare/snap/fm_ride.snap`.
Prose and formulas only. The wave query (`FUN_005c25d0`, `FUN_005c22b0`) is
treated as a black box whose outputs are recorded in the player object; see
`WAVE_QUERY.md`.

Every statement is **measured** (read in the binary, and where it says so,
checked against the recording) unless it is marked *inference*.

Offsets are into the player object `P` unless another base is named.
`M = P+0x36c` is the motion object (the board update's `this`): `M+0x08` is the
body pointer (`P+0x374`), `M+0x9b8` the board node (`P+0xd24`, equal to the
`node2` pointer `P+0xe18` in all 18000 records; the `node2` region is the
node's local matrix at node`+0x0c`, and the code reads the node's world
matrix through the pointer at node`+0x4c`, section 4), `M+0x9c0` points back
to `P`. Body offsets:
`+0x00` mass, `+0x14` velocity, `+0x20` position, `+0x2c` orientation (three
rows at stride 16), `+0x6c` momentum, `+0x80` `h`.

Controls are read with `FUN_004c8c80(id)` (value) and `FUN_004c8ca0(id)`
(edge) through the input manager `0x8cc84c` and the device key `P+0x19f0`;
`FUN_004c8cd0` is the value clamped to [-1, 1]. Ids: `0xcb` stick_x, `0xcc`
stick_y (Up = -1), `0xcd` J, `0xc9` G, `0xce`/`0xcf` F, `0xd1` C, `0xd3` N,
`0xd4` M, `0xd5` KP9, `0xd6` KP7 (`tap_real.InputModel` names).

## 1. Frame order

1. `FUN_00574810`, the main tick, polls every input device
   (`FUN_005972e0`, call at `0x574843`) and then calls `FUN_0050c100`. **Input
   is read once, before anything below.**
2. `FUN_0050c100` calls `FUN_0050fef0` (`0x50c2f8`).
3. `FUN_0050fef0` computes the frame step `h` (the elapsed time, clamped to at
   most 0.1 s, or 1/30 when a flag is set; `0x5100e4..0x51010e`),
   `FUN_004a3390` stores it to `0x6e222c` (`0x510149`), and the session-state
   jump table at `0x510188` sends state 5 (in a surf) to `FUN_00517340(h)`
   (`0x5103c7`).
4. `FUN_00517340`: `FUN_005151a0(h)` first; then the pause test
   (`0x51743a`, SNAPSHOT.md) and the replay test (`0x4ec670`); then
   `FUN_00577840(h, flag)` (`0x5174be`) sets `G_DT` (1/60 when the fixed-step
   bit `0x71c088` is set, else `h`) and advances `G_CLOCK` by it; then
   **the wave tick `FUN_005bb5d0`** (`0x5174c6`; `rw_clock += G_DT` and the
   rest of the `rw_*` globals); then the world update `FUN_005279f0(h)`
   (`0x5174dd`).
5. `FUN_005279f0` calls vtable slot 1 with `h` on the two players
   `world+0x140`, `world+0x144` (`0x52832e`): the player update
   `FUN_004cc3d0` (vtable `0x633880`).
6. `FUN_004cc3d0`, in order:
   - idle timer `0x18e0 += h` (`0x4cc445`);
   - `FUN_004f1c30` (the trick-input matcher) on `P+0xe2c` unless mode `0x34` is 1, 3, 4 or 8;
   - **the state machine `FUN_004d6f30(h)`** (`0x4cc4e6`), section 2;
   - the rotation driver `FUN_004c7e90(P+0x184c, h)` (call at `0x4cc4f2`);
   - **body integration `FUN_004eff90(h)`** (`0x4cc503`, unless mode is 1):
     the RK4 step of FIELD_MAP.md; for the free body this is
     `pos += h * momentum / mass`;
   - **`FUN_004d78b0(h)`**, which runs **the board update** (motion vtable
     `0x6335ec` slot 3 = `FUN_004b2480`, call at `0x4d79e3`, skipped when
     steer_mode `0xd14` is 6) and then `FUN_004d7500`. The board update holds
     **the wave query**, **the momentum update** (forces, integration,
     projection), the placement of the body on the wave, **the orientation
     rebuild**, **the node mirror** and the lean update (section 3).

So within one frame: input, then the wave tick, then the rider's state
handlers, then the body's RK4, then the board update (query, momentum,
placement, orientation, mirror, lean).

**The wave ticks before the rider.** The step from record N to N+1 sees the
wave globals of record N+1. Measured: the query's water velocity `x`
equals `-rw_rate` of record N+1 on every pair where `rw_rate` changed (3284
pairs in `fm_ride`, 4498 in the coast recording), and equals `rw_rate` of
record N on none. The step also uses N+1's inputs and `h` (SNAPSHOT.md); the
account below, run that way and fed the recorded query outputs, matches every
riding pair (section 6).

## 2. The state machine

### Driver `FUN_004d6f30(h)`

Once per frame: `0x15dc += h` (sm_clock); clears `0x1844` (frame-done byte),
`0x1824`, `0x1828`, `0x1913`. Then a loop. Each pass sets `M+0x18`
(`P+0x384`) and `P+0x388..0x390` to 0, then dispatches on mode `0x34`
through the jump table at `0x4d740c` (mode 2 is the riding handler
`FUN_004cf580`). The loop repeats until a handler sets the done byte `0x1844`
(test at `0x4d73c3`). So one frame can **chain** several states: a handler
that changes the state without setting done is followed, in the same frame,
by the new state's handler. A mode out of range sets state `0x4a`, mode 2 and
ends the frame.

### Prologue of `FUN_004cf580`, run on every pass

In order:

- `FUN_004d6110(0)`; `0x38 := mode`, with resets when the mode changed.
- `0x15b0 := 1`; `FUN_004b2250(M)`.
- State-`0xe` (barrel) entries and exits gated on F and on
  `dot(body velocity, P+0xe0c) > -1.1`: `0xe -> 0xf`, `-> 0xe` (it loads
  `[ESI+0x2c]` at `0x4cf93f` and compares with `0xe` at `0x4cf946`; part of
  the jump test below). Not reached in `fm_ride`.
- `FUN_004cf440`: trick requests, only with `0x1827` set (state `0x2e`,
  `0x5f`). State `0x47` with trick `0x15` goes to `0x48`.
- `FUN_004cdc80`: when not airborne and zone `0xdb4` is one of 7, `0x10`, 8,
  2, `0xf`: state `0x57`, mode 2.
- Upside down (the board node's up axis `y < 0` — `(0,1,0)` through the
  node's world matrix at `0x4cfd4e`, not its forward axis — and normal
  `0xd64 < 0`; corrected in Task 5): in zones 1,
  `0xf`, 9, `0x10` a crash with code `FUN_004b1830(0)` through
  `FUN_004b0520`; elsewhere, unless the state is `0xe`, `0x57`, 2 or the
  `0x35`/`0x14` flag is set, state `0x58`, mode 6.
- `0x1a04` set: state `0x24`, mode 2.
- **Jump test** (`0x4cf7b7`, `0x4cf9e8`; read in Task 5, not ported): on an
  F release (F changed and F not held), with G and J not held,
  `0x15d8 == 0` and the state not 2 or `0x57`, plus the flags decoded in
  TAKEOFF.md 5.3 (`bl` at `0x4cf79a`, `[esp+0x1b]` at `0x4cf933`, `cl` =
  `FUN_004b2250` at `0x4cf737`), the state becomes `0xe`. The jump test
  (`0x4cf7b7..0x4cfab6`) runs before `FUN_004cf440` (`0x4cfb05`),
  `FUN_004cdc80` (`0x4cfd39`), the upside-down test (`0x4cfdd7`) and the
  `0x1a04` test (`0x4cfde4`). Seen on 26
  `0x4a` pairs of the coverage trials.
- `FUN_004d9790` (zone 9).
- `rw_life - rw_clock < 2.5`: crash, code `0xc` (the wave ends).
- `0x1848 += h` on every pass, reset to 0 while `stick_y < -0.85`. Measured:
  over 13712 riding pairs `0x1848` rises by exactly (number of passes) x `h`,
  which confirms the 1-, 3- and 4-pass chains below.
- Dispatch on `state - 2` through the byte table `0x4d46c8` and the dword
  table `0x4d45e4`. Arms: `0x4a` at `0x4d00c7`, `0x1c` at `0x4d3c94`, `0x3d`
  at `0x4d3b92`, `0x32` at `0x4d0f8b`, `0x2d` at `0x4d1954`, `0x33` at
  `0x4d18cf`.

### Helpers

- **bucket** `FUN_004cd180(x)`: 0 for 0; 1 for (0, 0.25), 2 for [0.25, 0.75),
  3 for >= 0.75; negatives mirrored to -1, -2, -3.
- **lean step** `FUN_004cd220()`: `v = 9 * lean / (lean_max * pi/180)` with
  lean `0xd20` (= `M+0x9b4`) and lean_max `0x448` (= `M+0xdc`, through
  `FUN_004b5e60`); then `v + 1` if `v > 0` else `v - 1`, truncated toward 0,
  clamped to [-9, 9].
- **steer cache** `FUN_004cd8a0()`: `0x15c8 := clamp(stick_x)`,
  `0x15cc := |0x15c8|`.
- **is-trick** `FUN_004aef70()`: maneuver `0xdd4` in 7..`0xd`.
- **classify** `FUN_004cd8c0()`:
  1. `0x15d0 := 0x15d4`; `0x15d4 := zone`; `0x15bc := 0x15b8`.
  2. Class `0x15b8` by priority: G with (F edge, or stick and F) -> 5; G -> 2;
     J edge, or stick and J -> `0xe`; `0x1913` -> 7; C edge, or stick and C ->
     `0xf`; F edge, or stick and F -> 4; `stick_x != 0` -> 1; otherwise
     unchanged. ("stick" means `stick_x != 0`.) Then `0x1913 := 0`.
     - **"Edge" is a change, not a press** (Task 5). `FUN_004c8ca0(id)`
       calls `FUN_005974f0` -> `FUN_00597640`, which thresholds the
       device's current value (vtable `+0x14`) and its previous poll
       (`+0x18`) at 0.75 and returns the sign of the difference; the caller
       tests it for nonzero. So a release counts too. Measured: with
       press-only edges, 52 `0x1c`/`0x3d` pairs of the coverage trials go
       to `0x32` on the frame C is released; with change edges, none.
     - The value read `FUN_004c8c80` is the current poll; record N+1's
       buttons are the current poll and record N's the previous one (a
       one-frame lag made 0x1c/0x3d/0x4a worse, not better).
  3. *Left zone `0xe`* means `0x15d0 == 0xe`, `0x15d4 != 0xe`, not is-trick,
     and class not 4 or 5. If the class equals `0x15bc` and the rider has not
     left zone `0xe`: `0x15c0 := 0`. Otherwise (**class changed**):
     maneuver `0xdd4 := 0`, lean_max `0x448 := M+0x34` (45),
     turn_scale `0x44c := M+0x38` (4), `0x15c0 := 1`.

  Measured: without the left-zone-`0xe` rule 34 pairs of `0x1c`/`0x3d` ->
  `0x32` are mispredicted; with it, none.

- **turn** `FUN_004aefb0(dir, amount, h, rate_k)` (rate_k is 4.5 from every
  riding caller). Reads steer_mode `0xd14`, turn_rate `0xdd8`, turned
  `0xdc4`, turn_scale `e0 = 0x44c`, maneuver, zone, the body momentum and
  mass; writes `0xd18 := amount` (0 if airborne), `0xd1c := rate_k`,
  `0xd14`, `0xdd8`, `0xdc0`, `0xdc4`, and the body orientation.
  - Wiped (`M+0xa08`): return. Mode 7 has its own linear branch (not
    reached here).
  - If `steer_mode != dir`: `turned := 0`, `0xdc0 := 0`.
  - `amount == 0`: `steer_mode := 0`, `turn_rate := 0`, return.
  - `k = 1.5` if `0.3 * |momentum/mass| > 1.5`, else 1; `k = 1` when
    is-trick; `k = 1.35` when maneuver is 4 or 5.
  - **Ramp** (`|turn_rate| < 50` and not is-trick): for dir 4 the amount is
    negated and the rate zeroed if steer_mode was 5; for dir 5 the rate is
    zeroed if steer_mode was 4. If `|turned| <= 8.2` or the rate is 0,
    `rate += 300 * amount * h`, otherwise `rate := sign(rate) * 100`. Clamp to
    `±21 * k * e0`. If `|turned| < 8.2` and zone is 5, `0xb` or `0xc`, the
    rate is multiplied by 1.3 and **stored**.
  - **Snap** (otherwise): `rate := 2000 * e0 * B * k * amount / 60`, with
    `B` the per-beach `0x66a274` (0.6 at Sebastian; written by `FUN_004add10`
    at `0x4add85`); `rate := 100` if `|turned| > 8.2`, maneuver not 4 or 5
    and not is-trick; negated for dir 4. In zones 5, `0xb`, `0xc` the angle
    (not the stored rate) gets a further x1.3.
  - `angle = h * rate * pi/180`. The orientation rows become
    `R0' = c R0 + s R2`, `R1' = R1`, `R2' = -s R0 + c R2`
    (`c = cos angle`, `s = sin angle`): a rotation about the up axis
    `0x6e7030 = (0,1,0)`, applied on the left.
  - `steer_mode := dir`, `turned += angle`, `0xdc0 += |angle|`.

### State `0x4a` (handler `0x4d00c7`): stand / coast

Writes maneuver `0xdd4 := 1`, lean_max `0x448 := M+0x3c` (52), turn_scale
`0x44c := M+0x40` (6), base_state `0x30 := 0x4a`; animation clip choice
(`0x210`, the pump clip `0xfa` when `stick_y < -0.85`; no effect on the
state). C held: `M+0x18 := 0.05 * M+4`. Transitions, in order:

1. **-> `0x47`** if the board faces the break the right way (board node
   `row2.x < 0` agrees with the level's break flag `0x6e9910[level]`, i.e.
   flag set and `x < 0`, or flag clear and `x >= 0`) and `FUN_004cd270()` is
   true (zone not `0xa` or 4; zone 9 only if `FUN_004da5c0`) and
   `stick_y > 0.85`. Chains.
2. **-> `0x23`, mode 5** if J is held. Chains into the other mode.
3. If `0x1913 == 0` and `stick_x == 0`: **stays `0x4a`**; turn(4, 0, h, 4.5),
   which zeroes steer_mode and turn_rate (and turned, if steer_mode was not
   4); frame done.
4. Otherwise **-> `0x32`**, and `0x32` runs in the same frame.

### State `0x32` (handler `0x4d0f8b`): the re-pick

classify; base_state `:= 0x32`. Then by class: 2 -> `0x26`; 5 -> `0x31`;
4 -> `0x30`; `0xe` -> `0x2f` (mode 5); 0 -> `0x33`; 1 -> `0x2d`; `0xf` ->
`0x27`; any other -> `0x2e`. Always chains; `0x32` itself never ends a
frame, it is only seen in a record because `0x1c`/`0x3d` set it and then
finish the frame (below). In `fm_ride` the class is 1 (stick held) or 0.

The two pick states that `fm_ride` reaches:

- **`0x2d`** (`0x4d1954`), class 1: base_state `:= 0x2d`. If `stick_x == 0`
  -> `0x4a` (chains). Otherwise maneuver `:= 1`, lean_max `:= M+0x3c`,
  turn_scale `:= M+0x40`, `0x15c8 := clamp(stick_x)`, lean step
  `0x15c4 := FUN_004cd220()`, clip choice, and **-> `0x1c` if
  bucket(`0x15c8`) < 0, else `0x3d`** (chains).
- **`0x33`** (`0x4d18cf`), class 0: the same, with maneuver 0, lean_max
  `M+0x34`, turn_scale `M+0x38`, and `0x15c4` not refreshed.

The other pick states (read in Task 5; the class comes from buttons). All
first test `stick_x`: 0 -> `0x4a` (`0x4d43f0`, chains). Then they set
maneuver `0xdd4`, lean_max `0x448` and turn_scale `0x44c` from their own
pair, `0x15c8 := clamp(stick_x)`, choose a clip, and pick by
bucket(`0x15c8`) < 0:

| state | handler | class | maneuver | lean_max, turn_scale | lean step `0x15c4` | left / right |
|---|---|---|---|---|---|---|
| `0x26` | `0x4d101f` | 2 (G) | 2 | `M+0x44`, `M+0x48` | written | `0x1c` / `0x3d` |
| `0x27` | `0x4d1ad3` | `0xf` (C) | `0xf` | `M+0xac`, `M+0xb0` | written | `0x1c` / `0x3d` |
| `0x30` | `0x4d11a7` | 4 (F) | 4 | `M+0x54`, `M+0x58` | not written | `0x29` / `0x2a` |
| `0x31` | `0x4d10c4` | 5 (G+F) | 5 | `M+0x5c`, `M+0x60` | not written | `0x2b` / `0x2c` |

`0x2e` (`0x4d1c50`, any other class) was not read. `0x2f`, `0x23`, `0x1d`,
`0x3e`, `0x4c` and `0x4e` have no arm in this table (they fall to the
return at `0x4d30ce`): they belong to mode 5's handler, `FUN_004ce8a0`.

### States `0x1c` (`0x4d3c94`) and `0x3d` (`0x4d3b92`): turning

`0x1c` is stick left (turn direction 5), `0x3d` stick right (direction 4).
base_state `:=` the state. Transitions, in order:

1. J held: -> `0x1d` (from `0x1c`) / `0x3e` (from `0x3d`), mode 5.
2. Class 2 and G **not** held (released): class `:= 0`, -> `0x32`
   (`jp` at `0x4d3be1`/`0x4d3ce3` skips the arm when G is nonzero;
   corrected in Task 5).
3. With `b = bucket(0x15c8)`, **the previous frame's cached stick**:
   `0x1c` with `b >= 0`, or `0x3d` with `b <= 0`: -> `0x32`.
4. Else, if `FUN_004cd220()` differs from the stored lean step `0x15c4`:
   -> `0x32`.
5. Else classify; then `M+0x18 := 0.5 * M+4` when global `0x6ee590` is set
   (that branch also copies the constant `0x669f30`, 0.5, to `0x6ecf1c`;
   `0x4d3c1e`/`0x4d3d2a`) or the class is `0xf` or 1 (the constants
   `0x669f2c`/`0x669f34`, both 0.5); and if class_changed `0x15c0` is set:
   -> `0x32`.

Then **whatever the outcome of 1-5** (the J exit of 1 jumps to this tail: `0x1c` `0x4d3cbe` -> `0x4d405d`; `0x3d` `0x4d3bbc` -> `0x4d3c64`): steer cache (`0x15c8`, `0x15cc` from
this frame's stick), turn(5 for `0x1c` / 4 for `0x3d`, `0x15cc`, h, 4.5),
frame done. So a frame can end in `0x32` with the turn already applied, and
the next frame's `0x32` re-picks.

**Why `0x32` appears every 1-2 frames:** while the lean ramps toward its
target, `FUN_004cd220` crosses the next integer step within one or two
frames; each crossing sends `0x1c`/`0x3d` to `0x32`, whose next frame
re-picks through `0x2d`, which stores the new step. Measured run lengths of
`0x1c`/`0x3d` between `0x32` records: 876 of 1, 486 of 2, 136 of 3, a tail
beyond. Measured causes of `0x1c`/`0x3d` -> `0x32` in `fm_ride`: lean step
changed 1056 (`0x1c`) + 904 (`0x3d`); cached stick of the wrong sign (stick
released) 256 + 143; class changed (all leaving zone `0xe`) 30 + 4.

### Fields read and written, per state

| state | reads | writes |
|---|---|---|
| `0x4a` | `stick_x`, `stick_y`, J, C, `0x1913`, zone, break flag, board node `row2.x`, `M+0x3c`, `M+0x40`, `M+4`, then turn's reads | `0xdd4`, `0x448`, `0x44c`, `0x30`, `0x2c`, `0x210`, `M+0x18` (C), turn's writes when staying |
| `0x32` | classify's reads | `0x15b8`, `0x15bc`, `0x15c0`, `0x15d0`, `0x15d4`, `0x1913`, on change `0xdd4`/`0x448`/`0x44c`; `0x30`, `0x2c` |
| `0x2d`/`0x33` | `stick_x`, lean `0xd20`, `0x448`, `M+0x34..0x40` | `0x30`, `0xdd4`, `0x448`, `0x44c`, `0x15c8`, `0x15c4` (`0x2d` only), `0x2c`, clip |
| `0x1c`/`0x3d` | J, G, `0x15b8`, `0x15c8` (old), `0x15c4`, `0xd20`, `0x448`, classify's reads, `0x6ee590`, `M+4`, then turn's reads | `0x30`, `0x2c`, classify's writes, `M+0x18`, `0x15c8`, `0x15cc`, turn's writes |
| every pass | `0x34`, `0x38`, `0x1a04`, zone, normal `0xd64`, board node, `rw_life`, `rw_clock`, `stick_y` | `0x38`, `0x15b0`, `0x1848`, `M+0x18`, `0x388..0x390` |
| every frame | | `0x15dc`, `0x1844`, `0x1824`, `0x1828`, `0x1913`, `0x18e0` |

Other exits seen from the four states in `fm_ride`: **-> `0x54`** (crash,
10 pairs: 9 from `0x4a`, 1 from `0x3d`), from the board update's crash test
(section 3.1) with codes 8 (zone 9 -> `0xf`) and `0xc` (zones 9, `0xa`); and
**-> `0x24`** (3 pairs) from the prologue's `0x1a04` test. `0x1a04` is 1 in
record N in each, set when `M+0x104` (`P+0x470`) was 1 in record N-1.

## 3. Board update: position, momentum, orientation, lean

`FUN_004b2480` (general path, steer_mode not 2, 6 or 8) runs after the
handlers and the RK4. It writes all four outputs of the frame: position,
momentum, orientation and lean. The parts are listed in the order the code
runs them.

### 3.1 Query and placement point

1. **Request point.** `offset = (0, 0, 0.2) * R'`. The constant
   `0x6e2b28` is taken through `R'`, the body orientation **after** this
   frame's turn. Then `request = p + offset`, where `p = pos(N) + h *
   momentum / mass` is the RK4 position. If the request lies outside the
   wave extent (`0x6840b4..0x6840c0`), the code uses flat water instead
   (`FUN_005b71b0`/`FUN_005b71c0`, zone 2).
   - Static image: the extent reads ±2.
   - Measured: all 17999 rider records lie outside that box (x
     -6.21..72.38, z -8.55..9.51). They carry wave zones (11: 5818, 3:
     3857, 14: 3630, 6: 1664, 9: 1503, 15: 848, ...) and never the
     flat-water zone 2.
   - So the extent is rewritten before the ride. No store to these
     addresses was found. *Inference*: a block copy at level load writes
     them, the same four floats as the level box (below).
2. **Query** `FUN_005c25d0` (`0x4b2b08`), then `FUN_005c22b0` (`0x4b2bdf`).
   This is a black box (WAVE_QUERY.md). Its outputs are recorded in `P`:
   - solved point `0xcfc`
   - normal `n` `0xd60`
   - zone `0xdb4`
   - water velocity `w` `0xd54`
   - `surface_point` `0xdf4`

   Measured on the 13712 riding pairs: `solved - request` lies along `n`.
   The part in the tangent plane is at most 3.7e-6. The part along `n`
   has median 5.5e-3 and max 9.0e-2.
3. `height = request.y - solved.y` (`0x4b2c9e`). If `height >= 0.05` the
   board is airborne (`M+0xe8 := 1`) and the lift does not apply. It is
   still placed, and airborne reset to 0, unless the state is `0x58`,
   `0x59`, 1, `0x12`, `0x25`, `0xb` or `0xc` (`0x4b300c..0x4b30d2`;
   corrected in Task 5: it read "and is not placed").
4. **Lip routine `FUN_004b1ed0`** (`0x4b2cdc`).
   - **Gate.** The routine runs only when all of these hold:
     - zone is 5, `0xc` or 0;
     - grounded;
     - mode is not 1, 3 or 4;
     - state is not `0xe`, 7, `0x57` or 2.
     - The crash test is also skipped in state 7 (`0x4b2cc8`).
   - **Quantities.**
     - `dz = normalize(z - (z.n) n)`, where `z = (0,0,1)`.
     - `node` = the board node's world translation (`*(node+0x4c)+0x30`).
     - `dproj = (node - surface_point) . dz`.
     - `q = surface_point - node`.
   - **Proceeds** when:
     - `dproj > -0.2` (`0x668300`) or the zone is 0; and
     - `q.z <= 4` (`0x62e328`).

     With global `0x6ecee4 != 0`, the first condition also needs byte
     `P+0x15d8`. That byte is 0 in all 18000 records, and `0x6ecee4` is 0
     in the static image.
   - **What it does when it proceeds:**
     - In zone 0 with `dproj > 0` only (`0x4b2120..0x4b21f8`):
       `q *= 4 * 0.15 = 0.6` — the factor is 4 (`0x62e328`) in zone 0, else
       1 (`0x62e2a8`), times 0.15 (`0x6682fc`) — then the board node's local
       translation (`FUN_00416880` on node`+0xc`) and the body position
       (`0x4b21e8`) become `node + q`. Zone 0 does not occur in `fm_ride`;
       it does in the newer corpus (32 such moves in the Task 5 scoreboard
       run).
     - Always: **writes `momentum.z := -10 * |q.z|`** (`0x631e98`,
       `0x4b2229`), before any force, with `q` as scaled above.
     - If the zone is 0, restores it from `zone_prev`.
     - Returns 1, and **the crash test below is skipped**.
   - Measured: the momentum write fires on 44 of the 13712 riding pairs
     (zones 5 and `0xc`). Example 4 in section 6 is one of them.
5. **Crash test** `FUN_004b0dd0` (`0x4b2cf8`), a switch on zone (tables
   `0x4b11dc`, `0x4b11c4`):

   | zone | outcome |
   |---|---|
   | 0 | code `0xc` (`0x4b0f35`) unless the state is `0x57` |
   | 1 | `FUN_004b1830` (`0x4b1126`), always a crash with its code |
   | 2 | code 0 (`0x4b0f6f`) unless the state is `0x57` |
   | `0xf`, `0x10` | code 8 (`0x4b0f52`) unless the state is `0x57` |
   | above `0x10` | code 0 (`ja 0x4b0f6f` at `0x4b0e10`) |
   | 3, 5..`0xd` | `0x4b0e31`: respawn clock, then the timer and the marker check below |
   | 4, `0xe`, and 0/2/`0xf`/`0x10` in state `0x57` | `0x4b0e71`: the timer and the marker check below |
   | airborne | `FUN_004ab790` (`0xc`) |

   Read in the fix wave (`0x4b0dd0..0x4b1137`); `ebx` is the mode at entry:
   - **Respawn clock** (`0x4b0e31`, zones 3, 5..`0xd` only): when the state
     is `0x55` and `M+0xa44` (`P+0xdb0`) is below 0, base_state := `0x55`,
     state := `0x4a`, mode_copy := mode, mode := 2. Then `M+0xa44 -= h`
     (`0x4b0e61`).
   - **Riding-backwards timer** `M+0xa38` (`P+0xda4`). Backwards means the
     entry mode is 2 or 5, `momentum . c < -0.96` (`0x63363c`; `c` is the
     heading `M+0xc`, the momentum is not normalised) and `P+0x15d8 == 0`
     (`0x4b0e71..0x4b0eb8`).
     - Backwards and `w . c > 0` (`0x4b0ebe..0x4b0ee7`; `w` the water
       velocity): `t += h` (`0x4b0eed`). `t > 1.3 X` (`0x633610`) -> code 9
       (`0x4b0f16`). Else `t > 0.65 X` (`0x633020`) -> state `0x53`,
       base_state := old state, mode_copy := mode, mode := 2 (`0x4b0fa0`);
       then if F (`0xce`) and `stick_x` are both nonzero, state `0x30`
       (base `0x53`, mode 2) and `t := 0` (`0x4b0fb3..0x4b1018`).
     - Otherwise (`0x4b1024`, or `0x4b10bd` when not backwards): `t -= h`;
       below 0 it is set to 0 (`0x4b1045`). Else, in state `0x53` with
       `t < 0.65 X` (`0x4b10e4..0x4b1103`): state `0x4a`, base `0x53`,
       mode_copy := mode, mode := 2.
     - `X` is `[0x66a26c]` = 1.0 (section 4). Measured: `0x53` starts at
       0.65 s of riding backwards.
   - **Behind marker `0x2f`** (`0x4b1051..0x4b10a9`), entry mode 2 or 5:
     `(pos - marker[0x2f]) . A < 0` with `A = M+0xa94` -> code `0xc`. `pos` is
     the body position (the RK4 position at this point).

   - A crash calls `FUN_004b0520(code)` -> `FUN_004d8db0`, which sets state
     `0x54` and mode 3. Steer_mode 8 (and airborne 1) is set only by the
     launch `FUN_004b07c0` that `FUN_004b0520` calls next (`0x4b0bc3`); the
     codes without a launch (`0xd..0x14`) keep their steer_mode (LIMITS.md
     section 3.1). The board update returns **before** the momentum and
     placement steps only when steer_mode is then 8 (`0x4b2d56`); otherwise
     it continues on the general path, wiped.
   - Measured on the 10 crash pairs: position(N+1) is exactly the RK4
     position, airborne is 1, steer_mode is 8.
6. **Placement point** (`0x4b300c..0x4b30d2`): `local = solved - offset`.

### 3.2 Momentum

The board update builds a force `F` and integrates the momentum itself.
The body's RK4 only moves the position. Here `m` is the mass (1 in every
record) and `v = momentum / m`, read **after** the lip write of 3.1 step 4.
The beach constants come from SYSTEM.ST2 (section 4).

The force has these terms, all on the riding path (grounded, mode 2):

1. **Gravity** `-g * m * y`, with `g` = the beach gravity `0x6e9928` (61 at
   Sebastian) times 1.
   - Other factors exist but are not reached in the riding pairs:
     - 20 x 0.72 when the board was airborne the frame before;
     - 0 in state 7;
     - 5 in mode 4.
2. **Lift** `+|u.y * g * m| * u` (`0x4b2dfc..0x4b2ea4`). It applies when
   `height <= 0.05` and `n.y > 0`.
   - `u` is the board node's up axis (row 1). It is read from the node's
     world matrix through the pointer at node`+0x4c` (section 4).
   - In the snapshot `u` equals row 1 of the `node2` region of record N.
3. **Push** `+k_push * p * c`.
   - `c = (0,0,1) * R'` is the heading. It is stored at `M+0xc` (`P+0x378`).
   - `p = M+0x18` (`P+0x384`) is the handler's push. The driver zeroes it
     on every pass. It becomes `0.5 * M+4` = 8.5 when `0x1c`/`0x3d` take
     the classify path with class 1 or `0xf` (section 2). It is written
     through `FUN_004d4730`.
   - `k_push` is 1. It is 3 (4.5 with maneuver `0xf`) when `bl` holds.
   - `bl` means: zone is `0xa`, or zone is 9 and `FUN_004da5c0` is false.
     `FUN_004da5c0` is true when marker `0x28`'s z is at most the board
     node's world z.
   - Measured: `p` matches recorded `P+0x384` on every riding pair.
4. **Boundary push** `FUN_004b4e50`. It compares the placement point with
   the level box less a margin of 1, using two distances built from
   markers `0x38`/`0x39`:
   - Within `dmx` of the x-min side: `+(25 - dmx) * x`.
   - The mirror case on the x-max side.
   - Within `dmz` of the z-min side: `+(25 - dmz) * z`.
   - Only the z-min side fires in `fm_ride`, on 9 pairs (zone `0xa`, frames
     58127..58135).
   - *Inference* (fitted): box z-min -13.55, which is the beach grid's own
     value, and `dmz` = 6.885. Both are ORACLE-FED in the game.
   - Task 5 read the whole routine: box inset 1 on both axes; push
     magnitude `25 - d` where `d` is the distance of the marker's side
     (`0x38`/`0x39` give min/max x and z) from the inset box; x-min, else
     x-max (negative); z-min, else z-max (negative). The markers come from
     the grid (below), so `dmz = |-5.6625 - (zlo + 1)|` = 6.8875 at
     Sebastian, matching the fit.
5. **Relative velocity** `vr = v - w`, then `vr.x += 0.5 * w.x` (mode not 4).
6. **Keel** `-K * L74 * (vr - (vr.c) c)`.
   - `K` is 7.2.
   - `L74` is 1, or 0.22 when the maneuver is 4/5 or `bl` holds.
   - Clamped to `L74 <= 0.95 / (K h)`.
7. **Drag** `-D * L60 * vr`.
   - `D` is 0.25.
   - `L60` is 0.22 when `bl` holds. Otherwise it is the marker ramp:
     - `r . A > 0` gives `L60 = 1 + 15 * (r . A) / (Delta . A)`;
     - otherwise `L60` is 1.
   - `r = p - marker[0x1b]`, with `p` the RK4 position.
   - `Delta = marker[0x1d] - marker[0x1b]`.
   - `A` is `M+0xa94` (`P+0xe00`, in the snapshot; constant
     (-0.9991229, 0, 0.0418733) in `fm_ride`).
   - The ramp is skipped when the maneuver is 4/5, or when `break_active`
     (`P+0x474`) is set with `break_mode` (`P+0x478`) 4 or 5.
   - Clamped to `L60 <= 0.95 / (D h)`.
   - *Inference* (fitted): `marker[0x1b] . A = -3.7259`, `Delta . A =
     27.785`. Task 5: the markers are built at level load by
     `FUN_005bcda0` (called from `0x5bbabb`) from the `.WAVE` grid, and
     the rebuild reproduces the fitted values (section 4).
   - Measured: the ramp is active on 3309 riding pairs.
8. **Pump** `-pump * sign(stick_y) * c` when `c.y <= 0`, `stick_y != 0`
   and the mode is not 4. Pump is 0.5. Not exercised: `stick_y` is 0 on
   every riding pair.
9. **Forward assist.** In zone 4 or `0xe` with mode 2 or 5, `+5 * z`.
   Otherwise, when `R'` row 1 `. y > 0.966` and the mode is not 4, `+z`.
   - Measured: the `+5` case fires on 1499 pairs, the `+1` case on 2648.
9a. **Maneuver 7** (the snap, `0x14`/`0x35`, FACETRICK.md 4;
   `FUN_004b2480` `0x4b3bef..0x4b3c33`): when `M+0xa68` (`0xdd4`) is 7,
   `F.x := 0`; the body's momentum z (`body+0x74`) `:= 0` when it is above
   0 (`0x62e2b0`); `F.z := 0` when it is above 0. Then item 10.
   - Measured: with it, every `0x14`/`0x35` pair of `plan7_face_seb_up`,
     `_seb_up2` and `_tre_up` steps with pos and speed error below 1e-5 on
     the played row (`face::tests::snap_pairs_exact`); without it, speed
     p95 is 0.09-0.10.
10. `+ M+0x1c..0x24` (zero in every record).
11. If the lip routine returned 1: `F.z := min(F.z, 0)` (`0x4b3c40`).
12. **Scale** `F *= stat * S` (`0x4b3c79`). `F` is the single accumulator
    `esp+0x10` that gravity (`0x4b286e`), the lift and the push started, so
    all terms are scaled. An airborne board jumps from `0x4b30de` past the
    scale to `0x4b3cb2`: its gravity is not scaled.
    - `stat = FUN_004c8d20(1)`, which returns `P+0x19f8` (0.93 in the
      snapshot).
    - The routine adds `(1 - 0.85) * 0.1` when `FUN_004f6e00(P+0x1568)` is
      true. That was not observed.
    - `S` is the beach scale `0x66a270`, 0.65.
13. **Integrate** `momentum += h * F` (`0x4b4094..0x4b40d6`). State 7's
    branch (`0x4b3297`/`0x4b3328`) comes before mode 4's (`0x4b347c`) and
    skips the integration (`0x4b4094 -> 0x4b40d9`), the projection, clamp
    and rebuild (`0x4b40e1`/`0x4b40f2`); it places `y := min(rk4.y, point.y)`
    instead of the clamped placement (`0x4b4b2e..0x4b4b4e`).
14. **Project** onto the wave surface, keeping the speed
    (`0x4b4100..0x4b422e`):
    `momentum := |momentum| * normalize(momentum - (momentum . n) n)`.

Other direct momentum writes exist but are not on the riding path:
- landing in states `0xb`, `0xc`, `0x59` or 1 does `momentum.y *= 0.25`, but
  only when the landing test passes; state `0x59`'s test returns 0 at once
  (`0x4b1a13`), so it always takes the 0.25 (`0x4b2fdf`);
- states `0x47`, `0x48` and `0x4e` have their own path;
- mode 7 has its own path.

### 3.3 Position

- `local` (3.1 step 6) has x and z clamped to the level box with margin 5
  (`FUN_005c2760`, `0x4b4231..0x4b4323`). A clamp on x (`0x4b42d0`) or on
  z (`0x4b431c`) also clears both ok bytes, `M+0x98c` (`P+0xcf8`, the second
  query's) and `M+0x98d` (`P+0xcf9`, the main query's), so the next frame's
  queries start cold.
- Then **`body+0x20 := local` at `0x4b4c12`** (a 3-float copy). This is
  **the direct position write**: the body ends the frame on the solved
  point, not where the RK4 left it.
- The difference `request - solved` lies along the normal (3.1 step 2).

### 3.4 Orientation

The block at `0x4b4323..0x4b4b18` rebuilds the body orientation from the
wave. It runs unless the state is `0x57` or 7, or the zone is 7.

1. **`lean_integral`** `M+0xa70` (`P+0xddc`) `+= |amount| * lean_max *
   pi/180 * h / 0.4` (`0x4b43b7..0x4b440e`).
   - `amount` is `0xd18` (the turn amount); `lean_max` is `0x448`.
   - It is set to 1 on landing (`0x4b2ec9`).
2. **Blend weight** `t = max(|lean(N)| / lean_integral, 0.5)`, using
   `0x62e3b4` = 0.5. `t` is 0.5 when `lean_integral` is 0.
   - Measured: `t` is 0.5 on every riding pair. `lean_integral` runs from
     1 to 74.9 and `|lean|` stays below half of it.
3. **Up vector** `U = t * n + (1 - t) * (0,1,0)` (`0x6e7030`).
4. **Second query** `FUN_005c25d0` (`0x4b4595`, record `M+0x11c`). The
   request is `local + (0, 0, 0.5) * R'` (the immediate 0.5 at `0x4b437a`).
   - Outputs: `query2_point` `s2` (`P+0xd08`) and its ok byte (`P+0xcf8`).
     This is a black box, ORACLE-FED.
   - Measured: `s2` lies within 4.7e-5 (median) of the request in the
     tangent plane, max 0.037.
5. **Forward** `F = normalize(s2 - local)`.
   - **Fallback** to `R'` row 2. It is used when either:
     - the counter `M+0xec` (`P+0x458`) is >= 0, `F . row2 < 0.866`,
       `row2.y < 0`, `F.z > 0` and the zone is not 7; or
     - `|F . n| > 0.99`.
   - The counter is set to 0 when the previous frame was airborne. It
     counts up to 15, then becomes -1.
   - Measured: the fallback never fires in `fm_ride`.
6. **Basis.** `X = normalize(U x F)`, `Y = F x X`. `FUN_004b0750` stores
   the rows `[X, Y, F]` into `body+0x2c`.

So **`R(N+1)` does not come from turning `R(N)`**. `R'` (the turned
matrix) feeds only the offset, the heading `c`, the second query's
request and the fallback. The stored orientation is then rebuilt from `n`,
`s2` and the placed position.

### 3.5 Node mirror and lean

1. **Node mirror** (`0x4b4bb8..0x4b4c02`): `FUN_0048f4b0` on the board
   node, and `FUN_004b4d60` for the translation.
   - Measured:
     - `node2` translation = body position + `(0, 0.1, 0.2)` in the body
       frame (max error 3.2e-6). From the binary: `(0, 0.1, 0)` is built on
       the stack at `0x4b24ca..0x4b24e0`, `(0, 0, 0.2)` is the global
       `0x6e2b28` set by `0x4ad920`; each is turned by the body rows
       (`FUN_0059a1c0` at `0x4b4b65`/`0x4b4b97`), added to the position
       (`FUN_004b4d30`) and handed to `FUN_004b4d60` (`0x4b4c02`). The same
       `0x6e2b28` is the request offset of 3.1 (`0x4b2496`);
     - `node2` orientation = `Rz(lean) * R`, i.e. `node2` row 1 =
       `sin(lean) R0 + cos(lean) R1`;
     - the rider node translation = `node2` + `(0, 0.61922, 0)` in
       `node2`'s frame. **FITTED**: the rider node is set by the
       animation/skeleton system, not by the rider update, and 0.61922 is
       not in the executable. 6038 of 6056 riding records of
       `query_sebastian_1` read 0.61922 and 18 read 0.6152, so the value is
       probably a pose. `ride.rs` labels it `// FITTED:`.
   - These writes go to the node's **local** matrix at node`+0x0c` (the
     `node2` region).
   - `FUN_004b4d60` then builds the world matrix at `*(node+0x4c)`. If
     node`+0x64` names a parent, it combines with the parent's world
     matrix (`FUN_00599f50`). Otherwise it uses the local matrix itself
     (section 4).
2. **Lean** (`0x4b4c23..0x4b4c8e`):
   `lean(N+1) = lean + (target - lean) * 4.5 * h`.
   - `target = -amount * lean_max * pi/180` for steer_mode 5;
   - `target = +amount * lean_max * pi/180` for steer_mode 4;
   - `target = 0` otherwise.

**`0x4b0146`** belongs to the respawn `FUN_004b0110`: the spawn point plus
±5 / ±20 by break direction, with zero momentum. It runs only when
`wipe_timer` (`M+0xa3c`) has run out, and is not part of a riding frame.

## 4. Reads outside the snapshot (ORACLE-FED)

Everything here must come from outside the snapshot in a port. The first
group is per frame and comes from the wave or the input. The rest is
per-level data.

| what | where | holds | in `fm_ride` |
|---|---|---|---|
| device input | `0x8cc84c`, key `P+0x19f0` | the controls | recorded as the header's stick/buttons (`InputModel`) |
| main query outputs | `FUN_005c25d0` at `0x4b2b08`, `FUN_005c22b0` at `0x4b2bdf` | solved point `0xcfc`, normal `0xd60`, zone `0xdb4`, water velocity `0xd54`, `surface_point` `0xdf4` | recorded in record N+1 |
| second query outputs | `FUN_005c25d0` at `0x4b4595` | `query2_point` `0xd08`, ok byte `0xcf8` | recorded in record N+1; used by the orientation (3.4) |
| zone at the start of the frame | `0xdb4` of record N | the classifier's zone, the lip and crash gates | the previous frame's query output |
| beach constants | SYSTEM.ST2 beach row into the level table `0x6e9910 + level * 0x214`; `FUN_004add10` copies table `+0x0c..+0x20` to `0x6682a4` (drag `D`), `0x6682a8` (keel `K`), `0x6682ac` (pump), `0x66a270` (scale `S`), `0x66a274` (snap `B`). `0x66a26c` is **not** written there (fix wave): no instruction stores to it; it is read at `0x4b0efd`, `0x4b0f83`, `0x4b10ee` and only registered with a tuning slider at `0x4e8f98` (`FUN_004eebf0`, range 0..3), so it keeps its image value 1.0; gravity is table `+0x18` = `0x6e9928` | the force and turn constants | shipped data. Sebastian row fields 9..14: `.25, 7.2, .5, 61, .65, .6`. The static image holds other defaults (0.1, 4, 2.5, 1, 0.6) |
| break-direction flag | `0x6e9910[level]` | `0x4a`'s `-> 0x47` test | shipped (SYSTEM.ST2) |
| level index | `*(0x71bff4) + 0x268` | indexes the level table | 0 (Sebastian) |
| wave extent and level box | `0x6840b4..0x6840c0`, read by `FUN_005c2760` | flat-water test (3.1); placement clamp (margin 5); boundary push (margin 1) | static image ±2; rewritten at runtime (3.1). *Inference*: x [-38, 77.38], z [-13.55, 19.71] from the beach grid; the boundary-push fit agrees on z-min |
| markers | `0x952270 + 32 i` (`FUN_005c2470(i)`) | world points derived from the wave: `0x1b`/`0x1d` drag ramp, `0x28` (`FUN_004da5c0`), `0x38`/`0x39` boundary push, `0x2f` crash check | **Built at level load by `FUN_005bcda0`** (from `0x5bbabb`; Task 5). A record is `(column, row)` then the point at `+8`. `x = index_to_x(map_index(column))`, mirrored through `xlo + xhi` when the wave is flipped; `y`, `z` = the cross-section of the unmirrored line (scale 1, offset 0) at `row`. Records: `0x1b` (11.8, 9), `0x1d` (13, 9), `0x28` (4.6, 9), `0x2f` (3, 3), `0x38` (1.5, 1.25), `0x39` (13.5, 13), the same at every beach. The rebuild equals the recorded `wave2` markers (`ride::tests::markers_match_the_recorded_ones`) and the earlier fits (`marker[0x1b] . A = -3.726`, `Delta . A = 27.786`, `marker[0x28].z = 2.415`, `dmz = 6.8875`) |
| board node world matrix | `*(*(P+0xd24) + 0x4c)` | the lift's up axis `u`, `node` in the lip routine, `0x4a`'s `row2.x` test, the upside-down test | see below |
| globals | `0x6ee590`, `0x6ecee4`, `0x6ecfdc` | `0x6ee590`: the 0.5 push flag of `0x1c`/`0x3d` (it also stores `0x669f30` = 0.5 to `0x6ecf1c`); `0x6ecee4`: the lip routine's `0x15d8` gate | 0 in the static image |
| stat | `FUN_004c8d20(1)`: `P+0x19f8`, plus a bonus when `FUN_004f6e00(P+0x1568)` | the force scale | `P+0x19f8` is in the snapshot (0.93); the bonus at `P+0x1574` is observed (FLIP.md) |
| wave life | `rw_life`, `rw_clock` | the prologue's 2.5 s test | in the `wave` region (not oracle-fed; listed for completeness) |
| animation controller | `P+0x210` and the clip system | clip choice | no effect on state, position, orientation or momentum |
| tuning constants | `.data` `0x669f2c`, `0x669f30`, `0x669f34`, `0x6e2b28`, `0x668300`, `0x62e328`, `0x631e98`; `M+4` = 17; `M+0x34..0x40` = 45, 4, 52, 6 | static; `M+...` are in the player region | — |

**Board node matrix.** `P+0xd24` (= `M+0x9b8`) holds the board node.
It equals the `node2` pointer `P+0xe18` in all 18000 records.

- **Reads.** The handlers and the board update read the node through the
  pointer at node`+0x4c`. Example: `0x4d028e` loads it, then
  `FUN_0059a1c0` turns `(0,0,1)` through it for `0x4a`'s `row2.x` test.
- **Writes.** The `node2` region is node`+0x0c`. That is the **local**
  matrix that `FUN_0048f4b0` and `FUN_004b4d60` write.
- **The world matrix** `*(node+0x4c)` is the local matrix itself, or the
  local matrix combined with the parent's world matrix when node`+0x64`
  names a parent (`0x4b4d7e..0x4b4dc2`).
- *Inference*: the board node has no parent, or its parent is the
  identity. Evidence: using the `node2` region's row 1 for `u`, and its
  translation for `node`, gives momentum exact on every pair (section 6).
- A port should read the world matrix if the node graph is ported.

Fixed vectors, each with a single writer (its static initializer):
`0x6e6814 = (1,0,0)`, `0x6e7030 = (0,1,0)`, `0x6e91e0 = (0,0,1)`,
`0x6e9768 = (0,0,0)`, `0x6e2b28 = (0,0,0.2)`. (rider.rs says `0x6e91e0` has
many writers; only the initializer stores to it by address.)

## 5. One riding frame, as a formula

**Inputs.**
- From the snapshot, record N:
  - the player handler fields, including `lean_integral`;
  - zone(N);
  - body position, orientation `R`, momentum and mass;
  - the board node's up axis `u` and translation `node`.
- Record N+1's `stick_x`, `stick_y` and `h`.
- **ORACLE-FED** (record N+1's query outputs): solved point, `n`, `w`,
  zone, `surface_point`, `s2`.
- The constants and markers of section 4.

The frame assumes no buttons and `stick_y <= 0.85`. (Task 5 ports the
button paths of section 2 too; see "Buttons and the pick states".)

1. Run the state chain of section 2 from state(N). It ends in state(N+1)
   and leaves:
   - `R'` (the turned orientation);
   - steer_mode and the turn amount;
   - the push `p`.
2. `p_rk4 = pos(N) + h * momentum(N) / m`.
3. `offset = (0,0,0.2) * R'`, `request = p_rk4 + offset`, query (ORACLE).
   - A crash (section 3.1 step 5) ends the frame here.
   - Else, with zone 5, `0xc` or 0, apply the lip routine.
4. Momentum: the force of 3.2 from gravity, lift(`u`), push(`p`, `c`),
   boundary, keel, drag(`w`, markers), forward assist, then scale,
   integrate and project on `n`.
5. `pos(N+1) = solved - offset`, with the box clamp.
6. `lean_integral(N+1)`, `t`, `U`, then `s2` (ORACLE), `F`, `X`, `Y`. This
   gives `R(N+1) = [X, Y, F]`.
7. `lean(N+1)` from 3.5.
8. For the next frame: `node(N+1) = pos(N+1) + (0,0.1,0.2) * R(N+1)` and
   `u(N+1) = sin(lean(N+1)) R0(N+1) + cos(lean(N+1)) R1(N+1)`.

**Not found or not covered.**
- The writer of the wave extent / level box (*inference*: a block copy at
  level load).
- ~~The marker values.~~ Read in Task 5 (section 4).
- `FUN_004f6e00`. (`FUN_004b4e50` was read in Task 5, 3.2 step 4.)
- These were read but never exercised, so they are unverified: the
  airborne path (`height >= 0.05`), landing, the orientation fallback, a
  blend weight `t > 0.5`, and the pump.

## 6. Verification and worked examples

**What is predicted, and what is fed.** The pairs are every `fm_ride` pair
N -> N+1 with:
- consecutive frames;
- no `NO_RIDER`, `PAUSED` or `WRITTEN` flag;
- state(N) one of the four riding states.

That gives 13725 pairs. Each run uses record N, record N+1's stick and `h`,
and record N+1's oracle-fed query outputs.

- **The solved point is oracle-fed. So the position is about 99%
  oracle**: the account supplies only the offset `(0,0,0.2) * R'`.
- What the account itself predicts:

| quantity | result |
|---|---|
| next state | 13712 / 13725 from the handlers alone. With the prologue's `zone_exit_pending` test (`0x1a04` set in record N on the 3 pairs that go to `0x24`, and on no other) 13715 / 13725. The 10 misses are the crashes to `0x54` (zones 9, `0xa`, `0xf` of record N+1), which need the crash test's oracle-fed inputs |
| handler fields | `0x30`, `0x15b8`, `0x15c0`, `0x15c4`, `0x15c8`, `0x15cc`, `0xdd4`, `0x448`, `0x44c`, `0xd14`, `0xdd8`, `0xdc4`, `0x15d0`, `0x15d4`, `M+0x18`: exact on all riding pairs |
| request vs solved | differ only along `n`: tangent-plane part ≤ 3.7e-6 |
| RK4 alone as the position | error median 5.5e-3, p99 3.2e-2, max 9.0e-2 (the part the oracle supplies) |
| lean | 13712 / 13712, max 4.3e-8 |
| `lean_integral` | exact on every pair |

On the 13712 riding -> riding pairs, with record N reloaded at every step:

| output | max error | median |
|---|---|---|
| position | 1.9e-6 | 2.2e-7 |
| orientation `R(N+1)` (with `n`, `s2` oracle-fed) | 2.4e-6 | 2.7e-7 |
| momentum (with `n`, `w`, zone, `surface_point` oracle-fed, markers fitted) | 3.0e-5 | 3.8e-7 |

All 13712 pairs are within 1e-4 in every row.

**Multi-frame check.** `R`, momentum, position, lean, `lean_integral`, the
node's up axis and translation, and every handler field are carried from
the prediction. Nothing is reloaded from the recording except the inputs,
`h` and the oracle-fed outputs above.
- Run: 444 disjoint chains of 30 consecutive riding frames (13320 frames).
- Result over all frames, and at the 30th frame of each chain:

| quantity | all frames, max | all frames, median | 30th frame, max | 30th frame, median |
|---|---|---|---|---|
| state mismatches | 0 | — | — | — |
| position | 2.3e-6 | — | 2.0e-6 | — |
| orientation | 2.7e-6 | — | 2.3e-6 | — |
| momentum | 3.8e-5 | 1.8e-6 | 3.8e-5 | 3.1e-6 |
| lean | 2.0e-7 | — | 1.9e-7 | — |

The error does not grow along a chain. The orientation and position are
re-anchored on the oracle-fed surface every frame; the momentum's
projection onto `n` does the same for its normal part.

**Real code.** The shipped `FUN_004b2480` was run under an x86 emulator,
with the queries stubbed from record N+1, the beach constants from
SYSTEM.ST2 and the fitted markers. It reproduces momentum, position and
orientation exactly on the pairs tried (frames 50896, 51270, 51574,
55100).

### Worked examples

All vectors are row vectors, `v * R = v0 R0 + v1 R1 + v2 R2`. Numbers are
the recorded float32 values; small differences in the last digit are
float32 rounding. In every example `m = 1`, `stat = 0.93`, beach `K = 7.2`,
`D = 0.25`, `g = 61`, `S = 0.65`, `M+4 = 17`, `A = (-0.9991229, 0,
0.0418733)`, and `stick_y = 0`. Sums of forces are listed so that each step
can be checked.

**Example 1: coast, `0x4a` -> `0x4a`, frames 51264 -> 51265.**

Inputs:
- `stick_x = 0`, `h = 0.019257817`.
- `pos = (13.5202789, 0.8546557, 6.7062664)`.
- `R` rows:
  - `R0 = (-0.1695663, 0.4069316, 0.8975824)`
  - `R1 = (-0.1162301, 0.8961576, -0.4282432)`
  - `R2 = (-0.9786408, -0.1769416, -0.1046604)`
- `momentum = (-10.5902176, -1.2311434, -1.0787081)`.
- `lean = -0.2714234`, `lean_integral = 14.417536`, steer_mode 0, zone 11,
  maneuver 1.
- `u = (-0.0665137, 0.7542498, -0.6532099)`.

Oracle-fed:
- `solved = (13.120606, 0.7889613, 6.6718693)`
- `n = (0, 0.67007, -0.742298)`
- `w = (5.5000005, 3.3589022, 3.03207)`
- zone 11
- `s2 = (12.827014, 0.7368518, 6.6394534)`

Step:
- **Chain** `4a`: the stick is 0, so steer_mode and the rate are zeroed,
  there is no turn, `R' = R` and `p = 0`.
- **Heading** `c = R2`.
- **Position.**
  - `p_rk4 = (13.3163345, 0.8309465, 6.6854928)`.
  - `offset = 0.2 R2 = (-0.1957282, -0.0353883, -0.0209321)`.
  - `request = (13.1206063, 0.7955582, 6.6645608)`, so `(solved -
    request) . n = -0.0098455`.
  - `pos(N+1) = solved - offset = (13.3163342, 0.8243496, 6.6928014)`.
  - Recorded: `(13.3163347, 0.8243496, 6.6928015)`.
- **Momentum.**
  - Forces:

    | term | value |
    |---|---|
    | gravity | `(0, -61, 0)` |
    | lift (`|u.y| * 61 = 46.00924`) | `(-3.0602441, 34.7024594, -30.0536912)` |
    | `vr = v - w`, `vr.x += 0.5 w.x` | `(-13.3402178, -4.5900456, -4.110778)` |
    | keel | `(-4.6949923, 14.8333623, 18.8235079)` |
    | drag (`r . A = -9.299 < 0`, so `L60 = 1`) | `(3.3350545, 1.1475114, 1.0276945)` |

  - No forward assist: `R'1.y = 0.896 < 0.966`, zone 11. No boundary push.
  - Sum `(-4.420182, -10.3166669, -10.2024888)`; times `0.93 * 0.65` =
    `(-2.672, -6.2364252, -6.1674045)`.
  - `momentum + h F = (-10.6416745, -1.3512433, -1.1974788)`, speed
    10.79375.
  - Projected on `n`, keeping the speed: `(-10.641687, -1.3401609,
    -1.2097589)`.
  - Recorded: `(-10.6416864, -1.3401608, -1.2097588)`.
- **Orientation.**
  - The amount is 0, so `lean_integral` stays at 14.417536.
  - `t = max(0.2714 / 14.4175, 0.5) = 0.5`, so `U = (0, 0.835035,
    -0.371149)`.
  - `F = normalize(s2 - pos(N+1)) = (-0.9787655, -0.175018, -0.1067094)`.
  - `X = normalize(U x F) = (-0.1697542, 0.4002641, 0.9005399)`.
  - `Y = F x X = (-0.1148987, 0.8995318, -0.4214747)`.
  - Recorded within 1.9e-7.
- **Lean.** The target is 0: `lean = -0.2714234 * (1 - 4.5 h) = -0.2479018`.
  Recorded: -0.2479018.

**Example 2: snap turn, `0x3d` -> `0x3d`, frames 51529 -> 51530.**

Inputs:
- `stick_x = 1`, `h = 0.022524275`.
- `pos = (27.5922794, -0.3572447, 0.550733)`.
- `R` rows:
  - `R0 = (0.2916844, -0.0217821, 0.9562666)`
  - `R1 = (0.0000711, 0.9997413, 0.0227507)`
  - `R2 = (-0.9565147, -0.0065680, 0.2916104)`
- `momentum = (-6.7941828, -0.2455714, 5.3876867)`.
- `lean = 0.9030074`, `lean_integral = 21.524197`, steer_mode 4, rate
  -180, turned -3.1762738, zone `0xe`, maneuver 1, `lean_max = 52`,
  `turn_scale = 6`.
- `u = (0.2290725, 0.601988, 0.7649421)`.

Oracle-fed:
- `solved = (27.252546, -0.3630823, 0.7438427)`
- `n = (0, 0.9990211, 0.0442349)`
- `w = (5.5000005, -0.1983152, 4.478843)`
- zone `0xe`
- `s2 = (26.972496, -0.365834, 0.8513762)`

Step:
- **Chain** `3d`: classify gives class 1, so `p = 0.5 * 17 = 8.5`.
- **Turn.** This is a snap.
  - `|v| = 8.675`, and `0.3 * 8.675 > 1.5`, so `k = 1.5`.
  - Rate: `2000 * 6 * 0.6 * 1.5 * 1 / 60 = 180`, negated for dir 4:
    -180.
  - Angle: `h * (-180) * pi/180 = -0.0707621`.
  - `R'` rows:
    - `R'0 = (0.3585829, -0.0212632, 0.9332558)`
    - `R'1 = R1`
    - `R'2 = (-0.9334979, -0.0080916, 0.3584916)`
- **Position.**
  - `p_rk4 = (27.4392454, -0.362776, 0.6720867)`.
  - `offset = (-0.1866996, -0.0016183, 0.0716983)`.
  - `pos(N+1) = (27.4392459, -0.361464, 0.6721444)`.
  - Recorded: `(27.4392452, -0.361464, 0.6721444)`.
- **Momentum.** Here `c = R'2`.
  - Forces:

    | term | value |
    |---|---|
    | gravity | `(0, -61, 0)` |
    | lift | `(8.4118339, 22.105764, 28.089645)` |
    | push `8.5 c` | `(-7.9347323, -0.0687788, 3.0471787)` |
    | `vr` | `(-9.544183, -0.0472562, 0.9088435)` |
    | keel | `(6.6434706, -0.1978223, 17.2948806)` |
    | drag (`L60 = 1`) | `(2.3860458, 0.0118141, -0.2272109)` |
    | forward assist (zone `0xe`, mode 2) | `(0, 0, 5)` |

  - Sum `(9.5066179, -39.149023, 53.2044934)`; scaled: `(5.7467506,
    -23.6655846, 32.1621165)`.
  - `momentum + h F = (-6.6647414, -0.7786215, 6.1121151)`, speed
    9.076507.
  - Projected: `(-6.6751836, -0.2720532, 6.1441754)`.
  - Recorded: `(-6.6751833, -0.2720532, 6.1441751)`.
- **Orientation.**
  - `lean_integral = 21.524197 + 52 * pi/180 * h / 0.4 = 21.575303`.
  - `t = 0.5`, so `U = (0, 0.9995106, 0.0221174)`.
  - `F = (-0.9335024, -0.00874, 0.3584646)`.
  - `X = (0.3585703, -0.0206517, 0.9332743)`.
  - `Y = (-0.0007539, 0.9997485, 0.0224123)`.
  - Recorded within 4.6e-7.
- **Lean.**
  - Target `52 * pi/180 = 0.9075712`.
  - `lean = 0.9030074 + (0.9075712 - 0.9030074) * 4.5 h = 0.9034700`.
  - Recorded: 0.9034700.

**Example 3: marker drag ramp, `0x4a` -> `0x4a`, frames 50950 -> 50951.**

Inputs:
- `stick_x = 0`, `h = 0.019736575`.
- `pos = (3.3232586, 0.5426604, 6.3488688)`.
- `R` rows:
  - `R0 = (-0.3000875, 0.2862486, 0.90995)`
  - `R1 = (-0.0905565, 0.9410577, -0.3258985)`
  - `R2 = (-0.9496036, -0.1802, -0.256478)`
- `momentum = (-12.1842527, 0.332936, 0.476815)`.
- `lean = 0.1662213`, `lean_integral = 4.355638`, steer_mode 0, zone 11.
- `u = (-0.1389599, 0.975449, -0.1708491)`.

Oracle-fed:
- `solved = (2.8928626, 0.516315, 6.304794)`
- `n = (0, 0.8187478, -0.5741533)`
- `w = (5.4534082, 2.5760171, 3.6734424)`
- zone 11
- `s2 = (2.6079814, 0.4597129, 6.2295485)`
- markers (*inference*): `marker[0x1b] . A = -3.7259`, `Delta . A = 27.785`

Step:
- **Chain** `4a`, `R' = R`, `p = 0`.
- **Position.**
  - `p_rk4 = (3.0827832, 0.5492314, 6.3582795)`.
  - `pos(N+1) = solved - 0.2 R2 = (3.0827833, 0.552355, 6.3560894)`.
  - Recorded: `(3.0827832, 0.5523551, 6.3560896)`.
- **Drag ramp.**
  - `p_rk4 . A = -2.8138374`, so `r . A = -2.8138374 + 3.7259 = 0.9120618
    > 0`.
  - `L60 = 1 + 15 * 0.9120618 / 27.785 = 1.4923871`.
- **Momentum.**
  - Forces:

    | term | value |
    |---|---|
    | lift | `(-8.2684448, 58.0415418, -10.1659266)` |
    | `vr` | `(-14.9109569, -2.2430811, -3.1966273)` |
    | keel | `(2.1791999, -3.809065, -5.3922179)` |
    | drag | `(5.56323, 0.8368863, 1.1926514)` |

  - Sum `(-0.5260149, -5.9306368, -14.3654931)`; scaled: `(-0.317976,
    -3.58507, -8.6839406)`.
  - `momentum + h F = (-12.1905285, 0.262179, 0.3054238)`.
  - Projected: `(-12.1905918, 0.2300047, 0.3279888)`.
  - Recorded: `(-12.1905918, 0.2300047, 0.3279887)`.
  - With `L60 = 1` the error would be about 0.02 in x.
- **Orientation.**
  - `t = 0.5`, so `U = (0, 0.9093739, -0.2870767)`.
  - `F = (-0.949543, -0.1852724, -0.2530658)`.
  - `X = (-0.2986127, 0.2873065, 0.9101019)`.
  - Recorded within 3.1e-7.
- **Lean.** `lean = 0.1662213 * (1 - 4.5 h) = 0.1514584`.

**Example 4: lip write, `0x1c` -> `0x1c`, frames 51574 -> 51575.**

Inputs:
- `stick_x = -1`, `h = 0.019907523`.
- `pos = (23.9637184, 2.6563342, 6.5591702)`.
- `R` rows:
  - `R0 = (0.3231348, 0.5865958, 0.7426233)`
  - `R1 = (0.2066701, 0.7220385, -0.6602635)`
  - `R2 = (-0.9235103, 0.3668321, 0.112084)`
- `momentum = (-1.2093881, 1.6370406, 0.3896904)`.
- `lean = -0.3648037`, `lean_integral = 22.541525`, steer_mode 5, rate
  48.37424, turned 0.0368437, zone 5.
- `u = (0.0777864, 0.4652465, -0.8817568)`.
- `node = (23.7996826, 2.8019044, 6.5155606)`.

Oracle-fed:
- `solved = (23.753408, 2.7605553, 6.580882)`
- `n = (0, 0.2357754, -0.9718076)`
- `w = (5.5000005, 3.0774336, 0.7465397)`
- zone 5
- `surface_point = (23.753408, 2.7345374, 6.574543)`
- `s2 = (23.47406, 2.8528602, 6.627196)`

Step:
- **Chain** `1c`: class 1, so `p = 8.5`.
- **Turn.** This is the ramp.
  - `k = 1`.
  - `48.37424 + 300 h = 54.346`, below the clamp 126.
  - Zone 5 and `|turned| < 8.2`, so the rate is multiplied by 1.3 and
    stored: 70.650447.
  - `R'2 = (-0.9311635, 0.3523235, 0.0938224)`.
- **Lip.**
  - `dz = (0, 0.9718076, 0.2357752)`.
  - `dproj = (node - surface_point) . dz = 0.0515613 > -0.2`.
  - `q = (-0.0462742, -0.0673671, 0.0589824)`, and `q.z <= 4`.
  - So `momentum.z := -10 * 0.0589824 = -0.5898237`, before any force.
- **Position.**
  - `p_rk4 = (23.9396425, 2.6889236, 6.5474283)`. (Task 5: the body's
    RK4 runs before the board update and uses `momentum(N)`; velocity(N+1)
    equals `momentum(N) / m` on all 6056 riding pairs of
    `query_sebastian_1`, and the port that does so matches this example and
    the corpus. The figure here only feeds the oracle-fed request.) It uses the rewritten
    momentum.
  - `pos(N+1) = (23.9396411, 2.6900906, 6.5621176)`.
  - Recorded: `(23.939642, 2.6900907, 6.5621176)`.
- **Momentum.**
  - Forces:

    | term | value |
    |---|---|
    | lift | `(2.2075819, 13.2037126, -25.0242896)` |
    | push | `(-7.9148895, 2.9947498, 0.7974903)` |
    | `vr` | `(-3.9593884, -1.440393, -1.3363634)` |
    | keel | `(8.0326116, 18.1179312, 11.6848397)` |
    | drag | `(0.9898471, 0.3600982, 0.3340908)` |

  - Sum `(3.3151511, -26.3235082, -12.2078687)`. `F.z` is already ≤ 0.
  - Scaled: `(2.0040089, -15.9125608, -7.3796567)`.
  - `momentum + h F = (-1.1694933, 1.3202609, -0.7367344)`.
  - Projected: `(-1.3867848, 1.2783643, 0.3101508)`.
  - Recorded: `(-1.3867848, 1.2783644, 0.3101507)`.
- **Orientation.**
  - `lean_integral = 22.586694`, `t = 0.5`.
  - `F = (-0.9358629, 0.3271827, 0.1308135)`.
  - `X = (0.3099317, 0.5877138, 0.7473519)`.
  - Recorded within 6.7e-7.
- **Lean.** Target `-52 * pi/180`, so `lean = -0.4134269`. Recorded:
  -0.4134269.

The scratch scripts that ran these checks are not project code. The port
(Task 5 onward) re-implements the account.
