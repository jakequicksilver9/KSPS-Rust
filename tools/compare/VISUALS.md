# VISUALS: spray, wake, particles, sky and distance, CubeEnv, shadow and rider lighting

This account comes from kspsOLD.exe (static analysis with capstone, REA and the Ghidra
export in captures/re/) and the beach stash files, read in place. No recordings were
used. Every claim is tagged:

- **[C]** confirmed: read directly from code or data at the address given.
- **[I]** inference: a reading of the code that has not been checked against a
  recording or the live game.

Function names are Ghidra's `FUN_xxxxxxxx`. Data addresses are VAs.

Scripts, all under `tools/compare/checks/visuals/`, all read-only:

| script | what it prints |
| --- | --- |
| `particles.py [--out F]` | Hard-coded particle emitter types 4..13. It sweeps the stores in `FUN_005b0640` into the type table at `0x94e6c0`. |
| `skytable.py [--out F] [BEACH..]` | Per beach: the TER ambient, the SCN lights, and every far or sky mesh placed by SCN/TER (bounds, material, blend, uv scroll), plus the CUBEENV, SKY and FOG DDS headers. |
| `lighting.py [--out F] [BEACH..]` | Per beach: rider ambient A, sun S, lit at N·L = 1 and the shadow:lit ratio per channel, from the section 7 formula. |
| `beachcols.py COL..` | BEACHDATA.DAT columns for all beaches. |
| `stashcat.py BEACH NAME..` | One stash asset: text, a DDS header, or a mesh summary. |
| `disx.py VA [n]` | Capstone disassembly, annotated with the f32/i32 value of each absolute address it uses. |
| `xscan.py PAT.. [--out F]` | Linear sweep of `.text`: every instruction whose operands match a regex (writers of an address or displacement). |
| `spray.py [SNAP..]` | Spray and shadow-projector constants checked against this account, then the spray strength series computed from recordings (2.2). |
| `../re_depth/zstates.py [--all] [--range LO HI]` | Every device `SetRenderState` site with its state and value; depth, stencil and z-bias states by default (section 8). |
| `../re_depth/rider_materials.py [--root DIR] [--flat] PAT..` | Per mesh section: material flag bit 0 (sorted list) and blend mode, as a histogram (section 8.2). |

Per-beach values are game data. They are not copied here: run the scripts.

---

## 1. Particle system (all spray except the board sheet and the wake)

### 1.1 Records and the type table

- **[C]** There is a pool of 100 emitter records of 200 bytes each at `0x949888`,
  allocated as a ring with its index at `0x9529c4`.
- **[C]** `FUN_005b2f80(type, rec, scale, alpha)` fills a record from the type row
  `0x94e6c0 + 0x80*type`.
- **[C]** Types 0..2 are loaded from WAVEDATA by `FUN_005b20f0`. Type 0 is slots
  22..51, type 1 is slots 52..81 and type 2 is slots 82..111. Type 3 is a copy of
  type 2. So the WAVEDATA "sub-blocks" are particle emitter rows.
- **[C]** Types 4..13 are hard-coded in `FUN_005b0640`; `particles.py` prints them.

Type row → record field map (**[C]**, from `FUN_005b2f80`):

| row offset | meaning | record |
| --- | --- | --- |
| +0x04 | minimum size | |
| +0x14, +0x18, +0x1c | size at birth, random size added, size at death. All three are multiplied by `scale`. | |
| +0x20 | aspect | |
| +0x24, +0x28, +0x2c | ARGB colour at birth, per-channel random range, colour at death. Alpha is multiplied by the `alpha` argument. | |
| +0x30, +0x34 | lifetime base and random spread | +0x18, +0x1c |
| +0x38 | particle count (float, ftol) | +0x08 |
| +0x3c..+0x44 | initial velocity as (azimuth deg, polar deg, speed) | +0x70 |
| +0x48.., +0x54.., +0x60.. | three random velocity vectors, each multiplied by its own random scalar | +0x80, +0x90, +0xa0 |
| +0x6c..+0x74 | acceleration (azimuth, polar, magnitude) | +0xb0 |
| +0x78 | blend mode | +0x04 |
| +0x7c | flags | +0x00 |

Conversion from (azimuth, polar, speed) to a vector, **[C]** `FUN_005b05b0`:

    x = cos(a+180)·sin(b)·s
    y = cos(b)·s
    z = sin(a+180)·sin(b)·s

Other record fields **[C]**:

- +0x20 emission period, +0x24 age, +0x3c random seed.
- +0x40 position, +0x50 and +0x60 emitter segment vectors.
- +0xc0 texture.
- +0xc4 bit 1: wind drift. `FUN_005c1d80` adds the wind to the position.

### 1.2 Update and draw (stateless)

- **[C]** `FUN_005b3290` advances each record by `age += dt` (dt at `0x71c078`).
  A record is freed when `age >= life + spread + period`.
- **[C]** `FUN_004a7630` queues the record as a depth-sorted deferred draw. The
  draw callback is `0x4a6900`.

The callback recomputes every particle from the seed alone. For particle `k`
(**[C]**, `0x4a6900`..`0x4a6f95`):

- A linear congruential generator (LCG) is seeded from +0x3c. Every `r` below is
  its next value, in the range 0..1.
- `t = k·|period/count| + age`
- `life_k = base + r·spread`
- `age_k = fmod(t, life_k)`
- `u = age_k / life_k`
- Colour, per channel: `lerp(c0 + r·jitter, c1 + r·jitter, u)`. The particle is
  skipped when alpha < 0x10.
- Velocity: `v = V70 + r1·V80 + r2·V90 + r3·VA0 + age_k·VB0`
- Position: `pos = P40 + r4·D50 + r5·D60 + v·age_k`
- Half-size: `(r·size_rand + (size1 − size0)·u + size0)·0.5`
- Each particle is a camera-facing quad, rotated by a random angle taken from a
  32-entry sine table. It is textured and modulated by the vertex colour, with
  lighting off.

### 1.3 Blend modes

**[C]** `FUN_005f8860`, jump table `0x5f8af8`:

| mode | effect |
| --- | --- |
| 0 | opaque, depth write on |
| 1 | alpha test, reference 0x80 |
| 2 | SRCALPHA / INVSRCALPHA, no depth write |
| 3 | SRCALPHA / ONE (additive) |
| 4, 7 | reverse subtract |

**[C]** Material field +0x38 holds this blend-mode number: `FUN_005fefb0` copies the
material into the draw section and the section's draw `FUN_005fa9a0` passes `+0x38` to
`FUN_005f8860` (LOOK_COLUMNS.md 5). Every sky and cloud mesh gives a value that fits
(see section 2). Modes 2 and 3 also set ALPHATESTENABLE 0 and ZWRITEENABLE 0.

### 1.4 Which emitter fires when

| type | texture | caller | trigger | tag |
| --- | --- | --- | --- | --- |
| 0..3 | fx_crash1/2 | `FUN_005b4f70` | Lip spray along the lip table `0x90ceb0`. The underwater tint is BEACHDATA col 83 plus 0x28. | [C] |
| 4 | fx_bspray_p | `FUN_005af3d0` | One burst per board-spray point: 15 particles, size 0.1→0.2, life 0.5 s, white fading to alpha 0. Velocity is −0.3·the history velocity (`DAT_948f70` = 0.3). Only when the point's y ≥ −2. | [C] |
| 7 | | `FUN_004d6ae0`, `FUN_004d7f70` via `FUN_005b4220` | Wipe-out | [C] |
| 8 | fx_bspray_p (drift) | `FUN_004d7500` | Foot or board splash | [C] |
| 9 | | `FUN_004da5f0`, `FUN_005b4460` | Tube mist: 50 particles, size 0→6, life 1 s | [C] |
| 10 | | hand and drag code | Hands in the water: every 0.05 s (`0x683eec`) at bones BIP01 L/R HAND. Also every 0.05 s (`0x683ee0`) while 0x9a8 == 2. | [C] |
| 11 | | `FUN_005ae090` | Alternate spray path | [C] |
| 13 | | `FUN_004af8d0`, `FUN_004b2480` via `FUN_005aeae0` | Launch and landing | [C] |
| 5, 6, 12 | | not traced | | |

There are also snap-spray and launch records at `0x951280`
(`FUN_005b42b0`, `FUN_005b4370`).

