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
`node2` pointer `P+0xe18`), `M+0x9c0` points back to `P`. Body offsets:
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
   - `FUN_004f1c30` on `P+0xe2c` unless mode `0x34` is 1, 3, 4 or 8;
   - **the state machine `FUN_004d6f30(h)`** (`0x4cc4e6`), section 2;
   - `FUN_004c7e90` on `P+0x184c`;
   - **body integration `FUN_004eff90(h)`** (`0x4cc503`, unless mode is 1):
     the RK4 step of FIELD_MAP.md; for the free body this is
     `pos += h * momentum / mass`;
   - **`FUN_004d78b0(h)`**, which runs **the board update** (motion vtable
     `0x6335ec` slot 3 = `FUN_004b2480`, call at `0x4d79e3`, skipped when
     steer_mode `0xd14` is 6) and then `FUN_004d7500`. The board update holds
     **the wave query**, the placement of the body on the wave (section 3),
     **the node mirror** and the lean update.

So within one frame: input, then the wave tick, then the rider's state
handlers, then the body's RK4, then the board update (query, placement,
mirror, lean).

**The wave ticks before the rider.** The step from record N to N+1 sees the
wave globals of record N+1. Measured: the query's water velocity `x`
equals `-rw_rate` of record N+1 on every pair where `rw_rate` changed (3284
pairs in `fm_ride`, 4498 in the coast recording), and equals `rw_rate` of
record N on none. The step also uses N+1's inputs and `h` (SNAPSHOT.md); the
account below, run that way, matches every pair (section 6).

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
- Zone-`0xe` (barrel) entries and exits gated on F and on
  `dot(body velocity, P+0xe0c) > -1.1`: `0xe -> 0xf`, `-> 0xe`. Not reached in
  `fm_ride`.
- `FUN_004cf440`: trick requests, only with `0x1827` set (state `0x2e`,
  `0x5f`). State `0x47` with trick `0x15` goes to `0x48`.
- `FUN_004cdc80`: when not airborne and zone `0xdb4` is one of 7, `0x10`, 8,
  2, `0xf`: state `0x57`, mode 2.
- Upside down (board node forward `y < 0` and normal `0xd64 < 0`): in zones 1,
  `0xf`, 9, `0x10` a crash with code `FUN_004b1830(0)` through
  `FUN_004b0520`; elsewhere, unless the state is `0xe`, `0x57`, 2 or the
  `0x35`/`0x14` flag is set, state `0x58`, mode 6.
- `0x1a04` set: state `0x24`, mode 2.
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

### States `0x1c` (`0x4d3c94`) and `0x3d` (`0x4d3b92`): turning

`0x1c` is stick left (turn direction 5), `0x3d` stick right (direction 4).
base_state `:=` the state. Transitions, in order:

1. J held: -> `0x1d` (from `0x1c`) / `0x3e` (from `0x3d`), mode 5.
2. Class 2 and G held: class `:= 0`, -> `0x32`.
3. With `b = bucket(0x15c8)`, **the previous frame's cached stick**:
   `0x1c` with `b >= 0`, or `0x3d` with `b <= 0`: -> `0x32`.
4. Else, if `FUN_004cd220()` differs from the stored lean step `0x15c4`:
   -> `0x32`.
5. Else classify; then `M+0x18 := 0.5 * M+4` when global `0x6ee590` is set
   (which also sets `0x6ecf1c := 0.5`) or the class is `0xf` or 1 (the
   constants `0x669f2c`/`0x669f34`, both 0.5); and if class_changed `0x15c0`
   is set: -> `0x32`.

