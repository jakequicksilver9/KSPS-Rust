# The landing tests: what makes a touchdown clean or a crash

When an airborne flip state touches the water, the board update runs a
landing test. The test decides two things. First, is this a clean landing or
a crash? Second, if it is clean, what grade does it get? This account covers:

- the landing branch of the board update `FUN_004b2480`
  (`0x4b2ea8..0x4b300c`);
- its two tests, `FUN_004b19e0` (the usual one) and `FUN_004b11f0` (taken
  when `0x460` is set);
- the trick-crash code `FUN_004b1520`;
- the two crashes the branch can start: `FUN_004b0520(code, 0)` (LIMITS.md
  3.1) and `FUN_004b0c10(0x140, 0x141)`;
- the landing grade `0xd9c`, and how it relates to the turn in the air (the
  stick turn and the spin controller, AIR.md 6.1 and 6.2).

Sources: `kspsOLD.exe`, read through the Ghidra export in `captures/re/`
(`FUN_004b2480`, `FUN_004b19e0`, `FUN_004b11f0`, `FUN_004b1520`,
`FUN_004b14e0`, `FUN_004b0c10`, `FUN_004d8c20`, `FUN_004aeed0`,
`FUN_004db420`, `FUN_004b5f60`, `FUN_004cc580`, `FUN_004abc10`,
`FUN_004e8510`, plus their disassembly), and the recordings. The checker is
`tools/compare/checks/landing/check_landing.py`, and the model it runs is
`landing_model.py` beside it (section 10). Addresses are virtual addresses in
`kspsOLD.exe`. The notation follows FLIP.md:

- `P` is the player.
- `M = P+0x36c` is the motion block. Every function here runs on `M`, so
  `M+x` is `P+0x36c+x`. Offsets with no prefix are `P+`.
- The body is `*(P+0x374)`: velocity at `+0x14`, rows at
  `+0x2c/+0x3c/+0x4c`, momentum at `+0x6c`.
- `row1` is the board's up axis and `row2` its nose (FLIP.md 3.2).

## 1. Where it runs

The landing branch runs in the board update, in the frame the rider comes
down. The player update calls things in this order (FLIP.md 10):

1. the trick inputs;
2. the state machine (the arm: for `0xb`/`0xc` (`FUN_004d6380`) and 1
   (`FUN_004d6620`), the stick turn when `0x1878` is clear, then
   `FUN_004d5bc0(0x462, h, 1)` when `0x45e` is clear or `0x462` is set,
   FLIP.md 3.3 step 8 and 3.4 step 6);
3. the spin controller `FUN_004c7e90` when `0x1878` is set: the type-4
   auto-yaw that the `0x12` launch starts, or a type 0..3 spin, each a yaw
   about world up (AIR.md 6.2);
4. the body step;
5. the board update.

Inside the board update, these steps come before the test:

- The first wave query runs (`FUN_005c25d0` at `0x4b2b08`). Its argument
  block holds out-pointers to zone `M+0xa48` (`0xdb4`) and water velocity
  `M+0x9e8` (`0xd54`) (`0x4b26f0`, `0x4b2705`). `FUN_005c22b0` at
  `0x4b2bdf` writes `surface_point` `0xdf4`.
- The heading is set: `M+0xc` (`0x378`) := `forward_local` `(0,0,1)`
  carried through the body rows (`0x4b294e..0x4b298a`). This is `row2` at
  that moment, after the arm and the spin controller have turned the body.
  Nothing between the frame's start and `0x4b294e` turns the rows on the
  airborne path (the calls at `0x4b2567..0x4b293f` read them;
  `FUN_004b50e0`, which calls `FUN_004d5bc0` at `0x4b55db`, is reached only
  with airborne clear, `0x4b2628..0x4b2641`).