## 2. Board spray sheet (the "rooster tail")

The chain is `FUN_005ad4e0` → `FUN_005afc40` → `FUN_005aedf0`, and the sheet is
drawn by `FUN_005af3d0`.

### 2.1 History

- **[C]** There are two 25-entry rings of rail history at `trail+0xcd7c`, one per
  rail. Their head indices are at `trail+0xc80` and `trail+0xc84`.
- **[C]** Each entry is 0x40 bytes: position, base, pointer, velocity, age (+0x34)
  and a valid flag.

### 2.2 Spray strength

`FUN_005afc40(side, _, dt, k)` is called once per rail by `FUN_005ad4e0`. Below,
`P` is the player, `M = P+0x36c`, the body is `*(P+0x374)` (mass 1) and `trail` is
the spray block `*(this+0xcd7c)` of the effects object `*(P+0x28)`.

- **[C]** `dt` is `G_DT` (`DAT_0071c078`), passed by `FUN_005b4d70` through
  `FUN_005ad260`. It is not the rider's step `h`.
- **[C]** `k = DAT_00948f68 = 200000`, stored at `0x5b2034`.
- **[C] The two vectors.**
  - `A` = body momentum (`body+0x6c`) minus the water velocity (`P+0xd54`), built at
    `0x5afcd5..0x5afd04`. With mass 1 this is the board's velocity relative to the
    water under it.
  - `H` = `trail+0xcb0`. `FUN_005ad4e0` stores the same difference there as its last
    act (`0x5ae03d` onward, decompiled tail of `FUN_005ad4e0`). So `H` is `A` from the
    previous ground update. The store is skipped while airborne (`FUN_005ad260` runs
    `FUN_005ae090` instead and returns), so after a jump `H` is the velocity from the
    last frame before take-off.
- **[C] The stack slots** (offsets after the two pushes):
  - `[esp+0x0c]`: `A`, normalised, then `y := 0` (`0x5afe25`) and normalised again.
  - `[esp+0x18]`: `H`, normalised (3-D). Kept.
  - `[esp+0x24]`: first `A` raw, then overwritten with `(Hn.x, 0, Hn.z)` (`0x5afe09..0x5afe1d`)
    and normalised.
  - **`[esp+0x30]`: the caller's `side` vector**, copied from the first argument
    (`0x5afc9b..0x5afcbd`). The gate at `0x5afeda..0x5afefe` is `side · Hn > 0`
    with `Hn` the 3-D unit of `H`. (The old text read `[esp+0x30]` as a second vector;
    it is `side`, and the other factor is `Hn`.)
- **[C] The turn term.** `dot = hz(A) · hz(H)` (x and z only, both unit).
  `w = 1 − dot` when `dot > 0`, else 0 (`0x5afe9f..0x5afed4`). So `w = 1 − cos Δψ`,
  where `Δψ` is the change in the horizontal heading of the water-relative velocity
  over one update. A reversal of more than 90° gives 0.
- **[C] The formula** (`0x5aff11..0x5aff3e`):

      raw = (1/dt) · w · (0.025 + decel · (1/dt) · 0) · k  =  5000 · w / dt

  0.025 is `0x683f10`; `0x683f14` = 0 switches the deceleration term off
  (`decel = max(|H| − |A|, 0)`, `0x5afd97..0x5afe05`).
- **[C] Order inside `FUN_005afc40`:**
  1. `M+0xa08` (wiped, `P+0xd74`) set: return **0, unclamped** (`0x5afc83..0x5afc98`).
  2. `raw := 0` unless `side · Hn > 0`.
  3. Trick multipliers, before the clamp. Each needs **both** the maneuver
     (`P+0xdd4`) and a non-zero input channel (`FUN_004c8c80` → `FUN_00597340`):

     | maneuver | input channel | multiplier | constant |
     | --- | --- | --- | --- |
     | 15 | `0xd1` | ×5 | `0x683fa8` |
     | 4 or 5 | `0xce` | ×5 | `0x683fac` |
     | 7 | `0xd0` | ×25 | `0x683fb0` |

  4. Clamp to `[DAT_948f60, DAT_948f64]` = **[2, 20]** (stores at `0x5b2020`, `0x5b202a`).
- **[C] Idle strength is 2.** A straight run (`w = 0`), the far rail (gate false) and
  every multiplier-free case below the threshold return 2. Only the wiped return is 0.
- **What `w` means in turn rate** (arithmetic from the formula). With `Δψ = ω·h` and
  `h = dt`: `raw ≈ 2500·ω²·dt` (ω in rad/s). At 60 updates/s:
  - `raw = 2` at ω = 0.219 rad/s = **12.5°/s**;
  - the sheet becomes visible (2.4: `raw > √6 ≈ 2.45`) at **13.9°/s**;
  - `raw = 20` at ω = 0.693 rad/s = **39.7°/s** (`1 − cos Δψ = 20·dt/5000`).

  Above 39.7°/s nothing grows: the cap **is** the design, not a gap in the account.
  The scale depends on the update rate (`raw ∝ ω²·dt`): at 30 updates/s the cap is
  reached at 28°/s.
- **Measured on recordings** (`spray.py`, fm_ride.snap, takeoff_sebastian_1.snap,
  coverage_trestles_1.snap; inputs from records N−1 and N only). `ω` of the
  water-relative velocity is large even when the board holds its heading. The water
  velocity `P+0xd54` changes along the face, and the board climbs and drops. Median
  51–72°/s on ground riding records. With the stick centred and the board turning
  < 5°/s, the computed strength has mean 10–13 and the sheet is visible on 75–92% of
  those records. With the stick held: mean 12–15, at the cap on 33–50%.
  Correlation of this rate with the board's own heading rate (body row 2) is
  0.23–0.58. So in the original the sheet shows on most ground frames. **The code does
  not give "no spray on a straight ride"**; mode 4 (prone) does give no spray (below).

### 2.3 Sheet geometry

**[C]** `FUN_005af3d0`, texture fx_bspray_g, blend mode 2.

Each history entry `i` of `n` (+0x10 base, +0x24 velocity, +0x34 age) is drawn
as three bands, `b` = 0..2, along an arc that starts at the rail.

- **[C]** `t_b = b·age/3`. The constant is 0.33333334.
- **[C]** `m = max(i/n, age/0.65)`. 0.65 is `0x683f3c`.
- **[C]** `p_b = base + (1 − m)·vel·t_b + (0, −30·(1 − m)·t_b², 0)`
  (`0x683f28` = −30; `0x683f2c` = 1 multiplies `t²`).
  - **All three** velocity components are scaled by `(1 − m)`.
  - The drop is `−30·(1 − m)·t²`, which is `½·g·t²` with `g = 60·(1 − m)`.
  - The same fade `m` therefore shortens and flattens the arc as the entry ages
    and as it moves back along the ring.
- **[C]** A quad joins band `b` to band `b+1`, so the sheet reaches `t = age` at
  its outer edge.
- **[C]** Lifetime is 0.65 s.
- **[C]** Entries with `|vel|² ≤ 12` (`0x683f38`) are drawn flat at the base point.
- Vertex colour is 0xDEDEDE.
- Alpha is `255·(1 − 0.25·min(age/0.65, 1))`.
- Texture coordinates: u = band/3, v = arc length·0.1.

### 2.4 From strength to the sheet: gates, emission, what the strength scales

**[C]** `FUN_005ad4e0`, after the hand splashes:

1. **Gate** (`0x5ada1e..0x5ada3d`). If mode (`P+0x34`) is 4 (prone) or 1, or state
   (`P+0x2c`) is 2: both rails' stored strengths (`trail+0xc88`, `+0xc8c`) and both
   boosts (`+0xca8`, `+0xcac`) := 0, and nothing is emitted. After a wipe-out every
   crash code leads to state 4, mode 4 (LIMITS.md 3.1). So paddling back and climbing
   back on gives no spray. Airborne (`P+0x454`) skips `FUN_005ad4e0` entirely
   (`FUN_005ad260`): the stored values are held and nothing is emitted.
