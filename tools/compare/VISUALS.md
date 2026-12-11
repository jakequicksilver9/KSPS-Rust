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

**[I]** Material field +0x38 holds this blend-mode number. Every sky and cloud mesh
gives a value that fits (see section 2).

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

`FUN_005afc40(side, _, dt, k)` is called once per rail by `FUN_005ad4e0`.

- **[C]** `dt` is the frame time: `FUN_005b4d70` passes `DAT_0071c078` through
  `FUN_005ad260` into `FUN_005ad4e0`.
- **[C]** `k = DAT_00948f68 = 200000`, written in `FUN_005b0640`.
- **[C]** The formula is

      strength = (1/dt) · w · (0.025 + decel·(1/dt)·0) · k  =  5000·w/dt

  - 0.025 is `0x683f10`.
  - The deceleration term is multiplied by `0x683f14` = 0, so it is disabled.
- **[C]** `w` comes from a dot product of two normalised vectors whose y components
  are zeroed first (`0x5afe1d`, `0x5afe25`), so the dot uses x and z only:
  - `w = 1 − dot` when `dot > 0` (`0x5afebb`..`0x5afeca`);
  - `w = 0` otherwise.
  - The first vector starts from `trail+0xcb0`. Inference: it is the previous
    horizontal heading.
- **[C]** The whole term is used only when the 3-D dot of `side` with the
  vector at `[esp+0x30]` is > 0 (`0x5afefe`). Otherwise strength = 0 before
  clamping.
- **[C]** The result is clamped to `[DAT_948f60, DAT_948f64]` = [2, 20].
- **[C]** Trick multipliers. Each one needs **both** a rider state (`+0xdd4`) and
  a non-zero input channel read through `FUN_004c8c80` → `FUN_00597340`:

  | state | input channel | multiplier | constant |
  | --- | --- | --- | --- |
  | 15 | `0xd1` | ×5 | `0x683fa8` |
  | 4 or 5 | `0xce` | ×5 | `0x683fac` |
  | 7 | `0xd0` | ×25 | `0x683fb0` |

- **[C]** After the call:
  - `FUN_005b4db0` rate-limits the strength by 2 per frame (`DAT_948f5c` = 2).
  - When both rails exceed 2, only the stronger rail sprays.
  - A boost decays at 10/s (`0x683efc`).
  - Spray velocity is `(side + (0,1,0))·strength`.
- Worked figure (arithmetic, not measured): a turn of 1° per frame at 60 fps gives
  `w = 1.52e-4` and `5000·w·60 = 45.7`, which clamps to 20. Any steady carve sprays
  at the cap.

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
- **[C]** The material field +0x38 is 3, or 2 at level 0x16. **[I]** This is the
  blend mode.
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
  thousands of units away). They are zero on beaches without a flare.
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
    (`*(0x6ee5d0 + 0x140 + 4·player)`) has `+0x34` == 3 or `+0x2c` ∈ {4, 7, 10}.
    It also skips it in some two-player cases (`0x71bff4 + 0xe4/0xe0`).
- **[C]** The light camera's projection is `FUN_005c6810(fov 0x6846c0 = 3.0, aspect,
  near 0x952b88, far 0x6846c4 = 100000)`.
- **[C]** The light eye is the board position plus the offset at
  `0x930d88/8c/90`. This is bss, and no writer was found in the exported code
  (LIVE_REQUEST). The look-at point lies between the board and the rider.
- **[C]** The `vsf_projector_dir` shader projects the target onto the wave:
  - oT0 is the projective texture coordinate;
  - `oD0.a = max(dot(L, −N), k)·k2`.
- **[C]** The wave gets the target through `FUN_005c3270` → `FUN_00425dd0` in
  `FUN_005b5cd0`, when render flag `0x40000` is set.
  - **NOT TRACED:** how the wave's pixel stage combines it.
- **[C]** Each surfer also ships `SHADOW.XBMESH` (untextured, material 0x149800),
  loaded by `FUN_00520bf0` and `FUN_0041c070("shadow")`. **[I]** It is the fallback
  blob shadow used when projected shadows are off.

Bevy approximation **[I]**: a dark, soft-edged quad or decal under the board, aligned
to the sun direction. How the wave pass combines the map is not traced. That is close to the projected
silhouette at the default fov of 3.0 rad (very wide) from a distant light.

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

---

## Headline figures: provenance

All figures are static except the 7.4 and 7.5 ridertint checks, each taking one recording-derived
mean (skin RGB, frame N only). No input comes from N+1.

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| Particle types 4..13 (sizes, colours, life, count, blend) | none (binary) | none | `particles.py [--out F]` |
| WAVEDATA slots 22..111 → particle types 0..2 | none (binary) | none | `disx.py 0x5b20f0` |
| Board spray: 0.65 s life, −30·(1−m)t² drop, (1−m) on all velocity, strength 5000·w/dt clamped 2..20, ×5/×5/×25 with input channels | none (binary) | none | `disx.py 0x5af3d0`, `disx.py 0x5afc40 320 --noret` |
| Wake: 30 records, 1/30 s, 1.0 s life, ×1.75 ageing | none (binary) | none | `disx.py 0x5ac880`, `disx.py 0x5ad260` |
| Sky dome, cloud dome, region plane, backdrop geometry and materials | none (stash) | none | `skytable.py [--out F] [BEACH..]` |
| Water skirt 50 and ±39999; projection 0.2..65536 | none (binary) | none | `disx.py 0x5b78b0`, `disx.py 0x5b8d20`, `disx.py 0x4a2a30` |
| CUBEENV format; reflection weight = 1 − BumpFalloff | none (binary, stash) | none | `stashcat.py TEAHUPOO CUBEENV.DDS`; shader text at `0x667549` |
| Shadow target 256², border cleared (0,0,0,0), inner (0.5,0.5,0.5,1) only when `0x684628`=0 (file value 1), fov 3.0, far 100000 | none (binary) | none | `disx.py 0x5c3c00 500 --noret`; `pe.py` reads of `0x684620..0x684730` |
| Rider lighting `min(tex·min(A+S·ndl, 2), 1)`; ×0.5 VS output and mul_x2 PS | none (binary) | none | shader text `0x69d3d4..0x69de90`, `0x69c7ac`; `disx.py 0x600ce0 120 --noret` |
| Per-beach A 0.41–1.00, S 0.38–4.45, shadow:lit 0.21–0.66 | none (stash) | none | `lighting.py` |
| Game-mode sun ×(E_p⊙A_p) (7.4); SEBASTIA per-channel mean ndl 0.63/0.66/0.65 vs 7.1's 0.29/0.41/0.48 | binary, stash, skin mean (175,126,78) from a real recording | none | `disx.py 0x5271ab 200 --noret`; `ridertint.py SEBASTIA KELLYSLA 175 126 78` |
| Light direction T = row 1 of the `po` matrix, D = −T, no special case (7.5); guess off by 10.0° at SEBASTIA, 150.1° at BELLSNIG | none (binary, stash) | none | `disx.py 0x527496 20`, `disx.py 0x5f8d50 40`, `lightdir.py` |
| BELLSNIG mean ndl 0.60/0.55/0.47 (7.5) | stash, skin mean (132,99,72) from a real recording | none | `ridertint.py BELLSNIG KELLYSLA 132 99 72` |

The common ndl 0.647 in 7.4 and 0.540 in 7.5 are FITTED (one scalar each). Otherwise no constant in this
account is FITTED, and no check is ORACLE-FED.
