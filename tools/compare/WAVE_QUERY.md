# The wave surface query

How the real game places a point on the wave each board update: the call
`FUN_005c25d0` at `0x4b2b08` (the main query, inside the board update
`FUN_004b2480`) and `FUN_005c22b0` at `0x4b2bdf` (the ride-line target).
Read from `kspsOLD.exe` (PE timestamp `0x3f40da1b`) with capstone, then checked
against `captures/compare/snap/fm_ride.snap` (Sebastian, 18000 records). No
decompiler output is reproduced here: the code is described in prose and
formulas.

Notation: `M` is the motion object at `player+0x36c`, so `M+x` is
`player+0x36c+x`. `F` is the board update's stack frame after its prologue.
Every measured statement says so and gives its count. Statements marked
*inference* are not measured.

## Call tree

```text
FUN_004b2480 board update (general path; steer_mode not 2/6/8, state not 0x58/0x12/0x25)
 |- 0x4b2681..0x4b2713  build the request block (below)
 |- body position outside the grid box?  -> 0x4b2c07 off-grid branch, no query
 |- 0x4b2b08  FUN_005c25d0(block, warm, on_water, 1, 0, -1, -1)
 |    |- point outside the grid box -> FUN_005b71b0 (height 0), FUN_005b71c0 (normal),
 |    |                                 FUN_005c1d80 (water velocity), zone = 4
 |    '- FUN_005c0cd0(request)                 the solve
 |         |- FUN_005be2b0(x)                  breaking line ("line")
 |         |    '- mode object vtable slot 1 (only when rw_stage != 0), ripple
 |         |- FUN_005be520(x, line, buf, 1)    cross-section splines for this x
 |         |    |- FUN_005be820(x)             scale oscillator (+ build-phase taper)
 |         |    |- FUN_005be8f0(x)             offset oscillator
 |         |    '- FUN_004f0b30 x2             natural cubic fit over the rows
 |         |- Newton / bisection loop          (inline)
 |         |- FUN_005c1c60(record, x, line, t, buf)   write the record
 |         |- FUN_005c1b60(buf, t, &n)         surface normal
 |         |- (inline) water velocity
 |         '- (inline) zone lookup; FUN_005c2510(15 / 17 / 40) marker x positions
 |- 0x4b2b1b..0x4b2b40  M+0x98d = result; M+0x990 = solved point
 |- 0x4b2b46..0x4b2bba  zone-16 veto: FUN_004b23a0 (break-state test)
 '- 0x4b2bdf  FUN_005c22b0(&M+0x338, &M+0x554, &block, &M+0xa88)
      '- FUN_005c1c60(&M+0x554, x, line, t_ride, &M+0x338+0x1c)
```

Leaves: `FUN_005be270` (fractional index lerp, load time only),
`FUN_00607c74` (float to int, truncating), `FUN_00609bec` (`ceil`, used once to
size the iteration cap), `FUN_00406ba0` (vec3 copy), `FUN_0059a1c0` (row
vector times the upper 3x3 of a matrix).

Other callers exist (21 sites call `FUN_005c25d0`). Two matter for the rider
because they write the same record `M+0x338`: `FUN_004b50e0` at `0x4b521f`
(steer_mode 2) and `FUN_004b58f0` at `0x4b59c7` (steer_mode 8, which is every
airborne record in `fm_ride`, 270/270). They are outside this document except
where noted under Edges.

## Inputs

### The request, built by the board update

| what | where | value |
| --- | --- | --- |
| request point `P` | `F+0x9c..0xa4` (block +0..+8) | `body.position + 0.2 * body.orientation.row2`. The vector is `(0, 0, 0.2)` at `0x6e2b28` (static initialiser `0x4ad920`), turned by `FUN_0059a1c0` with the body orientation at `body+0x2c` (row vector times matrix). Measured: `query_x == position.x + 0.2*row2.x` within 1e-5 on 35% of on-water records, median 2.5e-5. The point is built from the position *before* a later write to `body+0x20` in the same update (FIELD_MAP.md, "Remaining unexplained"), so a recorded position reproduces `P` only approximately. Only `P.x` is stored (record +0, `query_point.x`) |
| normal out | block +0x0c | `&M+0x9f4` (`surface_normal`) |
| water velocity out | block +0x10 | `&M+0x9e8` (`water_velocity`) |
| zone out | block +0x14 | `&M+0xa48` (`zone`) |
| record | block +0x18 | `&M+0x338` (main record, `query_*`) |
| `d1` | block +0x1c | if `warm`: `|body.position - M+0x990| + 1`, else 1.0 |
| `d2` | block +0x20 | if `warm`: the same value, else 0.0 |
| `warm` | arg 2 | byte `M+0x98d` (`query_ok_flags` byte 1, `player+0xcf9`): the previous update's result |
| `on_water` | arg 3 | 1 when `M+0xe8` (airborne) is 0 and the player state (`player+0x2c`) is not 7 |
| always 1 | arg 4 | |
| 0, -1, -1 | args 5..7 | arg 5 = 0 disables the "row window" (flag `0x100`); args 6, 7 are its marker indices |

