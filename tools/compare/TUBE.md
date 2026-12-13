# TUBE: the barrel (mode 7, states `0x4c`, `0x4e`, `0x4f`)

Everything here is read in `kspsOLD.exe` (the Ghidra export in `captures/re/`: decompilation
checked against the disassembly wherever the two disagree) or measured on the recordings by
`tools/compare/checks/tube/check_tube.py` (model in `checks/tube/tube_model.py`). Claims are
marked **verified** (asm and recording agree, with the checker's row) or **asm-only** (read,
not exercised by any recording). Anything else is *inference*. Nothing is FITTED: every
constant is read from the executable or the shipped tables (BEACHDATA, WAVEDATA) at run time.

This account replaces LIMITS.md 2.6 ("out of scope") and corrects it in three places
(section 10).

Recordings with a tube record (`check_tube.py --census`; none of them has a `timers` region):

| file | beach | wave2 | tube runs (natural) | states |
| --- | --- | --- | --- | --- |
| `query_sebastian_1` | Sebastian | yes | 1 (1) | `0x4e` |
| `query_trestles_1` | Trestles | yes | 1 (1) | `0x4e` |
| `query_wavehouse_1` | Wave House | yes | 1 (1) | `0x4c` |
| `coverage_sebastian_1` | Sebastian | no | many, mostly written cells | `0x4e` |
| `coverage_sebastian_1_lib`, `coverage_sebastian_3_lib` | Sebastian | no | 1 (1) each | `0x4e` |
| `coverage_wavehouse_1` | Wave House | no | many, mostly written cells | `0x4c`, `0x4f`, `0x4e` |
| `coverage_wavehouse_1_lib` | Wave House | no | 2 (2) | `0x4c` |

A "written cell" is a record the coverage recorder wrote (flag 8); pairs with a written record
on either side are not scored. All three beaches are free surf; no demo frame is used. No
recording holds a barrel beach (BEACHDATA column 40 clear and a real barrel: Teahupoo,
Pipeline), a goofy rider, or a tube exit that is not a crash (section 11).

## 1. Answers

1. **Entry.** Two arms share one test: the duck-dive arm `0x47` and the `0x48` arm (mode 2;
   `0x48` falls into it at `0x4d0d7a`; the test is `0x4d0d83..0x4d0e4d`), which call
   `FUN_004da400` when the zone is 9, the board node's z is **beyond** marker `0x28`'s z
   (strictly greater), and the board faces the break. The state is `0x4e` when BEACHDATA
   column 40 is set, else `0x4c`. The driver then runs the mode-7 handler in the same frame.
   Verified: 790 of 790 `0x47` pairs in the wave2 files (2 entries, 788 refusals); 22 of 22
   entry frames (19 from `0x47`, 3 through `0x32`) with their balance objects. The air path that `air/flight.rs:415` calls "the `0x11`
   tube entry" does not enter mode 7: it is `FUN_004cd4a0`, which sets state `0xe` in mode 2
   (section 2.4).
2. **In the tube**, each frame (`FUN_004da5f0`): an out-of-tube clock (exit after 0.5 s
   outside zone 9 or behind marker `0x28`); a **balance** integrator driven by the stick's x
   with a destabilising term and a clock that makes it harder with time (section 3); the
   **tube depth** `d` along the current break segment, against three WAVEDATA thresholds
   (section 4); a push along the heading from J / stick up, or forced when too deep;
   transitions `0x4c <-> 0x4e` on G or depth, `0x4c -> 0x4f` on a tube trick (section 5).
   The board update replaces the momentum: `0x4e` on the ground takes the duck-dive block
   (vx clamp 30, vz scaled by 0.2); `0x4c`/`0x4f` keep only `vx` (clamp 10) plus the push.
   Verified: balance value/rate/clock/period exact on 3862 of 3862 pairs, next state on
   3862 of 3862 (with `d` ORACLE-FED; 609 also feed a `0x4f` exit or start), push and speed on 2565 of 2565 `0x4c`/`0x4f` pairs
   (p95 1.2e-7 relative), `0x4e` speed on 82 of 82 scorable pairs, clip id on 2864 of 2864.
3. **Exit or wipe.** The balance beyond +1 crashes with code `0x12` (regular stance; `0x11`
   goofy), beyond -1 with `0x11` (`0x12` goofy); a too-flat normal crashes through
   `FUN_004b1830(0)` except in `0x4e` on a column-40 beach. Every recorded tube run that ends
   naturally ends in a balance crash (53 of 53 crash pairs predicted with their code). The
   clean exit (`FUN_004da520`: state `0x4a`, mode 2, then the mode-2 handler in the same frame)
   is asm-only.

## 2. Entry and leaving

### 2.1 The test in the `0x47` and `0x48` arms (`0x4d0d83..0x4d0e4d`)

`caseD_48` (`0x4d0d10`) plays its clips on its first pass (`0x4d0d13 JZ 0x4d0d63` skips
them after), calls `FUN_004f4570(3, ...)` and jumps to `0x4d0d83` (`0x4d0d7a`), the first
instruction of `caseD_47` after its prologue: both states run the same tube test and reach
`FUN_004da400` at `0x4d0e4d`. `0x48` (reached from `0x47` with trick `0x15`, RIDER_STEP.md 2) has
no recorded pair: its entry is asm-only.

The test, before any duck-dive work, with `zone` = `P+0xdb4` (record N's),
`node` = the board node's world translation (`*(P+0xe18)+0x4c`, `+0x30..0x38`; record N's
`node2`), and `m28` = marker `0x28`'s point (`FUN_005c2470(0x28)`, `0x4cfb7b..0x4cfba9`):

- `zone == 9`;
- `node.z > m28.z` (`FCOMP; AND 0x4100; JNZ skip` at `0x4d0d98..0x4d0da3`: skip when
  `node.z <= m28.z`);
- facing: `v` = `0x6e91e0` through the node matrix (`FUN_0059a1c0`); enter when
  `(v.x < 0 and col7) or (v.x > 0 and not col7) or v.x == 0`, with `col7` the break
  direction (`0x6e9910 + 0x214 level`). The engine's existing reading (`node_rows[2][0]`) is
  kept.