- **So the test reads the rows of this frame's spin controller step.** In
  particular the touchdown frame's own auto-yaw step (about 0.5° at
  `h` = 1/60 on the recorded flights) is in the heading the bands grade.
  The yaw is about world up, so it leaves `row1.y` (the tilt gate's input)
  unchanged.
- The contact test runs (FLIP.md 4.4). The landing branch is entered only on
  contact, that is, height < 0.05.

The board node `*(P+0xd24)` is copied from the body later in the board
update (RIDER_STEP.md 1; AIR.md 8). At the test, the node therefore still
holds **the previous frame's matrix**, which is record N's `node2`.

## 2. The landing branch (`0x4b2ea8..0x4b300c`)

On contact:

1. **The descent test.** If the body's velocity y (body `+0x18`) is not
   `< 0` (`0x4b2eab`; NaN counts as not), nothing below runs.
2. If airborne (`M+0xe8` = `0x454`) is set: `M+0xa70` (`0xddc`) := 1.0
   (`0x4b2ec9`).
3. States other than `0xc`, `0xb`, `0x59` and 1 (`0x4b2ed3..0x4b2eee`) go
   straight to step 9.
4. A splash effect: `FUN_005aea70` when `0x45c` is set, else `FUN_005aeae0`
   (`0x4b2ef4..0x4b2f10`). These are on `*(P+0x28)`; that they are effects
   is *inference*.
5. turn_rate `0xdd8` := 0 (`0x4b2f1b`).
6. **When `0x460` is set** (`0x4b2f15`):
   - with `0x45f` also set: **no test**. The landing is clean (step 8), and
     `0xd9c` keeps its old value (`0x4b2f2d` -> `0x4b2f58` -> `0x4b2fdf`);
   - with `0x45f` clear: `FUN_004b11f0` (section 4) at `0x4b2f3a`. If it
     returns 0, the landing is clean (step 8). If it returns 1:
     `FUN_004b0520(crash_code, 0)` (`0x4b2f4e`), then **straight to step 9**
     (`0x4b2f53`). There is no steer_mode test on this path, so the update
     goes on even after the crash launch.
7. **When `0x460` is clear**: `FUN_004b19e0` (section 3) at `0x4b2f6d`. If
   it returns 0, the landing is clean (step 8). If it returns 1:
   - with `0x462` set: `FUN_004b0c10(0x140, 0x141)` (`0x4b2f8c`, section
     6.2), then `FUN_005b41b0(P+0x1594)`;
   - otherwise: `FUN_004b0520(crash_code M+0xa34, 0)` (`0x4b2fb1`).

   Then, if steer_mode `M+0x9a8` (`0xd14`) is 8 (`0x4b2fb6`): `0x45c` := 0,
   `0x45d` := 0, and **the board update returns at once**. The placement,
   the momentum step, `0xd6c += h` and the node copy are all skipped, and
   airborne stays 1. Otherwise go to step 9.
8. **A clean landing**: `momentum.y *= 0.25` (`0x4b2fdf`, `[0x62e40c]`).
9. `0x4b2fee`: airborne := 0, `0x45c` := 0, `0x45d` := 0. The position is
   then placed and the general grounded path runs (FLIP.md 4.4 and 8;
   RIDER_STEP.md 3).

**Which crash, and whether the update goes on.** Only the crash launch
`FUN_004b07c0` sets steer_mode 8 (`0x4b0bc3`, RIDER_STEP.md 2).
`FUN_004b0520` calls it unless the code's flags1 has `0x20`. Codes 0..7 have
flags1 `0x11` (LIMITS.md 3.1), so they always launch. The outcomes are:

- **`FUN_004b19e0` crash with `0x462` clear:** the board update returns
  early with airborne 1 and steer_mode 8. This is the recorded case.
- **`FUN_004b11f0` crash:** the update also launches, but it skips the
  test at `0x4b2fb6`, so airborne is cleared and the grounded path runs.
  Recorded once (`plan6_land_seb_sm2b` record 668: code 3, steer_mode 8,
  airborne 0).
- **`FUN_004b0c10`:** no launch. The update goes on with wiped set
  (section 6.2).

Both tests take two stack arguments (`RET 8`): `&local` (`ESP+0x9c`) and
`EBP`. Neither function reads them (*inference*: neither has a read at
those stack offsets).

## 3. `FUN_004b19e0`: the test when `0x460` is clear

It reads, at the moment of the test:

- body `row1`;
- the heading `M+0xc`;
- `landing_ref_dir` `M+0xa5c..0xa64` (`0xdc8..0xdd0`);
- flags `0x1828`, `0x15d8`, `0x461`, `0x462`;
- zone `M+0xa48`;
- `DAT_006ecfdc`;
- through `FUN_004db420`: `0x1924`, control `0xcf`, `0x45f`, the node and
  `surface_point`.

It writes:

- the grade `M+0xa30` (`0xd9c`);
- `landing_ref_dir`;
- `0x19d0..0x19ec`;
- through `FUN_004b1520`, `crash_code` `M+0xa34` (`0xda0`).

In order:

1. `FUN_004aeed0(0, 1)` (`0x4b1a08`). With its second argument set, the
   function does not change `air_spin` `0xdbc`. When `|air_spin| > π − 0.35`
   (`0x6330e4`, `0x6682d0`), it calls `FUN_004f4790(9, 1)` on `P+0x1008`.
   That is the score object's half-turn counter (AIR.md 6.1): a turn within
   20° of a half turn is credited at the landing. Nothing in the snapshot
   changes (*inference*: the counter lives behind `P+0x1008+0x1c0`).
2. **State `0x59`** (`0x4b1a13`): grade := 0, return 0. The upside-down
   recovery always lands clean.
3. **`0x1828` or `0x15d8` set** (`0x4b1a1d`, `0x4b1a25`). `0x1828` means
   the state-1 (trick) arm ran this frame, also on the frame of the release
   exit, where the state is already `0xb` (plan 7, TRICK.md 7: the touchdown
   takes the trick branch; `FUN_004b11f0` step 2 likewise). `0x15d8` means the trick inputs
   queued a trick with flag `0x20` (section 11):
   - `0x19d0..0x19ec` := 0 (`0x4b1a31..0x4b1a5b`);
   - if `DAT_006ecfdc` is 0: `FUN_004b1520()` writes the trick-crash code
     (section 5). Then, unless player 2 (`FUN_004db4b0`) or `0x462` is set,
     `FUN_00447100(9)` on `*(0x6a8acc)+0x454` (a hint message: it counts and
     shows message 9, *inference*). **Return 1.** The grade is not written;
   - if `DAT_006ecfdc` is not 0: go on to step 5.
4. **Neither flag set, and `0x462` set** (`0x4b1aa3`): **return 1** at once.
   Nothing is written: no grade, no code, no zeroing. This is the branch the
   B1 review found missing. With `0x460` clear, the caller then always takes
   `FUN_004b0c10(0x140, 0x141)`. The caller also takes it after step 3 when
   `0x462` is set.
5. **The gate** (`0x4b1ab5..0x4b1b25`). If any of the following holds,
   grade := 0 and return 0 (clean), in this order:
   1. `FUN_004db420()` is true. That needs both of these:
      - `0x1924 != -1`, or control `0xcf` (F) held;
      - `0x45f` set, or `FUN_004b5f60()`. `FUN_004b5f60` is true when the
        board node's position is within `sqrt(0.4)` of `surface_point`
        `0xdf4`, with y ignored when `0x45e` is set.

      The second half is the same test as in the `0x11` arm's tube entry
      (AIR.md 7, step 5).
   2. `0x461` (air_from_ride) is set.
   3. The zone is 7, 8 or 0.
   4. `|row1 · (0,1,0)| > 0.9063` (`0x63365c`, cos 25°). The board is within
      25° of level, or of upside down.

   So **the heading is graded only when the board comes down tilted more
   than 25°** on a flight that did not start from the ride (`0x461` clear),
   outside zones 7, 8 and 0.
6. **The launch-heading rewrite** (`0x4b1b2b..0x4b1d47`). Let
   `ref = landing_ref_dir`:
   1. `ref.x := |ref.x|`, negated when the beach's break flag is set. The
      flag is the dword at `0x6e9910 + 0x214 * level` (stride 532 bytes,
      133 dwords; level = `*(0x71bff4)+0x268`, `0x4b1b2b..0x4b1b49`).
   2. If `|ref.y| ≥ |ref.z|` (a tie or a NaN counts here too): `ref.y :=
      −ref.y`, `ref.z := 0`. Otherwise `ref.z := −ref.z`, `ref.y := 0`.
   3. `ref` is normalised when `|ref|² > 1e-10` (`0x6330e0` squared) and
      **stored back** to `0xdc8..0xdd0`.

   The heading is flattened onto the same plane: `(h.x, h.y, 0)` in the
   first case, `(h.x, 0, h.z)` in the second. It is normalised under the
   same rule, and `dot = (h.z ref.z + h.y ref.y) + h.x ref.x`.

   The launch branches of `FUN_004af8d0` write `landing_ref_dir` as a copy
   of the heading (AIR.md 5; the field map, `landing_ref_dir`). The rewrite
   therefore turns the launch heading into its mirror:
   - the larger of its y/z components is reversed;
   - x is pointed along the break.

   The grade measures how close the landing heading is to that mirror.
   *Inference*: a turn that brings the nose round to face back the way it
   came scores best.
7. **The bands** (`0x4b1d65..0x4b1e2b`). Read from the binary. The
   recordings exercise only the crash band (one touchdown); grades 1, 2,
   `0x10`, `0x11` and `0x12` are never recorded:

   | `dot` | angle to the mirrored launch heading | grade `0xd9c` | result |
   |---|---|---|---|
   | `> 0.9781476` (`0x63312c`) | under 12° | 1 | clean |
   | `(0.866, 0.9781476]` (`0x633130`) | 12° to 30° | 0 | clean |
   | `(0.5, 0.866]` (`0x633134`) | 30° to 60° | 2 | clean |
   | `[−0.5, 0.5]` | 60° to 120° | not written | **crash** |
   | `[−0.866, −0.5)` | 120° to 150° | `0x12` | clean |
   | `[−0.9781476, −0.866)` | 150° to 168° | `0x10` | clean |
   | `< −0.9781476` | over 168° | `0x11` | clean |

   **The crash band** (`0x4b1e41`):
   - `0x19d0..0x19ec` := 0;
   - if `DAT_006ecfdc` is set, return 0, and the grade is not written;
   - otherwise `FUN_004b1520()`, then `FUN_00447100(5)` unless player 2, and
     **return 1**.

`DAT_006ecfdc` is the debug toggle "No Wipeouts". The image pushes its
address with that string at `0x4e9088` (`FUN_004e8510`, a debug menu). No
instruction in the image stores to it: a scan of every file-backed section
for its address (`check_landing.py --refs`) finds 6 reads and that push. It
is 0 in play.

## 4. `FUN_004b11f0`: the test when `0x460` is set and `0x45f` clear

**Read from the binary only.** `0x460` is never set at a recorded
touchdown.

`0x460` is set by `0x23`'s exit to mode 6 when steer_mode is 1 or 2
(`0x4ceb76`; the field map, `unk_player_0460`). That is a jump from the
J-turn's settle state while turning. The test, in order:

1. `FUN_004aeed0(0, 1)`, as in section 3.
2. **`0x1828` or `0x15d8` set** (`0x4b1205..0x4b1217`):
   `0x19d0..0x19ec` := 0. If `DAT_006ecfdc` is 0: `FUN_004b1520()` and
   **return 1** (`0x4b14cf`). There is no hint call, and no `0x462` branch.
   If `DAT_006ecfdc` is set, the test falls through to step 3, the rebuild
   (`landing_model` does the same).
3. **The reference is rebuilt from the wave axis** `A = M+0xa94..0xa9c`
   (`0xe00..0xe08`; only `A.x` and `A.z` are read):
   1. `d = (−Z)·(A.x, 0, A.z)`, and `v = −Z − d (A.x, 0, A.z)`, with
      `Z = (0,0,1)`;
   2. `v` is normalised when `|v|² > 1e-10`;
   3. `ref := 0.70710677 (A.x + v.x, v.y, A.z + v.z)` (`0x633640`), which is
      the bisector of `A` and `v`;
   4. `ref` is stored to `0xdc8..0xdd0` (`0x4b1391`).

   There is no gate: no zone, tilt, `0x461` or `FUN_004db420` test.
4. The heading's `(h.x, 0, h.z)`, normalised, is dotted with `ref`. Grades:
   - `> 0.9781476`: 1;
   - `(0.5, 0.9781476]`: 0;
   - `< −0.9781476`: `0x11`;
   - `[−0.9781476, −0.5)`: `0x10`;
   - `[−0.5, 0.5]`: crash.

   On a crash, `FUN_004b14e0` zeroes `0x19d0..0x19ec`. Then, if
   `DAT_006ecfdc` is 0, `FUN_004b1520()` runs and the test returns 1.
   Otherwise it returns 0 with the grade not written.

The caller ignores `0x462` on this path: a 1 always means
`FUN_004b0520(crash_code, 0)`.

## 5. `FUN_004b1520`: the trick-crash code (0..7)

The code is written to `crash_code` `M+0xa34` (`0xda0`). It is computed as
follows:

1. `f` = `(0,0,1)` through the board node `*(M+0x9b8)+0x4c`. This is record
   N's node2 `row2`, the board's nose one frame old (section 1). Then
   `f.y := 0`, and `f` is normalised when `|f|² > 1e-10` (the factor rounds
   to float32, since `FUN_004025b0` takes it as a float argument).
2. `m` = momentum, with `m.x -= 0.3 * water_velocity.x` (`0x6682f8`,
   `M+0x9e8`). Then `m.y := 0`, and `m` is normalised the same way.
3. `c = (m.z f.z + f.x m.x) + m.y f.y`, `s = (f × m) · (0,1,0)`, and
   `stance = 0x1dc`.
4. Let "same" mean `(s ≥ 0) == (stance ≠ 0)`. The code is:

   | `c` | code |
   |---|---|
   | `≥ 0.924` (`0x633650`) | 0 |
   | `[0.383, 0.924)` (`0x63364c`) | 5 if same, else 4 |
   | `[−0.383, 0.383)` (`0x633648`) | 3 if same, else 2 |
   | `[−0.924, −0.383)` (`0x633644`) | 7 if same, else 6 |
   | `< −0.924` | 1 |

   So the code says which way the board was pointing relative to its travel
   when it went down: along it, across it on either side, or against it
   (*inference* from the arithmetic).

Before the bands, `FUN_004d8b20()` may call `FUN_0058b230(2 or 3, 0, 0)` on
`0x71c3bc` (a camera or sound cue, *inference*). Nothing in the snapshot
changes.

## 6. The two crashes

### 6.1 `FUN_004b0520(code, 0)`

The trick codes 0..7 run the crash of LIMITS.md 3.1:

- crash_code, wiped `0xd74`, `wipe_limit` 50;
- the copy to `0x15f4`, and `0x19d0..0x19ec` := 0;
- `FUN_004d8db0(code)`: state `0x54`, mode 3, the pelvis set-up. With
  `mode_copy` 6 and `0x45c` clear, the board momentum is multiplied by 0.4;
- the launch `FUN_004b07c0` (steer_mode 8, airborne 1);
- `0x71c07c += 10` in single player.

All eight rows have flags1 `0x11` and launch `0x3` (LIMITS.md 3.1).

### 6.2 `FUN_004b0c10(0x140, 0x141)`: the crash with `0x462` set

**Read from the binary only.** `0x462` is never set in the recordings.

`0x462` (air_assist) is set when the prologue's `0x19c8` is: a trick `0x27`
request early in the flight (FLIP.md 3.3, AIR.md 2). It is never set in the
recordings. In order (`0x4b0c10..0x4b0dca`):

1. `FUN_004d6f00`: when the player's camera target equals `0x1a1c`,
   `FUN_004ccc00(0x1a08)` (*inference*: a camera-clip hand-over).
2. wiped `M+0xa08` (`0xd74`) := 1.
3. `M+0x338` (0x21c bytes) is copied to `P+0x15f4`, as in `FUN_004b0520`.
4. `wipe_limit` `M+0xa40` (`0xdac`) := 50.0.
5. `FUN_004f6d80(0)` and `FUN_004db7a0()` (feedback, *inference*).
6. `0x19d0..0x19ec` := 0.
7. `FUN_004c8f10`: `0x15d8`, `0x1827` := 0; `0x181c`, `0x1814`, `0x1818`
   := −1.
8. `FUN_004d8c20(0x140, 0x141)`, on `P`:
   - `FUN_004f4990(1)`;
   - `pelvis_velocity` `0x1894` := `(0,0,0)` (`0x6e9768`);
   - `pelvis_point` `0x18a0` := the world position of `BIP01 PELVIS`;
   - **state `0x54`, mode 3**;
   - `wipe_clip_4` `0x18f8` := `0x140`, `wipe_clip_5` `0x18fc` := `0x141`,
     `wipe_clip_6` `0x1900` := −1;
   - `pelvis_floor` `0x18d0` := `pelvis_point.y − 1.5`;
   - `0x1960` := 0, `0x1964` := 0.3;
   - `wipe_normal` `0x18b8` := normal `0xd60`;
   - `wipe_phase` `0x18c8` := 4;
   - `pelvis_in_air` `0x1910` := 0, `0x1810` := 0;
   - `wipe_zone` `0x18c4` := zone;
   - `wipe_water_velocity` `0x18ac` := `0xd54`;
   - body `+0x94` := 0 unless player 2.
9. Camera calls when the camera is not on this rider, then
   `FUN_0059b810(1, player, 1)`, an event broadcast to the listeners at
   `0x7495c8` (*inference*: score and HUD).

Compared with `FUN_004b0520`, this crash:

- writes no `crash_code`;
- calls no `FUN_004d8db0`, so there is no impulse and `pelvis_velocity` is
  0;
- calls no launch, so steer_mode is not 8. The board update therefore
  clears airborne, places the rider and runs the grounded path with wiped
  set;
- adds no clock penalty;
- starts in wipe phase 4 with clips `0x140`/`0x141`.

*Inference*: a deliberate bail-out that always ends in its own wipe-out.

### 6.3 What `0x19d0..0x19ec` hold

They hold two short lists of level-object ids (field names in
`field_map.d/landing.json`):

- `FUN_004cc580`, called from the board update at `0x4b2dd9`, appends an id
  to `0x19d0..0x19d8` while the count `0x19dc` is below 3, skipping
  duplicates.
- `FUN_004abc10` scores them on level 9 (the `sebastian_pier` check, events
  `0xab`/`0xaa`). It also keeps the second list `0x19e0..0x19e8` with count
  `0x19ec`.

Every crash path clears both lists, so a crash forfeits the object bonus
(*inference* from the scoring calls). The lists are 0 at every recorded
touchdown, so their zeroing cannot be seen in the recordings.

## 7. The landing grade

`0xd9c` is written only by the two tests: by the gate and the bands, never
on a crash. Its readers are:

- **The `0x11` arm's first pass**, in the next frame. It tests the low byte
  of the grade with `TEST AL,0x4` (`0x4d5441..0x4d545b`; AIR.md 7) and plays
  clip `0x14` when that bit is set, else `0x13`. **No value a test writes
  (0, 1, 2, `0x10`, `0x11`, `0x12`) has bit `0x4` set**, so a landing always
  plays clip `0x13`: the grade never selects `0x14`. The arm then
  broadcasts `FUN_0059b810(0, player, grade)` (`0x4d54e9`), which passes
  the grade on to the listeners (*inference*: score and HUD).
- The unreachable `0x5e` arm (`0x4d588c`).

It persists: a landing with `0x460` and `0x45f` both set, or a crash, leaves
the previous value.

Recorded grades (section 10): 0 on 311 touchdowns, 2 on 2, `0x11` on 3
(the test writes it on 316 of 334; the other 18 are crashes). Grades 1,
`0x10` and `0x12` are read from the binary only.

**Relation to the turn in the air.** The grade compares two things:

- the heading at the test: `row2` after the stick turn (AIR.md 6.1;
  FLIP.md 3.3), `FUN_004d5bc0` (AIR.md 9), and the spin controller's yaw
  (AIR.md 6.2);
- the mirror of `landing_ref_dir`.

The `0x12` arm starts the spin controller's type-4 auto-yaw
(`FUN_004c8070(…, 4, T)`). AIR.md 6.2 says the auto-yaw turns the nose
towards `(v.x, −v.y, −v.z)`, the launch nose `v` with y and z reversed. The
test's mirror reverses only the larger of y and z, drops the other, and
points x along the break. *Inference*: the two agree on the reversed
component, so a flight the auto-yaw finishes should grade well, and a
flight the stick cuts short (the stick block cancels the auto-yaw, AIR.md
6.2) grades by wherever the stick left the nose.

Measured (section 10): on the 24 recorded touchdowns with the auto-yaw
running, the touchdown frame's own step (0.502..0.509°) is part of the
graded heading. On 16 of them (`plan6_land_seb_spin12` 4,
`plan6_land_seb_trick_g` 12) it moves `dot` from 0.8648164 to 0.8670786, across the 0.866
band: grade 0 instead of 2. Leave the step out and those 16 grade wrong.

The heading decides nothing in two cases:

- every flight launched from the ride (`0x461` set);
- every landing with the board within 25° of level.

Separately, `FUN_004aeed0(0, 1)` at the start of each test credits a
near-complete half turn of `air_spin` to the score (section 3, step 1).

## 8. Fields read and written

| piece | reads | writes |
|---|---|---|
| landing branch | body velocity y, airborne, state, `0x45c`, `0x45f`, `0x460`, `0x462`, steer_mode | `0xddc`, `0xdd8`, momentum y (clean), airborne, `0x45c`, `0x45d` |
| `FUN_004b19e0` | state, `0x1828`, `0x15d8`, `0x461`, `0x462`, `0x1924`, control `0xcf`, `0x45f`, `0x45e`, node2 (translation and row 2), `0xdf4`, zone `0xdb4`, body `row1`, heading `0x378`, `0xdc8`, break flag, `0xdbc` | `0xd9c`, `0xdc8..0xdd0`, `0x19d0..0x19ec`, via `FUN_004b1520` `0xda0` |
| `FUN_004b11f0` | `0x1828`, `0x15d8`, `0xe00`, `0xe08`, heading `0x378`, `0xdbc` | `0xd9c`, `0xdc8..0xdd0`, `0x19d0..0x19ec`, `0xda0` |
| `FUN_004b1520` | node2 row 2, momentum, `0xd54`, stance `0x1dc` | `0xda0` |
| `FUN_004b0520` | LIMITS.md 3.1 | LIMITS.md 3.1 |
| `FUN_004b0c10` | `0xd60`, `0xdb4`, `0xd54`, the pelvis bone | `0xd74`, `0x15f4..`, `0xdac`, `0x19d0..0x19ec`, `0x15d8`, `0x1827`, `0x181c`, `0x1814`, `0x1818`, `0x2c`, `0x34`, `0x1894`, `0x18a0`, `0x18f8..0x1900`, `0x18d0`, `0x1960`, `0x1964`, `0x18b8`, `0x18c8`, `0x1910`, `0x1810`, `0x18c4`, `0x18ac` |

New names: `landing_grade` (`0xd9c`), the `prop_hit_*` words
(`0x19d0..0x19ec`), and `trick_flag20` (`0x15d8`, which was
`unk_player_15d8`). They are in `field_map.d/landing.json`.

## 9. Reads outside the snapshot (ORACLE-FED) and play-time rules

In the checker, the test's inputs come from two places:

- from record N: state (through the arm), flags, `0x1924`, stance,
  `landing_ref_dir`, `A`, momentum, node2, body rows, turned as the frame
  turns them before the board update (section 1: the arm's stick turn,
  `FUN_004d5bc0`, the spin controller; `check_landing.rows_at_test`);
- from the step's own inputs: `h`, stick_x, and the buttons in record N+1's
  header: F (control `0xcf`) and Spin Left/Right (bits `0x10`/`0x20`,
  actions `0xbc`/`0xbf`), which run the spin controller's button clock.

The table lists what else it reads.

| read | where | checker input | play-time rule |
|---|---|---|---|
| contact (solved point `0xcfc`) | entry to the branch | record N+1 (FLIP.md 8) | FLIP.md 8: the ported wave query |
| zone `0xdb4` | the gate, `0x4b1ad4` | record N+1; record N under `--from-n`, with the same result | this frame's first query (`0x4b2b08`), before the test. Inside the wave extent it always answers. Outside it (RIDER_STEP.md 3.1) the flat-water path at `0x4b2c07` sets zone 2 and does not rewrite `0xdf4` or `0xd54`, so the test reads the previous values of those two. States `0x58`, `0x12` and `0x25` skip the query, but they are not landing states |
| `surface_point` `0xdf4` | `FUN_004b5f60` through `FUN_004db420` | record N+1 / record N | the same query (`FUN_005c22b0`); on flat water, the previous value |
| water velocity x `0xd54` | `FUN_004b1520` | record N+1 / record N | the same query's out-pointer. The second query (`0x4b4595`) writes it again after the test, but a `FUN_004b19e0` crash returns before that |
| heading `0x378` | the bands | record N+1's `0x378` (exact: the board update's own copy of `row2`); under `--from-n` the model's `row2` | the port's own rows after the arm, `FUN_004d5bc0` and `FUN_004c7e90`. There is no oracle in play |
| `row1` (tilt) | the tilt gate | the model's in both modes. Record N+1's `row1` cannot stand in: the grounded path after the test levels the board (section 10, "the 22") | as above |

