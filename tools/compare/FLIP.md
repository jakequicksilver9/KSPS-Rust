# Mode 6, the upside-down and landing arms: `0x58`, `0x59`, `0xb`, `0xc`, 1, `0x5e`

Mode 6 is the airborne mode. Its handler `FUN_004d48d0` runs a short
prologue and then one arm per state. AIR.md has the prologue, the launch
and flight arms `0x11`, `0x12`, `0x25` and the flight orientation
`FUN_004d5bc0`. This account has the other arms:

- `0x58` and `0x59`: upside down. The rider tipped over on the face, and
  the board settles back upright in the air.
- `0xb` and `0xc`: flying after a jump. These two states are one function.
- 1: a trick in the air.
- `0x5e`: an arm with no writer.

It also covers the airborne branch of the board update that these states
take. **State 2 is not a mode-6 arm** (section 1).

Sources: `kspsOLD.exe`, through the Ghidra export in `captures/re/`
(`FUN_004d48d0`, `FUN_004d6380`, `FUN_004d6620`, `FUN_004b2480`,
`FUN_004af8d0`, `FUN_0049ef10`, `FUN_004aefb0` and their disassembly), and
the recordings. The checks are `tools/compare/checks/flip/census_flip.py`
and `check_flip.py` (section 9). Addresses are virtual addresses in
`kspsOLD.exe`. `P` is the player object and `M = P+0x36c` is its motion
block. In the board update, `ECX` is `M`, so the board update's `M+x` is
`P+0x36c+x`. Offsets with no prefix are `P+`. The body is `*(P+0x374)`:
mass at `+0`, position at `+0x20`, rows at `+0x2c/+0x3c/+0x4c`, momentum
at `+0x6c`.

## 1. Where it lives

- The driver `FUN_004d6f30` calls `FUN_004d48d0(h)` for mode 6. It repeats
  passes until the done flag `0x1844` is set.
- The prologue runs from `0x4d48d0` to `0x4d4958` (AIR.md). It does this:
  - `mode_copy 0x38 := mode`;
  - calls `FUN_004d6110`;
  - `0x15b0 := 1`;
  - `0x19c8 := 0`, then sets `0x19c8 := 1` when all of these hold
    (`0x4d4917..0x4d494b`):
    - `0x1827` is set and `0x181c == 0x27`;
    - `0xd6c < 0.4`;
    - `0x461` is clear, `0x45d` is set and `0x460` is clear.
  - `0x1827 := 0` in that case.
- The dispatch is at `0x4d4958..0x4d496f`. The index is `state - 1`, and
  values above `0x5d` go to `0x4d5b17`. A byte table at `0x4d5b5c` gives
  an index into the dword table at `0x4d5b34`. Measured from the image
  (`limits_model.exe_bytes`):

  | state | arm | body |
  |---|---|---|
  | 1 | `0x4d53fb` | `FUN_004d6620(h)` (section 3.4) |
  | `0xb` | `0x4d53d3` | `FUN_004d6380(h)` (section 3.3) |
  | `0xc` | `0x4d53e7` | `FUN_004d6380(h)`: the same call |
  | `0x11` | `0x4d540f` | AIR.md |
  | `0x12` | `0x4d4e4f` | AIR.md |
  | `0x25` | `0x4d528e` | AIR.md |
  | `0x58` | `0x4d4976` | section 3.1 |
  | `0x59` | `0x4d4a1e` | section 3.2 |
  | `0x5e` | `0x4d57e3` | section 3.5 |
  | any other, **2 included** | `0x4d5b17` | return; done is not set |

- **State 2 in mode 6 would hang the game.** Its arm returns without
  setting done, so the driver calls mode 6 again and gets the same result.
  State 2 is a mode-2 state (the mode-2 table maps it to `0x4cfe88`). The
  census found it in mode 2 in 25864 live records and never in mode 6
  (`census_flip.py`).
- **Census of mode 6** (`census_flip.py`, all 32 recordings, live
  records):

  | state | records in mode 6 |
  |---|---|
  | `0xb` | 26810 |
  | `0x59` | 12715 |
  | `0x12` | 4498 |
  | `0x11` | 2668 |
  | `0x25` | 2641 |
  | `0x58` | 15 |
  | 1, 2, `0xc`, `0x5e` | none |

  The coverage recordings hold windows of 15 to 30 records. Every `0x25`
  window ends before the clip of `0x25` ends, so `0x25 -> 0xc` is never
  recorded. This explanation is *inference*.
- **Who sets each state.** Every immediate store of the state value to
  `+0x2c` in `captures/re/disasm`:
  - `0x58`: `0x4cfdbe`, in the mode-2 prologue (section 2).
  - `0x59`: `0x4d49d7`, in the `0x58` arm.
  - `0xb` has three writers:
    - `0x4d4fde`: the `0x12` arm, when `FUN_004cd150` is true (AIR.md);
    - state 1 (`FUN_004d6620`), at the end of a trick;
    - `0x4aeb5f`: `FUN_004ae810`, the path playback started by control
      `0xcf` with `M+0xa10` set. It also sets mode 6 and base to the old
      state. Not reached in play.
  - `0xc`: `0x4d5356`, the `0x25` arm, when the clip has ended.
  - 1: `0x4d65b4`, in `FUN_004d6380`.
  - `0x5e`: **no store found.** No `+0x2c` store has the value `0x5e`, and
    no `MOV reg, 0x5e` appears in `FUN_004a*`..`FUN_004e*`. The only
    `0x5e` immediate there is a sound id pushed in `FUN_004cdd00`. The arm
    is unreachable unless something stores a computed value: *inference*.