The block also carries, unused by the query, `R*(0,0,0.2)` at +0x24, the
per-wave beach index (`FUN_005c2550`) at +0x30, body y, 0, 0.1, 0.

`FUN_005c25d0` turns the arguments into a flag word: `0x10` if arg 4, `0x08` if
a record is given, `0x04` if that and `warm`, `0x01` if `on_water`, `0x02`,
`0x20`, `0x40` for the normal, velocity and zone pointers, `0x100` if arg 5.
The main call therefore always has `0x10|0x08|0x02|0x20|0x40`, plus `0x04`
when warm and `0x01` when on the water.

### Globals and tables

"Held" = in the snapshot's 13-word wave region (SNAPSHOT.md). File = derived
at beach load from `.WAVE`, `.BEACH` or `WAVEDATA.DAT`.

| address | type | what | written by | held |
| --- | --- | --- | --- | --- |
| `0x6840b4`, `0x6840b8` | f32 | `xlo`, `xhi`: first and last x knot | `FUN_005bb870` (`0x5bba23`, `0x5bba42`), file | no |
| `0x6840bc`, `0x6840c0` | f32 | `zlo`, `zhi`: z of column 0 at row 0 and row n-1 | `FUN_005bb870`, file | no |
| `0x6840f4` | ptr | the wave slot (`0x930db0 + i*0x2808`; `i` from the per-wave table `0x90e428`). Slot `+0x1400/+0x1800/+0x1c00` are the x/y/z planes and `+0x2000` the zone plane, each `[row][col]` of 16x16 dwords; `+0x2800` rows, `+0x2804` columns. y is pre-scaled by the `.BEACH` row's scale | `FUN_005bb870`, loader | no |
| `0x949848[16]` | f32 | x knots: x of row 0, each column | `FUN_005bb870` | no |
| `0x951b78[16]` | f32 | row knots: `r` (0..n-1), since `0x68421c` is 0 in the image (else z of column 0) | `FUN_005bb870` | no |
| `[0x684520]` = `0x94ee00`, 0x2000 bytes | f32 | per row: natural cubic in x through that row's y (cubic, quadratic, linear, constant arrays of 16 at +0, +0x40, +0x80, +0xc0 within each 0x100), then the z rows at +0x1000 | `FUN_005be090` | no |
| `0x9496a0..0x94979f` | f32 | "rest" spline: natural cubic over the row knots through z of column 0 | `FUN_005bb870` (`0x5bba0e`) | no |
| `0x9385c8..0x9386c7`, `0x94edc0[16]` | f32 | index-to-x spline: natural cubic through `(j, x_j)`; `0x94edc0[j] = j` because the delta table at `0x6840f8` is all 1.0 and `0x684218` is 0 | `FUN_005bb870` | no |
| `0x949078[16]`, `0x92c654`, `0x951178..0x951277` | f32, u32 | marker-1 ride line: knots, count, coefficients (below) | `FUN_005bc3e0` | no |
| `0x90e6a4` | f32 | `t_star`: row knot of the first marker-2 or marker-3 point in column-major order (9.0 at Sebastian) | `FUN_005bc3e0` | no |
| `0x952268 + 32*i`, i < 58 | f32 | marker records: column parameter (static, `0x5b9a00..`), row parameter; `+8` / `+0x18` their grid x (`index_to_x(column)`, mirrored when `0x952a20`) | `FUN_005bcda0` | no |
| `0x948a58..0x948cab` | object | the ripple (wavemode.rs `Ripple`): knots `0x948c18`, period `0x948c2c`, coefficients `0x948c48..`, enable `*(0x948a88)` (points at `0x684200`, 1) | load | no |
| `0x92c368` | ptr | installed break-mode object (used only when `rw_stage != 0`) | `FUN_005bd8d0` | no |
| `0x6841fc` | u32 | oscillator enable (1 in the image) | static | no |
| `0x92c6e8 + 0x248*b` slots 10..13 | f32 | `WAVEDATA.DAT` record `b`: offset amp, offset rate, scale amp, scale rate (Sebastian 0.2, 0.5, 0.07, 0.3); `b = 0x90e42c[5*rw_wave]` | parser, file | no |
| `0x948cac` | f32 | across-wave water speed (`SpeedZ` eased; -5.0 standing at Sebastian) | `FUN_005beac0` | **no** |
| `0x68455c` | u32 | Newton iteration cap: 25 in the image, set to 37 the first time any query falls back to bisection, never reset | `FUN_005c0cd0` | no |
| `0x9490c8`, `0x90ccb0`, `0x948d84`, `0x94e6ac` | | lazily built constants: bisection step 0.56 (= 14*0.04), `ceil(log2(0.56) - log2(0.0002)) + 25 = 37` | `FUN_005c0cd0` | no |
| `0x6842cc` | u32 | if nonzero `FUN_005be2b0` returns the mirrored x unchanged (0 in the image) | static | no |
| `0x63d228[1000]` | f32 | sine table, `sin(2*pi*(i+0.5)/1000)` (wavemode.rs) | .rdata | no |
| `0x952a20` | u8 | break-direction flag (mirror) | load | yes (`rw_flip`) |
| `0x938758` | f32 | `rw_phase` | `FUN_005beac0` | yes |
| `0x948cc8` | f32 | `rw_rate` | `FUN_005beac0` | yes |
| `0x949698`, `0x948ec0` | u32, f32 | `rw_wphase`, `rw_wphase_k` | `FUN_005bdfb0` | yes |
| `0x90e3d4`, `0x90e0b8` | u32, f32 | `rw_stage`, `rw_stage_k` | `FUN_005bece0` | yes |
| `0x952a2c` | u32 | `rw_wave` (selects the slot and the WAVEDATA record) | | yes |