No read stalls play. With no recording, the port has every input at the
moment of the test, as long as it keeps `0xdf4` and `0xd54` across a
flat-water frame.

## 10. Verification and worked examples

### The recordings and the script

`python tools/compare/checks/landing/check_landing.py`. It reads the 12
recordings with flip states (`check_flip.DEFAULT`) and keeps every pair
N -> N+1 (consecutive, both live) that meets all of these:

- record N is in mode 6, state `0xb`, `0xc`, `0x59` or 1;
- record N is airborne;
- record N+1 is either not airborne or crashed (`0x54`/3).

That gives **229 touchdowns: 228 clean, 1 crash**. `--all` reads all 32
recordings over 1 MB and finds the same 229. `--land` adds lane L2's 11
landing recordings (`captures/compare/plan6_land_seb_*.snap`, `land.py`:
jumps, jumps12, jumps12_long, sm2, sm2b, spin, spin12, steer, trick12_gdown,
trick_cup, trick_g): **105 touchdowns, 88 clean, 17 crashes, 38 distinct**.
`--all --land` scores all 334. It also counts the pairs of
the same shape that it does not score:

- 556 whose record N+1 is `WRITTEN`: the coverage recorder's seed write
  resets airborne, so these are not landings;
- 40 in the attract-mode demos (`fm_demo*`, flags `DEMO|PAUSED`). The
  demos do not run this code: the heading there is fixed at `(0,0,−1)`, and
  `0xd9c` holds junk (the detail file's `FLAGGED` lines).

The coverage windows repeat one seed, so the 229 are **27 distinct
situations** (by file and momentum): 14 in `0x59` and 13 in `0xb`.

For each touchdown, `flip_model.step` runs the arm and the free flight
(FLIP.md). `check_landing.rows_at_test` then turns the rows as the rest of
the frame does before the board update: the state-1 arm's stick turn (which
`flip_model` leaves out, FLIP.md 3.4 step 5), `FUN_004d5bc0(0x462, h, 1)`
where the arm calls it (`air_model.settle`), and the spin controller
`FUN_004c7e90` (a copy of `air_model.autorot_step` with the button clock fed
from bits `0x10`/`0x20`). Then `landing_model.landing` runs the branch and
the test, in float32 at every x87 step.