## 2. The entry into `0x58`: the mode-2 prologue

This is the upside-down test of the mode-2 prologue `FUN_004cf580`, at
`0x4cfd3e..0x4cfde4`. RIDER_STEP.md 2 lists it. Here are the exact
conditions:

- Let `up.y` be the y of `(0,1,0)` (`0x6e7030`) carried through the board
  node `*(P+0xd24)` (`FUN_0059a1c0`, called at `0x4cfd57`). In the
  snapshot this is row 1 of node2.
- The test needs `up.y < 0` and `normal.y` (`0xd64`) `< 0`.
- Then:
  - In zones 1, `0xf`, 9 and `0x10`, the rider crashes (code
    `FUN_004b1830(0)`, LIMITS.md).
  - Otherwise, the test does nothing when the state is `0xe`, `0x57` or 2,
    or the flag at `[esp+0x18]` is set. That flag is set when the state is
    `0x35` or `0x14` (`0x4cf7a0..0x4cf7b2`).
  - Otherwise: `0x15d8 := 0`, `0x1827 := 0`, state `0x58`, mode 6, then
    `FUN_004c8f00` (`0x1814`, `0x1818 := -1`).
- `FUN_004cdc80` runs earlier in the same prologue (`0x4cfd39`). When the
  rider is not airborne and the zone is 7, `0x10`, 8, 2 or `0xf`, it has
  already set `0x57`, so the test does nothing.
- The `0x1a04` test comes after (`0x4cfde4`). It can still replace `0x58`
  with `0x24`, mode 2.
- The mode-2 dispatch maps `0x58` to `0x4d30ce`, the plain return with
  done not set (`0x4d46c8[0x56]`, measured). The driver therefore runs
  mode 6 in the same frame: the first pass of the `0x58` arm
  (section 3.1).
- Measured: all 15 entries are predicted from record N
  (`check_flip.py`, group `entry`). The recorded entries came from `0x1c`
  and `0x3d` (`census_flip.py`).

## 3. The arms

### 3.1 `0x58` (`0x4d4976`): two passes

- **First pass** (state != base 0x30; in the entry frame), `0x4d4a00`:
  1. `FUN_004af8d0()` on `M`: the launch. Its `0x58` branch starts
     at `0x4af9e2`.
     - It clears `0x462`, `0x45e`, `0x45f`, `0x45c`, `0x45d`.
     - When `0x461` is clear, the momentum becomes
       `(0.5 mom.x, 3.5, -3.5)`. That is `[0x6682e8] * 3.5` for y and
       `[0x6682e4] * -3.5` for z, and both constants are 1.0. These are
       momentum values, and the mass is 1 in every recording.
     - Then the tail `0x4b00e5`:
       - `0xd6c := 0`;
       - `0xd70 := 2 FUN_004b5e80() = 2 mom.y / 14.4` (0.4861 here);
       - steer_mode `0xd14 := 0`;
       - `0xdbc := 0`.
     - Erratum: the `0x461`-set branch of the launch is taken from mode 2:
       the `0x57` arm sets `0x461 := 1` at `0x4d0cb3` before its launch at
       `0x4d0cba` (494 launches checked exactly, AIR.md). The mode-2 prologue
       clears `0x461` on every pass (`0x4cf6b1`), but the arm sets it again.
  2. done `:= 1`; base `:= 0x58`.
- **Second pass** (state == base; the next frame), `0x4d497f`:
  1. `FUN_004f4300(0x3d)` on `P+0x1008`: a score event, *inference*.
  2. The clip: `FUN_004ccc70(0x105, 0.3, 1, 0, 0)` and
     `FUN_004ccdf0(0x61, 0.3, 1, 0)`. When `0x461` is set, it is
     `0x10e`/`0x68` with blend 0.1 instead.
  3. state `0x59`, `0x1960 := 0`, `0x1964 := 1.0`, base `:= 0x59`,
     done.
- So `0x58` lasts exactly one record. All 15 do (`census_flip.py`).
- Its board update has no query and is always airborne (section 4). It
  does not touch the body's rows.

### 3.2 `0x59` (`0x4d4a1e`): the board settles upright

On every pass:

1. `c = 0x1960 + h`. Store `0x1960 := c`, clamped to `0x1964` (1.0). The
   clamp applies only when `c > 0x1964`.
2. base `:= 0x59`; done `:= 1`.
3. **The slerp of the body's rows.** `t = 0x1960 / 0x1964`, and
   `R := slerp(R, T, t)`:
   - `R` is the body's current rows.
   - `T` is a fixed target with rows `(row1 × v, (0,1,0), v)`, where
     `v = normalize(-Z + X)`. With the level's break flag
     `0x6e9910[level]` set, `v = normalize(-Z - X)`. With `0x461` set,
     `v = -Z`. Here `X = (1,0,0)` is `0x6e6814`, `Z = (0,0,1)` is
     `0x6e91e0` and the up vector `0x6e7030` is `(0,1,0)`.
   - Built at `0x4d4a9c..0x4d4cba`. Then `FUN_0059b0d0` turns each matrix
     into a quaternion, `FUN_0049ef10(out, q(R), q(T), t)` interpolates,
     the result is normalized (`0x4d4d08..0x4d4d76`), `FUN_0049ee20` turns
     it back into a matrix, and the matrix is written to the body rows
     (`0x4d4e26`).
   - `t` grows from about 0 to 1 over one second, but every pass starts
     from the current `R`. So the rows approach `T` faster than linearly.