2. **Side vectors** (`0x5ada6d..0x5adcc7`). `R` is the body orientation
   (`body+0x2c`, rows), `n` the surface normal `P+0xd60`.
   - `sL = normalise(n × (−row0)) × n`: unit, in the surface plane.
   - `sR = (n × row0) × n`: the same direction, not normalised (length
     `√(1 − (row0·n)²)`).
   - The two are swapped when a value from `FUN_005aebc0` is negative (`bVar6`;
     not traced which).
3. **Per rail**: `s_i = FUN_005b4db0(FUN_005afc40(side_i, …), stored_i, 2)`. Each update
   the value moves toward the new one by at most 2 (`DAT_948f5c`). From idle it takes
   9 updates to reach 20, and a wipe-out (0) takes 10 to fall from 20.
4. **One rail** (`0x5add4c..0x5add8a`): if both `s_i > 2`, the smaller is set to 0
   (on a tie, the first). This is stored back as `stored_i`.
5. **Boost** (`0x5addb4..0x5ade38`): `e_i = s_i + boost_i`. Then
   `boost_i −= 10·dt` (`0x683efc`), floored at 0. A boost is set to 10 (`0x683f00`):
   - on one rail by `FUN_005aeaa0` on the first frame of the face-trick arms that
     set `0x1828` (FACETRICK.md 4: rail `+0xca8` for dir 5, `+0xcac` for dir 4);
   - on both by `FUN_005aea70` at a landing when `P+0x45c` is set (`0x4b2f01`;
     LANDING.md step 4).

   So the 10/s decay belongs to **the boost, not to the strength**. The emitted
   value can reach 20 + 10.
6. **Emission** (`0x5ade42..0x5adf72`). If `e_i ≠ 0`, `FUN_005aedf0` pushes a history
   entry, with velocity `e_i · (side_i + (0, 1, 0))` (`0x683f18` = 1). It pushes only
   when the wake's current record differs from the head entry's (`param_1[7]`
   against entry `+0x1c`). A new wake record starts every 1/30 s (section 3), so
   **one entry per rail per 1/30 s**. The entry's base point is
   `edge + 0.7·(point − edge)` (`FUN_005aeec0`, `DAT_948f54` = 0.7).