### Results

Default run (zone, surface point, water velocity and the heading `0x378`
from record N+1), `--all --land`:

| score | 12 default files | `--land` (11 files) | all 43 |
|---|---|---|---|
| touchdowns (distinct) | 229 (27) | 105 (38) | 334 (65) |
| outcome (clean or crash) | 229 of 229 | 105 of 105 | 334 of 334 |
| grade `0xd9c` | 229 of 229 (written on 228) | 105 of 105 (written on 88) | 334 of 334 |
| `landing_ref_dir` `0xdc8`, bit-equal | 229 of 229 (rewritten on 1) | 105 of 105 (rewritten on 37) | 334 of 334 |
| crash code `0xda0` | 1 of 1 (6) | 17 of 17 (0 x11, 2, 3 x3, 4, 6) | 18 of 18 |
| steer_mode 8; airborne 1 after a `FUN_004b19e0` crash, 0 after a `FUN_004b11f0` crash | 1 of 1 | 17 of 17 | 18 of 18 |
| `0x19d0..0x19ec` zero after a zeroing test | 1 of 1 | 17 of 17 | 18 of 18 |
| model `row2` vs recorded `0x378` | max 1.3e-3 (7 at 7e-4..1.3e-3, below) | max 4.3e-7 | |

`--from-n` takes zone, surface point and water velocity from record N and
the heading from the model's `row2`. **It gives the same figures on every
line, on all 334**, so the outcomes, grades, rewrites and codes are
predicted from record N plus the step's inputs, given the touchdown frame.