Then **whatever the outcome of 2-5**: steer cache (`0x15c8`, `0x15cc` from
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
(section 3) with codes 8 (zone 9 -> `0xf`) and `0xc` (zones 9, `0xa`); and
**-> `0x24`** (3 pairs) from the prologue's `0x1a04` test. `0x1a04` is 1 in
record N in each, set when `M+0x104` (`P+0x470`) was 1 in record N-1.

## 3. Board update and the position write

`FUN_004b2480` (general path, steer_mode not 2, 6 or 8), after the handlers
and the RK4:

1. **Request point.** `offset = (0, 0, 0.2) * R`, the constant `0x6e2b28`
   through the body orientation **after** this frame's turn;
   `request = body.pos (after RK4) + offset`. If the request lies outside the
   wave extent (`0x6840b4..0x6840c0`), flat water is used instead
   (`FUN_005b71b0`/`FUN_005b71c0`, zone 2).
2. **Query** `FUN_005c25d0` (`0x4b2b08`), then `FUN_005c22b0` (`0x4b2bdf`):
   black box. Outputs recorded: solved point `0xcfc`, normal `0xd60`, zone
   `0xdb4`, water velocity.
3. `height = request.y - solved.y` (`0x4b2c9e`). If `height >= 0.05` the board
   is airborne (`M+0xe8 := 1`) and is not placed.
4. `FUN_004b1ed0` (`0x4b2cdc`). Its position write at **`0x4b21e8`** is
   gated by `P+0x15d8`, which is 0 in all 18000 records, and would be
   overwritten by step 6 anyway. **It does not run.**
5. **Crash test** `FUN_004b0dd0` (`0x4b2cf8`), a switch on zone (tables
   `0x4b11dc`, `0x4b11c4`): zone 0 -> code `0xc`; 1 -> `FUN_004b1830`;
   2 -> code 0; `0xf`, `0x10` -> code 8 (each unless the state is `0x57`);
   zones 3..`0xe` -> the riding-backwards timer `M+0xa38` (code 9, state
   `0x53`) and a marker-`0x2f` check (`0xc`); airborne -> `FUN_004ab790`
   (`0xc`). A crash calls `FUN_004b0520(code)` -> `FUN_004d8db0`: state
   `0x54`, mode 3, steer_mode 8, and the board update returns **before**
   placement. Measured on the 10 crash pairs: position(N+1) is exactly the RK4
   position, airborne 1, steer_mode 8.
6. **Placement** (`0x4b300c..0x4b30d2`): `local = solved - offset`; x and z
   clamped to the level box (`FUN_005c2760`, margin 5; `0x4b4231..0x4b4323`);
   **`body+0x20 := local` at `0x4b4c12`** (a 3-float copy). **This is the
   direct position write behind the 0.004 residual**: the body ends the frame
   on the solved point, not where the RK4 left it; the residual is
   `request - solved` (measured on the coast example: `0.0098455 *` normal).
7. **Node mirror** (`0x4b4bb8..0x4b4c02`, `FUN_0048f4b0` on the board node,
   `FUN_004b4d60` for the translation). Measured: node2 translation = body
   position + `(0, 0.1, 0.2)` in the body frame; the rider node translation =
   node2 + `(0, 0.61922, 0)` in node2's frame.
8. **Lean** (`0x4b4c23..0x4b4c8e`):
   `lean(N+1) = lean + (target - lean) * 4.5 * h`, `target = -amount * lean_max
   * pi/180` for steer_mode 5, `+amount * lean_max * pi/180` for 4, else 0
   (`amount = 0xd18`). Measured: 13712/13712 pairs to 6e-8.

**`0x4b0146`** belongs to the respawn `FUN_004b0110` (spawn point plus
±5 / ±20 by break direction, zero momentum), which runs only when a wipe
timer has run out. It is not part of a riding frame.

## 4. Reads outside the snapshot (ORACLE-FED)

| what | where | holds |
|---|---|---|
| device input | `0x8cc84c`, key `P+0x19f0` | the controls; recorded as the header's stick/buttons (`InputModel`) |
| wave query outputs | `FUN_005c25d0`/`FUN_005c22b0` | solved point, normal, zone, water velocity (recorded in `P`; WAVE_QUERY.md) |
| wave extent | `0x6840b4..0x6840c0` | where the query is used instead of flat water. The static image reads ±2; *inference*: overwritten at level load by a block copy |
| level box, markers | `FUN_005c2760`, marker `0x2f` | the x/z clamp (margin 5); the marker test of the crash switch |
| per-beach turn constant | `0x66a274` (also `0x66a26c`) | snap scale `B`, 0.6 at Sebastian (`FUN_004add10`, `0x4add85`) |
| level index | `*(0x71bff4) + 0x268` | indexes the break-direction flag `0x6e9910` (stride `0x214`) and `0x6e9994`, `0x6e9998`, `0x6e9928` |
| globals | `0x6ee590`, `0x6ecee4`, `0x6ecfdc` | the 0.5 push flag in `0x1c`/`0x3d`; other session flags read on the way |
| wave life | `rw_life`, `rw_clock` | in the `wave` region (not oracle-fed, listed for the prologue's 2.5 s test) |
| board node matrix | `*(P+0xd24)` `+0x4c` | *inference*: the same matrix as the `node2` region |
| animation controller | `P+0x210` and the clip system | clip choice only; no effect on state or position |
| tuning constants | `.data` `0x6682xx`, `0x669f2c`, `0x669f34`, `0x6e2b28`, `M+0x34..0x40` | static; `M+0x34..0x40` are in the player region (45, 4, 52, 6) |

Fixed vectors, each with a single writer (its static initializer):
`0x6e6814 = (1,0,0)`, `0x6e7030 = (0,1,0)`, `0x6e91e0 = (0,0,1)`,
`0x6e9768 = (0,0,0)`, `0x6e2b28 = (0,0,0.2)`. (rider.rs says `0x6e91e0` has
many writers; only the initializer stores to it by address.)

## 5. One riding frame, as a formula

Given record N's player and body and record N+1's `stick_x` and `h`, with no
buttons and `stick_y <= 0.85`:

1. Run the state chain of section 2 from state(N); it ends in state(N+1) and
   leaves `R'` (the turned orientation), steer_mode, turn amount.
2. `p = pos(N) + h * momentum(N) / mass` (the RK4 for the free body).
3. `offset = (0,0,0.2) * R'`; `request = p + offset`; query; then
   `pos(N+1) = solved(N+1) - offset` unless crashed or airborne.
4. `lean(N+1)` from section 3, step 8.

## 6. Verification and worked examples

Run over every `fm_ride` pair N -> N+1 (consecutive frames, no `NO_RIDER`,
`PAUSED`, `WRITTEN`) whose state(N) is one of the four, using record N's
fields, N+1's stick and `h`, and N+1's recorded solved point: the next state
and position (to 1e-4) are right on **all 13711 pairs** whose next state is a
riding state; largest position error 1.9e-6. Every field the handlers write
(`0x30`, `0x15b8`, `0x15c0`, `0x15c4`, `0x15c8`, `0x15cc`, `0xdd4`, `0x448`,
`0x44c`, `0xd14`, `0xdd8`, `0xdc4`, `0x15d0`, `0x15d4`) is exact on
13711/13711. The 10 crash and 3 zone-exit pairs are accounted for in
section 2.

| state | frames | chain | what it shows | position error |
|---|---|---|---|---|
| `0x4a` | 51264 -> 51265 | `4a` | coast: stick 0, `h` = 0.019257817; steer_mode and rate zeroed; `request - solved = 0.0098455 * n` | 1.4e-7 |
| `0x1c` | 51571 -> 51572 | `1c` | ramp in zone `0xb`: rate 7.841826 -> 17.991506 (x1.3 stored), angle 0.006277919 | 9.6e-7 |
| `0x1c` | 52823 -> 52824 | `1c -> 32` (frame ends) | leaving zone `0xe` sets class_changed; turn still applied, rate 120 (snap) | 3e-8 |
| `0x3d` | 51529 -> 51530 | `3d` | snap: rate -180, angle -0.0707621 | 6.7e-7 |
| `0x3d` | 51116 -> 51117 | `3d -> 32` | re-pick: lean step 6 against stored 5 | 4.2e-7 |
| `0x32` | 51117 -> 51118 | `32 -> 2d -> 3d` | re-pick stores lean step 6 | 2.5e-7 |
| `0x32` | 52880 -> 52881 | `32 -> 2d -> 1c` | turn rate 25.667395 | 4.5e-7 |

State(N+1) is exact in every row. The scratch script that ran this account is
not project code; the port (Task 5 onward) re-implements it.