Constants: 1e30 sanity bound (`0x62e5b4`), 3.0, 6.0, 0.5, 0.1, 1e-4, 0.0002,
1e-5 (normal threshold), 2.0 and 1.0 (zone-override box), 2*pi, 1000.

### Missing from the snapshot

Everything below is needed to evaluate the query and is not in any recorded
region. Smallest covering ranges:

- `0x948cac..0x948caf`: the across-wave speed. Can be recovered approximately
  as `delta rw_phase_z / dt` (measured -4.995 median, 0.2% off, because
  `rw_phase_z` is a large f32), or exactly from `K * s'(t)` in recorded records
  (5.00000, p1..p99 4.99999..5.00001 over 14442 standing records). It ramps
  during the build phase (`rw_wphase` 0) and is not reproduced there.
- `0x68455c..0x68455f`: the iteration cap (25 or 37; history-dependent).
- `0x6840b4..0x6840c3`, `0x6840f4..0x6840f7`, the wave slot
  (`0x930db0 + i*0x2808`, 0x2808 bytes), `0x949848..0x949887`,
  `0x951b78..0x951bb7`, `0x94ee00..0x950dff`, `0x9496a0..0x94979f`,
  `0x9385c8..0x9386c7`, `0x949078..0x9490b7`, `0x92c654..0x92c657`,
  `0x951178..0x951277`, `0x90e6a4..0x90e6a7`, `0x952268..0x9529a7`: all
  rebuilt from the shipped `.WAVE` / `.BEACH` files (checked: the rebuild
  reproduces the recorded coefficients, below).
- `0x948a58..0x948cab`: the ripple; rebuilt from the grid by wavemode.rs
  `Ripple::build`, which must be done in f32 (an f64 period is 2 ulp off and
  costs ~3e-4 in `line`).
- `0x92c368` and the mode object it points at: only when `rw_stage != 0`.
- `0x92c6e8 + 0x248*b`, slots 10..13: `WAVEDATA.DAT`.
- `0x6e9998 + 532*player`: the per-player flag in the zone-16 veto (below).

Player-side inputs are all in the `player` region: `M+0x98d`, `M+0x990`, the
previous record `M+0x338`, `player+0x34` (mode), the break-state copy
`player+0x474..0x487`.