Branches taken (all 334; the same with `--from-n`):

| state | outcome | branch | count | grades / codes |
|---|---|---|---|---|
| `0x59` | clean | `0x59` exit | 55 | 0 |
| `0xb` | clean | `0x461` gate | 173 | 0 |
| `0xb`, `0xc` | clean | tilt gate (level) | 56 | 0 |
| `0xb` | clean | `FUN_004b19e0` bands | 27 | 0 x22, 2 x2, `0x11` x3 |
| `0xb`, `0xc` | crash | `FUN_004b19e0` crash band | 5 | codes 2, 3, 3, 6, 6 |
| `0xc` | clean | `FUN_004b11f0` bands | 5 | 0 |
| `0xc` | crash | `FUN_004b11f0` crash band | 1 | code 3 |
| 1 | crash | trick (`0x1828`) | 12 | codes 0 x11, 4 |

**The 22 (round-2 finding).** The checker of the first two rounds took
`row1` and the heading from record N+1 whenever `FUN_004d5bc0` or the spin
controller had turned the body. On the 22 `--land` touchdowns flown with the
auto-yaw running (`0x1878` set, type 4: trick_g 12, trick12_gdown 5,
spin12 4, jumps12 1) the board was tilted at the test (`|row1.y|`
0.7661, 0.8146 or 0.8591, below 0.9063), so the game graded the heading and
rewrote `landing_ref_dir`. Record N+1's `row1` comes after the grounded
path, which levels the board (`|row1.y|` about 0.97), so the checker took
the level gate and kept the old ref: 22 ref misses, and one grade miss
(jumps12 record 83, grade 2). With `--from-n` it had the tilt right but the
heading without the touchdown frame's own auto-yaw step: `dot` 0.8648164
instead of 0.8670786 on 16 of them, grade 2 instead of 0. The fix is the
order of section 1: the test reads the rows after the arm, `FUN_004d5bc0`
and the spin controller of the same frame, and the yaw about world up does
not change `row1.y`. The "steer_mode 8 kept on 16/17 crashes" was the
checker's metric, not the game: the 17th is the `FUN_004b11f0` crash, which
does not return early (section 2), so airborne is 0 there as the account
already said.