Verified (`check_tube.py`, row `entry`): 790 of 790 `0x47` pairs in `query_*` predicted, with
marker `0x28` from record N+1 (record N's gives the same). With the z test reversed
(`--ablate entry_le`, what `engine/limits.rs` does today) both recorded entries are missed
(788 of 790). All 788 refusals are refused by the zone (the checker counts the reason): the
z and facing tests never decide a refusal, so the row rests on the 2 recorded entries. The
z direction also has the asm and the stay test (2.3), which holds on all 219 in-tube pairs
with wave2; the facing test is asm-only.

Entries from other states go through `0x47` in the same frame: `0x32 -> 0x4c` and
`0x32 -> 0x4e` are recorded (`query_trestles_1` k 4852, `coverage_wavehouse_1` k 13051): the
re-pick `0x32` classifies to `0x47` (RIDER_STEP.md 2), whose arm then runs the test.

### 2.2 `FUN_004da400`, the set-up (`0x4da400..0x4da51f`)

In order: `P+0x1984 := 0`; `P+0x1990 := -1`; mode := 7; the sound filter at `P+0x19b8` reset
(`FUN_004df570(0)`: four floats 0); state := `0x4e` if column 40 else `0x4c`;
`FUN_004da280(0, 5.0)` (a rotation-driver start, section 6.2); the balance set-up
`FUN_004db5d0(P+0x1594, 0, 3.0, stat3, fresh)` (section 3.1) with
`fresh = (FUN_004f53c0(0x13) == 0)` on the score object; `tube_balance` `P+0x197c := 0`;
`FUN_00459d00` (sound); `FUN_004d6110(2)` (`P+0xfc := 2`, an event when it changes);
`FUN_004f3fc0(0x13)` (the score object: a tube starts; lane B); `P+0x1824 := 1`;
`P+0x19a2 := P+0x19a3 := 0`; `P+0x19a4 := P+0x19a8 := 0`; `P+0x19ac := 0` (16 bits);
`P+0x1998 := 0`; `P+0x1828 := 1`; `P+0x1988 := -1`; `P+0x15b0 := 1`; `P+0x199c := 0`;
`P+0x19b0 := 0`.

The 0x47 arm then jumps to the end of the mode-2 handler without setting the frame-done byte
`P+0x1844`, so the driver `FUN_004d6f30` loops (`do ... while (P+0x1844 == 0)`) and runs
`FUN_004da5f0` once in the same frame. Verified: the clock of the balance at the entry record
is `period/2 + h` on all 22 entries (row `init`).

### 2.3 Staying, and the clean exit

At the top of every mode-7 pass (`0x4da5f9..0x4da758`):

1. If `P+0x199c == 0`: `P+0x199c := 1`, base `P+0x30 := 0` (so each arm's "first pass" branch
   runs once).
2. If `zone == 9` and `FUN_004da5c0()` (`m28.z <= node.z`, `TEST AH,0x41; JP` at
   `0x4da5df`): `tube_out_clock` `P+0x19b0 := 0`.
3. Else `P+0x19b0 += h`; when it exceeds 0.5 (`0x62e3b4`): `FUN_004b04e0` on `M`
   (`P+0xdb0 := 0`, `P+0xda4 := 0`) and `FUN_004da520`, then return. `FUN_004da520`:
   `mode_copy P+0x38 := mode`; `steer_mode P+0xd14 := 0`; base := state; state := `0x4a`;
   mode := 2; `FUN_004db7a0` (stops the balance sound); if `FUN_005b4420()` then
   `thrust P+0x384 := push_scale P+0x370 * 0.18`; `P+0x1828 := 0`. The done byte is not set,
   so the mode-2 handler runs in the same frame on `0x4a`.

Verified (row `timer`): `P+0x19b0` exact on 219 of 219 pairs in the wave2 files; its form
(0 or old + h) on 3643 of 3643 pairs without wave2. **No natural timer exit is recorded**
(every recorded run ends in a crash or a written cell): the exit itself is asm-only.

### 2.4 Not a tube entry: the F release in the air (`0x4d5615..0x4d5693`)

In the flight state the code at `0x4d5681` (when the break is active in break mode 4/5, F is
released, `FUN_004b2250` holds and the board is near the surface) calls `FUN_004cd4a0`. That
routine picks a landing pose into `P+0x1924`/`0x1928` (`0x41..0x44`, clips `0xa2..0xa5`) and
sets **state `0xe`, mode 2, steer_mode 2** (`0x4cd81a..0x4cd841`), clip `0xe0`. Mode 7 is
not involved. The `unported:0x11 tube entry` note in `air/flight.rs` names this path; it
belongs to the air family (TAKEOFF.md 5.3 for state `0xe`), not to this account.
FUN_004db420 ("tube landing" in `air/landing.rs`) tests the same `P+0x1924`.

## 3. The balance

### 3.1 The object at `P+0x10`

`FUN_004db640` and `FUN_004db5d0` are methods of a small object at **`P+0x10`** (`LEA
ECX,[ESI+0x10]` at `0x4da96e`, `0x4da494`):

| offset | field | meaning |
| --- | --- | --- |
| `P+0x10` | `tube_bal_value` | the balance `b` |
| `P+0x14` | `tube_bal_rate` | its rate `r` |
| `P+0x18` | `tube_bal_clock` | `t`, += h per pass |
| `P+0x1c` | `tube_bal_period` | `T` |
| `P+0x20` (u8) | `tube_bal_channel` | 0; passed to the sound calls |
| `P+0x24` | `tube_bal_player` | `P+0x1594` |

`P+0x197c` (`tube_balance`) is the handler's copy of `b` after each update (`0x4da976`).

Set-up `FUN_004db5d0(player, ch, p3, p4, fresh)`: `T := 2 p3 p4 + p3` (`0x66a070` = 2,
`p3 = 0x66a024` = 3, `p4 = FUN_004c8d20(3)` = rider stat 3, `P+0x1a00`); when `fresh`:
`b := 0`, `r := 0`, `t := T/2`. When not fresh (the score object already counts a `0x13`)
the value, rate and clock carry over from the last tube: asm-only, every recorded entry is
fresh. Measured: `T` = 6.0 at every entry (stat 3 = 0.5 on the recorded surfer).

### 3.2 One update, `FUN_004db640(u, h)` (`0x4db640..0x4db79b`)

In float32, in this order:

```
t := t + h;  q := t / T
(k, m) := (0.6, 0.007)                        0x66a060, 0x66a064
          (0.2, 0.003) only when [[0x71bff4]+0xa0] == 0 and the level is 0xc (Wave House)
if b == 0:  b := ±(q * 0.7 * k * h)           sign from the rider's generator (*0x6ed9b8):
                                              x := x*0x41c64e6d + 0x3039,
                                              minus when ((x >> 16) & 0x7fff) * 6.103702e-05 - 1 <= 0
r := (h * 0.5 * u * k) * (q * 0.7) + r        0x4db6ee..0x4db70a, in this order
a := |b| * 10 * m * h
r := r - a  if r <= 0  else  r + a           (pushes r away from 0 in its own direction)
b := col87 * r * 60 * h + b                   col87 = BEACHDATA column 87, 0x66a074 = 60
```

then the sound calls with `b`. The handler stores `b` to `P+0x197c`.

Verified (rows `balance value/rate/clock/period`): exact on 3862 of 3862 pairs (max error
7.5e-9). The pair `(0.2, 0.003)` is **not** used at Wave House in free surf: with it
(`--ablate soft`) the balance value fails on 1504 pairs (section 9). REAL_TAP.md read
`[[0x71bff4]+0xa0]` = 1 in free surf; *inference*: 0 means the tutorial. Column 87 is 1 at
Sebastian and Wave House and 0.5 at Trestles (also Teahupoo, Pipeline, Jaws, Mundaka 2,
Cosmos); Trestles' one run (58 pairs) passes, so the factor is verified there.

The input `u` (`0x4da8e3..0x4da96e`): `s` = stick x clamped (`FUN_004c8cd0(0xcb)`, stored to
`steer_cached P+0x15c8`), `sy` = stick y clamped (`0xcc`):
- if `s == 0` and `sy == 0`: `tube_trick_held P+0x19a0 := 0`;
- `u := 0` if (F held and `P+0x19a0`) or `-0.1 <= s <= 0.1`; else `u := +1` for `s > 0.1`,
  `-1` for `s < -0.1`.

So the stick pushes the rate; the balance runs away on its own in whichever way the rate
points, faster as `|b|` grows and as the clock nears the period.

### 3.3 The period doubles and halves (`0x4db2de..0x4db300`)

A pass flag `L` (false at the start of the pass) becomes true when the forward push fires
(section 4.2) on a level with column 40 clear, and in the `0x4e` arm on such a level, except
that the `0x4e` arm clears it again when `d > T2 - 0.2` and G is not held. At the end of
the pass, if `L != P+0x1984`: `T := 2T` when `L`, `T := T/2` when not; `P+0x1984 := L`.
The timer exit returns before this. Verified (row `balance period`): with the step removed
(`--ablate no_double`) 34 period values in `coverage_wavehouse_1` go wrong; with it, 0.

### 3.4 The crash tests (`0x4da97c..0x4daacd`)

After the update, with `ny` = normal y `P+0xd64` (record N's):
- `b > 1`: `FUN_004b0520(0x12 - stance)` (`stance` = `P+0x1dc` != 0);
- `b < -1`: `FUN_004b0520(0x11 + stance)`;
- else, unless the state is `0x4e` on a column-40 level: when
  `(col40 and ny < 0.25) or (col41 and ny < 0.15) or (neither and ny < 0.2)`
  (`0x66a044`, `0x66a04c`, `0x66a048`): `FUN_004b0520(FUN_004b1830(0), 0)` (`0x4daa95..0x4daaaf`).

The codes: `0x12 + (stance ? -1 : 0)` at `0x4da9a8..0x4da9ba`, `0x11 + (stance != 0)` at
`0x4da9f4..0x4daa01`.

Each crash also stops the balance sound (`FUN_004db7a0`) and, outside multiplayer
(`FUN_004db4b0`), raises hint 7 (balance) or 8 (normal) through `FUN_00447100`. The handler
does not return: the push block (4.2) still runs, the state arms do not (state is `0x54`),
and the done byte stays clear, so the mode-3 handler runs in the same frame (LIMITS.md 3).
Verified (row `crash`): 53 of 53 mode-7 -> `0x54` pairs, all by the balance (46 with
`b > 1`, code `0x12`; 7 with `b < -1`, code `0x11`; regular stance only). The normal test
never fired in the recordings: asm-only.

## 4. Depth, push and momentum

### 4.1 The tube depth `d`

`FUN_004d9ad0(&in_segment, 0, 1e6)` (LIMITS.md 2.3 reads it for the duck dive) at
`0x4da68a`: inside a break segment `[a, b]` along x it returns `-f` (col7 set) or `f - 1`
(clear), `f = (x - a.x)/(b.x - a.x)`; outside every segment, the distance
`min(1, |a - x|/S, |x - b|/S)` (DUCK.md 1). The handler takes `d := -return`, and `d := 0`
when `in_segment` is 0 (`0x4da68f..0x4da69d`). So inside a segment `d` is the fraction of the
segment behind the rider, from the end the wave breaks from, in [0, 1]; outside it is
negative. Measured (the port, `tube.rs` `tube_table_depth` on DUCK.md's table): `in_segment`
is set whenever the list has a segment, inside or not (negative `d` is recorded); it is clear,
and `d = 0`, only with no segment. The routine on the table gives the recorded `d` on all 222
tube pairs of the three `wave2` files.

The thresholds are WAVEDATA slots 121, 122, 123 of the level's wave (`0x92c8cc/d0/d4 +
0x248 b`, `b = FUN_005c2550()` = `[0x90e42c + 20 rw_wave]`; SNAPSHOT.md `wavedata`): call them
`T1 < T2 < T3` on a barrel line (for instance 0.25, 0.5, 0.55). On the column-40 lines
(Sebastian, Trestles, Bells) they run the other way (0.7, 0.35, 0.15) and only `T3` matters
much (section 4.2).

`d` against the thresholds:
- `d > T1`, column 40 clear, first time: `FUN_004f4300(2 level)`, `P+0x19a2 := 1`
  (`0x4da868`); `d > T2`: `FUN_004f4300(2 level + 1)`, `P+0x19a3 := 1` (`0x4da8aa`) (score
  object, lane B);
- the push block (4.2) and the `0x4c`/`0x4e` transitions (section 5);
- `d / T3` feeds a second-order filter `FUN_004df590(&x, h, 0.8, 1e6)` on `P+0x19b8..0x19c4`
  whose output is the tube sound's level (`FUN_00459c10`).

**The break-segment table is not recorded** (LIMITS.md 2.3), so `d` is not computable from
a record. The filter gives it back exactly from the next record: its state word
`P+0x19c0 := x - P+0x19b8(old)`, so `d = T3 * (P+0x19c0(N+1) + P+0x19b8(N))`. The checker
uses that: **`d` is ORACLE-FED** (from N+1) on every mode-7 pair. On an entry pair
`FUN_004da400` has just reset the filter, so there `d = T3 * P+0x19c0(N+1)` (record N's
`P+0x19b8` is stale).

### 4.2 The push block (`0x4daad2..0x4dac17`)

With J the jump control (`0xcd`), `sy` the stick y, `F` held and `P+0x19a0` together called
"held":

| test, in order | push `FUN_004b5fd0(p)` | momentum x | `push_dir` |
| --- | --- | --- | --- |
| (J or `sy < -0.25`) and not held; or a trick `0x4d` requested or running | `+0.09` | | 1; `L := !col40` |
| `d > T3` | `+0.18` | := 0 first | -1 |
| `d > T2` | none | := 0 | 0 |
| `sy > 0.25` and not held | `-0.09` | | -1 |
| otherwise | none | := 0 | 0 |

`FUN_004b5fd0(p)` on `M` (`0x4b5fd0`): `thrust M+0x18 (P+0x384) := p * push_scale (P+0x370)`;
momentum x scaled by `|axis_x|` (`P+0xe00`), momentum y and z zeroed; momentum `+=` thrust
times the heading `M+0xc` (`P+0x378`, record N's). `push_dir` is stored to `P+0x1988`
(`0x4db314`).

### 4.3 The board update's mode-7 momentum (`FUN_004b2480`, `0x4b3cc3..0x4b4094`)

It replaces the force integration (`momentum += h F` is not done; the forces are still
computed):

- **`0x4e` on the ground** (`M+0xe8`, `P+0x454`, clear; `0x4b3cdc..0x4b3f93`): the `0x47`
  block of LIMITS.md 2.3 with two differences: `vx` is clamped to ±30 (not ±10,
  `0x4b3dad`), and `vz` is multiplied by `0x66833c` = 0.2 (`0x4b3f50`). Its ratio `r` is `clamp(FUN_004d9ad0(), 0, 0.8)`, which is 0 wherever
  `d > 0`.
- **otherwise in mode 7** (`0x4c`, `0x4f`, or `0x4e` in the air; `0x4b3f98..0x4b408f`):
  `vx := momentum.x / mass`;
  `vx -= 12h` if the node's row-2 x > 0.25, `+= 12h` if < -0.25; clamped to ±10;
  `momentum := (vx m, 0, 0) + thrust * heading`, the heading being `M+0xf8` through the body
  matrix (`P+0x378` as this frame writes it).

Then the projection onto the surface keeps the speed, and the placement and orientation are
the general path (RIDER_STEP.md 3.2 step 14, 3.3, 3.4).

Verified (rows `thrust`, `speed 0x4c/0x4f`, `speed 0x4e`): the push stored at `P+0x384` on
2565 of 2565 `0x4c`/`0x4f` pairs; `|v(N+1)|` on 2565 of 2565 (p95 relative error 1.2e-7;
the heading from N+1 is ORACLE-FED as the frame's own intermediate); `0x4e` on the ground on
82 of 82 pairs where `d > 0` and wave2 is present (p95 4.1e-4; the solved point, WAVEDATA
`+0x1d0/+0x1dc` and the box from N+1, as in LIMITS.md 2.3). The 1125 other `0x4e` pairs are
in files without wave2, or have `d <= 0` (`r` unknown).

### 4.4 The mode-7 turn (`FUN_004aefb0`, `0x4aefd0..0x4af0a2`)

In mode 7 and not wiped, `turn(dir, amount, h, rate_k)` does not steer: `amount` is negated
when col7 is clear; `vz := momentum.z / mass ± h * 20 * 2.0 * amount` (`0x6682cc`; minus for
`dir == 5`); momentum z := `vz m`; `steer_amount P+0xd18 := 0`, `lean_rate P+0xd1c :=
rate_k`. The `0x4c` arm calls `turn(4, 0, h, 4.5)` (only the two stores matter); the `0x4f`
arm calls it for tricks `0x51` (`turn(5, a, ...)`) and `0x52` (`turn(4, a, ...)`) with
`a = 1.4` (`0x66a05c`) when col7 is set (`0x51`) / clear (`0x52`), else 1. The board
update then overwrites momentum z in those states (4.3), so the `vz` change is dead except
for `0x4e` in the air. Asm-only.

## 5. The states

The arms run on the state as it was when the arm starts; a transition takes effect next
frame.

### 5.1 `0x4c` (`0x4daf76..0x4db2d7`)

`P+0x1814 := -1`. Clip (section 6.1). If `P+0x1878` (spin active) is 0 and the byte
`0x66a034` (1) is set: `FUN_004da280(∓0.1, 60)`, alternating with `P+0x19a1` (6.2).
`FUN_004f4570(3, h, 0x1000)` (score object: tube time). Then:

1. G held (`0xc9`) or `d > T2`: state := `0x4e`;
2. else N held (`0xd3`) with `P+0x1974 == -1` and `P+0x1990 == -1`: request trick
   `0x51` (`FUN_004f14a0(0x66e4b8)`), M held (`0xd4`) the same for `0x52` (`0x66e510`);
3. else if `P+0x1974 >= 0`: **start the tube trick** (5.3).

Then `turn(4, 0, h, 4.5)`. Verified (row `state 0x4c`): 1702 of 1702 pairs.

### 5.2 `0x4e` (`0x4dae1b..0x4daf70`)

`P+0x1814 := -1`. First pass (`P+0x30 != 0x4e`): `P+0x30 := 0x4e`, and with column 40 clear
`FUN_004c8ec0(0x14)` (a trick event). With column 40 clear: `L := 1`. Clip (6.1).
`FUN_004f4570(3, h, col40 ? 0x1000 : 0x2000)`. Then, column 40 clear only:
- `d <= T2 - 0.2` (`0x66a058`) and G not held: state := `0x4c`;
- `d > T2 - 0.2` and G not held: `L := 0`.

A pending trick request is dropped (`P+0x1974 := -1`). On a column-40 level `0x4e` never
leaves except by a crash or the clock. Verified (row `state 0x4e`): 1242 of 1242.

### 5.3 Tube tricks and `0x4f` (`0x4dac40..0x4dae16`; the start ends at `0x4db29e`)

**Requests.** `FUN_004f14a0(entry)` (the trick-input queue, `P+0xe2c`) hands a trick whose
flags have bit 2 to `FUN_004da580(id, clip, clip2)` when the zone is 9 and the state is not
`0x4f`: `P+0x1974 := id`, `P+0x1978 := clip`, `P+0x198c := clip2`, `P+0x1990 := -1`,
`P+0x19a0 := 0`, `P+0x19b4 := 0`. It is called from the trick matcher `FUN_004f1c30`
(before the state machine) for combinations, and from the `0x4c` arm for N and M.

**Start** (in the `0x4c` arm, `P+0x1974 >= 0`): `P+0x19a0 := 1` (`0x4db190`); the clip (the
trick table's flags at `0x66c8ec + 0x58 id`: bit 6 adds the pose index to `P+0x1978`,
`0x4db1a5`; bit 4 loops) and its
second clip (`P+0x198c`, or for `0x51`/`0x52` the first clip again) at blend 0.3; trick `0x4d`
also calls `FUN_005b4460`; `P+0x1990 := P+0x1974` (`0x4db28e`), `P+0x1974 := -1`, state := `0x4f` (`0x4db297`),
`tube_trick_time P+0x1994 := 0`, `FUN_004c8ec0(id)`, `P+0x1814 := id`.

**`0x4f` each pass:** `P+0x30 := 0x4f`; `trick_clock P+0x19b4 += h`; the clip replayed when
the pose index changes and the trick's bit 6 is set (blend 0.45, `0x3ee66667`); for `0x51`:
`FUN_004b5fd0(-0.09)` and `turn(5, ...)`; for `0x52`: `FUN_004b5fd0(-0.09)` and
`turn(4, ...)`; `P+0x1994 += h` (`0x4dad43`); `FUN_004f4570(3, h, 0)` and `(3, h, 0x1000)`. Exit to
`0x4c` (clip `pose + 0x19`, blend 0.3; `P+0x15d8 := 0`, `P+0x1990 := -1`) unless the trick is
`0x4d` (requested or running):
- trick flags bit 5 clear: when `FUN_004f1370()` is false (no trick button held in the input
  ring) and `P+0x19b4 >= 0.9` (`0x669ff8`);
- bit 5 set (`0x51`, `0x52`): when the clip has finished (`FUN_004cd070`).

Verified (rows `state 0x4f`, `trick clock`, `speed 0x4c/0x4f`): 918 of 918 next states; the
second push is needed (`--ablate no_push2` breaks 411 speeds). The recorded tricks are
`0x51` (331 frames), `0x52` (301), and `0x45`, `0x47`, `0x48`, `0x4a`, `0x4b`, `0x4c` from
the matcher. **No `0x4f -> 0x4c` exit is recorded** (every `0x4f` run ends in a crash or a
written cell before 0.5 s), so both exits are asm-only; the clip-end exits of `0x51`/`0x52`
are counted ORACLE-FED in the checker (no `timers` region).

## 6. Clips and the board's wobble

### 6.1 Clip choice

Pose index `p = trunc(4 * P+0x197c)` taken **before** this frame's update (`0x4da7fa`,
`0x66a050` = 4, truncation by `__ftol`), negated for a goofy stance; stored to `P+0x1980`
(`0x4db30e`).
- `0x4c`: clip `p + 0x19` (push dir 0 or -1) or `p + 0x20` (push dir 1). First pass: blend
  0.3 plus `FUN_004ccdf0(0, 0.3)`; later passes: replayed with blend `1.4 * 0.3` when `p` or
  the push dir changed.
- `0x4e`: clip `p + 0x74` when col7 xor stance, else `p + 0x6d`, blend 0.3, every pass, with
  `FUN_004ccdf0(0, 0.3)`.

Verified (row `clip`): `P+0x210` at N+1 on 2864 of 2864 pairs that stay in `0x4c` or `0x4e`.

### 6.2 `FUN_004da280(a, w)` (`0x4da280..0x4da3f0`)

Builds a direction from the wave's axis and the side vector `0x6e91e0` through the node
matrix, offset by `a - 0.2` (`0x66a028`), copies it with `FUN_00406ba0`, and passes it with
`w` (5 at entry, 60 in `0x4c`) as the level-out's `k` to `FUN_004c8070` (pushed at
`0x4da3c2`; duration `|theta| K w`, LEFTOVER.md 5), which starts the rotation driver (`P+0x184c`, AIR.md 6.2) as type 5, the
level-out the `0x57` arm uses. In `0x4c` it is restarted with the other sign whenever the
driver is idle (`0x4db058..0x4db0a4`, side in `P+0x19a1`): the board rocks. Asm-only; the orientation is rebuilt by the board update
afterwards (RIDER_STEP.md 3.4), so its visible share is not measured here.

## 7. BEACHDATA columns 40, 41, 87

The level record `0x6e9910 + 0x214 level` starts at column 7 (beachdata.rs), so `+0x84` is
**column 40**, `+0x88` column 41, `+0x140` column 87. All three are read by the tube code
with integer compares (`CMP [EBX+0x6e9994], 0`) except column 87, a float factor.

- Column 40 set (Sebastian, Trestles, Bells, Bells night): the tube is `0x4e` only, no depth
  bonus, no normal crash in `0x4e`, no period doubling; *inference*: these breaks do not
  barrel, so the game gives a "covered up" state instead.
- Column 41 (Cortes Bank, G-Land, Jaws and their variants): the normal-crash threshold 0.15.
- Column 87: the balance gain (1 or 0.5).

`engine/limits.rs:786-792` reads column 40 with `float(40)`; the column is `%d`
(`beachdata::INT_COLUMNS`), so the read is always `None`. `ride.rs::tube_table()` reads it
correctly (`Field::Int`).

## 8. What the port needs

- One family module (`engine/tube.rs`) with `STATES = [0x4c, 0x4e, 0x4f]`, the handler of
  sections 2.3-5, the balance object, and the entry of 2.1. The entry test must be shared by
  the `0x47` and `0x48` arms (today it lives only in `limits.rs`'s `duck`), and fixed in two
  places: the column-40 read (use `tube_table()`), and the z test (enter when
  `node.z > m28.z`).
- The driver loop matters three times: the entry frame runs one tube pass; a crash runs the
  mode-3 handler in the same frame; the clean exit runs the mode-2 handler in the same frame.
- `ride.rs`: the mode-7 turn (4.4) and the two momentum paths (4.3).
- **ORACLE-FED reads and their play-time rules:**

| read | replay (from N+1) | play |
| --- | --- | --- |
| the depth `d` | `T3 * (P+0x19c0(N+1) + P+0x19b8(N))` | `FUN_004d9ad0` on the break-segment table (DUCK.md, `duck::step_table`), ported in `tube.rs` |
| the balance's first sign | the sign of `P+0x10(N+1)` | the rider generator: `x := x*0x41c64e6d + 0x3039`, minus when `((x>>16)&0x7fff)*6.103702e-05 - 1 <= 0` |
| `fresh` (`FUN_004f53c0(0x13) == 0`) | not needed (all recorded entries fresh) | lane B's score object; until then true |
| `[[0x71bff4]+0xa0]` | 1 (free surf) | 1 in free surf |
| `0x4f` exits | `timers` clip end; the input ring `P+0xe2c` | the animation controller; the input ring |

## 9. Verification

`python tools/compare/checks/tube/check_tube.py` (default files: the eight tube recordings in the table at the
top plus `query_sebastian_long_1`, `query_wavehouse_2`; cache under the lane directory):

| row | default | `--ablate entry_le` | `--ablate soft` | `--ablate no_double` | `--ablate no_push2` |
| --- | --- | --- | --- | --- | --- |
| entry (0x47 pairs, wave2) | 790 / 790 | 788 / 790 | 790 / 790 | 790 / 790 | 790 / 790 |
| init (entry frames) | 22 / 22 | 22 / 22 | fails (11 / 19 before the 0x32 entries were added) | 22 / 22 | 22 / 22 |
| timer (wave2) | 219 / 219 | 219 / 219 | 219 / 219 | 219 / 219 | 219 / 219 |
| timer form (no wave2) | 3643 / 3643 | | | | |
| balance value, rate, clock | 3862 / 3862 each, max err 7.5e-9 | | value 2358 / 3862 | | |
| balance period | 3862 / 3862 | | | 3828 / 3862 | |
| 0x197c copy | 3862 / 3862 | | | | |
| crash (pair and code) | 53 / 53 | | | | |
| next state | 3862 / 3862 (609 of them ORACLE-FED, below) | | | | |
| by state | `0x4c` 1702, `0x4e` 1242, `0x4f` 918, all agree | | | | |
| trick clock `P+0x19b4` | 908 / 908 | | | | |
| clip id | 2864 / 2864 | | | | |
| push `P+0x384` | 2565 / 2565 | | | | |
| speed `0x4c`/`0x4f` | 2565 / 2565, p95 1.2e-7 rel. | | | | 2154 / 2565 |
| speed `0x4e` ground, d > 0, wave2 | 82 / 82, p95 4.1e-4 rel. | | | | |

Blank cells are unchanged from the default. Markers from record N instead of N+1
(`--markers N`) change nothing: the two cannot be told apart on these files. The
entry's z direction is decided by only the 2 entries in wave2 files (`entry_le` loses
exactly those), plus the 219 in-tube pairs whose stay test (`m28.z <= node.z`, the same
direction) gives the timer exactly.

ORACLE-FED counts (default run): the depth `d` on 3884 pairs (every mode-7 and entry pair);
the balance's first sign on 22; the `0x4f` exit on 608 pairs (tricks `0x51`/`0x52`, clip
end, no `timers` region; all stay in `0x4f`); one `0x4c -> 0x4f` start by the trick matcher.
So 3253 of the 3862 next states are predictions from N and the step's inputs (with `d`
from N+1); 609 are fed.

Headline figures, each with its inputs:

| figure | from N (and the step's inputs, N+1 header) | from N+1 | script |
| --- | --- | --- | --- |
| entry 790 / 790 | zone, node2, break flag; marker `0x28` (wave2 of N+1, the step's own wave) | none | `check_tube.py`, row `entry` |
| init 22 / 22 | stat 3 `P+0x1a00`, h, stick, buttons | `d`; the first sign of the balance | row `init` |
| timer 219 / 219 | zone, node2, `P+0x19b0`, h; marker `0x28` (N+1 wave) | none | row `timer` |
| balance 3862 / 3862 | `P+0x10..0x1c`, `P+0x1984`, `P+0x19a0`, stance, h, stick, buttons, BEACHDATA 87 | `d` (period doubling only), first sign (22 pairs) | rows `balance *` |
| crash 53 / 53 | as balance, plus `P+0xd64` | as balance | row `crash` |
| next state 3862 / 3862 | state, `P+0x1974`, `P+0x1990`, `P+0x19b4`, buttons, WAVEDATA 121..123 | `d`; 608 clip-end exits; 1 matcher start | rows `state*` |
| clip 2864 / 2864 | `P+0x197c`, stance, break flag, push dir inputs | `d` (push dir) | row `clip` |
| speed 2565 / 2565 | momentum, mass, `P+0x378`, `P+0xe00`, `P+0x370`, node2 | `d` (push choice); heading `P+0x378` as this frame writes it | row `speed 0x4c/0x4f` |
| speed `0x4e` 82 / 82 | momentum, node2, markers | `d`; solved point `0xcfc`, box, WAVEDATA `+0x1d0/+0x1dc` | row `speed 0x4e` |

## 10. Errata (for other documents)

- LIMITS.md 2.3 (line 222, the `0x47` handler's tube entry): "node2's world `z` <= marker
  `0x28`'s `z`" is reversed; the arm enters when `node.z > m28.z` (`0x4d0d98..0x4d0da3`).
  The same section misses that `0x48` shares the test (`0x4d0d7a`).
- LIMITS.md 2.6, "Crashes: `tube_balance` >= 1 ... depending on `P+0x1dc`; <= -1: the other":
  the tests are strict (`b > 1`, `b < -1`; `FCOMP [0x62e2a8]` = 1.0 at `0x4da982`,
  crash when not `<=`), and the code is `0x12 - stance` for `b > 1`, `0x11 + stance` for
  `b < -1` (`0x4daa9d`, `0x4da9f4`).
- LIMITS.md 2.6, "`0x4f` ... does not appear in the recordings": 918 `0x4f` pairs are in
  `coverage_wavehouse_1`.
- LIMITS.md 2.6, "In `0x4e`, `vx` rises by about 1.46 per frame against the block's 0.2": the
  rise is the push block (4.2): `+0.09 * push_scale` along the heading on each J/stick-up
  frame, before the `0x4e` block, whose clamp is ±30.
- `engine/limits.rs:782-783` (the tube entry): the z test is reversed (`node_t[2] <=
  marker(0x28)[2]`); the binary enters when `node.z > m28.z` (`0x4d0d98..0x4d0da3`).
- `air/flight.rs:414-415` ("The tube entry"): `FUN_004cd4a0` sets state `0xe`, mode 2; it is
  not a mode-7 entry (2.4).

## 11. Live requests (for L1)

1. Free surf on a barrel beach (Teahupoo or Pipeline, column 40 clear, column 87 0.5) with
   `wave2` and `timers`: at least 5 tube rides that **leave the tube cleanly** (ride out the
   end of the barrel: zone leaves 9 or the node falls behind marker `0x28`), 5 that crash,
   and holds of G (`0x4c <-> 0x4e`), N and M (tricks `0x51`/`0x52`, past their clip end),
   and a matcher trick held past 0.9 s. Gives: the clean exit, the depth transitions with
   `d > T2`, the `0x4f` exits, `col87 = 0.5` on a barrel.
2. Add to the snapshot, per frame in mode 7: the break-segment table `0x90cd2c..0x90ce60`
   (also lane E's request), the generator word `*(0x6ed9b8)`, and `[[0x71bff4]+0xa0]`.
3. One goofy rider in the tube (stance: codes swap, pose negated, `0x4e` clip choice).
4. Two tubes in one ride without a wipe-out (the not-fresh balance).
5. The existing tube rows carry no `timers` region (answer to Task 2's question).

## 12. Not settled

- What `FUN_004f53c0(0x13)` counts (fresh or not); lane B.
- `FUN_004da280`'s target and what the type-5 rotation adds to the drawn board in the tube.
- The normal-crash thresholds and column 41: never fired.
- `P+0x19a4`, `P+0x19a8`, `P+0x19ac`: zeroed at entry, no reader found in the tube code.

## 13. The trick-table rows in the tube (hold `0x02`, tube `0x04`, trick `0x4d`)

Plan 10 H1. Read in `kspsOLD.exe` (the export in `captures/re/`, disassembly where it and the
decompilation disagree) and measured by `tools/compare/checks/tube/check_tuberows.py` (model:
`tube_model.py`, and `checks/trick/trick_model.py` for the matcher) on check_tube's ten files.
Every recorded tube trick is in `coverage_wavehouse_1` (the indoor level, column 40 clear,
column 7 set, regular stance). Row ids, flags and types below are the executable's columns of
the trick table (TRICK.md 3); the keys, windows and points come from the install's key file at
run time and are not written here. The recorded surfer is list 3 (TRICK.md 2.2).

### 13.1 Answers

1. **Hold rows (flag `0x02`) never run.** The five rows with flag `0x02` (`0x40..0x44`, type 1)
   all carry flag `0x400`, and the matcher skips a row with `0x400` before any other test
   (`TEST AH,0x4` at `0x4f1615` and `TEST CH,0x4` at `0x4f16f2`, one on each of its two loop
   paths). `FUN_004f14a0` has
   two callers: the matcher `FUN_004f15c0` and the `0x4c` arm, which passes only the rows at
   `0x66e4b8` and `0x66e510` (`0x51`, `0x52`; `0x4db128`, `0x4db16a`). No instruction in the export
   references the address of rows `0x40..0x44` (search of `captures/re/disasm`). So the hold path of
   `FUN_004f14a0` (`0x1924..0x192c`, `0x4f14df`) and the matcher's "flag 2, hold key still held"
   branch (TRICK.md 2.2 step 6) are dead in this build. Asm-only (a negative). Row `0x40` is still
   used as an id: `FUN_004cd4a0` sets `0x1814 := 0x40` at the F-release jump (TRICK.md 4.2).
2. **Tube rows (flag `0x04`).** Sixteen rows have flag `0x04`. Four of them never match: `0x13`,
   `0x14`, `0x51`, `0x52` all carry `0x400`. `0x13` and `0x14` serve as score-event ids (`0x14` is
   the `0x4e` first pass's `FUN_004c8ec0(0x14)`, 5.2), and `0x51`/`0x52` come only from the
   `0x4c` arm's N and M (5.1). The other twelve, `0x45..0x50`, are type 4 and are all in list 3.
   Type 4 matches only in mode 7, and mode 7 matches only type 4 (`0x4f1726`, `0x4f178f`;
   TRICK.md 2.2 step 3). Their exe flags:

   | rows | flags | meaning in the tube |
   | --- | --- | --- |
   | `0x45..0x4c` | `0x54` | `0x40`: pose index added to the clip; `0x10`: clip loops (and not consumed by the matcher); exit after 0.9 s with no trick key held |
   | `0x4d` | `0xd4` | as above plus `0x80` (meter and unlock: a three-key special); never exits (13.4) |
   | `0x4e..0x50` | `0xa4` | `0x80` special; `0x20`: exit when the clip ends; no pose offset, no loop |
   | `0x51`, `0x52` | `0x20424` | `0x400` (matcher never), `0x20` clip-end exit; the arm turns and pushes back (5.3) |

   Measured (row `rows`): 5 hold rows, all never matched; 16 tube rows, 4 never matched, 12
   matchable and in list 3.
3. **How a tube row is chosen.** The matcher (before the state machine) matches against the
   surfer's list in list order and takes at most one row per frame (TRICK.md 2.2). For a flag-`0x04`
   row `FUN_004f14a0` first refuses the row outright (no tube path, no queue, `T+0x1d4` not set)
   when the queue is full (`T+0x1b8 == 10`, `0x4f14b6`) or when the row has flag `0x10` and its id
   equals `T+0x1cc`, the row last queued this frame (`0x4f14bf..0x4f14cf`; rows `0x45..0x4d` carry
   `0x10`). It then takes the tube path only when zone `P+0xdb4 == 9` and the state is not
   `0x4f` (`0x4f151c..0x4f152f`). The tube path calls `FUN_004da580(id, clip, clip2)` with the
   row's exe columns `+0`, `+4`, `+8`, then sets `T+0x1c4 := time`, `T+0x1c8 := key`, with no queue
   entry. Otherwise a flag-`0x04` row is queued like any other row (flags nonzero). The four
   specials need the full meter `P+0x1574` and the unlock test (TRICK.md 2.2 step 1; the port's
   `Session::set_meter_gate`, plan 10 T2).
   - In `0x4c` a pending request (`P+0x1974 >= 0`) starts in the same frame, unless G is held, `d >
     T2`, or the N/M branch is taken first (5.1). Measured (row `request`): the started id, or no
     start, predicted from record N (`P+0x1974`, else the matcher run on N with the step's inputs)
     on 1682 of 1682 natural `0x4c` pairs (25 starts) and 55 of 55 pairs after a written cell (10
     starts).
   - In `0x4e` the arm drops it (`P+0x1974 := -1`, `0x4daf59..0x4daf67`). **Asm-only**: row `0x4e`
     (`P+0x1974 = -1` at N+1 on 1219 of 1219 natural `0x4e` pairs, plus 40 after a written cell)
     only shows the value staying -1. No recorded `0x4e` pair has `P+0x1974 >= 0` at N, so the
     drop never fires in the recordings. From the asm: on a column-40 level the tube is `0x4e`
     only, so **no tube trick can start there** (asm-only too). The column-40 levels are the four
     of section 7.
   - In `0x4f` the tube path is refused, so a match goes to the queue. Measured (row `0x4f`): 38
     queueings in `0x4f` frames, each the running trick itself (the rows have flag `0x10`, so the
     key stays in the ring and the row matches again). `FUN_004c8e40` drops each one (id equals
     `0x1814`, which the start set), so `0x1827` stays 0 on 38 of 38. These 38 frames are the real
     test of the refusal. `P+0x1974` stays -1 on 908 of 908 natural `0x4f` pairs, but no
     recorded `0x4f` pair has `P+0x1974 >= 0` at N, so that row only shows a value staying the same. A *different* row matched in `0x4f` would set `0x181c`/`0x1827`
     (asm, TRICK.md 2.4). That request is not taken in the tube: only `P+0x1974` starts a tube
     trick. It is cleared by the crash (`FUN_004c8f10`) or by the mode-2 prologue after a clean
     exit (TRICK.md 4.2). Not recorded: *inference* from those stores.
   - N or M in `0x4c` with zone not 9 (the out-of-tube clock running) takes the queue path too
     (rows `0x51`/`0x52` have flags `0x20424`). Asm-only: the 22 recorded N/M requests are all in
     zone 9 (row `N/M in zone 9`: `P+0x1974` = the row at N+1, 22 of 22, after written cells).
4. **Trick `0x4d` and `FUN_005b4460`: effects only** (13.4). In the rider's own code, `0x4d` differs
   from the other rows in two places. The push block pushes `+0.09` along the heading every
   frame, as if J were held (`0x4daad2..`, 4.2). The `0x4f` arm never runs its exit test
   (`0x4dad70..0x4dad86`). Both are already in `tube.rs`. The run ends only by a crash or by the
   out-of-tube clock (2.3).
5. **The balance.** Every frame in mode 7 the balance object and its crash tests run, whatever the
   state (3.2, 3.4). Rows with flag `0x40` (`0x45..0x4d`) read the balance through the pose index
   `p = trunc(4 * P+0x197c)` (6.1). The start's clip is `clip + p + X` (`0x4db1a5..0x4db1b5`; the `p`
   term is asm-only at the start: no recorded flag-`0x40` start had `p != 0`, and
   `--ablate no_pose` keeps 35 of 35 start clips). In
   `0x4f`, when `p` differs from `P+0x1980`, the clip is replayed as `clip + p + X` with blend
   `0x3ee66667` (`0x4dac57..0x4daca3`). Measured: 17 of 17 recorded replays (row `replay clip
   (pose changed)`). With the pose forced to 0 (`--ablate no_pose`) the replay rows miss: 0 of
   the 126 frames it would replay, and 7 of 782 unchanged frames. Rows `0x4e..0x52` do not read it. F held with `P+0x19a0`
   set zeroes the balance's stick input `u` (3.2), and the start sets `P+0x19a0 := 1`. **With
   balance falls off (the viewer, `hold_balance_falls(false)`) the balance is held at 0**, so `p`
   is always 0. The flag-`0x40` rows then play their base clip (plus `X`) and are never replayed:
   a consistent play behaviour, not a fault. No hold or tube row reads the balance any other way.

### 13.2 The clip offset `X` (`0x4da6a5..0x4da7c9`)

At the top of every mode-7 pass the handler sets a float local `X` (`[ESP+0x1c]`) from
`P+0x1990` (running) and `P+0x1974` (requested, after this frame's matcher), the level's
column 7 (`SETNZ` at `0x4da685`) and the stance `P+0x1dc`:

- either id in `0x47`, `0x48`, `0x4a`, `0x4c`: `X := 7` when `col7 xor goofy`, else 0
  (`0x4da773..0x4da7c1`, the constant `0x40e00000`);
- else, goofy only: `X := 1` for `0x51` (`0x4da711`), `X := -1` for `0x52` (`0x4da769`);
- else `X := 0`.

`X` is added (then `__ftol`) to the start's clip (`FADD [ESP+0x28]` at `0x4db1cd`), to the start's
second clip for `0x51`/`0x52` only (`0x4db237`), and to the `0x4f` replay's clip (`FADD
[ESP+0x2c]` at `0x4dac97`). *Inference*: `X` picks the mirrored clip of a direction trick
for the break direction, and the mirrored pose of the N/M lean for a goofy rider. Measured: 9
recorded starts had `X = 7` (`0x47` x3, `0x48`, `0x4a` x3, `0x4c` x2; row `start clip` with census
`start clip moved by X`), and `--ablate no_x` fails 9 of 35 start clips and 14 of 17 replays.
These recordings show `X = 7` on a column-7 level with a regular rider. L1 (plan 10) measured the
`X = 0` branch live at Teahupoo (column 7 clear, regular rider): 12 direction-row starts (`0x47`
x4, `0x48`, `0x4a` x3, `0x4c` x4) have `X = 0`, and the engine matches their clips
(`tube_rows_from_l1_recordings`). So "always 7" is ruled out. Still asm-only: the goofy rider,
both the xor with a goofy stance (column 7 set with a goofy rider giving 0) and the goofy `+-1`.

### 13.3 The start, corrected (`0x4db17f..0x4db2b9`)

As 5.3, with two corrections:

- clip `:= __ftol(P+0x1978 + (flags & 0x40 ? p : 0) + X)`, loop `= flags bit 4`, blend 0.3
  (`FUN_004ccc70`);
- clip2 `:= P+0x198c` for every row except `0x51`/`0x52`, which take `__ftol(P+0x198c + X)`
  (`FILD [ESI+0x198c]` at `0x4db22e`), loop `= flags bit 4`, blend 0.3 (`FUN_004ccdf0`). **5.3's
  "or for `0x51`/`0x52` the first clip again" is wrong**: the second clip is the row's own
  second clip column. Measured (row `start clip2`): 25 of 25 natural starts and 10 of 10 after
  written cells. The rule "second clip = first clip" (the port today, `tube.rs:816-817`) holds
  on 0 of 24 `0x51`/`0x52` starts.

The other words the start writes (`P+0x1990 := id`, `P+0x1974 := -1`, `P+0x1994 := 0`, `P+0x19a0
:= 1`, `P+0x1814 := id`) were exact on 25 of 25 natural starts and 10 of 10 after written
cells (row `start words`). For a start the matcher made, `P+0x1978`/`P+0x198c` equal the row's exe
columns on 11 of 11.

### 13.4 `FUN_005b4460` (`0x5b4460..0x5b4681`): effects only

Called once, at `0x4db278`, as `FUN_005b4460(0.0, &local)` with `local = 0`, when the starting id
is `0x4d`. Read in the decompilation and the disassembly; not exercised by any recording:

1. If `FUN_005b4420()` is true (an effect started less than 1.54 s ago) it returns at once.
2. Otherwise `0x951b70 := G_CLOCK` (`0x71c074`). It takes a point from the break-segment table
   (DUCK.md): `0x90cd2c..0x90cd34` when column 7 is clear (and a float `0x94eb7c := 180`), else
   the entry indexed by `[0x90cd5c]` (and `0x94eb7c := 0`). It then:
   - moves the effect entity `*0x90e0b4` there (created by the effects init `FUN_005b0640` from
     a named model; *inference* from that name: spray blown out of the barrel), shows it
     (vtable `+0xac(1)`) and sets two integer fields from the clock;
   - spawns emitter type 9 at the point (`FUN_005b4c20(9, point, 1.0)`; AIRFIX.md (g): the
     100-record ring at `0x949888`, writes only into the record);
   - starts sound event `0x2b` (`FUN_0058b230`, 128 callers).
3. `FUN_005b4420` (`0x5b4420..0x5b4454`): false when `0x951b70 == 0`, else true while `0x951b70 +
   1.54 >= G_CLOCK` (`0x63d1a0` = 1.54). Its readers are the effects update `FUN_005b2790`, which
   hides the entity when false, and the clean exit `FUN_004da520`, which then sets `thrust P+0x384
   := push_scale * 0.18`. The driver zeroes `P+0x384` at the top of every pass of its loop
   (`0x4d732d..0x4d7339`, `push_scale * 0.0`), before the mode-2 handler runs on `0x4a`. So that
   thrust is never seen **on this path** (the tube's own out-of-tube exit, asm). `FUN_004da520`
   has a second caller, the session clock-out `FUN_004cc1d0` (`0x4cc290`, `0x4cc2ec`,
   `0x4cc325`, `0x4cc39d`), which is not inside the driver loop. A session that ends within 1.54 s
   of a `0x4d` start could leave the 0.18 thrust in `P+0x384`. Not traced: whether anything
   reads it after the clock-out is open. `0x951b70` is reset only by `FUN_005b0640` and `FUN_005b20f0`.

None of the stores above touch the player, body, wave or random state. The entity's vtable
calls and the matrix helpers `FUN_004b0750`, `FUN_00415010`, `FUN_00599f50` are not traced;
that they touch none either is *inference*. **The port needs nothing for the rider.** A renderer may show the barrel effect and an audio layer may play event `0x2b` for
1.54 s.

### 13.5 The row lookup (`tube.rs:774`)

The N/M request needs only the exe columns of rows `0x51` and `0x52` (`+0` id, `+4` clip, `+8`
clip2, `+0xc` flags). `FUN_004f14a0` reads nothing of the install's key file for them. The
port's note `unported:tube trick row (no trick table)` fires only when the setup has no trick
table: a setup without game data, or one whose key file did not load (`trick::load_table` needs
both the exe and the key file). Two options for the port, *inference*: resolve the two rows from
the exe image alone when the key file is missing, or keep the note as a test-only path. Separately,
the note `tube trick row outside the tube path` (`tube.rs:785`) covers a reachable case: N or M
with zone not 9 queues row `0x51`/`0x52` like any row (13.1 item 3). The port should call the
shared `FUN_004f14a0` (`trick.rs` `trick_enqueue`) with key 0 and time 0 instead of the note.

### 13.6 What the recordings exercise, and what needs L1

Recorded (all in `coverage_wavehouse_1`, indoor level): `0x51` x12 and `0x52` x12 (N/M), and
from the matcher `0x45`, `0x47` x3, `0x48`, `0x4a` x3, `0x4b`, `0x4c` x2. Ten of the eleven
matcher starts begin on a pair whose record N is written, which check_tube never scores.
`--after-write` scores them, and every prediction there agrees too. Ten `0x4f` runs end
naturally, all in a crash; the rest end in written cells.

Not recorded: rows `0x46`, `0x49`, the specials `0x4d..0x50` (with the meter full, or the gate
off), both `0x4f -> 0x4c` exits (the 0.9 s hold exit with the key released, and the clip-end exit
of `0x4e..0x50`/`0x51`/`0x52`), `0x4d`'s forced push to the out-of-tube exit, a goofy rider, and
N/M outside zone 9 (`X = 0` for the direction rows is now measured by L1, 13.2). The live requests are in 13.8.

### 13.7 What the port needs (H2)

- `X` (13.2), computed at the top of each mode-7 pass from `P+0x1990`/`P+0x1974` after the
  matcher, column 7 and the stance. Add it to the start's clip, to the `0x4f` replay's clip
  (`tube_4f`), and to the second clip of `0x51`/`0x52`.
- The start's second clip (13.3): `REQ_CLIP2` (+`X` for `0x51`/`0x52`), not the first clip.
- `FUN_005b4460`: remove the note (13.4). The rider-side behaviour of `0x4d` (forced push, no
  exit) is already ported. Correct the comment at `tube.rs:725` ("a wave test"): it is the
  `0x4d` effect clock.
- The N/M request outside zone 9: the queue path (13.5).
- Nothing to port for the hold rows (13.1 item 1).
- Play: with balance falls off, `p = 0`; the matcher already gives `0x45..0x50` in the tube.
  With the meter gate off, the four specials match at any meter level.

### 13.8 Live requests (for L1)

1. The indoor level (column 40 clear), the recorded surfer, `wave2` and `timers` regions, plus 4
   bytes at `0x951b70`: at least 3 starts of each of `0x46`, `0x49`, `0x4d`, `0x4e`, `0x4f`, `0x50`
   (the four specials with the meter full). Hold `0x45..0x4c` past 0.9 s and release, and let one
   of `0x4e..0x50` and one N/M lean run past their clip end (the `0x4f -> 0x4c` exits). Ride
   `0x4d` until the rider leaves the tube or crashes.
2. A column-40-clear level with column 7 clear (a barrel break; also section 11 item 1): 3 starts
   each of `0x47`, `0x48`, `0x4a`, `0x4c` (the `X = 0` branch).
3. Tube tricks on a column-40 level are impossible by the asm (13.1 item 3, asm-only); do not
   spend trials there.

### 13.9 Headline figures

| figure | from N (and the step's inputs, N+1 header) | from N+1 | script |
| --- | --- | --- | --- |
| request 1682 / 1682 (+55 / 55 after writes) | state, `P+0x1974`, `P+0x1990`, buttons, the matcher object and words, the trick table, list 3 | `d` (the `d > T2` branch only) | `check_tuberows.py --after-write`, row `request` |
| start clip, clip2, words 25 / 25 (+10 / 10) | `P+0x1974`, `P+0x1978`, `P+0x198c`, `P+0x1990`, `P+0x197c`, stance, column 7, the row's exe flags and columns | the id (`P+0x1990`; the request row predicts the same id from N) | rows `start *` |
| replay 17 / 17, unchanged 891 / 891 | `P+0x197c`, `P+0x1980`, `P+0x1978`, `P+0x1990`, stance, column 7, clip of N | none | rows `replay clip *` |
| `0x4f` refuses the tube path: queued row dropped 38 / 38 (`P+0x1974 = -1` 908 / 908 is a value staying the same) | state, the matcher object | none | rows `0x4f: *` |
| `0x4e` drops the request: asm-only (1219 / 1219 is a value staying -1; the drop never fires) | state | none | row `0x4e: *` |
| hold rows never matched 5 / 5; tube rows 4 never, 12 matchable | exe flags (`0x400`), list 3 | none | row `rows` |

**Live observation (plan 10 L1, added by H3; not from the asm).** The `0x4e` drop fires in the
L1 recordings. Seven requests were made while the rider was in `0x4e`: `FUN_004da580` rewrote
`P+0x1978` to the row's clip, `P+0x1974` read -1 on the same record, and no trick started there.
They are `plan10_ind_d` records 878 (`0x4d`) and 1441 (`0x49`), `ind_e` 448 (`0x4f`), 774 (`0x4d`)
and 2773 (`0x50`), `ind_f` 56 (`0x46`), and `tea_a` 2069 (`0x48`). Five of those trials started no
row at all. The "never fires" in 13.1 item 3 and in the table above holds only for check_tube's ten
files. The port already drops the request (`tube_4e`), and `tube_rows_from_l1_recordings`
reproduces all seven drops from a free run.
