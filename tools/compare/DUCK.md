# The duck dive: states `0x47`, `0x48` and the break-segment table

This account covers the duck dive (`0x47`), its deeper variant (`0x48`),
and the ratio that sets how hard the rider is pulled down while ducking.
LIMITS.md section 2.3 described the board update's duck block and the ratio
function `FUN_004d9ad0`, but left the table behind the ratio as "built at
run time, not recorded". This account finds where the table is built. It
shows that every input can be rebuilt from a record or from a running
`Session`, and gives the formula the port needs.

Read out of `kspsOLD.exe` (PE timestamp `0x3f40da1b`) from the Ghidra export
in `captures/re/` (disassembly checked by hand). The account was then checked
against the free-surf recordings in `captures/compare/snap/` (no demo
frames). Labels: **verified** means a named script reproduces it on named
recordings; **asm-only** means it was read in the binary but the recordings
never exercise it.

| script | what it checks | section |
|---|---|---|
| `checks/duck/probe/` (Rust, detached workspace) | rebuilds the three break-segment lists for every record with `wave2` | 3, 4 |
| `checks/duck/check_ratio.py` | the `0x47` momentum with the ratio from the rebuilt table, under five timing hypotheses | 5, 6 |
| `checks/duck/check_exits.py` | `0x47` run lengths, entries, exits, the tube-entry test | 2, 7 |

## 0. The answer (what the port needs)

For state `0x47` (and `0x48`, `0x4e` grounded) the board update replaces the
force integration with (LIMITS.md 2.3, unchanged):

```
vz = 3 dz (1 - r)        behind marker 0x11 (every recorded pair)
vz = 6 dz                ahead of it (never recorded)
r  = clamp(R(x), 0, 0.8)                     (0x4b3dd0..0x4b3e66; [0x668338] = 0.8)
```

`R` is `FUN_004d9ad0(0, 0, 1e6)`:

```
x    = the board node's world x (P+0xe18 -> +0x4c -> +0x30), as it is before
       this frame's board update (the same x the marker-0x11 side test reads)
S    = 2.1 * |X(8.0) - X(10.0)|             ([0x66a020] = 2.1)
       X(c) = the static grid x of marker column c: markers 0xc (col 8, row 3.5)
       and 0x16 (col 10, row 9), the initialiser's stores at 0x5b9b6f and
       0x5b9c9b: setup.marker_point(8.0, 3.5, flip)[0] and
       setup.marker_point(10.0, 9.0, flip)[0]
       (mirroring under flip does not change |difference|)
list = 2 if n[2] != 0 else 1                ([0x90ce5c] is n[2])
r    = 1
for i in 0 .. n[list]:
    (a, b) = ends[list][i]
    if a <= x <= b: return a value <= 0      (r = 0 after the clamp)
    r = min(r, |a - x| / S, |x - b| / S)     (1/S is stored as f32 first)
return r
```

The lists, their counts `n[c]` and their ends `ends[c][i] = (a, b)` are
section 3. Which record feeds which input is section 4. In one line:

- **with `wave2` in record N** (the `World`'s `prev_wave`): the ends come
  from record N.
  - `cols_N` = `prev_wave.extra[8..208]`, then `xhi`.
  - `lines_N` = `breaking_line(setup, Globals::from_wave(setup, prev_wave), cols_N[c])`,
    with `c = 0` and `c = 50` the wave's ends.
  - The segments are scanned on `lines_N`; `a = cols_N[start]`,
    `b = cols_N[end]`.
- **the counts `n[c]` and the list choice** come from record N+1's wave
  (`world.wave`).
  - In every recorded `0x47` pair they equal record N's, so taking them from
    N is measured to give the same result (section 6).
- **without `wave2`**: rebuild the columns with `timeline::render_cols` from
  record N's wave words (`wphase, wk, stage, sk, mode, flip`) and record N's
  body x. That is exactly the table tick N+1 writes (`cols_{N+1}`).
  - Scan record N's lines at those columns and take the ends there.
  - This is one tick late against the binary. Measured speed p95 error
    7.1e-4 (relative), against 1.8e-1 for the 0.8 hold (section 6).
    Caveat: the check stands record N+1's recorded columns in for
    `render_cols`; that the two are equal is from WAVE_TIMELINE.md and was
    not measured again here (section 6).
  - The WAVEDATA words the momentum reads are static: `setup.wavedata`
    slots `0x74` (`+0x1d0`) and `0x77` (`+0x1dc`). They equal the recorded
    `wave2 +0x68dc` words in every record of the six files (probe, section 6).
- **in play (`Session`)**: keep the table across frames, as the binary
  does.
  - After the wave tick: recompute the counts from the current columns and
    lines.
  - Rider step: read the counts and the ends that are already stored.
  - After the step (the "draw"): rewrite the ends of the indices
    `< n[c]` from the current columns.
  - Ends past the current count keep their old values.

Ownership: the tube-entry z test fix (section 2.2, Errata in the lane
report) belongs to lane A (the tube port), not E2. E2 puts the
break-segment table where the tube port can reuse it.

With this the 0.8 FITTED hold (`limits.rs` `duck_ratio`, `HELD_RATIO`) and
the ORACLE-FED solve go away: the ratio is a prediction from record N and the
step's own wave.

## 1. Frame order for the table

The game frame runs (WAVE_TIMELINE.md 1, SNAPSHOT.md "What a record means"):
the wave tick `FUN_005bb5d0`, then the world update (the rider), then the
draw. A record is taken between the simulation and the draw.

| when | function | writes |
|---|---|---|
| wave load (`FUN_005bb870`, also from the wave start `FUN_005bdd10`) | `FUN_005bcb20` | each list's type, mask, x span `lo..hi`, row span, row segments |
| wave load | `FUN_005bcac0` | zeroes the two header points of lists 0 and 1 |
| wave tick, step 9 (after step 3 the render columns, step 7 the lines); also called from `FUN_005bb650` and `FUN_005baea0` | `FUN_005bcfe0` | each list's segment column pairs and count |
| draw (`FUN_004db7c0 -> FUN_005b6b30 -> FUN_005bb6f0 -> FUN_005c0030`) | `FUN_005c07b0` | each segment's end points `a`, `b` (and two header points) |
| rider (board update `FUN_004b2480`, `0x4b3dd0`) | `FUN_004d9ad0` | reads count (this tick), ends (last draw) |

So the step from record N to N+1 reads the counts that tick N+1 computed, and
the ends that the draw after record N wrote from record N's columns and
segments (**verified**, section 6: keeping record N's segment indices but
reading the ends at record N+1's columns, hypothesis P, fails 366 of 1220
pairs).

The old guess that `FUN_004f7300`, `FUN_004f89d0`, `FUN_004f9880` and
`FUN_005b4460` write the table is wrong. They only read it: no store to
`0x90cc..0x90ce` in any of them. They read lists 0 and 2, *inference*: the
lip and tube effects. Other readers of `FUN_004d9ad0`: the mode-2 prologue
(`0x4cfb70`, before the duck test), the tube `FUN_004da5f0`,
`FUN_004d8b20`, the shadow pass `FUN_005c3c00`. The tube lane needs the same
table.

## 2. The states

### 2.1 Entry into `0x47` (ported in `ride.rs` / `face.rs`; recap)

The state `0x4a` arm (`0x4d02b0..0x4d02ef`) and the `0x45` arm
(`0x4d4371..0x4d43b0`) both set state `0x47` when all of these hold:
- the facing test on the level's break flag (`[0x6e9910 + 0x214 * level]`);
- the duck test `FUN_004cd270`:
  - zone (`P+0xdb4`) is not `0xa` and not 4;
  - in zone 9, `FUN_004da5c0` must also hold: marker `0x28`'s z ≤ the
    board node's z;
- `stick_y > 0.85` (`[0x633624]`).

Measured (`check_exits.py`, 12 files): 138 runs. The record before a run is
`0x4a` 75 times. The other records before a run (`0x32`, `0x1c`, `0x25`,
`0xe`, `0xb`, `0x3d`) are from runs that pass through `0x4a` within the
same frame, or from the coverage files' restarts.

### 2.2 The `0x47` arm (`0x4d0d7c..0x4d0f86`)

EBX = h, EBP = zone as the prologue read it (record N's `P+0xdb4`).

1. **Tube entry** (`0x4d0d83..0x4d0e52`), when all of these hold:
   - zone == 9;
   - **node z > marker `0x28`'s z**:
     - `0x4d0d95` `FLD node+0x38`, `FCOMP [esp+0x40]`, `JNZ` to step 2 when
       node z ≤ marker z;
     - `[esp+0x40]` is marker `0x28`'s `+8` z, stored at `0x4cfba9`;
   - the facing test: `f = FUN_0059a1c0(...)` on `[P+0xd24]+0x4c`, with
     `L` the level's break flag:
     - tube if `(f >= 0 and L == 0)` or `(f <= 0 and L != 0)`;
     - the engine reads `f` as the node z-axis `x`.

   Then `FUN_004da400` enters mode 7 (`0x4c`/`0x4e`, the tube lane's) and
   the frame ends. **Verified**:
   - both recorded entries from `0x47` in files with `wave2` have
     node z > marker z, zone 9 and facing;
   - no zone-9 record stays in `0x47` (`check_exits.py`);
   - see Errata: LIMITS.md and `limits.rs` have the comparison the other
     way round.
2. Lean set `0x10`: `M+0xa68 = 0x10`, `M+0xdc = M+0xb4`, `M+0xe0 = M+0xb8`.
3. On entry (`P+0x30 != P+0x2c` and the state is `0x47`), all three:
   - clip `0xfb` on the main channel (`FUN_004ccc70(0xfb, 0.3, 1, 0, 0)`,
     `0x4d0e98`);
   - clip `0x55` on the second channel (`FUN_004ccdf0(0x55, 0.3, 1, 0)`,
     `0x4d0eaa`);
   - if `P+0x15a0 == -1`, a looping sound `0x2e` whose handle goes to
     `P+0x15a0`.

   In `0x48` this block is skipped: it tests for state `0x47` (`0x4d0e81`).
4. `P+0x30 := state`.
5. If `stick_y ≤ 0.85` (`FUN_004c8c80(0xcc)`): state `:= 0x4a`,
   `P+0x1844 := 1`, and the frame ends (`0x4d0ef5`).
6. Else, if `stick_x != 0` (`FUN_004c8c80(0xcb)`):
   - `FUN_004cd8a0` (the steer cache);
   - lean set 0: `M+0xa68 = 0`, `M+0xdc/e0 = M+0x34/38`;
   - the turn `FUN_004aefb0(k, [P+0x15cc], h, 4.5)` with `k = 4` when
     `[P+0x15c8] > [0x62e400]` (double 0.0), else `k = 5`
     (`0x4d0f48..0x4d0f86`, the `k = 5` call at `0x4d4078`).
7. `P+0x1844 := 1` on every path (the frame-done flag).

**No clip-end exit and no timer.** Nothing in `0x4d0d10..0x4d0f86` reads the
animation controller. A duck lasts while the stick is held down and nothing
else ends it. Measured: runs of 9 to 111 records, median 31
(`check_exits.py`). The exits between consecutive records are:
- `0x4a`, 15 times, every one with `stick_y ≤ 0.85`;
- the tube (`0x4c` 8, `0x4e` 9), every one with `stick_y > 0.85`;
- `0x53` (bogged, from the board update, LIMITS.md 2.1), 17 times, 16 of
  them from the two `bog30` files.

### 2.3 `0x48`: the duck under a double tap (asm-only)

The mode-2 prologue (`0x4cfb0a..0x4cfb3d`) checks, after `FUN_004cf440`:
- if `P+0x15d8 == 0`, `P+0x1827 != 0`, request `P+0x181c == 0x15` and state
  `0x47`, then:
  - `FUN_004c8ec0(0x15)`: if `0x15 != P+0x1814`, the score call
    `FUN_004f3fc0(0x15)` on `P+0x1008`, then `P+0x1824 := 1` and
    `P+0x1818 := 0x15`;
  - `P+0x1827 := 0`, state `:= 0x48`.

Request `0x15` is the down, down double tap (LIVE_NOTES.md).

The `0x48` arm (`0x4d0d10..0x4d0d7a`):
- on entry (`P+0x30 != 0x48`):
  - clip `0xfd` on the main channel (`FUN_004ccc70(0xfd, 0.3, 1, 0, 0)`);
  - clip `0x57` on the second channel (`FUN_004ccdf0(0x57, 0.3, 1, 0)`);
  - the sound `0x2e` as in `0x47`;
- every frame: `FUN_004f4570(3, h, 0)` on the score object `P+0x1008` (the
  score lane's);
- then the whole `0x47` arm from step 1: the tube test, the lean set, no
  entry clips, `P+0x30 := 0x48`, the stick exit to `0x4a`, the turn.

In the board update `0x48` clamps `vx` to ±30 instead of ±10 (LIMITS.md 2.3).
Nothing returns `0x48` to `0x47`. It ends like `0x47`: stick released, tube,
bog or crash. No recording has a `0x48` record (`check_exits.py`: 0).

## 3. The table at `0x90cce0`: three lists of `0x80` bytes

List `c` (0, 1, 2) starts at `B = 0x90cce0 + 0x80 c`. The byte layout is
from the stores in `FUN_005bcb20`, `FUN_005bcfe0` and `FUN_005c07b0`:

| offset | type | field | writer |
|---|---|---|---|
| `+0x00` | u32 | type: 0 = test the region plane, 1 = test the marker plane | `FUN_005bcb20` |
| `+0x04` | u32 | bit mask over the plane value | `FUN_005bcb20` |
| `+0x0c` | f32 | `lo`, x span start | `FUN_005bcb20` |
| `+0x10` | f32 | `hi`, x span end | `FUN_005bcb20` |
| `+0x14`, `+0x18` | f32 | row span (row-knot units) | `FUN_005bcb20` |
| `+0x1c`, `+0x20` | u32 | start column of segments 0, 1 | `FUN_005bcfe0` |
| `+0x24`, `+0x28` | u32 | end column of segments 0, 1 | `FUN_005bcfe0` |
| `+0x2c`, `+0x30` | u32 | row-knot segment of the two row spans | `FUN_005bcb20` |
| `+0x34` | 3 f32 | first header point | `FUN_005c07b0` (`FUN_005bcac0` zeroes it) |
| `+0x40` | 3 f32 | second header point | `FUN_005c07b0` |
| `+0x4c` | 2 x 6 f32 | segment `i`: `a` at `+0x4c + 0x18 i`, `b` at `+0x58 + 0x18 i` | `FUN_005c07b0` |
| `+0x7c` | u32 | segment count `n[c]` | `FUN_005bcfe0` |

The three lists (`FUN_005bcb20`, `0x5bcb23..0x5bcb53`):

| list | type | mask | grid points it spans | who reads it |
|---|---|---|---|---|
| 0 | 0 (region) | `8` | region 3 | effects (`FUN_004f7300` and others), `FUN_005b4460` |
| 1 | 1 (marker) | `4` | marker value 2 | `FUN_004d9ad0` when list 2 is empty |
| 2 | 0 (region) | `0x200` | region 9 (the tube zone) | `FUN_004d9ad0`, effects |

The test is `mask & (1 << (value & 31))` (`SHL EAX, CL`, `0x5bcbd5`, `0x5bcbe6`).

**Spans** (`FUN_005bcb20`, once per wave load). The function walks the
slot's plane at `+0x2000` (type 0) or `+0x2400` (type 1), outer over the
x index, inner over rows (`4 x + 0x40 r`). It keeps the smallest and largest
x index and row index of the grid points whose bit is set. `X` is the x knot
table `0x949848` (`setup.x_knots`) and `nx` is the slot's `+0x2804`:

```
lo = X[0]                            if xmin == 0,  else (X[xmin-1] + X[xmin]) * 0.5
hi = X[nx-1]                         if xmax == nx-1, else (X[xmax] + X[xmax+1]) * 0.5
```

The row span has the same form over the row knots `0x951b78`. Its "last"
test compares against `+0x2804` (the x count), not `+0x2800`; the duck does
not read the row span. A list with no matching grid point keeps
`xmin = 0x7fffffff` and reads outside the table (*asm-only*; every shipped
wave the probe met has all three).

**Segments** (`FUN_005bcfe0`, wave tick step 9, `0x5bcfe0..0x5bd13c`).
`L[col] = 0x948dd0[col]` is the breaking line at render column `col`:
`FUN_005bffb0`, `surface::breaking_line(setup, g, cols[col])`, with
`L[0] = xlo` and `L[50] = xhi` (swapped under flip). `N = [0x6840c4] = 50`
and `m = (xhi - xlo) * [0x68453c] * 0.5`, where `[0x68453c] = 0.02`,
`[0x62e3b4] = 0.5`. Nothing writes `0x68453c`; its only reference is this
read. Per list:

```
inside = (lo < L <= hi);  enter = (lo + m < L <= hi - m);  leave = (L <= lo - m or L > hi + m)
k = 0; inseg = false; inflag = false; outflag = false; start = end = -1 (kept between segments)
for col in 0 .. N-1:
    if not inseg:
        if inside(L[col]): if not inflag: start = col; inflag = true
        else: inflag = false
        if enter(L[col]): inseg = true; inflag = false; start_k[k] = start
    else:
        if not inside(L[col]): if not outflag: end = col; outflag = true
        else: outflag = false
        if leave(L[col]): end_k[k] = end; k += 1; inseg = outflag = false
if inseg: end_k[k] = N; k += 1
n[c] = k
```

So a segment is a run of render columns whose breaking line falls inside
the list's x span. It starts at the first column inside and ends at the
first column outside, with a 1 % hysteresis on the way in and out. Only two
segments fit. A third would write its start over `end_k[0]` (`+0x24`) and
its end over `+0x2c` (*asm-only*). The probe met none in about 45 000 records.

**Ends** (`FUN_005c07b0`, in the draw, called by `FUN_005c0030` for every
render column `col = 0..50` with its x = `cols[col]` = `0x951088[col]`,
`cols[50] = xhi`). For each list and each segment `i < n[c]`:
- when `col == start_k[i]`, it writes `a = (cols[col], ...)`;
- when `col == end_k[i]`, it writes `b = (cols[col], ...)`.

The y and z are averages of section values that the duck does not read.
So `a.x = cols[start]` and `b.x = cols[end]`. An end of `N = 50` gives
`b.x = xhi`. A start of -1 never matches, so `a` keeps its old value (*asm-only*).

## 4. Inputs, by record

| input | binary | from (step N -> N+1) | engine source |
|---|---|---|---|
| `x` | node `P+0xe18` world x | N | the node the board update starts from (`node_t[0]`) |
| `S` | markers `0xc`, `0x16` | static | `setup.marker_point` (or `wave2` markers) |
| list, `n[c]` | `FUN_005bcfe0` | N+1 (this tick) | lines of `world.wave` at its columns |
| `a.x`, `b.x` | `FUN_005c07b0` | N (last draw) | `prev_wave` columns and lines |
| spans `lo`, `hi` | `FUN_005bcb20` | static per wave slot | `setup.zones`, the marker plane, `setup.x_knots` |
| `dz` words | WAVEDATA `+0x1d0`, `+0x1dc` | static | `setup.wavedata` slots `0x74`, `0x77` |

## 5. Verification

`check_ratio.py` (with the probe), over the six recordings that have `wave2`
and grounded `0x47 -> 0x47` pairs. It predicts momentum(N+1) with
`limits_model` (LIMITS.md 2.3) and the ratio from the rebuilt table. The
momentum counts as right within 1e-4 per component, the threshold of
`check_duck.py`.

| file | pairs | A | N0 | L | P | N1 | 0.8 |
|---|---|---|---|---|---|---|---|
| query_sebastian_1 | 308 | 308 | 308 | 167 | 168 | 114 | 104 |
| query_trestles_1 | 195 | 195 | 195 | 103 | 103 | 101 | 103 |
| query_wavehouse_1 | 160 | 160 | 160 | 68 | 68 | 67 | 66 |
| query_wavehouse_2 | 109 | 109 | 109 | 67 | 67 | 67 | 67 |
| plan5_bog30_sebastian_1 | 84 | 84 | 84 | 84 | 84 | 84 | 84 |
| plan5_bog30_sebastian_2 | 364 | 364 | 364 | 364 | 364 | 364 | 364 |
| **all** | **1220** | **1220** | **1220** | 853 | 854 | 797 | 788 |

Speed p95 (relative, all 1220 pairs):

| A | N0 | L | P | N1 | 0.8 |
|---|---|---|---|---|---|
| 1.4e-7 | 1.4e-7 | 7.1e-4 | 6.2e-4 | 2.3e-3 | 1.8e-1 |

The columns are hypotheses about which record each table input comes from:
- `A`: this account, ends from N, counts from N+1;
- `N0`: every table input from N;
- `L`: what a port can rebuild without `wave2`, columns one tick late
  (section 0);
- `P`: A's segment indices read at N+1's columns;
- `N1`: every table input from N+1;
- `0.8`: the old hold.

What the recordings cover:
- every pair is on the "behind" side;
- every pair uses list 2;
- 432 pairs have `0 < r < 0.8` and 788 have `r = 0.8`; none has `r = 0`
  (inside a segment);
- the list count never changed between N and N+1 in a scored pair, so A and
  N0 cannot be told apart by these files. A is the binary's order
  (section 1).

The probe also checks, on every record with `wave2` of these files plus
`plan5_duck_sebastian_1`:
- the recorded slot's region plane equals the shipped grid's
  (`setup.zones`), 0 mismatches;
- the two WAVEDATA words equal `setup.wavedata`, 0 mismatches;
- no list ever has more than two segments.

## 6. Headline figures: inputs and scripts

- **1220 of 1220 `0x47` pairs within 1e-4** (A).
  - From N: the rider state, the node, and the segment ends (record N's
    `wave2` columns, `wave` globals, slot planes).
  - From N+1: stick, `h`, the list count and selector (record N+1's wave),
    and the oracle-fed query outputs that `limits_model` reads for the
    board update (solved point, normal, zone). These are not part of the
    ratio.
  - Static: markers, WAVEDATA, grid box.
  - Reproduce with `py tools/compare/checks/duck/check_ratio.py`.
- **Speed p95 7.1e-4 without `wave2`** (L). Same, except the columns are
  record N+1's recorded ones and the segments are scanned on record N's
  globals. That record N+1's columns are `render_cols` of record N's words
  and body x is from WAVE_TIMELINE.md 1 and 5.2; this lane did not measure
  it again. Reproduce with
  `check_ratio.py`.
- **Tube entry needs node z > marker `0x28` z**: 2 of 2 recorded entries
  with markers; 0 zone-9 records stay in `0x47`. Inputs are record N's
  zone, node and marker against record N+1's state. Reproduce with
  `py tools/compare/checks/duck/check_exits.py`.
- **Exits**: `0x4a` only with `stick_y ≤ 0.85` (15 of 15); runs of 9..111
  records. Inputs are record N's state against record N+1's state and
  stick. Reproduce with `check_exits.py`.

## 7. Not settled

- **The counts' timing** (A against N0): asm-only, because the recordings
  never change a count inside a scored pair. A live read of
  `0x90cce0..0x90cee0` each frame across a segment appearing or vanishing
  would settle it.
- **List 1** (the marker-2 span, used when list 2 is empty), **`r = 0`
  inside a segment**, **stale ends**, **the "ahead" side** (`6 dz`): never
  in a recorded `0x47` pair; asm-only.
- **The hysteresis `m`** agrees with the recordings, but the check does not
  test it alone.
- **`0x48`**: asm-only (no record). A down, down tap during a free-surf
  duck would record it.
- **The facing function `FUN_0059a1c0`**: not read here. The engine
  stands in for it with the node z-axis `x`, which LIMITS.md and the
  recordings support.