**The 7 headings off by 7e-4..1.3e-3** (`coverage_sebastian_2` records
12852, 13627, 14402, 15177, 15900, 17502, 18277; two distinct situations,
state `0xb`, stick_x 1, `0x461` set, `FUN_004d5bc0(0)` running). The
model's `row2` matches record N+1's `0x378` in x but not in y (0.03246
against 0.03379 on record 12852). On the frame before each (same stick,
same settle) it matches to 3e-7. Not explained; none of these reaches the
bands (`0x461` gate), so no score depends on it.

The spin controller's button clock: in `coverage_wavehouse_1` (10
touchdowns, records 52837..54232) a type-0 spin is running with Spin Left
or Right held (bits `0x10`/`0x20`) and its clock already past 0.2 s. With
the buttons read as 0 (AIR.md 13: the checker's choice; the buttons are bits
4 and 5 of the record, plan 7 erratum) the spin ends there; the game turns the
nose 4.755° that frame, and the model matches it (3e-7) only with the
buttons fed. These touchdowns are `0x461` gated, so the scores do not
depend on it either.

**How much these figures test.** Of the 334, 228 of the old 229 are
settled by the `0x59` exit or the `0x461` gate, and 56 of the new 105 by
the tilt gate, and 12 by the trick branch; on those `landing_ref_dir`
matches because it is carried over. The reference, the dot product and a
band are computed on 38 (32 of `FUN_004b19e0`, 6 of `FUN_004b11f0`), and
each of the 38 rewrites the ref. The closest `dot` to a band edge
is 0.8670786 (0.0011 above 0.866, 16 touchdowns); the closest `|row1.y|`
to 0.9063 is 0.0265 away. Which frames are touchdowns is decided by the
contact test, which is ORACLE-FED (FLIP.md 8).

**Ablations** (`--ablate`; each drops or inverts one gate):

| ablation | outcome agrees | what it shows |
|---|---|---|
| no `0x59` return | 188 of 229 (41 false crashes) | the `0x59` exit is needed |
| no `0x461` gate | 229 | on the recordings, `0x461` always comes with a level board |
| no tilt gate | 229 | the same 173, gated by `0x461` |
| no `0x461` and no tilt gate | 56 of 229 (173 false crashes) | at least one of them is needed. The recordings do not separate the two |
| tilt test reversed (grade when level) | 228 of 229 (misses the crash) | the direction of `0x4b1b18` |
| `--land`: no tilt gate | 65 of 105 (40 false crashes) | the 56 level touchdowns need the tilt gate (`0x461` is never set in `--land`) |
| `--land`: tilt test reversed | 61 of 105 | the direction again, now with graded touchdowns on the other side |
| `--land`: no zone gate; or no `0x461` gate | 105 of 105 each | zone 7/8/0 and `0x461` never occur at a `--land` touchdown |