## Algorithm

### FUN_005c25d0 (the gate)

If `P.x` is not strictly inside `(xlo, xhi)` or `P.z` not strictly inside
`(zlo, zhi)`: set `P.y = 0`, normal `(0, 1, 0)`, water velocity
`(-rw_rate, 0, -c)` with `c = [0x948cac]`, zone 4, return 0. `P.x`, `P.z`
are left alone and the record is not written. Otherwise build the flag word
(above) and return what `FUN_005c0cd0` returns.

### FUN_005be2b0: the breaking line

Re-checked against the disassembly. wavemode.rs `breaking_line_rippled`
already states the same arithmetic, and its stage-1/5 weights are confirmed.

1. `v = x`, or `v = xhi + xlo - x` when `rw_flip` (`0x952a20`) is set.
2. If `rw_stage != 0` and the mode object is enabled, `v = mode.slot1(v)`,
   clamped to `[xlo, xhi]` (not reproduced here).
3. Ripple (when enabled): `u = v + |rw_phase| + (xhi - xlo)`;
   `r = u - trunc(u / period) * period`; `L = v + ripple(r) - r`, where
   `ripple` is the ripple's natural cubic. Then by stage: 0 gives `L`, 1 gives
   `k*v + (1-k)*L`, 5 gives `(1-k)*v + k*L` (`k = rw_stage_k`), and 2..4 give
   `v`. Clamp to `[xlo, xhi]`.
4. Build phase: `s = (v - xlo)/(xhi - xlo)`. Phase 0: `s = min(s + 1 - rw_wphase_k, 1)`.
   Phase 2: `s = s - rw_wphase_k`, and if negative the result is `xlo`.
   Result `line = xlo + s*(xhi - xlo)`.

`line` is in grid (unmirrored) space and is stored at record +8.

### FUN_005be520: the cross-section at `line`

Re-checked. This matches wavemode.rs `Surface::profile`, except for the sign
of the scale oscillator noted below.

- Oscillators, both keyed by the **query x** (not `line`). `S(v)` is the sine
  table at `i = trunc(v)` with C remainder by 1000, negated table for negative
  `i`:
  `scale = 1 + S((rw_phase + x)/(2*pi) * scale_rate * 1000) * scale_amp`;
  `offset = S((rw_phase + x)/(2*pi) * offset_rate * 1000) * offset_amp`.
  The sign is **+**: wavemode.rs writes `1 - ...`. Measured: with `+` the
  rebuilt row values match the record to median 8e-7, and with `-` to 0.18.
  In the build phase (`rw_wphase` 0) only: `k = (x - xlo)/(xhi - xlo)`, or
  `1 - k` when `rw_flip` is 0. If `k > rw_wphase_k`, then
  `scale *= (1 - k)/(1 - rw_wphase_k)`.
  With `0x6841fc` clear, `scale = 1`, `offset = 0`.
- Find `i` with `X[i] < line <= X[i+1]` (binary search over the x knots; no
  clamp, so the end segments extrapolate). With `u = line - X[i]`, each row
  `r` gets `y_r = rowY_r(u) * scale` and `z_r = rowZ_r(u) + offset` from the
  per-row table.
- Fit a natural cubic over the row knots through `y_0..y_{n-1}` and another
  through `z_0..z_{n-1}` (`FUN_004f0b30`, spline.rs). The result is
  `buf = (Y, Z)`: four arrays of 16 each, cubic, quadratic, linear, constant.
  The fit does not write the last segment's slots (index n-1 and up), which
  stay stale.

Segment search over the row knots, used everywhere below: `lo = 0`,
`hi = n-1`, and halve while `hi - lo > 1`, moving `lo` up when
`t > knot[mid]`. With `u = t - knot[lo]`, `Y(t) = ((a3 u + a2) u + a1) u + a0`,
`Y'(t) = (3 a3 u + 2 a2) u + a1`, `Y''(t) = 6 a3 u + 2 a2`.

### FUN_005c0cd0: the solve

The solver looks for the parameter `t` in `[t_lo, t_hi] = [knot[0], knot[n-1]]`
that minimises the distance from `P` to the curve. With `on_water` (flag 1)
the distance is 2-D: `D(t) = (Y(t) - P.y)^2 + (Z(t) - P.z)^2`. Without it,
only z counts, so the solution is `Z(t) = P.z`. (With flag `0x100` the
interval is two marker records' row parameters instead. The main call does
not set it.)

