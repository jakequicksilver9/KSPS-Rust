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
| `particles.py` | Hard-coded particle emitter types 4..13. It sweeps the stores in `FUN_005b0640` into the type table at `0x94e6c0`. |
| `skytable.py` | Per beach: the TER ambient, the SCN lights, and every far or sky mesh placed by SCN/TER (bounds, material, blend, uv scroll), plus the CUBEENV, SKY and FOG DDS headers. |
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

- **[C]** `strength = clamp(0.025·200000·w/h, 2, 20)`, where
  `w = 1 − dot(previous displacement dir, current dir)`.
- **[C]** `w` is set only when `side·dir > 0`.
- **[C]** The deceleration term is multiplied by `0x683f14`, which is 0, so it is
  disabled.
- **[C]** `FUN_005b4db0` rate-limits the strength by 2 per frame (`DAT_948f5c` = 2).
- **[C]** When both rails exceed 2, only the stronger rail sprays.
- **[C]** A boost decays at 10/s (`0x683efc`).
- **[C]** Spray velocity is `(side + (0,1,0))·strength`.
- **[C]** Trick multipliers on the rider state at `0xdd4`:
  - state 15: ×5 (`0x683fa8`)
  - states 4 and 5: ×5 (`0x683fac`)
  - state 7: ×25 (`0x683fb0`)

### 2.3 Sheet geometry

**[C]** `FUN_005af3d0`, texture fx_bspray_g, blend mode 2.

- Each history point is drawn as three bands along a ballistic arc from the rail.
- For band `b`: `t = b·age/3`, and the drop is `−30·(1 − m)·t²`, where
  `m = max(i/n, age/0.65)`.
- Lifetime is 0.65 s.
- Points with `|vel|² ≤ 12` are drawn flat.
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
  render target (`0x952b68`).
  - The target is cleared to (0.5, 0.5, 0.5, 1).
  - Intensity `0x6846ac` = `0x684730` = 1.0. The height fade is bypassed because
    `0x68472c` = 1.
- **[C]** The light camera's projection is `FUN_005c6810(fov 0x6846c0 = 3.0, aspect,
  near 0x952b88, far 0x6846c4 = 100000)`.
- **[C]** The light eye is the board position plus the offset at
  `0x930d88/8c/90`. This is bss, and no writer was found in the exported code
  (LIVE_REQUEST). The look-at point lies between the board and the rider.
- **[C]** The `vsf_projector_dir` shader projects the target onto the wave:
  - oT0 is the projective texture coordinate;
  - `oD0.a = max(dot(L, −N), k)·k2`.
- **[I]** The 0.5 grey clear means the target is a modulate-2x style map: 0.5 leaves
  the wave unchanged, and the silhouette darkens it.
- **[C]** Each surfer also ships `SHADOW.XBMESH` (untextured, material 0x149800),
  loaded by `FUN_00520bf0` and `FUN_0041c070("shadow")`. **[I]** It is the fallback
  blob shadow used when projected shadows are off.

Bevy approximation **[I]**: a dark, soft-edged quad or decal under the board, aligned
to the sun direction, darkening multiplicatively. That is close to the projected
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
- **[C]** Magnitudes from `skytable.py`:
  - TER ambient is about 0.4–0.7 per channel on every beach, night beaches included.
  - The FDIRECT colour is about 1.4–6 per channel before the ×0.75 scale.
  - So ambient is about a quarter to a half of the sun, not a few percent.
- **[C]** Night beaches are lit the same way. The difference is in the data:
  - the ambient is lower and bluer;
  - TEANIGHT's key light is a warm, strong orange;
  - BELLSNIG's key light is cool blue-white, with a direction that has a positive y
    component.
- **[I]** On BELLSNIG, either the light shines from below or that SCN's matrix
  convention differs. Check before relying on it.

---

## Headline figures: provenance

All figures are static: no recording inputs (N or N+1) are involved anywhere.

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| Particle types 4..13 (sizes, colours, life, count, blend) | none (binary) | none | `particles.py` |
| WAVEDATA slots 22..111 → particle types 0..2 | none (binary) | none | `disx.py 0x5b20f0` |
| Board spray: 0.65 s life, −30 gravity, strength clamp 2..20, ×5/×5/×25 tricks | none (binary) | none | `disx.py 0x5af3d0`, `disx.py 0x5aedf0` |
| Wake: 30 records, 1/30 s, 1.0 s life, ×1.75 ageing | none (binary) | none | `disx.py 0x5ac880`, `disx.py 0x5ad260` |
| Sky dome, cloud dome, region plane, backdrop geometry and materials | none (stash) | none | `skytable.py` |
| Water skirt 50 and ±39999; projection 0.2..65536 | none (binary) | none | `disx.py 0x5b78b0`, `disx.py 0x5b8d20`, `disx.py 0x4a2a30` |
| CUBEENV format; reflection weight = 1 − BumpFalloff | none (binary, stash) | none | `stashcat.py TEAHUPOO CUBEENV.DDS`; shader text at `0x667549` |
| Shadow target 256², grey 0.5 clear, fov 3.0, far 100000 | none (binary) | none | `disx.py 0x5c3780` |
| Ambient + col84/256; sun × col86 | none (binary, stash) | none | `beachcols.py 84-86`, `skytable.py` |

No constant in this account is FITTED, and no check is ORACLE-FED.