Precision: computing in float64 and rounding only at the stores left the
crash's rewritten `ref.x` one ulp off. That was measured with an earlier
float64 variant of `landing_model`, which the checker no longer has.
Computing in float32 at every step makes it bit-equal. This agrees with FLIP.md's air turn: the game runs the
x87 at 24-bit precision.

**Now recorded** (`--land`): grades 2 and `0x11`; `FUN_004b11f0` (6
touchdowns: 5 graded 0, 1 crash, code 3); the trick branch through `0x1828`
(12, state 1, codes 0 and 4); the `FUN_004b19e0` crash band with codes 2,
3 and 6; the tilt gate on its own (56).

**Not exercised by any recording:**

- grades 1, `0x10`, `0x12`;
- the trick branch through `0x15d8` (0 at every touchdown);
- `0x460` with `0x45f` (no test);
- the `0x462` branch and `FUN_004b0c10`;
- the zone gate;
- `FUN_004db420`, which is true only on 3 `0x59` touchdowns, where it is not
  reached;
- crash codes 1, 5, 7.

These branches are read from the binary only.

### Worked examples (`check_landing.py --examples`; `h` = 1/60)

**takeoff_sebastian_1 record 7025 (frame 909121): the crash.**

- History: a J release from `0x4a` at record 6972 launched `0x12` with
  `0x461` clear and `0x45c`/`0x45e` set. The launch copied the heading into
  `landing_ref_dir = (0.7638407, 0.5264512, 0.3733585)`. The stick was then
  held right through the flight.
- Record N: state `0xb`, flags `0x15d8`/`0x45f`/`0x460`/`0x461`/`0x462`
  all 0, `0x1924` −1, F up, stance 0, momentum
  `(−3.688889, −6.384497, 0.1546014)`.
- Rows (modelled, `0x45e` set and `0x462` clear, so `FUN_004d5bc0` does not
  run): `row1 = (−0.4417698, 0.6061984, −0.661334)`, heading
  `(0.5441316, −0.4050423, −0.7347529)`, equal to record N+1's `0x378`.
- Gate: `FUN_004db420` false (`0x1924` = −1, F up), `0x461` clear, zone 11,
  `|row1.y|` = 0.606 ≤ 0.9063. The heading is graded.
- Rewrite: Sebastian has the break flag, and `|y| ≥ |z|`, so
  `ref = normalize(−0.7638407, −0.5264512, 0) = (−0.8233818, −0.5674879, 0)`.
  This is bit-equal to record N+1.
- `dot` = −0.3216278, which is in `[−0.5, 0.5]`: the crash band.
- `FUN_004b1520`: `f = (0.5951359, 0, −0.8036251)`,
  `m = (−0.999581, 0, 0.02894547)` (water velocity x 5.5), `c` = −0.6181478,
  `s` = 0.7860619 ≥ 0, stance 0, so not same: **code 6**.
- Record N+1: `0x54`/3, `0xda0` 6, `0xd9c` 0 (not written), steer_mode 8,
  airborne 1.

**coverage_sebastian_2 record 12490: a clean landing from the ride.**

- State `0xb`, `0x461` set, ref `(0,0,0)`.
- Gate step 2 (`0x461`): grade 0, ref unchanged.
- Record N+1: `0xb`/6, `0xd9c` 0, airborne 0.
- Without the gate, the zero ref would give `dot` 0: a crash.

**coverage_trestles_1 record 43432: `0x59`.**

- State `0x59`, F held.
- The test returns 0 at `0x4b1a13`, with grade 0.
- Record N+1: `0x59`/6, airborne 0. The next frame goes to `0x11`.

**plan6_land_seb_spin12 record 87 (frame 61836): the auto-yaw decides
the grade.**

- State `0xb`, `0x461`/`0x460`/`0x462` clear, ref
  `(−0.9353832, 0.2770938, 0.2197213)`, `0x1878` set (type 4), stick_x 0.
- Rows: the arm leaves them (stick 0, `0x1878` set: no stick turn;
  `0x45e` set: no `FUN_004d5bc0`); the spin controller yaws them 0.506°
  about world up. `row1 = (0.3849698, 0.8145932, −0.4338617)`, heading
  `(−0.8941226, 0.2126459, −0.3941124)`, equal to record N+1's `0x378`.
- Gate: `|row1.y|` 0.8146 ≤ 0.9063, so the heading is graded. Record N+1's
  `row1.y` is 0.9736: the grounded path levelled it after the test.
- Rewrite: Sebastian has the break flag and `|y| ≥ |z|`, so
  `ref = normalize(−0.9353832, −0.2770938, 0) = (−0.9588139, −0.2840348, 0)`,
  bit-equal to record N+1.
- `dot` = 0.8670786 > 0.866: **grade 0**, as recorded. Without this
  frame's yaw step the heading is `(−0.896109, 0.2174055, −0.3869388)`,
  `dot` 0.8648164: grade 2.

**plan6_land_seb_jumps12 record 83**: the same flight shape, tilt 0.8591,
`dot` 0.8633038 with the step (0.8614992 without): **grade 2**, recorded 2.

The census's one `0x59 -> 0x54` pair (coverage_sebastian_2_lib record 3288)
is not a landing test. Airborne was already 0 in record N, so the arm went
to `0x11`, which is not a landing state. The crash came from the general
path's crash test in zone 1, with code `0xf`. *Inference* from the code:
codes `0xd..0xf` belong to `FUN_004b1830` (LIMITS.md 3.1).

## 11. For the port

- **Where the test sits.** The board update's landing branch, after this
  frame's first query (zone, water velocity, surface point) and the heading
  copy. It runs on contact only and needs velocity y < 0. The node is the
  previous frame's.
- **Inputs at the test:**
  - the rows after the arm, `FUN_004d5bc0` and the spin controller **of
    the same frame** (section 1). The touchdown frame's own auto-yaw step
    decides the band on 16 recorded touchdowns (section 7). The spin
    controller's button clock reads Spin Left/Right (actions `0xbc`/`0xbf`,
    controls `0x10`/`0x11`); a held spin goes on turning past 0.2 s;
  - `0x1828` = 1 only if the state-1 arm ran this frame (the driver clears
    it at `0x4d6f64`; in mode 6 only `0x4d6647` sets it);
  - `0x15d8` = 1 is stored only by the trick-input code `FUN_004f1b40`
    (`0x4f1bec`, called from `FUN_004f1c30`, which runs before the state
    machine). It is stored when the queued trick's descriptor has flag
    `0x20`, just before `FUN_004c8e40` requests that trick. Every other
    store in the export writes 0. The `0xb`/`0xc` exit clears it
    (`0x4d65cb`), but only once airborne is clear, which is the frame after
    the test. So a flag-`0x20` trick entered in the air makes the landing a
    trick crash. It is 0 at every recorded touchdown.