Set-up:
- `tol2 = d1^2` when `on_water` (the main call always has flag `0x10`), else 1e-4. `slack = d2^2`.
- Warm (flag 4): `t = t0 =` previous record +4. Using the previous record's
  coefficients: `zp0 = Zprev'(t0)`, `ym = on_water ? Yprev(t0) : P.y`,
  `zm = Zprev(t0)`. Cold: `t = t_lo`, `zp0 = 0`.
- `t_start = t`; `step = 0.56`; `bisect = false`; `sign = 0`; `reversed = false`;
  `at_lo = (t == t_lo)`; `at_hi = (t == t_hi)`; `it = 0`; `moved = -1e10`;
  `first = true`; `check = false`; `ok = 1`.

Loop:
1. Evaluate at `t`: `dy = on_water ? Y(t) - P.y : 0`, `dz = Z(t) - P.z`,
   `d = dy^2 + dz^2`, `z1 = Z'(t)`.
   On the first pass of a warm call: `moved = (Y(t) - ym)^2 + (Z(t) - zm)^2`
   (the y term only when `on_water`). This is how far the surface moved at
   the old parameter.
2. If `check` is set (a converged `t` is being verified): clear it. Accept
   (stop) if `d < tol2` and either the call is not (warm and on_water) or
   `moved + slack > ((|z1| + |zp0|) * |t - t_start| * 0.5)^2`. Otherwise go to
   **Reject**.
3. Otherwise take a step. If `on_water`: `y1 = Y'(t)`, `y2 = Y''(t)` (else
   both stay 0). Then `g = 2(z1 dz + y1 dy)`, `h = 2(Z''(t) dz + z1^2 + y1^2 + y2 dy)`.
   - Newton: `delta = -g/h`, or `+0.1` when `h == 0`.
   - Bisection mode: `s = +1` if `g > 0` else -1. If `s * sign < 0`,
     `reversed = true`. If reversed (now or before), `step *= 0.5`.
     `sign = s`; `delta = -s * step`.
   - `t += delta`. If `t < t_lo`: `t = t_lo`, and if `at_lo` was already set
     the solve is **stuck**; `at_lo = true`. Same at the top with `t_hi` and
     `at_hi`.
   - If the old `it` equals the cap `[0x68455c]`, or the solve is stuck, go to
     **Fail**. `it += 1`.
   - If `|delta| >= 0.0002` repeat. Otherwise, with flag `0x10` set (always
     in the main call), set `check` and repeat; without it, stop.
- **Reject** (from 2): if (warm and on_water) or (`at_lo` and `at_hi`): if
  already bisecting, `ok = 0`, stop. Otherwise enter bisection: `t = t_start`,
  `bisect = true`, recompute `at_lo/at_hi`, set the global cap to 37, and set
  `moved` to the first-pass value. Otherwise, if not `at_lo`: `t = t_lo`,
  `at_lo = true`, `moved = 0`. Otherwise `t = t_hi`, `at_hi = true`,
  `moved = 0`. Then reset `it = 0` and stuck, and if bisecting reset `sign = 0`,
  `step = 0.56`, `reversed = false`. Repeat.
- **Fail** (from 3): the same as Reject, except that when already bisecting
  it sets `ok = 0` and stops **without re-evaluating** at the new `t`.

So a cold solve tries Newton from `t_lo`, then from `t_hi`, then bisection
from `t_lo`. A warm on-water solve tries Newton from `t0`, then bisection from
`t0`.

Then, with `t` final:
- Record (flag 8), via `FUN_005c1c60`: +0 `x`, +4 `t`, +8 `line`, +0xc
  segment of `line` in the x knots, +0x10 segment of `t` in the row knots,
  +0x14 segment of `x` in the render column table `0x951088` (count
  `0x6840c4`), +0x18 segment of `t` in the render row table `0x950e38` (count
  `0x6840c8`), +0x1c..+0x21b `buf` (512 bytes).
- Point (block +0..+8): `(x, Y(t), Z(t))`. In 2-D, Y and Z come from the
  last evaluation in step 1. In z-only mode, `Y(t)` is evaluated afresh.
- Normal (flag 2), `FUN_005c1b60`: `n = (0, Z'(t), -Y'(t))`, normalised if
  `|n|^2 > 1e-10`, evaluated afresh at the final `t`.