7. `trail+0xcb0 := A` (next update's `H`). This runs even in the step-1 gate case.

**What the strength changes, and what it does not** (**[C]**, 2.3 and `FUN_005af3d0`):

- **Sheet shape.** The velocity is `e·(side + up)`. The arc of band `t` is
  `(1−m)·e·(side+up)·t − 30·(1−m)·t²`, so its peak height
  `(1−m)·(e·(1+side.y))²/120` and its reach both grow as `e²`. At `e = 20` and
  `side.y = 0` the peak is 3.3·(1−m); at `e = 3` it is 0.075·(1−m).
- **Visibility.** Entries with `|vel|² ≤ 12` are drawn flat (zero area). With
  `side.y ≈ 0`, `|side + up|² ≈ 2`, so the sheet shows only when `e > √6 ≈ 2.45`. Idle
  (2) is invisible.
- **Particles.** One type-4 emitter per adjacent pair of valid entries, every draw
  (`FUN_005b2f80(type, rec, 1.0, 1.0)`: scale and alpha 1). Count (15), size
  (0.1→0.2) and life (0.5 s) are the type row's and **do not depend on strength**.
  Only the random velocity term `−0.3·vel` (`DAT_948f70`) scales with it.
- **No other mapping exists.** Strength reaches the picture only through the entry
  velocity.

Port, in viewer terms (inference where marked):

    v      = board velocity − water velocity at the board      (per update)
    c      = dot(unit(v.x,0,v.z), unit(vp.x,0,vp.z));  w = c > 0 ? 1 − c : 0
    raw_i  = wiped ? 0 : clamp((side_i·unit(vp) > 0 ? 5000·w/dt : 0) · trick_i, 2, 20)
    s_i    = s_i + clamp(raw_i − s_i, −2, 2);  if s_L > 2 and s_R > 2: zero the smaller
    e_i    = s_i + boost_i;  boost_i = max(boost_i − 10·dt, 0)
    every 1/30 s, if e_i ≠ 0: push entry(vel = e_i·(side_i + (0,1,0)))
    vp     = v   (not while airborne);  prone (mode 4), mode 1, state 2: s, boost := 0, no push

## 3. Wake

**[C]** `FUN_005ae1f0` draws the wake with texture fx_trail. The trail object is made
by `FUN_005ac880(30.0, 1.0)`.

- **[C]** 30 records of 0x6d8 bytes. A new record starts every 1/30 s and lives 1.0 s.
- **[C]** Edge positions come from a lerp in `FUN_005c2250`. The fraction is
  `min(0.03/param, 0.2)`, rate-limited by 0.03.
- **[C]** Vertices are lifted 0.1 along the surface normal.
- **[C]** Alpha is `255·min(1 − age/life, 1 − i/n)`.
- **[C]** The texture v coordinate is `(index % 20)/20` and steps down by 1/20 per
  record.
- **[C]** The material field +0x38 is 3, or 2 at level 0x16. **[C]** This is the
  blend mode (1.3): additive, or SRCALPHA / INVSRCALPHA on row 22 (LOOK_COLUMNS.md 5).
- **[C]** `FUN_005ad260`: records over region codes 7, 2, 8 and 13 age 1.75 times as
  fast.

## 4. Sky and distance

### 4.1 Meshes per beach

The meshes are placed by the beach SCN/TER files. `skytable.py` lists them per beach.

- **[C]** `SKYCLOUDS.XBMESH` is the sky dome.
  - Horizontal extent about 8500; y from about −530 to 4770.
  - Texture SKY.DDS: 256², 32-bit, no mips.
  - Material 0x9812, blend 0.
  - It is drawn opaque, behind everything.
- **[C]** `ANIMCLOUDS.XBMESH` is a second dome.
  - Extent about 7760; y from about −100 to 4280.
  - Texture CLOUDS.DDS.
  - Vertex alpha 0, 0x7f or 0xff, so the clouds fade out towards the horizon.
  - Blend 2 or 3, depending on the beach.
  - Material flag 0x200000: uv scroll by time. The rate is at material +0xd8/+0xdc
    and is on the order of 0.02–0.07 u per second.
- **[C]** Region mesh `<BEACH>R` is a flat plane at y = −625.
  - Extent about 8760; uv tiled ±5.5.
  - Sky texture; material 0x49010, which has fog bit 0x40000 set.
  - **[I]** It is the far "sea" floor seen past the end of the water grid.
- **[C]** `BEACH.XBMESH` holds alpha-blended (blend 2) backdrop panels: land and
  headlands.
  - They stand at radius 600–5450 from the origin, up to 715–1212 high.
  - Material 0x9413.
- **[C]** Night and special beaches (BELLSNIG, TEANIGHT, COSMOS) add extra meshes:
  - `STARFIELD` (stars, squiggles);
  - a moon and a moon glow (additive);
  - starry panels.
- **[C]** Antarctica adds `NORTHERNLIGHTS` (additive, scrolling).
- **[C]** Several beaches have `WIND` and `SHOREBREAK` strips (blend 3 or 2,
  scrolling).

Material flag bits seen in these meshes. **[C]** for the bit values; meanings **[I]**
from use:

| bit | meaning |
| --- | --- |
| 0x10<<slot | texture slot used |
| 0x400 | two-sided |
| 0x800 | back-face cull |
| 0x40000 | fog |
| 0x100000 | lit |
| 0x200000 | uv scroll |

### 4.2 Water skirt and far plane

- **[C]** `FUN_005b78b0` extends the wave grid's box by 50 units (`0x684088`/`8c`).
- **[C]** With render flag bit 11 set, `FUN_005b8d20` extends the grid to the view
  frustum, clamped to ±(40000 − 1) (`0x684098`/`9c`).
- **[C]** `FUN_004a2a30` builds the projection with near 0.2 and far 65536
  (arguments 0x3e4ccccd and 0x47800000). **[I]** This is the game camera.

### 4.3 Fog

**[C]** The renderer state block is at `0x69c5ec`:

| offset | meaning | default |
| --- | --- | --- |
| +0x140 | clear colour | |
| +0x148, +0x14c | fog near / far | 1 / 1000 (`FUN_005f6e00`) |
| +0x150, +0x154 | fog min / max | 0 / 1 |
| +0x158 | fog colour | white |
| +0x17c | time | |

- **[C]** The vertex shader's fog constants are FogMin (+0x150), FogNearZ (+0x148)
  and `FogCoeff = 1/((far − near)·(max − min))`.
- **[C]** These constants are used only for mesh sections with material flag 0x40000.
- **[C]** `FUN_0041be90` turns fog off for some mesh categories (string "Mesh %s has
  fog set. Turning it off").
- **[C]** Script functions `get_fog_distance` and the `wait_animate_fog_*` family
  exist. `get_fog_distance` reads `DAT_008cc8b8+0x18`.
- **NOT FOUND:** the per-beach fog values. No static writer of `DAT_008cc8b8+0x18` or
  of renderer +0x148.. was found besides the defaults. **[I]** They are set by
  script. See the LIVE_REQUEST in the lane report.
- **[C]** FOG.DDS (32², DXT5) exists in the beach stashes. Its reader was not traced.
- **[I]** Practical reading: the water and the sky dome are not fogged. Distance haze
  comes from the painted SKY.DDS, the fogged region plane, and alpha in the backdrop
  panels.

### 4.4 Sun position

- **[C]** BEACHDATA columns 36..38 hold the lens-flare sun position (a world point
  thousands of units away): the flare node's translation (`0x50f216..0x50f223`) and the
  point its line-of-sight test aims at (`0x53d298`; LOOK_COLUMNS.md 3). They are zero on
  beaches without a flare.
- **[I]** On beaches that have a flare, the column 36..38 direction roughly opposes
  the SCN FDIRECT01 light direction (its third matrix column). Compare with
  `beachcols.py 36-38` and `skytable.py`.

## 5. CubeEnv (water reflection)

- **[C]** Each beach has a `CUBEENV.DDS`: a 128² DXT1 cube map with no mips.
  - TEANIGHT's is DXT3 with 8 mips.
  - `FUN_005c4b10` has a special case that loads the TEA_NIGHT cube from
    `Data\Interface\`.
- **[C]** Pixel shader "B" (the water with bump):

      tex t0                  ; wtcnormal bump map
      texm3x3pad t1, t0
      texm3x3pad t2, t0
      texm3x3vspec t3, t0     ; CUBEENV sample
      r0 = (1 - v1.a)·t3 + v0
      r0.a = 1 - v0.a

- **[C]** The vertex shader builds the tangent-to-world basis from v5 and v6:
  - v5 is the tangent, multiplied by BumpScale and by a distance falloff
    `clamp(rsq(dist²)·c.z + c.y, c.x, c.z)`;
  - v6 is the normal;
  - the world-space eye vector goes into oT1..3.w.

  So the cube map is sampled with the world-space reflection of the eye vector about
  the bump-perturbed normal. The sample is **added** to the lit water colour v0.
- **[C]** The reflection weight is `1 − BumpFalloff(cos)`, because `oD1.w = r6.y`
  (shader text at `0x667549`). `.y` is the Bump component of the falloff vector
  packed by `FUN_004a8410`, whose components are `.x` Alpha, `.y` Bump and `.z` RGB.
- **[C]** Each falloff component is `f = clamp((cos + off − 0.5)·scale + 0.5, min, max)`
  (`FUN_004a8410`, `FUN_004a98b0`).
  - The setters are `FUN_004a8300` (A), `FUN_004a8330` (B), `FUN_004a8360` (RGB) and
    `FUN_004a83c0` (spec). Their arguments are (scale, offset, min, max).
  - The values are stored at: scale `0x666490/98/a0`, offset `0x6e22a0/a8/b0`, min
    `0x6e22a4/ac/b4`, max `0x666494/9c/a4`.
- **[C]** `FUN_005f7df0(15.0)` is called when both CubeEnv and wtcnormal load.
  - WTCNORMAL.IFL lists frames wteznormal0000..0109.
  - **[I]** The bump animation runs at 15 frames per second, which is 110 frames,
    7.33 s per loop.

Bevy approximation **[I]**:

1. Perturb the water normal with the animated wtcnormal frame, scaled by BumpScale
   and faded with distance.
2. Reflect the view vector about that normal.
3. Sample the beach CUBEENV.
4. Add `(1 − bump_falloff(N·V))·sample` to the water colour.

No Fresnel term, no tone mapping. Neither the 128² face size nor the DXT1 artefacts
need to be reproduced.

## 6. Shadow under the board

**[C]** The shadow is a projected texture (`FUN_005c3c00`, `FUN_005c3780`). It is
gated by the "Shadows" / "Player Shadows" options; the toggle `0x6846b8` = 1.

- **[C]** The board and the rider are rendered from a light camera into a 256×256
  render target (`0x952b68`; size `0x68469c`/`0x6846a0`). `FUN_005c3c00` clears
  it in two steps:
  1. The whole target (viewport 0,0..255,255) is cleared to **(0,0,0,0)**:
     `FUN_005fb160(0,0,0,0)`, `FUN_005fb200(3)`.
  2. The inner viewport (1,1..254,254) is cleared to `0x68471c..28` =
     (0.5, 0.5, 0.5, 1). **But** when `0x684628` ≠ 0 it is cleared to (0,0,0,0)
     instead, and the file's initial value of `0x684628` is **1**.

  So with the shipped defaults the whole target clears to transparent black. The
  1-pixel border stays (0,0,0,0) in either case, so projected texels outside the
  map add nothing.
  - **[I]** A runtime writer of `0x684628` (options or debug menu) was not
    searched for.
- **[C]** The board ("BOARD", via `FUN_0056f750`) is drawn into the target through
  its draw method, vtable slot +0x40, with these arguments:
  - flags 3, or `0x103` when `0x684620` ≠ 0 (initial value 1);
  - intensity `0x6846ac`;
  - a last argument `0x6846c8` = 1.0.
- **[C]** When `0x6846b5` ≠ 0 (initial 1), the current surfer is drawn again
  with view `0x92bf48`.
- **NOT TRACED:** the silhouette colour. It is decided by the per-object draw
  method at vtable +0x40, which was not resolved statically.
  - **[I]** With a transparent clear, the shadow is carried in the alpha written
    by the silhouette pass, scaled by intensity.
- **[C]** Intensity `0x6846ac` = `0x684730` = 1.0. The height fade
  (`FUN_004d9ad0`) is bypassed because `0x68472c` = 1. The pass is skipped
  below an intensity of 1/128.
- **[C]** With `0x6846bc` = 1 (initial), the light camera (`FUN_005c3780`) is set
  up from the gate `FUN_005c35a0`, not from `FUN_005c3c00`.
  - The gate skips the pass when the current player's object
    (`*(0x6ee5d0 + 0x140 + 4·player)`, the player `P`) has mode `P+0x34` == 3
    (**wiped out**) or state `P+0x2c` ∈ {4 (prone), 7 (duck dive), 10}. It also skips
    it in some two-player cases (`0x71bff4 + 0xe4/0xe0`). So there is no projected
    shadow for the whole wipe-out, nor while prone (including after a respawn) or
    duck diving.
- **[C] The light camera is orthographic, 3 × 3 world units.** `FUN_005c6810` →
  `FUN_005facc0(w = 0x6846c0 = 3.0, h = *0x92c050, near 0x952b88, far 0x6846c4 = 100000)`
  calls `FUN_005c906c(m, −w/2, w/2, −h/2, h/2, near, far)`. Its matrix
  (`0x5c906c..0x5c910d`) has `m00 = 2/(r−l)`, `m11 = 2/(t−b)`, `m22 = 1/(f−n)`, `m33 = 1`,
  and no `w` from `z`: an orthographic off-centre box, not a perspective. `0x92c050`
  holds the pointer `0x6846c0` (static initializer `0x5c3550`), so `h` = 3.0 too. The
  old reading "fov 3.0 rad (very wide)" was wrong.
- **[C] The eye is 1000 units straight below the board.** `0x930d88/8c/90` =
  (0, −1000, 0), stored by the static initializer `0x5c3730`. It is listed in the CRT
  initializer table at `0x6590a0` (jump stub `0x5c3720`), and a full operand sweep of
  `.text` (`xscan.py`) finds no other writer. The up vector `0x92bc74` = (0, 0, −1)
  (initializer `0x5c3760`). In `FUN_005c3780` the eye is the "BOARD" node's world
  position (child of `*(P+0xe1c)`, `FUN_0056f750`) plus the offset. Two views are built
  with `FUN_005435b0(view, eye, target, up)`:
  - `0x92bf48`, target = (board + rider node `*(P+8)`)/2, used to draw the rider into
    the map (`FUN_005c3c00`, `0x6846b5`);
  - `0x92c5d8`, target = the board, used to draw the board. It is copied to `0x90e6a8`,
    with its translation row set to the eye (`0x5c3b55..0x5c3b89`).
- **[C] The projector.** `FUN_005c3670` (after the gate) registers `0x90e6a8` with
  `FUN_005fe100(0x80000000, &0x90e6a8, &(s, s, s, 1), 2, 0, target)`, where
  `s = DAT_948a40` = 3.0 (copied from `0x6846c0` by the initializer `0x5c3570`).
  `FUN_005fe100` builds `translate(−eye) · Rᵀ · scale(1/s) · translate(0.5, 0.5, 0)`.
  So a wave point `p` reads the map at `0.5 + (p − eye)·X/3`, `0.5 + (p − eye)·Y/3`,
  with `X`, `Y` the light camera's horizontal axes. The shader `vsf_projector_dir`
  agrees: `oT0.xy = (dp4 v0, c_a ; dp4 v0, c_b) · c.xx`, with no divide by `w`.
- **What that means** (from the two items above):
  - The shadow falls **straight down** (along −y). The sun plays no part in where it
    lands.
  - It has the silhouette's **true size**, with no change with height (orthographic).
    It is cut to a 3 × 3 square centred under the board.
  - It lands on **every** wave surface in that vertical column, as far as the
    projection is concerned (there is no depth test in a projector). A sloped face
    stretches it by `1/cos(slope)`: ×2 on a 60° face.
  - In the air the rider is high above the face, and the column below meets the face
    far down the slope. Seen from the chase camera, the shadow is then long and far
    below the rider. This matches the real game's air frames.
  - The rider's silhouette is drawn about the eye→(board+rider)/2 axis, but projected
    with the board's view. *Inference*: the rider's shadow is shifted by half the
    horizontal board-to-rider offset (under 0.5 units while standing).
- **[C]** The `vsf_projector_dir` term is `oD0.a = max(dot(L, −N), k1)·k2`. `L`, `k1`
  and `k2` are run-time shader constants (format strings filled at `0x600930..0x6009a6`
  from `0xa6c99c`, `0xa58558`). **NOT TRACED:** their values, and how the wave's pixel
  stage combines the map (`FUN_005c3270` → `FUN_00425dd0` in `FUN_005b5cd0`, render
  flag `0x40000`). *Inference*: `L` comes from the projector, which points along
  ±y, so the term varies with the wave normal's vertical component, not with the sun.
- **[C]** Each surfer also ships `SHADOW.XBMESH` (untextured, material 0x149800),
  loaded by `FUN_00520bf0` and `FUN_0041c070("shadow")`. **[I]** It is the fallback
  blob shadow used when projected shadows are off.

Viewer, against the above:

- Projecting along the sun onto the water plane is **wrong**. Project straight down
  (along −y) onto the wave mesh itself, not onto a flat plane. Use a 3 × 3 unit square
  centred on the board's x, z, at the silhouette's true size. On a sloped face this
  stretches the shadow, and in the air it carries it far down the face.
- No height fade is **right**.
- The darkening "up to 0.25·cos": the amount is not traced (above). The cosine should
  be against the vertical projector axis, not the sun (*inference*).
- Hide the shadow in mode 3 (wiped) and in states 4, 7, 10.

## 7. Rider and object lighting, day and night

- **[C]** The TER region "ambient" colour is parsed by `FUN_0055cc20` and stored at
  `region+0x90`.
  - In game mode (`DAT_006be139`), BEACHDATA col 84/256 is added to it. Col 84 is 10
    on every beach, so this adds 0.039.
  - Outside game mode, 10/256 from `0x67bd5c` is added instead.
- **[C]** Object ambient comes from `FUN_005455b0`; the default is 0.125.
  `FUN_005454c0` returns `region+0x90`. When the camera is underwater, it returns
  BEACHDATA col 83 RGB plus col 85 instead:
  - `FUN_005b5bf0` reads the flag at `0x948d70[cam]`;
  - `FUN_005b6230` sets that flag when the camera is less than 0.2 above the surface.
- **[C]** SCN directional lights (type 2, FDIRECT01) have their colour multiplied by
  BEACHDATA col 86 in `FUN_0051cda0`. Col 86 is 0.75 on every beach.
- **[C]** Lights are added per object by `FUN_005645a0`, with attenuation from
  `FUN_00544080`.
### 7.1 How ambient and sun combine on the rider

The renderer picks one of two paths at start-up.

- **[C]** `FUN_005f6e00` sets `DAT_00b7cf30` = 1 at `0x5f7203` when the device
  reports a vertex-shader and a pixel-shader version above 1.0.
  - With that flag set, meshes are drawn through generated vertex shaders and
    pixel shaders. This is the path on any shader-1.1 card, and under Wine.
  - Without it, the fixed-function fallback is used: stage 0 MODULATE in
    `FUN_005f9d70`, `D3DRS_AMBIENT = 0xff808080` and D3D lights in
    `FUN_005f8cd0`. **This fallback is not the reference.**

**Shader path.** The vertex shader is assembled by `FUN_006011e0` from the fragments
at `0x69d3d4..0x69de90`. Its constant `c[k] = (0, 0.5, 1, 2)` is uploaded by
`FUN_00600ce0` at `0x600e17`; `%s` operands name its components.

    vs.1.1
    mov r9, c[k].z                       ; 1.0                FUN_00600370
    ...transform / skin...
    mul r11, v1, c[tint]                 ; vsf_light_begin     FUN_006007c0 (tinted)
    dp3 r0, c[Ldir_i], -n̂                ; vsf_light_add_dir   FUN_00600870, once per light
    mul r0, r0, rsq(|n|²)                ; (n̂ / |n| again: 1 for unit normals)
    max r0, r0, c[k].x                   ; clamp N·L at 0
    mad r11, c[Lcol_i], r0, r11
    mov r9, r11                          ; FUN_006008e0
    mul oD0.xyz, r9.xyz, c[k].y          ; × 0.5               FUN_006003d0 (0x69d3e8)
    mov oD0.w, r9.w

The textured pixel shader is PS[1] at `0x69c7ac`:

    tex t0
    mul_x2 r0.rgb, t0, v0
    mul r0.a, t0.a, v0.a

- **[C]** `FUN_005fa2e0` selects that pixel shader through `DAT_00a567a0[section+0x3c]`.
  `FUN_00600fa0` creates the pixel shaders from the pointer table at `0x69cc80`.
- **[C]** Lights enter the shader key through `FUN_005f9220`:
  - directional lights (type 2) are always added;
  - point lights (types 0 and 1) are added within their range.
  - The key holds the counts in bits 10..17.

  Their direction and colour are uploaded as floats with no clamp
  (`FUN_005f8cd0`, `0x13c` = SetVertexShaderConstant).
- **[C]** The tint is set in `FUN_00420ef0` at `0x42116b`..`0x421246`. For a lit
  mesh with a light manager:

      tint = (entity colour 0x1cc / 255) ⊙ ambient

  - The ambient is the light manager's `+0x14..+0x20`.
  - `FUN_00545a40` copies that ambient from `0x6ef2cc` (written by `FUN_005455b0`
    with `ecx = 0x6ef2bc` at `0x545aa2`), clamping each channel to [0,1].
  - The tint is skipped only when it packs to 0xffffffff.
- **[C]** The tint enables shader-key bit 0x100 (`FUN_005f8400`). Its value is
  uploaded to `c[DAT_00a6c168]` (`FUN_005f9470`).
- **[I, D3D8 API]** The vs.1.1 diffuse output `oD0` is clamped to [0,1] before it
  is interpolated.

Net per channel, with `ndl = max(N·(−L), 0)`. The [C] parts are the shader text
and constants above:

    A     = clamp(TER ambient + col84/256, 0, 1) ⊙ entity colour   (entity colour taken as white)
    S     = Σ (type-2 SCN light colour) · col86
    pixel = min( tex · 2 · clamp(0.5·(v1·A + S·ndl), 0, 1), 1 )
          = min( tex · min(v1·A + S·ndl, 2), 1 )

- **The ceiling is 2, not 1.** The `×0.5` in the vertex shader and the `_x2` in
  the pixel shader cancel. So a texel of 0.5 can reach full white, and the clamp
  bites at `A + S·ndl = 2`.
- The vertex colour `v1` multiplies only the ambient term. The sun term is not
  scaled by `v1`.
- **In game mode `S` is also multiplied by the player's ambient and colour (7.4).**
  The formula above holds only outside game mode.

### 7.2 Port target: shadow:lit ratio per beach

`lighting.py` evaluates the formula above per beach. Inputs:

- the TER ambient;
- the SCN type-2 lights;
- BEACHDATA cols 84 and 86;
- `v1` = 1 and entity colour = white.

It prints, per channel, `A` (ndl = 0), `S`, `lit = min(A+S, 2)` at ndl = 1, the
ratio `A/lit`, and the ndl at which a channel first reaches 2. Measured with
`lighting.py` over all 25 beach stashes (static data, no recordings):

- `A` ranges 0.41–1.00 per channel.
- `S` (after ×col86) ranges 0.38–4.45 per channel. MAVBIG is the low end (0.5 × 0.75).
- The ratio `A/lit` ranges **0.21–0.66** per channel.
  - Six beaches never reach the ceiling: BELLS, GLAND2, JEFFERSO, MAVBIG,
    MAVERICK and OPENSEA.
  - The rest reach it at ndl 0.22–0.87.
- These are the ratios of the shader's lighting factor. For a texel `t > 0.5`,
  the framebuffer clamp `min(t·lit, 1)` lowers the lit side further. The
  per-pixel ratio is therefore `t·A / min(t·lit, 1)`.

The earlier "ambient is a quarter to a half of the sun" line in this account was
wrong and is withdrawn. Per channel, `A/S` ranges from 0.11 (TEANIGHT red) to
1.9 (MAVBIG blue).

Bevy mapping **[I]**. StandardMaterial's PBR lighting cannot reproduce this
model: diffuse is `albedo·E·N·L/π` and it has no ceiling at 2. A faithful port
evaluates

    rgb = tex · min(A + S·max(N·(−L), 0), 2)

directly, then clamps to 1. Two ways to do that:

- an unlit material with a custom fragment or extension shader, with A and S as
  per-beach uniforms from the stash;
- per-vertex CPU lighting into vertex colours, with the shader doing `tex·colour`.

Any lighting floor in the viewer should be replaced by the per-beach `A` from
the formula. This account does not judge the viewer's current constants.

### 7.3 Night beaches

- **[C]** Night beaches use the same code path. The difference is in the data
  (`skytable.py`, `lighting.py`):
  - the ambient is lower and bluer;
  - TEANIGHT's key light is strong and orange (red saturates at ndl 0.42);
  - BELLSNIG's key light is blue-white.
- BELLSNIG's light matrix third column has y > 0. That column is not the light
  direction; 7.5 traces the real source, and BELLSNIG's light comes from 31°
  above the horizon.

### 7.4 Game mode: the sun is scaled by the player's ambient

The shader lights do not come from the SCN colour directly. Each frame,
`FUN_00526c90` walks the scene's light objects (`+0x1ec` = light record). It
queues one light command per object: `FUN_005fd980` for directional,
`FUN_005fd9f0` for point. `FUN_005fd920` links each command into the group lists
at `DAT_00b7cf7c`. `FUN_005f9220` builds a mesh's light set from those lists.

- **[C]** The light record holds `color` at `+0x04..+0x10` (×col86 for type 2,
  `FUN_0051cda0`) and `addcolor` at `+0x14..+0x20` (`FUN_005440d0`).
- **[C]** Outside game mode the queued colour is `addcolor + (1+addcolor)·color`
  (`0x52736c..0x5273df`).
- **[C]** In game mode (`FUN_004700f0`, `0x527198`) the queued colour is
  `addcolor + (1+addcolor)·color·(E_p ⊙ A_p)` (`0x5271ab..0x52736a`). The
  factors are:
  - `A_p`: the light-manager ambient (`vtbl+0x25c` → `+0x14..+0x20`, the same
    clamped value as the tint in 7.1) of the object at
    `world(0x6ee5d0)+0x138[viewport]`;
  - `E_p`: that object's colour `+0x1cc`/255.
- **[I]** `world+0x138[i]` is player i's rider. In split screen, viewport 0 skips
  drawing `+0x13c` (player 2), and viewport 1 skips `+0x138` (`0x5276c5`,
  `0x5276e6`; again at `0x52782c`, `0x527849`).
- **[C]** Every type-2 light on all 25 beaches has `addcolor` RGB = 0 (`lights` in
  `skytable.scn_entities`). So the in-game sun is `S ⊙ E_p ⊙ A_p`.
- **[C]** The rider's other factors are white:
  - `E` = `0xffffffff`, set by the base constructor at `0x41bda8`;
  - every vertex colour `v1` in the rider XBMESH files (`xbmesh.py`);
  - material `+0xc8`.
- **[C]** The rider mesh's flag high byte (`0x01`) selects light group 0
  (directional only).

Net for the rider in game mode (`E = E_p = 1`, `A = A_p` at the same position):

    pixel = min( tex · min( A ⊙ (1 + S·ndl), 2 ), 1 )

- The ambient is the scene ambient. It is the TER region ambient + col84/256 at
  the rider (or col83+col85 underwater), clamped to [0,1]. Scene objects in the
  same region use the same value.
- The shaded side is still `tex·A`. What changes is the lit side, which is
  `tex·A⊙(1+S)`. At SEBASTIA that is (1.92, 1.87, 1.65). The 2.0 ceiling is not
  reached, and the orange of S is largely cancelled by the blue of A.
- `lighting.py`'s `S` and `lit` columns are the outside-game-mode values. In game
  mode, multiply `S` by `A`.
- Check `ridertint.py SEBASTIA KELLYSLA 175 126 78`:
  - inputs: the real rider skin mean (175,126,78) measured by the controller,
    and the skin texel mean (127,87,58) of the KELLYSLA `_T_`/hand textures;
  - solving each channel for the mean ndl gives 0.63/0.66/0.65 with this model,
    against 0.29/0.41/0.48 with 7.1's;
  - at the FITTED common ndl 0.647 the model gives (179,124,78). 7.1's best is
    (215,123,72).
  - The rider in the measurement is assumed to be Kelly Slater. NATHANFL fits
    equally well; TOMCARRO and BRUCEIRO fit worse.

### 7.5 Where the directional light comes from

The direction is the light matrix's second basis vector (its local Y axis), and
the light shines from that side. The steps, all **[C]**:

- **Parse.** The SCN `po` record's 12 floats `f[0..11]` fill a D3D row-vector
  matrix column by column: `M[r][c] = f[4c+r]`. The loop is at
  `0x51d6aa..0x51d708` in `FUN_0051cda0`. Rows 0..2 are then the images of the
  local X, Y and Z axes, `row r = (f[r], f[4+r], f[8+r])`. The translation is
  row 3, `(f[3], f[7], f[11])`. The viewer's `transform_of` (level.rs) builds
  the same matrix, so the viewer's world axes are the game's axes and no
  conversion is needed. The left-handed mirror is applied only to the finished
  picture (mirror.rs).
- **World matrix.** `FUN_00524370` copies that matrix into the light entity's
  local matrix `+0x0c` at `0x5243c7`. `FUN_00406490` copies local to world
  (`+0x4c`), or multiplies it by the parent's world when the entity has a
  parent (`+0x64`). No SCN on the 25 beach stashes gives a light `lookat`
  (`lightdir.py` reads all of them). **[I]** The SCN root has no rotation, so
  world = `po`. The same matrix's row 3 is what a point light uses as its
  position (`FUN_00526c90`, `+0x30..+0x38`).
- **Queue.** `FUN_00526c90` at `0x527496..0x5274d9` loads world row 1
  (`+0x10, +0x14, +0x18`), negates all three (`FCHS` ×3) and passes
  `D = -row1` to `FUN_005fd980`, which stores it with w = 0. Only the lights
  of the first light group (`[ebp+0xec]`) are queued as directional.
- **Upload.** In `FUN_005f8cd0` at `0x5f8d50..0x5f8dc4`, D is transformed as a
  row vector (`D3DX` slot 2, default `0x5c7ecd`: `out_j = Σ_i v_i·M[i][j]`) by
  the draw's matrix block `+0x40`. `FUN_005fd490` fills that slot at `0x5fd6c7`
  with the inverse of the block's `+0x00` world matrix (slot 18, called as
  `(out, NULL, m)`). D is then normalised and uploaded with no clamp. The
  fixed-function fallback puts the untransformed world D in
  `D3DLIGHT8.Direction`.
- **No special case.** Nothing tests the sign of any component. A light whose
  Y axis points down simply lights from below.

So, in the shader (`dp3 c[Ldir], -n̂`) and in world space:

    T   = (f[1], f[5], f[9])                  unit vector toward the light
    D   = -T                                  direction the light travels
    ndl = max(n_world · T, 0)

- **[I]** This assumes the skinned normal is in the same object space that
  `W⁻¹` maps into. Every light matrix has |row 1| = 1.00, so the normalise
  changes nothing.
- In the viewer's `RiderLight` terms ("the direction it travels"):
  `l = -(transform[1], transform[5], transform[9])`.
- The earlier guess `(-c.x, c.y, -c.z)` with `c = (f[2], f[6], f[10])` is
  wrong in general. It points toward `(c.x, -c.y, c.z)`, which is within 16°
  of T only at SEBASTIA (10.0°), PIPELINE, MAVERICK/MAVBIG, TRESTLES and TEAEVE.
  Elsewhere it is 27°–150° off; BELLSNIG is 150° off and TEANIGHT 132° off.
  That is why it fit Sebastian and failed at night.

Measured with `lightdir.py` (static, all 25 stashes):

| beach | elevation of T | elevation of the guess |
| --- | --- | --- |
| SEBASTIA | 50.0° | 40.0° |
| BELLSNIG | 30.9° | −57.7° |
| TEANIGHT | **−21.1°** | 68.9° |

- **TEANIGHT is the only beach whose T is below the horizon.** Its key light
  is the strong orange one, so the rider's downward- and −z-facing surfaces
  are the lit ones. This is a prediction from the code and has not been
  checked against a recording.
- Bells Night target (`ridertint.py BELLSNIG KELLYSLA 132 99 72`, 7.4 model):
  the real skin needs a mean ndl of 0.60/0.55/0.47 per channel. At the
  FITTED common 0.540 the model gives (124, 98, 78). That is a lit-from-above
  value, the same order as Sebastian's 0.647. With the guess the light came
  from below, which explains the viewer's dark (87, 65, 40).

## 8. Depth and draw order: board, rider and water

Question: when a carve banks the board so that a rail goes below the drawn water, does the
original show the buried rail? **No, on the wave face.** The water is drawn after the board
and rider with an ordinary depth test, and it writes depth. On the face its alpha is 1,
so it covers whatever is under it. There is no depth bias, no stencil and no second board
pass anywhere in the binary.

### 8.1 Device depth state (whole binary)

- **[C]** The binary has 149 `SetRenderState` calls on the device (`[0xb7cf24]`, vtable
  `+0xc8`), and every one has a constant state number. The only depth states that ever
  occur are `ZENABLE` (7), `ZWRITEENABLE` (14) and `ZFUNC` (23). **`ZBIAS` (47) is never
  set. No stencil state (52..59) is ever set.** Script:
  `re_depth/zstates.py`.
- **[C]** At device start-up (`0x5f69f5..0x5f6a19`, and the same three on a second set-up path at
  `0x5f734f..0x5f7373`) the code sets `ZENABLE` 1, `ZWRITEENABLE` 1 and `ZFUNC` 4
  (`LESSEQUAL`).
- **[C]** Each scene sets its own depth state when it is drawn (`FUN_005f84a0`,
  `0x5f85f1..0x5f861f`). `ZENABLE` = scene byte `+0x18c` or `+0x18d`. `ZFUNC` = 4
  (`LESSEQUAL`) when `+0x18d` is set, else 8 (`ALWAYS`).
  - At start-up `FUN_005f6e00` sets both bytes on the root scene `0xa54200`
    (`FUN_005fb250(1)`, `FUN_005fb270(1)`). Those setters have no other callers.
  - A child scene is a copy of the root (`FUN_005f7fe0`, a 0x1a0-byte copy).
  - So every 3D scene tests with `LESSEQUAL`. **[I]** The other byte writes at `+0x18c`
    in the binary are relative to `esi`/`esp` in game code, so they are taken to be other
    structures, not scenes.
- **[C]** Blend modes (`FUN_005f8860`, jump table `0x5f8af8`) also set the depth write.
  This completes 1.3:

| mode | alpha test | blend | `ZWRITEENABLE` |
| --- | --- | --- | --- |
| 0 | off | off | 1 |
| 1 | `GREATER` 0x80 | off | 1 |
| 2, 5 | off | `ADD`, `SRCALPHA` / `INVSRCALPHA` | 0 |
| 3 | off | `ADD`, `SRCALPHA` / `ONE` | 0 |
| 4, 7 | off | `REVSUBTRACT`, `SRCALPHA` / `ONE` | 0 |
| 6 | off | `ADD`, source blend unchanged / `ONE` | 0 |
| 8, 9 | as 0, 1 | as 0, 1 | 0 |

  Modes 0 and 1 become 8 and 9 when the scene's `+0x18c` is 0. In 3D scenes that byte is
  1 (above), so opaque and alpha-tested meshes write depth.

### 8.2 Draw order inside a scene

- **[C]** `FUN_005fd490` queues each mesh section in one of two scene lists
  (`FUN_005f87d0`). It looks at bit 0 of the section's material flag word:
  - Bit clear: the section goes to the **opaque list** (`scene+0x114`), sorted by
    shader key.
  - Bit set: it goes to the **sorted list** (`scene+0x118`). The key is a view-depth
    float, or the material's own key at `+0xd4` when material flag 2 is set.
  - A render flag 1 with object alpha < 1 also forces the sorted list (`|0x801`).
- **[C]** `FUN_005f84a0` draws a scene in this order:
  1. its child scenes, recursively;
  2. the clear;
  3. the whole opaque list, sorted by ascending unsigned key (`0x5f8110`);
  4. the whole sorted list, by descending key (`0x5f8130`), which is back to front.
- **[C]** Board and rider: their sections use the default draw `FUN_005fa9a0`, installed
  at load (`0x5fcc80`). That draw sets the material's own blend mode (`+0x38`, slot 0's
  blend op). The player boards (`*_BOARD.XBMESH` in `SURFERS/AUXSTASH`) have 46 sections.
  42 have bit 0 clear (35 in mode 0, 7 in mode 1). 4 have bit 0 set (3 in mode 2, 1 in
  mode 3). Script: `re_depth/rider_materials.py --root SURFERS/AUXSTASH _BOARD.XBMESH`.
- **[C]** The rider bodies (top-level `SURFERS/*.ST2`): 310 sections. 302 have bit 0
  clear (294 in mode 0, 8 in mode 1). 8 have bit 0 set (6 in mode 2, 2 in mode 3); these are
  single sections on a few surfers. Script:
  `re_depth/rider_materials.py --root SURFERS --flat .XBMESH`.
- **[C]** Order in the world draw `FUN_00526c90`:
  - Entities whose byte `+0x1e8` differs from the camera-underwater flag (`0x948d70[cam]`,
    7) are drawn into a pushed child scene. That scene inherits target, view and clear
    (`FUN_005c6850`), and the parent's clear is then set to 0.
  - Entities whose byte matches are drawn into the parent.
  - The wave (`FUN_004db7c0`) is queued last, into the parent.
  - Either way the board and rider are in an opaque list, and that list is drawn before
    the parent's sorted list.
- **[C]** The wave and the skirt have material flags `0x1001` (WATERSURF 1), so bit 0 is
  set and they go to the sorted list. **The water is drawn after the opaque board and
  rider.**
- **[I]** If the entity colour `+0x1cc` were not `0xffffffff`, `FUN_00420ef0` would set
  render flag 1. `FUN_005fa9a0` would then draw opaque materials in mode 2, which turns
  depth write off. The water would then paint over the whole board. The game does not
  look like that, so for board and rider the colour is taken to be `0xffffffff`. The
  ambient tint still applies through `FUN_00421530` (7.1). This is not read live.

### 8.3 The water passes

- **[C]** `FUN_004a8030` installs the wave, skirt and second-mesh draws:
  - pass 0: `0x4a9890` → `FUN_004a8ab0(0, ..)`;
  - pass 1: `0x4a98a0` → `FUN_004a8ab0(1, ..)`.

  `FUN_004a8ab0` is used only for water.
- **[C]** Each pass sets blend mode 2, then forces `ZWRITEENABLE` 1 (`0x4a8b66`).
  `ZENABLE` and `ZFUNC` stay as the scene left them (on, `LESSEQUAL`). This answers
  WATERSURF 1's open point.
  - Both passes test depth and write depth.
  - Pass 1 runs at exactly pass 0's depth, so `LESSEQUAL` lets it through.
  - Particles and spray drawn later (blend 2 or 3, no depth write) are hidden behind the
    water.
- **[C]** Pass 0's output alpha is `1 - f_A*(1 - mask)` (WATERSURF 3). The mask is 255 on
  every wave row except rows 1 and 2, the flat water in front of the face (WAVEMESH 4).
  - **On the face the water alpha is 1, so it is opaque. A buried rail there is fully
    hidden.**
  - On rows 1 and 2 the alpha is `1 - f_A`, so a rail buried there shows through by
    `f_A`.
  - **[I]** The skirt's mask was not traced.
- **[C]** Pass 1 (foam and shadow) blends over pass 0 at the same depth. It only darkens
  or whitens the water. It does not uncover anything.

### 8.4 What covers the rail

- **[C]** Nothing is drawn to hide or show a buried rail. There is no z-bias, no z-off
  pass and no stencil.
- **[C]** The projected shadow is part of water pass 1 (WATERSURF 4).
- **[I]** The board spray sheet (2, blend 2, no depth write, sorted list) is emitted at
  the throwing rail during a carve. It is drawn over the board where it lies in front,
  so in hard turns it partly hides the rail region. That is a side effect, not a
  depth rule.

### 8.5 Rule for the viewer (Bevy)

- Draw the board and rider opaque (or alpha-mask for blend-mode-1 sections), with depth
  write on and **no depth bias**.
- Draw the water after them. Use a normal depth test (Bevy's reverse-Z `GreaterEqual`
  is `LESSEQUAL`'s equivalent) and **depth write on**. With `AlphaMode::Blend`, Bevy turns
  depth write off. In that case force it back on in the material's `specialize`
  (`depth_stencil.depth_write_enabled = true`), or keep the face opaque.
- Alpha on the wave face must be 1, so a buried rail is cut off at the water line exactly
  as in the original. Only the flat strip in front of the face (rows 1 and 2) may show it
  faintly.
- Spray, foam particles and the wake: depth test on, depth write off, drawn after the
  water.
- **[I]** If the board dips below the water more than the original does, that is a
  placement difference (RIDER_STEP), not a render-state one. No depth trick in the
  original would hide it.

---

## Headline figures: provenance

All figures are static except the 7.4 and 7.5 ridertint checks, each taking one recording-derived
mean (skin RGB, frame N only), and the 2.2 strength series (records N-1 and N). No input
comes from N+1.

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| Particle types 4..13 (sizes, colours, life, count, blend) | none (binary) | none | `particles.py [--out F]` |
| WAVEDATA slots 22..111 → particle types 0..2 | none (binary) | none | `disx.py 0x5b20f0` |
| Board spray: 0.65 s life, −30·(1−m)t² drop, (1−m) on all velocity, strength 5000·w/dt clamped 2..20, ×5/×5/×25 with input channels | none (binary) | none | `disx.py 0x5af3d0`, `disx.py 0x5afc40 320 --noret` |
| Spray `A` = momentum − water velocity, `H` = previous `A` (trail+0xcb0, not stored airborne), `[esp+0x30]` = side; idle 2, wiped 0; boost 10 decaying 10/s; gates mode 4/1, state 2, airborne; one entry per rail per wake record | none (binary) | none | `disx.py 0x5afc40 330 --noret`, `disx.py 0x5ad4e0 1000 --noret`, `xscan.py '\+ 0xca8\]'`; constants by `spray.py` |
| Spray threshold 12.5°/s, visible 13.9°/s, cap 39.7°/s at 60 updates/s | none (arithmetic on the binary's constants) | none | `spray.py` (docstring formula) |
| Straight ground riding: computed strength mean 10–13, sheet visible 75–92%; stick held: at cap 33–50%; prone 0 | records N−1 and N (momentum, water velocity, body rows, normal, mode, state, wiped, airborne, G_DT, h) | none | `spray.py fm_ride.snap takeoff_sebastian_1.snap coverage_trestles_1.snap` |
| Shadow: orthographic 3 × 3 light camera, eye = board + (0, −1000, 0), up (0, 0, −1), projector scale 3.0: straight-down projection | none (binary) | none | `spray.py` (static part), `disx.py 0x5c3780 400 --noret`, `disx.py 0x5c906c 40`, `xscan.py 0x930d8` |
| Wake: 30 records, 1/30 s, 1.0 s life, ×1.75 ageing | none (binary) | none | `disx.py 0x5ac880`, `disx.py 0x5ad260` |
| Sky dome, cloud dome, region plane, backdrop geometry and materials | none (stash) | none | `skytable.py [--out F] [BEACH..]` |
| Water skirt 50 and ±39999; projection 0.2..65536 | none (binary) | none | `disx.py 0x5b78b0`, `disx.py 0x5b8d20`, `disx.py 0x4a2a30` |
| CUBEENV format; reflection weight = 1 − BumpFalloff | none (binary, stash) | none | `stashcat.py TEAHUPOO CUBEENV.DDS`; shader text at `0x667549` |
| Shadow target 256², border cleared (0,0,0,0), inner (0.5,0.5,0.5,1) only when `0x684628`=0 (file value 1), ortho width 3.0, far 100000 | none (binary) | none | `disx.py 0x5c3c00 500 --noret`; `pe.py` reads of `0x684620..0x684730` |
| Rider lighting `min(tex·min(A+S·ndl, 2), 1)`; ×0.5 VS output and mul_x2 PS | none (binary) | none | shader text `0x69d3d4..0x69de90`, `0x69c7ac`; `disx.py 0x600ce0 120 --noret` |
| Per-beach A 0.41–1.00, S 0.38–4.45, shadow:lit 0.21–0.66 | none (stash) | none | `lighting.py` |
| Game-mode sun ×(E_p⊙A_p) (7.4); SEBASTIA per-channel mean ndl 0.63/0.66/0.65 vs 7.1's 0.29/0.41/0.48 | binary, stash, skin mean (175,126,78) from a real recording | none | `disx.py 0x5271ab 200 --noret`; `ridertint.py SEBASTIA KELLYSLA 175 126 78` |
| Light direction T = row 1 of the `po` matrix, D = −T, no special case (7.5); guess off by 10.0° at SEBASTIA, 150.1° at BELLSNIG | none (binary, stash) | none | `disx.py 0x527496 20`, `disx.py 0x5f8d50 40`, `lightdir.py` |
| No `ZBIAS`, no stencil; `ZFUNC` `LESSEQUAL`; water passes write depth (8.1, 8.3) | none (binary) | none | `re_depth/zstates.py`; `disx.py 0x5f85f1 14`; `disx.py 0x4a8b5c 6` |
| Draw order: children, clear, opaque list ascending, sorted list back to front (8.2) | none (binary) | none | `disx.py 0x5f8110 30`; `disx.py 0x5f87d0 40` |
| Board 46 sections (42 opaque list), rider 310 (302 opaque list) (8.2) | none (stash) | none | `re_depth/rider_materials.py --root SURFERS/AUXSTASH _BOARD.XBMESH`; `... --root SURFERS --flat .XBMESH` |
| BELLSNIG mean ndl 0.60/0.55/0.47 (7.5) | stash, skin mean (132,99,72) from a real recording | none | `ridertint.py BELLSNIG KELLYSLA 132 99 72` |

The common ndl 0.647 in 7.4 and 0.540 in 7.5 are FITTED (one scalar each). Otherwise no constant in this
account is FITTED, and no check is ORACLE-FED.