- **Return values and side effects.** Port both tests with every branch in
  sections 3 and 4. Recorded: the `0x59` exit, the `0x461` gate, the tilt
  gate, the bands of both tests (grades 0, 2, `0x11`), both crash bands and
  the `0x1828` trick branch. The rest is binary-only (section 10). A test that returns 1 must not write the grade. The
  crash band and the trick branch zero `0x19d0..0x19ec`; the `0x462` branch
  zeroes nothing.
- **State the port must keep.** The rewrite of `landing_ref_dir` is stored,
  so a second test on the same flight starts from the mirrored vector. The
  grade persists across landings that skip the test.
- **Crash choice.** With `0x460` clear, `0x462` decides it:
  `FUN_004b0c10(0x140, 0x141)` (no code, no launch, the update continues) or
  `FUN_004b0520(code, 0)`. The latter always launches, so the board update
  returns at once with airborne 1 and steer_mode 8. With `0x460` set, a 1
  always means `FUN_004b0520`, and there the update does not return early
  (section 2, step 6).
- **A clean landing** is `momentum.y *= 0.25`, and only then the clears.
  B2's stub ("test returns 0, clean") is exact for `0x59`. For `0xb`/`0xc`
  it is exact only when the gate of section 3 step 5 passes (`FUN_004db420`,
  `0x461`, zone 7/8/0, or the board within 25° of level) and neither
  `0x1828` nor `0x462` is set. That covers 284 of the 334 recorded
  touchdowns (the `0x59` exit and the two gates); not the 38 graded or
  crash-band ones, nor the 12 trick crashes.
- **Float32 at every x87 step** (the `ref` rewrite is bit-equal only that
  way).
- `DAT_006ecfdc` ("No Wipeouts") is 0. A port may drop its branches, or keep
  them as a debug option.

## 12. Not settled

- The meaning of the grade values, and of the mirror (*inference* in
  section 3). The grade changes no state the snapshot holds: the `0x11`
  arm's mask `0x4` never matches a written grade (section 7), so its only
  use is the event `FUN_0059b810(0, player, grade)`, whose listeners are
  not read.
- Every branch listed under "Not exercised" (section 10).
- The 7 headings in `coverage_sebastian_2` off by up to 1.3e-3 in `y`
  (section 10). Gated, so no outcome depends on it; the cause is not found
  (`FUN_004d5bc0` with record N's or N+1's normal, a restarted clock or
  `up` = 1 does not give it).
- `0x1924` holds values such as `0x5c79a002` in the coverage recordings,
  where the field map expects −1 or `0x41..0x44`. Those recordings are
  seeded, which is the likely cause. It feeds `FUN_004db420`, which
  decides nothing on any recorded touchdown.
- What `FUN_004f4790(9, 1)` and the hint ids 5 and 9 show on screen.

## 13. Constants

Read from `kspsOLD.exe` (`limits_model.exe_bytes`); all are float32:

| constant | address | value | use |
|---|---|---|---|
| level cosine | `0x63365c` | 0.9063 | tilt gate |
| band 1 | `0x63312c` | 0.9781476 | ±, both tests |
| band 2 | `0x633130` | 0.866 | ±, `FUN_004b19e0` |
| band 3 | `0x633134` | 0.5 | ±, both tests |
| bisector | `0x633640` | 0.70710677 | `FUN_004b11f0` |
| code bands | `0x633650`, `0x63364c`, `0x633648`, `0x633644` | 0.924, 0.383, −0.383, −0.924 | `FUN_004b1520` |
| drift | `0x6682f8` | 0.3 | `FUN_004b1520` |
| normalise threshold | `0x6330e0` | 1e-5 (squared) | every normalisation |
| half-turn slack | `0x6682d0` | 0.35 | `FUN_004aeed0(0, 1)` |
| π | `0x6330e4` | 3.1415927 | `FUN_004aeed0` |
| landing damping | `0x62e40c` | 0.25 | clean landing |
| No Wipeouts | `0x6ecfdc` | 0 (`.bss`, no store) | both tests |

No constant in this account is FITTED.

## 14. Headline figures: what comes from where

All reproduced by `python tools/compare/checks/landing/check_landing.py`
with the flags shown (no flag: the 12 default recordings; `--all`: the 32
over 1 MB; `--land`: L2's 11 landing recordings).

| figure | inputs from record N | inputs from record N+1 | script, label |
|---|---|---|---|
| 334 touchdowns, 65 distinct (229 + 105) | airborne, state, mode | airborne, state, mode | `--all --land`; counted (selection uses N+1, like the contact test) |
| outcome, grade, ref bit-equal 334/334; crash code and steer_mode/airborne 18/18; `0x19d0` zeroing 18/18, default | state, flags, `0x1924`, ref, `A`, rows turned by the arm, `FUN_004d5bc0` and the spin controller, node2, momentum, stance | `h`, stick_x, buttons (step inputs); zone, `0xdf4`, `0xd54`, heading `0x378` | `--all --land`; ORACLE-FED |
| the same 334/334 and 18/18, `--from-n` | as above plus zone, `0xdf4`, `0xd54`; heading = model `row2` | `h`, stick_x, buttons | `--all --land --from-n`; prediction (given the touchdown frame) |
| the 22 auto-yaw touchdowns graded and rewritten; 16 at `dot` 0.8670786 grade 0 (0.8648164 without the touchdown frame's yaw step) | as `--from-n` | `h`, buttons | `--land --from-n`; `--examples` (spin12 record 87, jumps12 record 83) |
| model `row2` vs `0x378`: max 4.3e-7 (`--land`), 1.3e-3 (old 229; 7 unexplained) | rows as above | `0x378` (scored only) | default or `--from-n` |
| ablations | as default | as default | `--ablate 0x59`, `0x461`, `zone`, `tilt`, `"tilt reversed"`, with and without `--land` |
| worked examples | as default | as default | `--examples` |
| No Wipeouts references | the image | none | `--refs` |