- Water velocity (flag `0x20`): `(-rw_rate, y1 * K, z1 * K)` with
  `K = -[0x948cac] / s'(t)` and `s` the rest spline (`0x9496a0`) evaluated at
  the final `t`. `z1` is from the last step-1 evaluation (the final `t` when
  the loop ended through the check). `y1` is from the last Newton step, so it
  belongs to the `t` before the final small step. In z-only mode both are
  fresh. The viewer's comment that the `1/s'` factor is not part of the flow
  is wrong for this call. It is.
- Zone (flag `0x40`): take the record's +0xc segment `c` and +0x10 segment
  `r`, and round each to the nearer knot (`c+1` if `X[c+1] - line < line - X[c]`;
  a tie stays at `c`; the same for `r` with `t`).
  `zone = slot+0x2000 + r*0x40 + c*4`, the `.WAVE` region value. Then
  the override: let `xm(i)` be marker record `i`'s grid x (`index_to_x` of
  its column: `xm(15) = index_to_x(0) = xlo`, `xm(17) = index_to_x(6)`,
  `xm(40) = index_to_x(4.6)`). If `xm(15) < line < xm(17)` and
  `|Y(t) - Y(t_star)| < 2` and `|Z(t) - Z(t_star)| < 1`:
  `zone = 16` if `xm(40) < line`, else 15.
- Return `ok`.

### What the board update does with it

`M+0x98d = ok`; `M+0x990 = ` the solved point (`query_point`). Then the
**zone-16 veto**: let `flag71` be true when the per-player word
`0x6e9998 + 532*player` is 0, the state is not 0x57, and
`player+0x34` (mode) is 2 or 5. If `flag71` and zone is 16 and
`FUN_004b23a0` returns true, zone goes back to its value before the query
(`zone_prev`) and `M+0x104` (`tube_refused`) is set. On the next update
`FUN_004f4300` runs on `*(M+0x9c0)+0x1008` and the flag is cleared.
`FUN_004b23a0` reads the break-state copy that `FUN_005c23e0` writes each
update into `M+0x108..0x11b` (`break_active`, `break_mode`,
`break_time_left`, `break_stage`, `break_stage_k`). It returns true when:
- the break is not active, or
- the mode is 0 or 1, or
- the mode is 2 or 3 and the stage is 1 with `k > 0.3`, the stage is 2 or 3, or the stage is 5 with `k < 0.5`, or
- the mode is 4 or 5 and the stage is 1 with `k > 0.5`, the stage is 2, 3 or 4, or the stage is 5 with `k < 0.2`.

Otherwise it returns false.

### FUN_005c22b0: surface_point

Arguments: the main record (just written), the line record `M+0x554`, the
block (the solved point) and the out pointer `M+0xa88`.
`t_ride = ride(line)`, where `line` is main record +8 and `ride` is the
marker-1 natural cubic. That cubic's knots are the x knots of the columns
holding a marker-1 point, and its values are the row knots of those points,
taken in column-major order. If the first such column is not 0, a point
`(xlo, first value)` is put in front. If the last knot is not `xhi`, a point
`(xhi, last value)` is added at the end. The value is a **row parameter**,
not a world z: crates/ksp-viewer/src/wave.rs `ride_row` treats it as z, and
that is wrong for this build (`0x68421c` = 0). `FUN_005c1c60` writes the
line record with `(x, t_ride, line, ...)` and the main record's
coefficients. Then `surface_point = (x, Y(t_ride), Z(t_ride))` with the main
record's coefficients.

## Outputs

| output | written by | condition |
| --- | --- | --- |
| `query_point` `M+0x990` | board update, from block +0..+8 | every main call (in the grid) |
| `zone` `M+0xa48` | `FUN_005c0cd0` (flag `0x40`); 4 by the gate; 2 by the board update's off-grid branch (`0x4b2c59`); restored by the veto | always |
| `surface_normal` `M+0x9f4` | `FUN_005c1b60` (flag 2); `(0,1,0)` off-grid | always |
| `water_velocity` `M+0x9e8` | `FUN_005c0cd0` (flag `0x20`); gate off-grid. **Not written** in the board update's off-grid branch | |
| main record `query_*` `M+0x338` | `FUN_005c1c60` (flag 8) | in the grid only |
| `query_cell_a/b` | record +0xc / +0x10 | as the record |
| `query_ok_flags` byte 1 `M+0x98d` | board update | always; cleared off-grid and by the arena clamp (`0x4b42d7`, `0x4b4323`: rider clamped to the grid box inset by 5) |
| `surface_point` `M+0xa88`, line record `line_query_*` `M+0x554` | `FUN_005c22b0` | main path only (not off-grid, not airborne) |

The record field names (`query_t`, `query_line`, `query_y_c3_00`, ...,
`query2_*`, `line_query_*`) are in `field_map.json`.

## Edges

- **Past either end of the grid.** The board update tests the *body*
  position against the open box `(xlo, xhi) x (zlo, zhi)`. Outside it, there
  is no query: y 0, normal up, zone **2**, warm flag cleared, `query_point`,
  record, `water_velocity` and `surface_point` unchanged. If the body is
  inside but `P` (0.2 ahead) is outside, the gate gives zone **4** and the
  same y/normal, sets water velocity `(-rw_rate, 0, -c)`, and returns 0
  (*inference*: neither case occurs in `fm_ride`, where zones 2 and 4 never
  appear). Inside the box, `line` can still lie near or past the end knots,
  and the per-row cubics extrapolate. Afterwards the rider is clamped 5
  inside the box (the arena clamp), which clears the warm flag. Measured: all
  61 `fm_ride` records with `M+0x98d` = 0 have the body exactly on
  `xhi - 5` (61/61).
- **Behind the crest / off the profile ends.** `t` is clamped into
  `[knot 0, knot n-1]`. Hitting the same end twice in one attempt ends that
  attempt (stuck), which sends the cold search to the other end and then to
  bisection. A point beyond the last row converges to `t = t_hi`, the last
  row, and the 2-D distance check `d < d1^2` (≥ 1) can then fail, giving
  `ok = 0` and a cold start next update. In z-only mode (airborne, state 7)
  only the z root counts: an overhang with several z roots resolves to
  whichever the search reaches first. No "behind" zone is computed: the zone
  is the authored region value at the rounded cell.
- **In the flat.** There is no special case. Rows 0..1 are the flat in
  front, and zone 4 runs along the offshore edge of the authored plane. The
  zone comes from the table like everywhere else.
- **Iteration cap** is global and history-dependent (25 until the first
  bisection anywhere, 37 afterwards).
- **Fail exit** leaves the output point from the previous evaluation and the
  record `t` from the new step. These are inconsistent by one step (*inference*: not
  observed).
- **Airborne** (steer_mode 8): `FUN_004b58f0` queries with `P = body.position`,
  cold, z-only, no check flag (`0x10` clear). Measured: our z-only solve from
  `t_lo` reproduces `query_t` to median 7e-8 on 269/270 airborne records.
  `query_point` is not updated.

## Worked examples

Inputs come from records N-1 (previous record, warm byte, `query_point`) and
N (body position and orientation, wave region) of `fm_ride.snap`, plus the
shipped files: `SEBASTIAN.BEACH` row A (scale 0.95), `sebastian.WAVE`,
`WAVEDATA.DAT` SEBASTIAN, and `0x948cac = -5.0`. The computation is
`FUN_005be2b0` → `FUN_005be520` → solve → outputs → `FUN_005c22b0`, as
written above. The scratch script (f64 except the ripple, which is f32 from
`Ripple::build`) is not committed. "err" is |recorded - computed|.

| | frame 66936 (zone 6) | frame 68279 (zone 7) | frame 62553 (zone 16) |
| --- | --- | --- | --- |
| state, mode `0x34`, wave, phase, stage | 0x1c, 2, 0, 1, 0 | 0x54, 3, 0, 1, 0 | 0x54, 3, 0, 1, 0 |
| body position | (-2.772542, -0.257442, 3.109266) | (65.523712, 0.304124, 6.929013) | (40.780655, -0.515224, 1.596423) |
| orientation row 2 | (0.997648, -0.011285, -0.067602) | (-0.988050, 0.077707, -0.133109) | (-0.744106, -0.017316, 0.667837) |
| `P` | (-2.573012, -0.259699, 3.095746) | (65.326102, 0.319665, 6.902391) | (40.631834, -0.518687, 1.729991) |
| warm, `t0`, `d1` | 1, 2.551393, 1.072467 | 1, 10.031753, 1.081206 | 1, 2.284510, 1.110545 |
| `rw_phase`, `rw_rate` | -2724.742676, -5.5 | -2847.697998, -5.5 | -2357.874756, -5.5 |
| scale, offset | 0.931281, -0.040557 | 1.057016, -0.102349 | 1.054076, -0.117048 |
| `line` recorded / computed | 41.982002 / 41.982002 (4.0e-7) | -25.657978 / -25.657977 (9.9e-7) | -1.305569 / -1.305569 (2.7e-7) |
| coefficients, max err over segments 0..13 | 1.1e-6 | 1.2e-6 | 2.1e-6 |
| step-1 evaluations | 4 | 4 | 3 |
| `t` | 2.567585 (6.0e-8) | 9.994425 (5.1e-8) | 2.290140 (1.4e-7) |
| `query_point` | (-2.573011, -0.259641, 3.095744) (4.3e-7) | (65.326103, 0.319665, 6.902391) (1.1e-6) | (40.631836, -0.518807, 1.729988) (2.2e-6) |
| `surface_normal` | (0, 0.999481, -0.032207) (6.4e-8) | (0, 0.960897, -0.276907) (2.7e-8) | (0, 0.999690, 0.024878) (2.4e-8) |
| `water_velocity` | (5.5, 0.141591, 4.393950) (1.2e-7) | (5.5, 10.178564, 35.320770) (4.2e-6) | (5.5, -0.094654, 3.801057) (7.0e-7) |
| cells (`cell_a`, `cell_b`) → rounded | 12, 2 → (row 3, col 12) | 1, 9 → (row 10, col 2) | 4, 2 → (row 2, col 5) |
| zone: table → final | 6 → 6 | 7 → 7 | 9 → **16**: `xlo < line < index_to_x(6) = 2.0078`, dy -0.325, dz -0.566, `line > index_to_x(4.6) = -1.6456`; no veto (mode 3) |
| `ok` | 1 | 1 | 1 |
| `t_ride`, `surface_point` | 7.967204 (2.0e-7); (-2.573011, 1.339862, 7.940062) (4.3e-7) | 10.272757 (6.3e-7); (65.326103, 0.419767, 7.388958) (1.1e-6) | 11.061972 (1.5e-7); (40.631836, 2.145617, 6.864371) (2.2e-6) |

All three agree to 1e-4. The largest error is 4.2e-6, in a 35-unit velocity.

### Agreement over the whole recording (measured)

- Coefficients rebuilt from the grid at the *recorded* `line`: median 8e-7,
  p99 4.4e-4 (sine-bucket boundaries computed in f64 rather than the game's
  x87), on the `rw_wave` 0 stage-0 sample. Wave 1 and 2 records need the
  `.BEACH` rows B/C (scales 1.0, 1.05).
- `line` from `query_x` (stage 0, 16942 records): 85% within 1e-4, median
  2.4e-5, max 3.7e-4.
- Solve, given the recorded coefficients and the previous record: `t` within
  1e-4 on 87% of all ride records, and on 99.6% of the 4331 where `P.x`
  reconstructs to 2e-6 (median 5e-8). The rest is the reconstruction of `P.y`,
  `P.z` from a position written after the query.
- `query_point.yz == spline(query_t)` to 8e-7; normal to 1e-7 (all records);
  `water_velocity.x == -rw_rate` on 17730/17730; `K * s'(t)` = 5.00000.
- Zone: the table plus the override plus the veto reproduce 17726/17730 on-water
  records. The 4 misses are at the edges of the override box.
- `surface_point` / `line_query_t` reproduced to 1e-6 on 17720/17730. The
  other 10 are wipe-out frames off the main path.
- End to end from `query_x` on stage-0 standing records (13389): every output
  within 1e-4 on 59%. Zone, cells and `x` are 100%. `t` 85%, `query_point`
  85%, `water_velocity` 72%. The losses come from `line` (83%) and the `P`
  reconstruction.

## Not established

- The mode object's slot 1 (stage != 0) is cited from wavemode.rs and not
  re-checked here, so no worked example has a break in progress.
- `0x948cac` during the build phase (the ease in `FUN_005beac0`).
- The per-player word `0x6e9998 + 532*player` in the veto (assumed 0: the
  veto then explains every refusal in `fm_ride`).
- What `FUN_004f4300` does with a refused tube.
- The render tables `0x951088` / `0x950e38` behind `render_col/row`.
