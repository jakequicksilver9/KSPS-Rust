# Plan 5's carried engine items (plan 6, lane C)

Six items plan 5 left on the engine ("Carried to the next plan", Engine line), read out of
`kspsOLD.exe` (the Ghidra export in `captures/re/`, constants read from the image by
address) and checked on the recordings. Every statement is **measured** (read in the
binary at the address given, or reproduced by a named script on named recordings) unless
it is marked *inference*. `P` is the player, the body is `*(P+0x374)` (rows at body
`+0x2c`), as in RIDER_STEP.md. Engine lines are at `d998fdf`.

Two tools, both in `tools/compare/checks/carried/`:

- `check_carried.py` (recordings only, Python): the binary's routines as
  `carried_model.py` writes them, against record N+1. Detail in
  `.superpowers/lane/check_carried.md`.
- `carried_fix.py` is each fix of this account as an edit to a **copy** of
  `crates/ksps-formats/src`; `build.sh` builds that copy (`FIX=1`) or the committed crate
  with the probe `examples/carried_probe.rs`, which steps the engine on the pairs each
  item touches. On the fixed copy `KSPS_REQUIRE_DATA=1 cargo test --release` passes
  except `embedded_field_map_matches_tools_copy`, which reads `../../tools/` and so
  cannot pass in a copy.

| # | item | defect? | engine today | smallest fix | size |
|---|---|---|---|---|---|
| 1 | the settle's slerp (dead zone, acos table) and the flight settle | **yes**: wrong slerp and quaternion conversions; the flight node takes the wrong rows; the launch frame settles when it should not | `limits.rs:441-518`; `limits.rs:1203-1204`, `1248-1261`; `ride.rs:1310`; `takeoff.rs:1285-1297` | replace three functions; reorder two calls; delete one call and two oracle reads | ~80 lines |
| 2 | the per-frame clear of `0x1824` | **yes** (and `0x1828`) | `ride.rs:727-731` clears `0x1844` (as a u32) and `0x1913` only | two byte writes | 3 lines |
| 3 | momentum, y and rows after the duck dive's wave call | **yes**: the respawn turns the rows to `Ry(pi)`, which the binary skips here | `limits.rs:1286-1290` | keep the rows when `base_state == 7` | 5 lines |
| 4 | the +5 s penalty and the clock freeze | **yes**, inert while the session time is infinite (the only mode the port runs) | `takeoff.rs:762-763` (TODO), `limits.rs:832-833` (comment), `session.rs:515`, `timeline.rs:733-734` | a clock rule on `Timeline::remaining`, two penalties | ~40 lines |
| 5 | the clip calls the picks `0x30`/`0x31` omit | **yes** | `ride.rs:1019-1050` | one clip and one clip2 call in `pick` | 13 lines |
| 6 | is `duck_settle` limits' settle? | **yes, the same routine**; the copy exists only for the slerp | `takeoff.rs:810`, `831-844`, `1329-1356` | after 1, call `settle(true, ..)` and delete the copy | -40 lines |

## 1. The settle `FUN_004d5bc0` and its slerp `FUN_0049ef10`

### 1.1 The routine, read

`FUN_004d5bc0(up, h, which)`, on the player:

1. `clock P+0x1960 += h`; if `P+0x1964 < clock`, `clock := P+0x1964`.
2. `t` = `normalize(P+0xd60)` (the main query's normal) when `up == 0`, else the global
   `0x6e7030` (*inference*: the world up; `limits.rs` and this account take `(0,1,0)`).
3. The rows `R`: `which & [0x669f48]` (= 1): the body's (`*(P+0x374)+0x4c` is row 2);
   `which & [0x669f4c]` (= 2): the rider node's (`*(P+8)+0xc`).
4. `f' = R[2] - t (R[2] . t)`, normalised when its square exceeds `1e-5 * 1e-5`
   (`0x4d5d4c..`).
5. When `up == 0`: `d = t . P+0x1838`; if `d <= 1` and (`d < -1` or `d < 0.991445`),
   `clock := h`.
6. Target rows `[t x f', t, f']`. Both matrices go to quaternions by `FUN_0059b0d0`,
   then `FUN_0049ef10(out, q(R), q(target), clock / time)`, `FUN_004d6000` (normalise),
   `FUN_0049ee20` (rows), and the rows are written to the body (`which & 1`,
   `FUN_004b0750`), the node (`which & 2`) or copied on (`which & 4`, `FUN_0048f4b0`).

The quaternion routines, all f32 (the FPU runs at 24-bit precision, WAVE_QUERY.md
"Precision"):

- **`FUN_0059b0d0`** scales all nine entries by `1 / |row 0|` (`|row 0|` = 0 gives 1),
  then calls **`FUN_0049ece0`**: `tr = (m11 + m00) + m22`; if `tr > 0`:
  `s = sqrt(tr + 1)`, `w = s / 2`, `s = 0.5 / s`, `x = (m21 - m12) s`,
  `y = (m02 - m20) s`, `z = (m10 - m01) s`. Else the largest diagonal `u` (`m11 > m00`
  picks 1, then `m22 >` that picks 2) with `(i6, i4)` = (1, 2), (2, 0) or (0, 1):
  `s = sqrt(((m_uu - m_i6i6) - m_i4i4) + 1)`, `q_u = s / 2`, `s = 0.5 / s` (when
  `s != 0`), `q_i6 = (m_i6u + m_ui6) s`, `q_i4 = (m_i4u + m_ui4) s`,
  `w = (m_i4i6 - m_i6i4) s`. `m_rc` is row `r`, column `c` of the stored rows.
- **`FUN_0049ee20`**: with `x2 = x + x` (and `y2`, `z2`): rows
  `[1 - (z2 z + y2 y), y2 x - z2 w, z2 x + y2 w]`,
  `[y2 x + z2 w, 1 - (z2 z + x2 x), z2 y - x2 w]`,
  `[z2 x - y2 w, z2 y + x2 w, 1 - (y2 y + x2 x)]`.
- **`FUN_0049ef10(out, a, b, u)`** (`0x49efb2..0x49f1fd`):
  1. `d = ((a0 b0 + b3 a3) + b2 a2) + b1 a1` (`0x49efb2..0x49efcc`); `d > 0.999999`
     (`[0x632f84]` = 0x3f7fffef) returns `a` (`0x49efdf`), **before** any sign flip;
  2. `d < 0` (`0x49efe5..0x49eff4`): `d := min(-d, 1)` and `b := -b`;
  3. `i = __ftol((d + 1) * -8192)` (`[0x62e2d0]` = -8192, `__ftol` truncates); the
     angle is the f32 at `0x6d21c8 - 4 i`, i.e. `table[trunc((d + 1) 8192)]`
     (`0x49f0b8..0x49f0c2`);
  4. `|angle| < 1e-7` (`[0x632f80]`) returns `a`;
  5. `FUN_004a3580` is `fsin`/`fcos`; `k0 = sin((1 - u) th) / sin th`,
     `k1 = sin(u th) / sin th`; `out = b k1 + k0 a`. **No normalisation here.**
- **`FUN_004d6000`** (`0x4d6000..0x4d6027`): `s = ((q0 q0 + q1 q1) + q2 q2) + q3 q3`;
  when `s > 9.9999994e-11`, `q *= 1 / sqrt(s)`. `FUN_004d5bc0` calls it at `0x4d5f63`
  on whatever the slerp returned, **its two early returns included** (dead zone, angle
  below 1e-7): the held rows are renormalised too.
- **The table** `0x6d21c8`, `FUN_004a35a0` (`0x4a35b4..0x4a35db`):
  `table[i] = acos((i - 0x2000) * [0x633004])` for `i = 0..0x4000`, `[0x633004]` =
  1/8192, `FUN_006087f0` the CRT `acos`, stored f32.

`carried_model.py` is this, line for line, in f32.

### 1.2 Who calls it

| call | args `(up, h, which)` | what | in the engine |
|---|---|---|---|
| `0x4b5d27` (`FUN_004b58f0`, the wipe-out flight) | `(0, h, 1)` | body | `limits.rs:1248` `flight_orientation`, ORACLE-FED |
| `0x4ce7cf` (`FUN_004cdd00`, the duck dive `0x07`) | `(1, h, 1)` | body | `takeoff.rs:831` `duck_settle` |
| `0x4d0ce0` (`FUN_004cf580`, case `0x57`: switch `0x4cfe81`, byte `0x4d46c8[0x55]` = 54 -> `0x4d0b8b`; not jump `0xe`, whose case goes to `0x4d04e3`) | `(1, h, 1 | 4)` | body | `takeoff.rs:1285`, ORACLE-FED `jump_settle` |
| `0x4d8a28` (`FUN_004d7f70`, the pelvis point) | `(up, h, 2)` | rider node | `limits.rs:1606` `settle` |
| `0x4b55db` (`FUN_004b50e0`), `0x4d56eb` (`FUN_004d48d0`, mode 6), `0x4d660e`, `0x4d6acc` | not read here | | mode 6 is lanes A/B (AIR.md, FLIP.md) |

Every port of a mode-6 arm that settles should call the same routine.

### 1.3 The flight: order and the launch frame

- **The node is set before the settle.** In `FUN_004b58f0` the board node is written at
  `0x4b5cfe..0x4b5d0e` (`FUN_004b0750`, vtable `+0x1c`) and the settle is called at
  `0x4b5d27`, after it. Measured (`check_carried.py` row 1b): on the 130 flight pairs
  where the settle moves the rows, node2 of N+1 equals record N's body rows turned by
  N+1's lean (`limits_model.node_from_body`) to 8.2e-8, and misses N+1's (settled) rows
  by p50 2.6e-3, max 0.11. The engine does it the other way round (`limits.rs:1203-1204`:
  `flight_orientation()` then `node_from_body()`).
- **The launch frame does not settle.** `FUN_004b2480` (the general board update) is not
  among the callers of `FUN_004d5bc0`; the crash's launch returns from it at `0x4b2d56`.
  Measured (row 1c): of 20 launch pairs, the rows are held exactly in 16; three are
  launches from a turning state (`0x3d`, `0x1c`), whose turn in the state machine moved
  the rows, and one launches from the wiped ride and matches the flight settle from
  clock 0 (6.0e-8). The fixed engine (below) reproduces all 15 non-wiped launch pairs of
  query_sebastian_1 and takeoff_sebastian_1 with no oracle read, the turning ones
  included. The engine today reads record N+1's rows there (`ride.rs:1310`).
- `t` in the flight is record N's `0xd60`: the flight's own query keeps its normal in a
  stack local (LIMITS.md 3.2), so nothing in the flight writes `0xd60`.

### 1.4 Measured

`check_carried.py` (all from record N plus N+1's `h`; nothing ORACLE-FED):

| row | pairs | the binary's slerp, f32 | f64 dot | `limits.rs`'s slerp | holding the rows | recordings |
|---|---|---|---|---|---|---|
| 1a flight settle `0x4b5d27` | 823 | **823/823** within 1e-6, max 3.6e-7 | 822/823 (max 4.5e-4) | 129/823, p50 1.9e-3, max 2.9e-3 | 693/823, max 8.0e-2 | query_sebastian_1, query_wavehouse_1, takeoff_sebastian_1 |
| 1d jump settle `0x4d0ce0` | 483 | **483/483**, max 3.6e-7 | 483/483 | 263/483, p95 2.2e-3 | 176/483 | the three above, takeoff_sebastian_2, takeoff_wavehouse_1, takeoff_trestles_1 |
| 1e duck settle `0x4ce7cf` | 298 | **298/298**, max 1.2e-7 | 297/298 (max 1.3e-3) | 19/298, p50 1.5e-3 | 279/298 | plan5_duck_sebastian_1 |

**Plan 7 erratum:** the Rust `settle_matches_account` test (`limits.rs`) takes its seven
(R, T, u) inputs from `checks/carried/emit_settle_cases.py`; they have no recorded
source (commit 5612f94 does not name their records). The test checks the port against
`carried_model.py` on those inputs, not against a recording.

Of 1a's 823 pairs, 693 keep the rows within 1e-6 of record N (*inference*: the dead
zone), so they test the dead zone and the renormalisation; only the **130** pairs where the rows move (row 1b's frames) test the
angle path, and the binary's slerp has all 130 as well. The misses of `limits.rs`'s
slerp are the dead zone: it moves the rows by up to
`2 acos(0.999999)` = 2.8e-3 rad where the binary leaves them. The f64 dot's misses sit on
the threshold (dot 0.999998984 against 0.99999899): only the whole f32 chain, with the
binary's own matrix-to-quaternion conversion, decides them as the game did. **This is
the "flight-settle suspect" of plan 5: the flight settle is the ordinary settle, and
the ORACLE-FED `flight_orientation` read is not needed.** The acos table shows only
at 1e-6: the same chain with a plain `acos` in place of the table gives 822/823 (max
1.1e-6), 438/483 (max 2.2e-6) and 298/298 (max 1.2e-7) (`check_carried.py`, "game,
plain acos"), so the table is the binary's and the port should keep it.

The engine, by `carried_probe` in replay (record N's rider and controller, N+1's inputs,
`h`, wave; record N+1's rider only for the reads still marked ORACLE-FED), as committed
and with `carried_fix.py`, on plan5_duck_sebastian_1, plan5_spin_sebastian_1,
query_wavehouse_1 and takeoff_sebastian_1:

| row | as committed | fixed | oracle reads gone |
|---|---|---|---|
| flight body rows (250 pairs) | 250/250 (ORACLE-FED) | 250/250, max 1.8e-7 | `flight_orientation` 250 |
| launch body rows (6) | 6/6 (ORACLE-FED) | 6/6 | `flight_orientation` 6 |
| `0xe` body rows (147) | 147/147 (ORACLE-FED) | 147/147, max 1.8e-7 | `jump_settle` 147 |
| `0x07` body rows (298) | 297/298, max 1.3e-3 | 298/298, max 1.2e-7 | - |
| rider node rows while wiped (2635) | 1343/2635, p95 2.2e-3 | 2601/2635, p95 2.5e-7 | - |

And on query_sebastian_1 with takeoff_sebastian_1: flight 651/651 and launch 15/15 with no
oracle read; rider node 2477/3782 -> 3748/3782 within 1e-6. The rider node's remaining
misses (max 0.38 either way) are the pelvis point's own ORACLE-FED and unported inputs
(LIMITS.md 3.5), not the settle.

### 1.5 Engine today, and the fix

- `limits.rs:441` `rows_quat` (the textbook conversion, `s = 2 sqrt(..)`, no row
  scaling), `479` `quat_rows`, `501` `slerp` (no dead zone, `acos`, a lerp above 0.9999,
  renormalised in the slerp): **replace** with `FUN_0059b0d0`+`FUN_0049ece0`,
  `FUN_0049ee20` and `FUN_0049ef10`+`FUN_004d6000` exactly as 1.1, in f32 (the angle:
  `acos` of `((i - 8192) as f32) * (1/8192)` computed in f64 and rounded, the sines in
  f64 and rounded, which stands in for the 24-bit FPU's `fsin` and the CRT `acos`
  (*inference*; the checks below agree to 3.6e-7); `FUN_004d6000` on every result,
  the early returns included; `carried_fix.py` section 1). `takeoff.rs:1329` `slerp_game` (f64 dot
  over the textbook conversion) then has no caller.
- `limits.rs:1203-1205`: `node_from_body()` and the node translation first, then the
  settle.
- `limits.rs:1248` `flight_orientation`: `let r = self.settle(false, self.rows());
  self.set_rows(r);` and drop `flight_orientation` from `ORACLE_READS`.
- `ride.rs:1310`: delete the call (the launch frame keeps the rows).
- `takeoff.rs:1285-1297`: keep only the `else` branch (`self.settle(true, ..)`) and drop
  `jump_settle` from `ORACLE_READS`. Both reads then need no play-time rule.

## 2. The per-frame clears of the driver `FUN_004d6f30`

Read: `0x4d6f50..0x4d6f72`, once per frame before the loop: `sm_clock 0x15dc += h`;
**bytes** `0x1844` (done), `0x1824`, `0x1828`, `0x1913 := 0`.

- `0x1824` (`trick_event_new`) is written 1 by `FUN_004c8e80` (`0x4c8ea5`),
  `FUN_004c8ec0` (`0x4c8edc`, the F-turn and rail-grab awards) and `FUN_004da400`
  (`0x4da4cf`), 0 by the reset `FUN_004c91b0` (`0x4ca1d6`) and the driver. No
  instruction in the export reads it at a fixed offset (`grep "0x1824]"` over every
  function: writes only), so it is a one-frame flag for code that reads it through
  another base (*inference*), or for nothing.
- `0x1828` is written 1 at eleven sites of `FUN_004cf580` (`0x4d20f9..0x4d452d`), one of
  `FUN_004d6620` (`0x4d6647`) and one of `FUN_004da400` (`0x4da67a`); 0 at `0x4da56a`;
  copied from `AL` at `0x4da4fb`; 0 by the reset (`0x4ca1ee`). It is **read** by the
  board updates `FUN_004b11f0` (`0x4b1205`) and `FUN_004b19e0` (`0x4b1a1d`, with
  `0x15d8`) and by `FUN_004d9690` (`0x4d96c2`). Not in the field map.
  None of its writers is ported yet; it matters to the mode-6 lanes.
- `0x1844` is a byte everywhere (77 writes, 2 reads, all `byte ptr`).

Measured (`check_carried.py`): 68 records hold `0x1824 = 1` across the eight files of the
pick and jump rows; the next record holds 0 in all 68. `carried_probe`: as committed the
engine leaves `0x1824` at 1 where record N+1 has 0 on 16 of 16729 ported pairs (the four
files above); fixed, 4 remain (record N+1 has an event the engine does not raise; not
traced).

**Engine today**: `ride.rs:729-730` writes `SM_DONE` as a u32 and clears `0x1913`; nothing
clears `0x1824` (set by `fturn.rs:206`) or `0x1828`. In play the flag stays 1 from the
first spin award on. **Fix**: `wb(0x1844, 0)` instead of `set_u`, and `wb(0x1824, 0)`,
`wb(0x1828, 0)` beside the `0x1913` clear.

## 3. The duck dive's wave call: momentum, y and rows

Read: `FUN_004b0110` (the respawn), `0x4b01e4`: `CMP [P+0x30], 7; JZ 0x4b0345` past the block
`0x4b01ee..0x4b0344` that builds the yaw. **When `base_state` is 7 the respawn keeps
the body's rows**; the duck arm sets `base_state := 7` on every pass before the call
(EXTRA.md 1.3). Otherwise the block turns about `0x6e7030` by `+-3.14159`
(`[0x633638]` = 0x40490fd0, so `sin` is 2.5e-6, not 0) and multiplies by the matrix at
`0x6e6668`. The momentum is set from the global `0x6e9768..0x6e9770` at `0x4b01c1`
(*inference*: zero; every respawn record agrees). The rest is LIMITS.md 4.1 and EXTRA.md
1.4: the position, `FUN_004cbf10` (`base := 0`; state 5, because the state is not 4 or 5
and the rider is not wiped), the node from the body, `FUN_004cbf80`; the arm's settle
(`u` = 1: the duck's clock and time are 0.5/0.5); the frame's board update in mode 4.

Measured (`check_carried.py`, the one call in plan5_duck_sebastian_1, frame 1647306 ->
1647307):

| | record N+1 | model | from |
|---|---|---|---|
| rows | | settle of record N's rows (`up` 1, `u` 1): 1.4e-3 off; `Ry(pi)`: 1.72 off | N |
| momentum | (0.18969, 0, -0.05394) | one mode-4 force step from zero (TAKEOFF.md 3.5: keel `7.2 x 5` on the part of `-w` across the heading, drag `0.25 x 5` on `-w`, times `h x 0.6045`) with the heading = row 2 of the settled rows: (0.18968, 0, -0.05395), 5.5e-6 off. With `Ry(pi)`: (2.0641, 0, 0.0630) | rows from N; `h` and the water velocity `0xd54` from N+1 (ORACLE-FED: the query at the respawn point) |
| y | `pos.y - solved.y` = 4.7e-5 | | |

`carried_probe` (replay of that pair):

| | as committed | fixed (rows kept) |
|---|---|---|
| state, base, clip | 5, 5, `0xff` (as recorded) | the same |
| rows | 1.72 off (`Ry(pi)`) | 4.95e-4 off |
| momentum | (2.0647, 0, 0.0630) | (0.19486, 0, -0.05542): 5.2e-3 off in x, 5.4e-3 as a distance |
| `pos.y` | 4.7e-5 off (`pos.y = solved.y`) | 2.5e-4 off (`pos.y - solved.y` = 2.95e-4) |
| x, z | exact, 9.5e-7 | the same |

So the large error was the yaw; what remains is small and has two visible sources:

- `2.95e-4 = 0.2 x 1.47e-3`: the request offset `(0,0,0.2)` turned by record N's
  (unsettled) rows, whose row 2 has `y = -1.47e-3`. *Inference*: in the binary the
  nested `h = 0` player update of `FUN_004cbf80` (TAKEOFF.md 3.5 item 2: its own state
  machine, body step and board update) and the arm's settle run before the frame's
  board update; the engine's duck path calls `limits.rs` `respawn` alone
  (`takeoff.rs:804`), with no nested update. EXTRA.md 1.4 already asks that this frame
  go down the wipe-out's respawn path; that is still the next step.
- The momentum is 2.7 % large on both components (a uniform scale), with the same water
  velocity as the record (5.5, 0, 5.0). The hand formula above is not. *Inference*: the
  same unexplained mode-4 respawn residual as TAKEOFF.md 3.5 (2.45e-2 at Sebastian);
  not this item's.

**Engine today**: `takeoff.rs:804` calls `limits.rs:1264` `respawn`, which writes
`Ry(pi)` to the body and the node at `1289-1290`, `1299`. **Fix** (`carried_fix.py`
section 3): `let r = if self.u(p::BASE_STATE) == 7 { self.rows() } else { Ry(pi) };`
before `FUN_004cbf10`'s `base := 0`. The wipe-out's respawn is unchanged (its base is
never 7).

## 4. The session clock: +5 s, +10 s and the freeze

Read:

- `FUN_00517340` `0x517483..0x5174be`, before the wave tick `FUN_005bb5d0` (`0x5174c6`):
  in single player (`[*0x71bff4 + 0xe4] == 1`) the advance flag is 0 when the player
  (`[ECX + EAX*4 + 0x140]`) has mode `+0x34 == 3` **or** state `+0x2c == 7`, else 1.
  This runs before the frame's rider update, so it sees record N's mode and state.
  `FUN_00577840(dt, flag)`: step `0x71c078 := (0x71c088 & 1) ? 1/60 : dt`;
  `0x71c074 += step`; when the flag is set, **`0x71c07c += step`**. So the session clock
  stands still in the wipe-out (mode 3) and in the duck dive (as EXTRA.md 1.7 reads it).
- `FUN_005778c0(v)` is `0x71c07c := v`. Its callers: the duck's entry `0x4ce63c..0x4ce64c`
  (single player: `0x71c07c + [0x633150]` = +5.0); the crash `FUN_004b0520`
  `0x4b06e6..0x4b0705` (single player: `+ [0x633128]` = +10.0), reached unless
  `FUN_004db4b0` (player 2) at `0x4b0633`, and **whether or not the crash launches**: it
  comes after the `0x20` test (`0x4b061c`) and the launch `FUN_004b07c0` (`0x4b0628`),
  but that test gates only the launch, not the penalty;
  `FUN_004ed3e0` `0x4ed619` (a computed value; not read).
- The restart gate `0x5be040..0x5be060` reads `T = [0x71c080] - [0x71c07c]` and
  `[0x71c084]` (EXTRA.md 1.4, LIMITS.md 4.2). TAKEOFF.md 3.5 read `0x71c084 = 1` live.

None of these words is in the snapshot, so nothing here is checked on a recording.

**Engine today**: `Timeline::remaining` (`timeline.rs:734`) is `T`, but nothing advances
it; `infinite` is true in every session (`timeline.rs:786`, `Timeline::from_wave`).
`takeoff.rs:762` is a TODO; `limits.rs:832` is a comment, placed after the `0x20`
return, so a penalty put there would miss the crashes that do not launch (the binary
applies it after the launch, on both branches). While `infinite` holds, `T` is read
nowhere that changes play, so this is not observable today (*inference* from
`restart_allowed`, `install` and `stages`, which all test `infinite` first).

**Fix** (`carried_fix.py` section 4, about 40 lines): `Timeline::session_clock(dt,
frozen)` (`remaining -= dt` unless frozen; the binary's step is a fixed 1/60 when
`0x71c088 & 1`, else `dt`, and the session's `dt` is always 1/60, so the two agree in
the port); `Session::tick` calls it before the wave
tick with `frozen = mode(N) == 3 || state(N) == 7`; a thread-local penalty (as
`WAVE_CALL`) that the duck's entry adds 5 to and `crash` adds 10 to (placed before its
`0x20` return so both branches pay it; the order against the launch does not matter,
since the launch does not read the clock), which `Session::tick` takes after the final step (cleared before each step, so
the respawn's rerun does not count it twice) and subtracts from `remaining`. Single
player only, as the session is.

## 5. The picks' clip calls

Read (`FUN_004cf580`; FTURN.md 2.2 and EXTRA.md 3 already list them):

- `0x31` (`0x4d10c4`): after maneuver 5 and the steer cache, bucket in -3..-1:
  `FUN_004ccc70(0xd - alt, 0.175, 1, 0, 0)` and `FUN_004ccdf0(0, 0.175, 0, 0)`, state
  `0x2b` (`0x4d1169..0x4d119b`); else `FUN_004ccc70(0xc + alt, 0.175, 1, 0, 0)`,
  `FUN_004ccdf0(0, ..)`, state `0x2c` (`0x4d1131..0x4d115d`). **Looped**, clip2 id 0.
- `0x30` (`0x4d11a7`): bucket in -3..-1: `FUN_004ccc70(0x10a + alt, 0.175, 0, 0, 0)`,
  `FUN_004ccdf0(0x66 + alt, 0.175, 0, 0)`, state `0x29` (`0x4d125e..0x4d1296`); else
  `0x10b - alt`, `0x67 - alt`, state `0x2a` (`0x4d1214..0x4d1252`). **Once**.
- `alt` is `P+0x190c`; blend `0x3e333333` = 0.175.

Measured (`check_carried.py`): 46 entries into `0x29`/`0x2a`/`0x2b`/`0x2c` in
plan5_spin_sebastian_1 and the four takeoff files: clip 46/46, clip2 46/46, and the
controller of record N+1 (blend 0.175, loop bit 4 set for `0x2b`/`0x2c` only) 46/46.
Inputs: `alt` from N; the state from N+1 (the pick's own output, already right in
`ride.rs`). `carried_probe`: clip and clip2 as recorded on 2 of 22 entries as committed,
22/22 fixed.

**Engine today**: `ride.rs:1019` `pick` leaves the clip alone ("The animation clip calls
are left out"), so in play the F-turn's start clip never plays and the F-turn arm's swap
to the looped clip (`fturn.rs:188-198`, which tests for the start clip) never fires.
**Fix**: after choosing `next`, for `0x29`/`0x2a`/`0x2b`/`0x2c`:
`self.set_clip(id, 0.175, looped); self.set_clip2(id2);` with the ids above, and make
`takeoff.rs:569` `set_clip2` `pub(super)`. The other picks (`0x2d`, `0x33`, `0x26`,
`0x27`) were not read for clip calls here.

## 6. `duck_settle` is limits' settle

Both are `FUN_004d5bc0`: the duck calls it at `0x4ce7cf` with `(1, h, [0x669f48])`, the
same arguments as the jump at `0x4d0ce0` but for the `which & 4` copy, and the same
routine as the flight's and the pelvis point's. `limits.rs:1215` `settle(up = true, ..)`
does what `takeoff.rs:831` `duck_settle` does except the slerp (and `duck_settle`
skips the turn test, which only applies when `up == 0`). With the slerp of 1.5 it is
exact on the duck (row 1e: 298/298; `carried_probe` fixed: 298/298). **Fix**:
`takeoff.rs:810` calls `self.settle(true, self.rows())`; delete `duck_settle`,
`slerp_game`, `SLERP_DEAD`, `SLERP_MIN_ANGLE` from `takeoff.rs`.

## 7. Verification

| headline | value | from N | from N+1 | script |
|---|---|---|---|---|
| flight settle, binary's slerp | 823/823 within 1e-6 (130 of them move the rows) | body rows, `0x1960`, `0x1964`, `0xd60`, `0x1838` | `h` | `check_carried.py` 1a |
| flight node before the settle | 130/130 to 8.2e-8 (post-settle 0/130) | body rows | lean `0xd20` (its relax is LIMITS.md 3.2's) | `check_carried.py` 1b |
| launch frame holds the rows | 16/20 (3 turning, 1 wiped-ride launch = settle 6e-8) | body rows | `h` | `check_carried.py` 1c |
| jump settle | 483/483 | rows, clock, time | `h` | `check_carried.py` 1d |
| duck settle | 298/298 | rows, clock, time | `h` | `check_carried.py` 1e |
| `0x1824` cleared | 68/68 | `0x1824` | `0x1824` (the record itself) | `check_carried.py` |
| duck wave-call momentum | 5.5e-6 | rows | `h`, `0xd54` (ORACLE-FED) | `check_carried.py` |
| pick clips | 46/46 | `0x190c` | state (the pick's output) | `check_carried.py` |
| engine fixed: oracle reads gone | `flight_orientation`, `jump_settle` | as replay | as replay | `build.sh` + `carried_probe` |

Run: `python tools/compare/checks/carried/check_carried.py` (about a minute with the
cache in `.superpowers/lane/cache`), `FIX=1 bash tools/compare/checks/carried/build.sh DIR`
then `DIR/target/release/examples/carried_probe --game "$KSPS_GAME/Game" SNAP...`.

## 8. Not settled

- The duck call's remaining y (2.5e-4) and rows (4.95e-4) after the fix: the nested
  `h = 0` update is not on the engine's duck path (3).
- The +5 s, +10 s and the freeze are read, not recorded (LIVE_REQUEST in the lane
  report): `0x71c07c`, `0x71c080`, `0x71c084`, `0x71c088` are not in the snapshot.
- `0x6e7030` (the settle's up) and `0x6e9768` (the respawn momentum) are taken as `(0,1,0)`
  and zero, not read.
- `FUN_004ed3e0`'s write of the session clock (`0x4ed619`) is not read.
- 4 pairs where record N+1 raises `0x1824` and the engine does not (2).