4. **`FUN_0049ef10`** is a slerp with three quirks:
   - When `dot(a, b) > 0.999999`, it returns `a` unchanged. The constant
     is the float32 value at `0x632f84`.
   - When the dot is negative, it negates `b`.
   - The angle comes from a table: `θ = table[trunc(8192 (d + 1))]`, and
     the table at `0x6d21c8` holds `acos((i - 8192) / 8192)` for
     `i = 0..0x4000` (`FUN_004a35a0`).
   - When `|θ| < 1e-7` (`[0x632f80]`, compared at `0x49f0ca`) it also
     returns `a` unchanged. With the table this happens only at
     `d ≥ 1` (index 0x4000), which the first test has already caught.
   - Otherwise `s0 = sin((1-t)θ) / sin θ`, `s1 = sin(tθ) / sin θ` and
     `out = s0 a + s1 b`.

   **The board never quite reaches `T`.** The board stops moving when the
   remaining half-angle's cosine passes the threshold, about 0.0028 rad
   (0.16°) short. Measured: on runs that end near the target, the rows
   stop changing at that point (section 9).
5. When airborne (`0x454`, record N's value) is clear, the arm does this
   (`0x4d4e2b`):
   - state `0x11`;
   - `0x15d8 := 0`;
   - done `:= 0`, so the `0x11` arm (AIR.md) runs in the same frame.

### 3.3 `0xb` and `0xc` (`FUN_004d6380`): one function, no side

Both arms call the same function with `h`. The function never reads which
of the two states it is in: it compares `0x2c` with `0x30` only. Every
other place in the image that tests the state lists both or neither:

- the board update's two lists (`0x4b2ed3`, `0x4b305e..0x4b307f`);
- the airborne lists of LIMITS.md.

`FUN_004d6380` does this, in order:

1. done `:= 1`; `0x15b0 := 1`. When `0x19c8` is set: `0x462 := 1` and
   `0x1960 := 0` (`0x4d63a2`).
2. **The clip.** Let `vy` be `mom.y / mass`.
   - On a later pass (state == base): when clip `0x210` is `0x10e` and
     `vy < 0`, play `0x10f` (blend 0.3, looped) and clip2 `0x69`.
   - On the first pass with `vy ≥ 0`: play `0x10e`/`0x68`, blend 0.3, not
     looped, unless the clip is already `0x10e`.
   - On the first pass with `vy < 0`: play `0x10f`/`0x69`, blend 0.3, not
     looped.
   - Then, when `FUN_004cd070` says the clip has ended, restart the same
     clip and clip2 (blend 0.3). The ids do not change.
3. base `:= state`.
4. **The landing exit.** When airborne is clear: state `0x11`,
   `0x15d8 := 0`, done `:= 0`, and `FUN_004d5bc0` (step 8) runs before
   the return. The `0x11` arm then runs in the same frame (AIR.md).
5. When airborne is set:
   - When `stick_x != 0` and `0x1858 == 4`: `0x1878 := 0` and
     `0x184c := 0`. This cancels a flip of the spin controller at
     `P+0x184c` (`0x4d64d1`).
   - Controls `0xbf` and `0xbc`, on a press edge, start a spin
     (`FUN_004c8070(…, 0, ∓1)` on `P+0x184c`). When `0xbc` starts one,
     the steering below is skipped for this pass (`0x4d658c` jumps past
     it); after `0xbf` the steering test still runs, and `0x1878` decides
     it. **Corrected (plan 7): both controls are bound on the PC** (Spin
     Left/Right, controls `0x10`/`0x11`, registered by `FUN_00513730`,
     `0x51386b`, `0x51389b`; AIR.md 6.2). The start needs the value read
     and the edge read (`0x4d64e6..0x4d650d`) and has no `0x1878` test.
   - When `0x1878` is clear: `FUN_004cdb30(h)`, the steering in the air
     (below).
6. **The trick exit.** When `0x1827` is set and `0x461` is clear:
   - `0x19b4 := 0`, state 1, `0x1f0 := 1` (`0x4d65ae..0x4d65bb`);
   - done `:= 0`, so the state-1 arm runs in the same frame.
7. When airborne is clear, done is also cleared (`0x4d65d1`).
8. Finally, when `[0x669fe8]` (1.0 in the image) is nonzero and
   (`0x45e` is clear or `0x462` is set):
   `FUN_004d5bc0(0x462, h, [0x669f48])`, the flight orientation (AIR.md).

**The steering in the air, `FUN_004cdb30`:**

- It sets maneuver `0xdd4 := 0x12`, lean_max `0x448 := 0x430` (16.5)
  and turn_scale `0x44c := 0x434` (15).
- Then it calls `FUN_004aefb0(dir, amount, h, 4.5)`:
  - with stick_x 0: dir 4, amount 0;
  - otherwise: `0x15c8 := clamp(stick_x)` and `0x15cc := |0x15c8|`, then
    dir 4 when `0x15c8 > 0`, else dir 5, with amount `0x15cc`.

`FUN_004aefb0` takes the maneuver-`0x12` branch, `0x4af270..0x4af3c8`.
This branch is not RIDER_STEP.md's ramp. In order:

1. Common part:
   - `0xd18 := amount`, but 0 while airborne;
   - `0xd1c := 4.5`;
   - when steer_mode != dir: `0xdc4 := 0` and `0xdc0 := 0`;
   - when amount is 0: steer_mode `:= 0`, `0xdd8 := 0`, return.
2. `a = -amount` for dir 4, `+amount` for dir 5.
3. `s = FUN_004c8d20(2)`. That is `0x19fc` (0.634), plus
   `(1 - 0.39) * 0.1` when byte `0x1574` is set (`FUN_004f6e00` on
   `P+0x1568`).
4. `rate = clamp(s a h 875 + rate, ±s e0 30)`, stored in `0xdd8`. Here
   `e0` is turn_scale. The order is `((s a) h) 875 + rate` and the limit
   `(s e0) 30` (`0x4af299..0x4af2d9`). Rounding each step to float32
   makes `0xdd8` bit-equal; one rounding at the end left 956 of 25556
   pairs one or more ulps off. That figure was measured with an earlier
   `flip_model.air_turn`; the checker no longer has that variant.
5. The rows turn by `h rate` degrees about the up axis, applied on the
   left: `R0' = c R0 + s R2`, `R1' = R1`, `R2' = -s R0 + c R2`.
6. steer_mode `:= dir`.
7. `FUN_004aeed0(angle_rad, 0)` adds the angle to `0xdbc` and wraps it by
   π.
8. `0xdc4` and `0xdc0` are **not** accumulated in this branch.

Measured: `0xdd8`, `0xdbc` and steer_mode are bit-equal and the rows
within 7.3e-8 on every `0xb` pair where neither `FUN_004d5bc0` nor the
spin controller turns the body (section 9).

### 3.4 State 1 (`FUN_004d6620`): the trick

Never recorded, so this section is read from the binary only.

1. done `:= 1`; base `:= 1`; `0x1828 := 1`; `0x19b4 += h`. When `0x19c8`
   is set: `0x1960 := 0` and `0x462 := 1`.
2. **Starting the trick clip.** This runs when `0x1827` is set and one of
   these holds: `0x1f0` is set, `0x1e8 > 0.5`, or `0x1e8 < 0.07`.
   - `0x1f0 := 0`.
   - Read row `0x181c` of the trick table at `0x66c8e4` (stride `0x58`):
     clip `+0`, clip2 `+4`, flags `+8`.
   - With `0x1dc` set (stance, *inference*), swap clip `0xb7` with `0xb8`
     and clip2 9 with `0x1e`.
   - Play the clip and clip2 (blend 0.2, looped per `0x1825`).
   - `0x1826 := 0x1825`; `0x1820 := 0x181c`; `FUN_004c8ef0`
     (`0x1814 := 0x181c`).
   - `0x1827 := 0`; `0x1e8 := 0`.
3. When `0x1826` and `*(P+0xff4)` are set, `FUN_004f1370()` is false,
   `FUN_004cd150()` (corrected, plan 7: "the blend is done", it returns 0
   only while track 0's blend runs, `0x4cd150..0x4cd179`) is true and
   `0x19b4 ≥ 0.5`: state `0xb`, `FUN_004c8f00`, done `:= 0`. The pass
   **goes on**: `0x4d67b9` falls through to `0x4d67c0` (TRICK.md 6 step 3),
   and the row -1 type read at `0x66c8a0` is `0x3f800000`, not 6.
4. When airborne is clear: state `0x11`, done `:= 0`, `0x15d8 := 0`.
5. Otherwise the trick continues:
   - The table's `+0x14 == 6` marks a held trick (`b`).
   - Spin cancel and the `0xbf`/`0xbc` spin inputs, as in 3.3.
   - When `0x1878` is clear: `FUN_004cdb30(h)`.
   - When `0x1826` is clear and the clip has ended (`FUN_004cd070`):
     - a held trick loops its clip `+1` (or `+2` on the second loop of
       tricks `0x29`, `0x2c`, `0x2f`);
     - any other trick goes to state `0xb`, `FUN_004c8f00`, done `:= 0`.
   - When `FUN_004cd020() > 0.1`: `FUN_004c8e80`, `FUN_004c8ef0`.
   - When `0x1e8 > 0.07`: `FUN_004c8e80`, and `FUN_004f4570(3, h, 0)` when
     `0x1814 == 0x1818`.
6. Every pass then does this:
   - `0x1e4 += h`; `0x1e8 += h`;
   - `FUN_004d5bc0(0x462, h, [0x669f48])` when `0x45e` is clear or `0x462`
     is set.

### 3.5 `0x5e` (`0x4d57e3`): unreachable

Read only, since no writer exists (section 1).

1. `FUN_004aefb0()` and `0x15b0 := 1`.
2. On the first pass:
   - `0x1fc := 0`, `0x1f4 := 0.8`, `0x1f8 := 0`;
   - clip `0x14`;
   - momentum `:= mass (0,0,0)` (`0x6e9768`);
   - `FUN_004f48a0` when `0x460` is set; `FUN_0059b810`.
3. base `:= 0x5e`.
4. When the clip has ended: state `0x4a`, mode 2, the landing resets, and
   `momentum += -4.5 mass Z`. These are the same writes as the `0x11`
   clip-end exit.
5. Otherwise a second `FUN_004cd070` call guards a crash with code `0xc`.
   That call has the same inputs and returned false a moment earlier, so
   the crash is dead code.
6. Every pass: when `0x1f8 < 0.8` and C (`0xd1` = control `0x0d`) is
   held, `0x1fc := 1`. Then `0x1f8 += h`.

### 3.6 State 2

State 2 is not a mode-6 arm (section 1).

## 4. The board update in these states (`FUN_004b2480`, airborne branch)

The state machine, then the spin controller `FUN_004c7e90`, then the body
step `FUN_004eff90`, then the board update (RIDER_STEP.md 1; `FUN_004cc400`
calls them at `0x4cc4e6..0x4cc50b`). The body step moves the free body by
`pos += h mom / mass`, with the momentum as the arm left it. The board
update then sees the state the arm left, and does this:

1. **Gravity** (`0x4b2819..0x4b287a`): `g = 20 * 0.72 = 14.4` (`[0x66829c]`) when
   airborne (`M+0xe8 = 0x454`) is set at entry; otherwise the beach's
   gravity (`0x6e9928[level] * [0x668298]`). `F = (0, -g mass, 0)`, plus
   thrust `M+0x18` (SETTLE.md 2.2) times a direction (`0x4b29c1`). No flip
   arm sets thrust, and the checker needs no term for it (`|dmom|/|mom|`
   p95 2.5e-8, section 9).
   - With `0x462` set and airborne (`0x4b2868..0x4b28c3`): `k = 0xd6c /
     0xd70²` (1 when `0xd70 ≤ 0`; 0 when `k > 1`), `F.y := 0.8 F.y`,
     `F += 15 k (0,0,1)`. Not recorded.
2. **States `0x58`, `0x12`, `0x25`** (`0x4b29d0..0x4b2a36`): no wave
   query; the height is taken as 1.05 (`0x4b2d7f`), so the board is airborne; `M+0x98c := 0`.
3. **Every other state** (here `0x59`, `0xb`, `0xc`, 1): the wave query runs
   (`FUN_005c25d0`, `FUN_005c22b0`, which writes `surface_point 0xdf4`).
   Then, if airborne at entry, `FUN_004b5d40(&pos, h)` (`0x4b2c00`): when
   `0x45c` and `0x45e` are set and `0x462` is clear,
   `pos.x -= (pos.x - sp.x) h 4`, `pos.z -= (pos.z - (sp.z - 0.5)) h 4`
   (`sp` = `0xdf4`; no `-0.5` while break_active with break_mode 4/5),
   written to the body. Then the lip routine and crash test, which return
   at once while airborne (RIDER_STEP.md 3.1).
4. **Height** `= (pos + 0.2 R2).y - solved.y`.
   - `≥ 0.05`: airborne `:= 1` (`0x4b3005`). The position is not placed:
     the flip and flight states skip the placement (`0x4b305e..0x4b307f`),
     which other states take even off the surface.
   - `< 0.05` (contact): the lift `|u.y g m| u` is added when `n.y > 0`.
     If the body's velocity `y` (body `+0x18`) is `< 0` (`0x4b2eab`), the
     **landing**:
     - `0xddc := 1` if airborne;
     - in states `0xc`, `0xb`, `0x59`, 1 (`0x4b2ed3`): `FUN_005aeae0`
       (or `FUN_005aea70` when `0x45c` is set), turn_rate `0xdd8 := 0`
       (`0x4b2f1b`), then the landing test (`FUN_004b19e0` at
       `0x4b2f6d`, or `FUN_004b11f0` at `0x4b2f3a` when `0x460` is set).
       The test and its crash calls are accounted in LANDING.md (plan 6
       Task 12). A clean landing ends with `momentum.y *= 0.25`
       (`0x4b2fdf`, `[0x62e40c]` = 0.25);
     - airborne `:= 0`, `0x45c := 0`, `0x45d := 0` (`0x4b2fee`).
     The position is then placed at `solved - 0.2 R2`
     (`0x4b301d..0x4b3053`).
5. **Momentum**: airborne (tested at `0x4b30d6`) -> `mom += h F`; not airborne -> the
   general grounded path of RIDER_STEP.md 3 (forces, projection, rebuild).
6. Airborne and not wiped: `0xd6c += h` (`0x4b4d06`).

**The landing test** is accounted in LANDING.md (plan 6 Task 12). For the
arms here, two facts:

- In state `0x59` the test returns 0 at once (`0x4b1a13` -> `0x4b1eb6`,
  with `0xd9c := 0`). The upside-down recovery always lands clean.
- A clean landing (the test returns 0) takes `momentum.y *= 0.25`
  (`0x4b2f74` -> `0x4b2fdf`). A crash skips it.

## 5. Exits

| from | condition (record N, the step's inputs) | to | same frame |
|---|---|---|---|
| mode 2 | upside-down test (section 2) | `0x58`, mode 6 | the `0x58` first pass; record shows `0x58` |
| `0x58` | second pass | `0x59` | done |
| `0x59` | airborne clear | `0x11` | `0x11`'s first pass (AIR.md): `0x57`, mode 2 in zones 7/0 |
| `0xb`, `0xc` | airborne clear | `0x11` | as above |
| `0xb`, `0xc` | `0x1827` and not `0x461` | 1 | the state-1 arm |
| 1 | airborne clear | `0x11` | as above |
| 1 | trick clip ends (not held), or its blend is done with `0x19b4 ≥ 0.5` (`FUN_004cd150` = "blend done", plan 7) | `0xb` | the `0xb` arm |
| `0x5e` | clip ended | `0x4a`, mode 2 | the `0x4a` arm |
| `0xb`, `0xc`, 1 | landing in the board update, test fails (see LANDING.md) | crash (`0x54`, mode 3) | record N+1 |
| `0x59` -> `0x11` | the `0x11` frame's board update | crash | AIR.md |

Recorded (`census_flip.py`): `0x58 -> 0x59` 15, `0x59 -> 0x11` 50,
`0x59 -> 0x57` 4 (zone 7 or 0 in record N), `0x59 -> 0x54` 1,
`0xb -> 0x11` 173, `0xb -> 0x54` 1.

## 6. What these arms share with the prologue

From the prologue (`0x4d48d0..0x4d4958`, AIR.md) they take `mode_copy`,
`0x15b0 := 1` and `0x19c8`. `0xb`/`0xc`/1 turn `0x19c8` into `0x462 := 1`
and `0x1960 := 0`. `0x58` and `0x59` ignore it. No flip arm reads
`0x1827` after the prologue except `0xb`/`0xc` (the trick exit) and 1;
the prologue clears it only for trick `0x27`. With the flight arms they
share `FUN_004d5bc0` (`0xb`/`0xc`/1, AIR.md), `FUN_004cdb30` (the
steering; `0x12`/`0x25` call it too), the spin controller `P+0x184c`
(started by the `0x12` arm's `FUN_004c8070(…, 4, 0x1e0)`, stepped by
`FUN_004c7e90` after the state machine), and the launch `FUN_004af8d0`
(its `0x58` branch is here, its `0x12`/`0x25` branches in AIR.md).

## 7. Fields read and written

| piece | reads | writes |
|---|---|---|
| entry (mode-2 prologue) | node2 row 1, `0xd64`, zone, state, airborne | `0x15d8`, `0x1827`, `0x2c`, `0x34`, `0x1814`, `0x1818` |
| `0x58` first | `0x2c`, `0x30`, `0x461`, momentum, mass | `0x462`, `0x45c..0x45f`, momentum, `0xd6c`, `0xd70`, `0xd14`, `0xdbc`, `0x1844`, `0x30` |
| `0x58` second | `0x461` | clip `0x210`/`0x216`, `0x2c`, `0x1960`, `0x1964`, `0x30`, `0x1844` |
| `0x59` | `0x1960`, `0x1964`, body rows, `0x461`, level break flag, airborne | `0x1960`, `0x30`, `0x1844`, body rows; exit: `0x2c`, `0x15d8` |
| `0xb`/`0xc` | `0x19c8`, `0x30`, `0x2c`, clip `0x210`, momentum, airborne, stick_x, `0x1858`, `0x1878`, `0x1827`, `0x461`, `0x45e`, `0x462`; steering: `0x430`, `0x434`, `0xd14`, `0xdd8`, `0x19fc`, `0x1574` | `0x1844`, `0x15b0`, `0x462`, `0x1960`, clip, `0x30`, `0x2c`, `0x15d8`, `0x1878`, `0x184c`, `0x19b4`, `0x1f0`; steering: `0xdd4`, `0x448`, `0x44c`, `0x15c8`, `0x15cc`, `0xd18`, `0xd1c`, `0xd14`, `0xdd8`, `0xdc4`/`0xdc0` (reset only), `0xdbc`, body rows |
| board update | airborne, `0x45c`, `0x45e`, `0x462`, `0x460`, `0xd6c`, `0xd70`, zone, body, the query's outputs | position, momentum, airborne, `0x45c`, `0x45d`, `0xdd8`, `0xddc`, `0xd6c`, `0xdf4` and the query block |
| landing test (`FUN_004b19e0`, `FUN_004b11f0` and their crash calls) | see LANDING.md | see LANDING.md (`0xd9c` among them) |

Names for the new fields are in `field_map.d/flip.json`.

## 8. Reads outside the snapshot (ORACLE-FED) and play-time rules

The arms read nothing from record N+1 except the step's own inputs
(`h`, stick_x). Airborne is record N's (written by the previous frame's
board update), so every exit's next state is a prediction from record N.

| read | where | checker input | play-time rule |
|---|---|---|---|
| contact: solved point `0xcfc` of this frame's query | board update, `0x59`/`0xb`/`0xc`/1 | record N+1 | run the ported wave query at the body position after this frame's body step `FUN_004eff90` and before the pull `FUN_004b5d40`, as ride.rs does for the grounded states (RIDER_STEP.md 4); no stall: the query always answers. The height test then uses the pulled position (`flip_model.step`) |
| `surface_point 0xdf4` for the pull | `FUN_004b5d40` | record N+1 | the same query (its `FUN_005c22b0` output) |
| the lift's normal, and the grounded path after a landing | board update | record N+1 | ride.rs's existing oracle reads and their play-time behaviour |
| clip ended / blend done (`FUN_004cd070`, `FUN_004cd150`, `FUN_004cd020`) | `0xb`/`0xc` (restart only), 1 (exits), `0x5e` | not predicted (no state 1 recorded) | the ported animation controller (TAKEOFF.md 3.4). For `0xb`/`0xc` it changes no state, word or position: a port may skip it |

**Landing frames are outside the headline.** On a landing the grounded
path (RIDER_STEP.md 3) runs in the same board update after the placement,
so the recorded position is not `solved - 0.2 R2` alone. Measured
(`check_flip.py` detail, "placed max"): `0x59`'s 55 landings place within
2.3e-6. Of `0xb`'s 174 landings, 152 place within 1e-5 and 22 do not,
mostly along y: 2.7e-4 on the repeated coverage_sebastian_2 landings in
zone `0xe`. The largest, 4.1e-2, is the landing crash at
takeoff_sebastian_1 record 7025. That the grounded path moves them is
*inference*; the port takes it from ride.rs.

## 9. Verification and worked examples

### The recordings and the scripts

- `python tools/compare/checks/flip/census_flip.py`: every recording (32
  files, about 2 minutes uncached). It prints the mode-6 census and the
  transitions.
- `python tools/compare/checks/flip/check_flip.py`: the 12 recordings
  with flip states. It runs one frame N -> N+1 from record N plus the
  step's inputs (`flip_model.step`). Detail goes to
  `.superpowers/lane/flip_detail.txt`.
- `--examples` prints the worked examples. `--exact-acos` and
  `--no-pull` are the ablations.

### Results (`check_flip.py`, 12 files)

| group | pairs | next state | pos p95 / max, record N only | pos p95 / max, with oracle-fed contact and pull (landings out) | `|dmom|/|mom|` p95 (airborne, no contact) | rows max |
|---|---|---|---|---|---|---|
| entry | 15 | 100 % | 3.6e-8 / 1.2e-7 | same | 3.3e-8 | 0 |
| `0x58` | 15 | 100 % | 0.76 / 0.87 | 1.3e-6 / 1.6e-6 | 6.7e-10 | 0 |
| `0x59` | 12315 | 99.99 % (1 miss) | 0 / 0.18 | 0 / 1.9e-6 (12205 pairs) | 3.7e-8 | 9.8e-4 (1 pair > 1e-6) |
| `0xb` | 25730 | 99.996 % (1 miss) | 6.0e-8 / 0.22 | 6.0e-8 / 4.8e-7 (25383 pairs) | 2.5e-8 | 7.3e-8 |
| `0xc`, 1, `0x5e` | 0 | | | | | |

Notes on the table:

- **Words bit-equal on every scored pair** (floats compared as float32
  bits, `check_flip.py` `ULP_OK = 0`): base, `0x1960`, `0x1964`, clip
  `0x210`, `mode_copy`, `0xd6c`, `0xd70` (entry), maneuver, lean_max,
  turn_scale, steer_mode, `0xdd8`, `0xd18`, `0xd1c`, `0xdc4`, `0xdc0`,
  `0x15c8`, `0x15cc`, and `0xdbc`. `0xdbc` is scored only while `0x1878`
  is clear, because the spin controller adds to it too.
- **The two next-state misses** are crashes (`0x54`):
  - `0xb`, takeoff_sebastian_1 record 7025: the landing test
    (LANDING.md), ORACLE-FED.
  - `0x59`, coverage_sebastian_2_lib record 3288: the crash is in the
    `0x11` frame (AIR.md).
- **`0x58`, record N only, p95 0.76**: 8 of the 15 second passes are
  contact frames. The board is still under the face when the rider flips,
  so the frame's position is the query's placement. With the oracle-fed
  placement the error is 1.6e-6.
- **Rows** are scored where only this account turns the body: `0x59`,
  `0x58`, the entry, and the `0xb` pairs where `FUN_004d5bc0` does not run
  (`0x45e` set, `0x462` clear) and `0x1878` is clear.
- The one `0x59` pair over 1e-6 is the slerp's stop frame
  (coverage_trestles_1_lib record 13781). Its dot is one float32 ulp from
  the threshold.
- The quaternions are emulated with every operation rounded to float32.
  This reproduces the stop frame on the two other runs that end near the
  target; extended precision reproduces it on this one instead.
  *Inference*: the x87 runs at 24-bit precision.
- **The free-flight position** matches (max 4.8e-7) once the pull `FUN_004b5d40` is
  applied. It acts on 210 `0xb` pairs; with `--no-pull` the `0xb`
  free-flight max is 3.3e-2 instead of 4.8e-7.
  `0x58`, `0x59` and `0xb` show no other position term.

**Ablation** (`--exact-acos`, coverage_trestles_1 and
coverage_wavehouse_1, 9360 `0x59` pairs):

- With the 8192-step acos table the rows are within 4.0e-7 on every pair.
- With `acos` they are off by more than 1e-6 on 2080 pairs (max 5.6e-6).

The recordings measure the table.

### Worked examples (`check_flip.py --examples`; `h` = 1/60)

1. **Entry**, coverage_trestles_1_lib frame 144257 -> 144258 (Trestles,
   break flag set):
   - Record N: `0x1c`, mode 2, airborne 0, zone `0xb`, node2
     `row1.y = -0.0242724`, `normal.y = -0.4205214`. This gives `0x58`,
     mode 6, and the first pass.
   - Momentum `(6.0887, 2.26391, -1.049312)` becomes
     `(3.04435, 3.5, -3.5)`.
   - `pos = (55.00861, 3.096157, 7.420128) + h mom`
     `= (55.05935, 3.15449, 7.361794)`.
   - Airborne was 0, so gravity is the beach's:
     `mom.y = 3.5 - h g = 2.8475`.
   - `0xd70 = 0.4861111`. Recorded: identical.
2. **`0x58` -> `0x59`**, frame 144258 -> 144259: clip `0x105`, state
   `0x59`, clock 0. This is a contact frame: the position is placed at
   `solved - 0.2 R2 = (55.11009, 3.282391, 7.304737)`, as recorded. The
   momentum differs by the lift, which uses the query's normal
   (ORACLE-FED).
3. **`0x59` slerp**, frame 144280 -> 144281: clock 0.3500001 ->
   0.3666668, row 2 `(-0.7215136, 0.0119384, -0.6922976)` ->
   `(-0.7163057, 0.0074946, -0.6977464)`. Recorded:
   `(-0.7163058, 0.0074946, -0.6977466)`. The target's row 2 is
   `(-0.7071068, 0, -0.7071068)`.
4. **Air turn in `0xb`**, takeoff_sebastian_1 frame 909075 -> 909076:
   - stick_x 1 gives dir 4, `a = -1`, and
     `rate = -15.74583 - 0.634 * 875 / 60 = -24.99167`. The clamp is
     ±285.3.
   - Row 2 `(0.6770554, 0.7089221, 0.1975473)` ->
     `(0.6813163, 0.7062828, 0.1922816)`.
   - `mom.y = 4.655506 - 14.4 h = 4.415506`.
   - Recorded: identical.

## 10. For the port

- **Mirrors.** `0xb` and `0xc` are one function with no side
  (`mirror_pair_is_one_handler` holds for them). 1 and 2 are not a pair:
  2 is not a mode-6 state. Map it to "unreachable" and do not port it as
  an arm, since the original would hang. `0x58` and `0x59` are not a pair
  either: they are two phases, launch and then settle.
- **Port `0x58` as two passes.** The first pass is in the entry frame,
  chained from the mode-2 prologue, and does the launch. The second pass
  is the next frame, sets the clip and goes to `0x59`. The entry frame's
  gravity is the beach's (airborne was 0 in record N). From then on it is
  14.4.
- **The slerp must keep its quirks**: the 0.999999 stop, the acos table,
  and the restart from the current rows each pass. A clean slerp
  differs by more than 1e-6 on 22 % of the `0x59` pairs (ablation) and
  reaches the target where the game stops 0.16° short.
- **The air turn is not the ground turn.** It is maneuver `0x12`, with
  rate `s a h 875` and limit `s e0 30`, and it does not accumulate
  `0xdc4`/`0xdc0`. `s` needs `0x1574`.
- **Frame order inside the player update:** `FUN_004f1c30` (the trick
  inputs), the state machine, `FUN_004c7e90` (the spin controller), the
  body step, then the board update. The arms read momentum before the
  body step. The body step uses the momentum the arm left (`0x58`'s
  launch).
- `FUN_004b5d40`'s pull uses this frame's `surface_point`. It must come
  after the query in the board update, not before.
- Unported here: `FUN_004d5bc0` and the `0x11` arm (AIR.md); the spin
  controller `FUN_004c7e90`/`FUN_004c8070` (no lane owns it; it turns the
  body on 2745 recorded `0xb` pairs); the landing test (LANDING.md); state
  1's clip logic.
- **Float32 at every step.** `0xdd8` (the air turn), `0xdbc` and `0xd70`
  (`FUN_004b5e80`) are bit-equal only when each x87 operation is rounded to
  float32 in the game's order. The same holds for the slerp's stop frame.

## 11. Not settled

- State 1 and `0xc` are not recorded (LIVE_REQUEST in the lane report).
  The trick inputs come from `FUN_004f1c30`, which this account has not
  read.
- `0x5e` has no writer found. Its crash branch is dead (section 3.5).
- The x87 precision. It decides the slerp's stop frame within one ulp,
  and one pair differs (section 9).
- The landing test: LANDING.md (plan 6 Task 12).
- `0x45c`/`0x45e`: their setters are the `0x12` launch branches (AIR.md).
  This account only uses them.

## 12. Constants

Read from `kspsOLD.exe` (`limits_model.exe_bytes`):

| constant | address | value | use |
|---|---|---|---|
| air gravity | `0x66829c` × `0x633678` | 20 × 0.72 = 14.4 | board update, airborne at entry |
| beach gravity | `0x6e9928[level]` × `0x668298` | per beach × 1.0 | board update, grounded at entry |
| contact height | `0x62e5ac` | 0.05 | board update |
| landing damping | `0x62e40c` | 0.25 | `momentum.y` on a clean landing |
| launch | `0x6682e4`, `0x6682e8`, `0x633630` | 1.0, 1.0, -3.5 | `0x58` first pass |
| slerp stop | `0x632f84` | float32(0.999999) | `FUN_0049ef10` |
| slerp small angle | `0x632f80` | 1e-7 | `FUN_0049ef10` |
| acos table step | `0x633004` | 1/8192 | `FUN_004a35a0`, table at `0x6d21c8` |
| air turn | `0x633618`, `0x62f8c8`, `0x62e2a0` | 875, 30, -1 (dir 4) | `FUN_004aefb0`, maneuver `0x12` |
| flight orientation switch | `0x669fe8` | 1.0 | `0xb`/`0xc`/1 call `FUN_004d5bc0` |

## 13. Headline figures: what comes from where

Every figure is reproduced by `python tools/compare/checks/flip/check_flip.py`
over its 12 default recordings, unless named otherwise.

| figure | inputs from record N | inputs from record N+1 | label |
|---|---|---|---|
| next state, every group | state, base, mode, airborne, zone, flags, clip, momentum, node2 row 1, `0xd64` | `h`, stick_x (the step's inputs) | prediction |
| entry and `0x58` words, `0xd70` | momentum, flags | `h` | prediction |
| position, record N only column | position, momentum | `h` | prediction |
| position, oracle column | position, momentum, rows, flags | `h`; solved point `0xcfc` and surface point `0xdf4` | ORACLE-FED |
| `|dmom|/|mom|` | momentum, airborne, gravity | `h` | prediction (non-contact frames only) |
| `0x59` rows, slerp | rows, `0x1960`, `0x1964`, level, `0x461` | `h` | prediction |
| `0xb` turn words and rows | rows, `0xdd8`, `0xd14`, `0x19fc`, `0x1574`, `0x434`, flags | `h`, stick_x | prediction |
| acos-table ablation | as `0x59` rows | `h` | `--exact-acos` on coverage_trestles_1, coverage_wavehouse_1 |
| pull ablation | as the oracle column | as the oracle column | `--no-pull`, ORACLE-FED |
| census | state, mode | state, mode (the transition) | counted, `census_flip.py` over 32 recordings |

No constant in this account is FITTED.
