# The rendered wave: how kspsOLD.exe turns the wave state into the mesh you see

Scope: the draw path of the surfable wave (vertex generation, inputs, the
object transform, vertex colour, foam, translucency and the shader that uses
them). Everything here is read from `kspsOLD.exe` (Ghidra export in
`captures/re/`, capstone disassembly of the ranges Ghidra left undefined,
static values read from the file with `checks/wavemesh/pe.py`) or measured
with the two scripts in `tools/compare/checks/wavemesh/`. Each claim is marked
**confirmed** (read in the binary, or reproduced by a named script) or
*inferred*.

## 0. The answer

**The visible wave is the gameplay section. There is no separate render
mesh, no draw-time deformation and no extra scale.** Confirmed, and confirmed
live: the whole vertex buffer read from the running game at Sebastian
(1581 vertices) equals the prediction from that frame's record to the bit for
positions, colours and foam bytes (section 7.2).

- `FUN_005c0030` builds every wave vertex as `(x, Y(r), Z(r))`, where `Y`, `Z`
  are the two natural cubics `FUN_005be520(x, line, buf, 1)` fits for that
  column: the same call, with the same flag, that the rider's surface query
  makes (WAVE_QUERY.md "FUN_005be520"). `line` is the column's breaking line
  from `FUN_005be2b0` (via `FUN_005bffb0`).
- The object matrix the mesh is drawn with (`0x949800`) is a copy of
  `0xa6ad50` with its diagonal set to `(0x951be8, 0x951bec, 0x951bf0)`, rotated
  by the Euler angles at `0x950ff4` and translated by `0x90ce60`. Static
  initialisers set the scale to `(1, 1, 1)` (`0x5b9750`), the angles to 0
  (`0x5b9990`) and the offset to 0 (`0x5b9950`); a byte scan of the file finds
  no other reference to any of them. So the transform is the identity.
- The curl is authored. In `TEAHUPOO.WAVE` the x columns 2..8 contain a full
  spiral (rows 3..9: tube floor, back wall, ceiling, lip tip down to the
  water, then the lip's outer face up to the crest). Measured with
  `probe` (section 6): the engine's own section folds back up to **7.6 units**
  in z at Teahupoo (7.3 in the authored grid), 6.4 at Pipeline, 5.4 at Jaws,
  5.0 at Mundaka, 3.3 at Sebastian, on the 11..14 of 51 evenly spaced columns whose breaking line
  falls inside those authored columns, once the wave has built
  (`wphase` 1). During the build (`wphase` 0) the line sweeps in from `xhi`
  and the fold is 0 until `k` is about 0.9.

What the game adds on top of the section is sampling, colour and shading:
a column table that crowds columns where the wave breaks and around the rider,
a fixed 31-row distribution, a flat outer ring, per-grid-point vertex colour
with a translucency mask and a foam weight, and a two-pass water shader. Those
are sections 2 to 5.

## 1. Call tree (confirmed)

```text
FUN_004db7c0                       per frame, the wave's draw
 |- FUN_005b6b30                   build the wave's display lists
 |   |- FUN_005c48d0 / FUN_005c47c0   material slots (5 x 0xe0 at 0x948180)
 |   |- FUN_005b5ca0               camera position -> 0x9529e8/ec/f0
 |   |- FUN_005bb6f0               THE WAVE MESH
 |   |   |- (0x6842a8 "ReloadWave": FUN_005bb0f0, FUN_005bb870)
 |   |   |- object matrix 0x949800 (section 0)
 |   |   |- FUN_005ff340(0x80000000 [| 0x81000000 | 1])   begin list
 |   |   |- FUN_005c0030           vertices: 51 columns x 31 rows -> 0x90e718
 |   |   |   |- FUN_005be520       section splines per column (gameplay code)
 |   |   |   |- FUN_005c0730/0770  cubic value / derivative
 |   |   |   |- FUN_005b71b0/71c0  outer ring: y = 0, normal (0,1,0)
 |   |   |   |- FUN_005be960       per-column lip points -> 0x90cec0 (9 f32/column)
 |   |   |   '- FUN_005c07b0       per-column attachments (3 objects at 0x90cd5c)
 |   |   |- FUN_005c0b70           50 triangle strips (column c, c+1) -> FUN_004a98b0
 |   |   '- FUN_005ff2b0(&0x92bcc4, 0x6840e0)   end list
 |   |- FUN_005b7120               skirt sizes from 0x684088..
 |   |- FUN_005b7200               skirt knots (0x6840b0 & 0x200000 set)
 |   |- FUN_005b78b0               flat open-water skirt around the grid (bit 3)
 |   '- FUN_005b7f80               second water mesh (bit 4), not traced
 |- FUN_005b6d40                   materials and draw: FUN_005bbbc0 (wave),
 |                                 then the skirt, then FUN_005c52f0 (bit 4)
 '- FUN_005b3290                   when 0x66a07c, not traced
```

`0x6840b0` (render flags) is `0x0020f9fa` in the image: bits 3, 4, 7, 11 and
21 set, bit 10 (skip everything) clear.

## 2. The vertex generator, `FUN_005c0030` (confirmed)

For each render column `c = 0..50` (`0x6840c4` = 50):

```text
x     = cols[c]                       0x951088[c]   (wave2 +0x8; [50] = xhi)
line  = lines[c]                      0x948dd0[c]   FUN_005bffb0:
          c = 0  -> xlo (xhi when rw_flip 0x952a20), c = 50 -> the other,
          else FUN_005be2b0(cols[c])  (the gameplay breaking line)
seg   = x-knot segment holding line   (binary search over 0x949848)
cf    = (line - X[seg]) / (X[seg+1] - X[seg])
buf   = FUN_005be520(x, line, buf, 1) (Y cubics at buf+0.., Z cubics at buf+0x100..)
```

For each render row `j = 0..30` (`0x6840c8` = 30):

```text
r     = rows[j]          0x950e38[j]  row parameter (row-knot units, 0..n-1)
i     = rowseg[j]        0x948f88[j]  its row-knot segment
rz    = rest[j]          0x951008[j]  rest spline (z of column 0) at r
u     = r - knot[i]
if (c == 0 or c == 50 or j == 0 or j == 30):      0x684214 = 1
    P = (x, 0.0, rz),  N = (0, 1, 0)               ([0x62e2b0] = 0)
else:
    Y = ((a3 u + a2) u + a1) u + a0                (buf Y set, inline)
    Z = FUN_005c0730(Z set, r)                     (same cubic, Z set)
    Y' = (3 a3 u + 2 a2) u + a1 ;  Z' = FUN_005c0770(Z set, r)
    P = (x, Y, Z),  N = normalize(0, Z', -Y')     (FUN_00402630 at 0x5c02c7)
```

In the ring branch the height comes from `FUN_005b71b0` (`fld [0x62e2b0]`;
the x87 value is what the store at `0x5c046a` writes) and `z` is `rz` passed
through `EAX` (`0x5c02d2`..`0x5c02e3`). The disassembly, not the
decompilation, shows this: Ghidra prints it as `extraout_ST0`.

The vertex record is `0x4c` bytes (19 dwords) at `0x90e718 + 0x4c*(31c + j)`:

| dword | value |
| --- | --- |
| 0..2 | position `(x, Y, Z)` |
| 3..5 | `N = (0, Z', -Y') / L`, `L = sqrt(Y'^2 + Z'^2)`; `(0, 1, 0)` on the ring |
| 6 | packed colour `A<<24 \| c2<<16 \| c1<<8 \| c0` (below) |
| 7 | `u = 0x92bcbc * x + 0x950e28` |
| 8 | `v = 0x92bcb8 * rz + 0x950e2c` |
| 9..12 | `1, 0, 0, 0` |
| 13..15 | `(Y'/L, Z'/L, 0)`, `L = sqrt(Y'^2 + Z'^2)` |
| 16..17 | `N.y, N.z` (normalised; live dump) |
| 18 (byte) | foam weight byte (below) |

`v` follows the **rest** z of the row, not the vertex's own z: the texture is
laid along the row parameter, so it wraps round the curl instead of
stretching across the fold. `0x92bcbc = ±TileU / (xhi - xlo)` (negated when
`rw_flip` is clear) and `0x92bcb8 = TileV / (zhi - zlo)` (`FUN_005bbb30`);
TileU/TileV are WAVEDATA slots 2 and 3 (`0x6842e4/e8`, menu labels at
`0x684b3c`/`0x684b34`). The offsets scroll each frame in `FUN_005beac0`
(`0x950e28 = 0x952a10 + 0x938764`, `0x950e2c = 0x952a14 + 0x93875c`).

`FUN_005c0b70` emits 50 triangle strips, each alternating column `c` and
`c+1` row by row, through the immediate-mode vertex call `FUN_004a98b0`
(19 arguments = the 19 dwords). *Inferred*: the outer loop repeats each strip
`0x930d80` times, once per material pass of the list.

## 3. Columns, rows and the ring

**Columns** (confirmed, WAVE_TIMELINE.md 5.2): 51 x positions from
`FUN_005bf230`, sampled from a mass distribution that doubles the density
around the rider and follows the mode's breaking line, so the screen columns
crowd where the lip is. The viewer's evenly spaced columns are not what the
game uses.

**Rows** (confirmed and measured): `FUN_005bf230`'s row half, with `0x6842dc`
clear (0 in the image), samples the static distribution `0x951bd4 = {n =
rows, knots 0x951b78 = 0..n-1, widths 0x90ce70, masses 0x684178}` into 30
equal-mass parts with `FUN_005bf930`. The masses are
`1 2 2 1 2 2 1 1 2 2 4 0.5 0.5 1 1 3` (per row segment). For a 15-row grid
that is

```text
0 .7333 1.2333 1.6 1.9667 2.3333 2.7 3.1333 3.8667 4.3 4.6667 5.0333 5.4
5.7667 6.2667 7 7.7333 8.2333 8.6 8.9667 9.3333 9.7 10.0333 10.2167 10.4
10.5833 10.7667 10.95 12.0667 13.2667 14
```

`check_wavemesh.py` reproduces the recorded table exactly (0 difference) on
all 9 recordings (section 7). The rows do not move per frame.

**Ring** (confirmed): column 0, column 50, row 0 and row 30 are flat water at
`y = 0`, `z = rest(r)`, normal up. The ring is part of the same strips, so the
mesh always meets the flat skirt (`FUN_005b78b0`, which draws `y = 0` quads
from the grid box out to `0x684078..0x684084`, colour `0xff808080`, stitched
to the render columns and rows).

## 4. Vertex colour, foam weight and the translucency mask

The colour comes from plane 0 of the wave slot: 16x16 records of five f32
(`slot + 0x140*column + 0x14*row`). The vertex takes the bilinear mix of the
four records round `(seg, i)` with weights `(1-cf)(1-f)`, `(1-cf)f`,
`cf(1-f)`, `cf f` (`f = r - trunc(r)`), then truncates each channel
(confirmed, `0x5c0300`..`0x5c03fd`). The ring vertices get their colour the
same way (live dump: `0xff808080` at Sebastian's edge).

To reproduce the bytes exactly, every step must round to f32: the weights,
each product and each partial sum (the x87 runs at 24-bit precision; *inferred*
to be Direct3D's default FPU mode, since the match is exact with per-operation
f32 rounding and 441 of 1581 colours are off by one with the weights stored
as f32 but summed in extended precision). The four colour bytes sum
`((w11 P11 + w01 P01) + w10 P10) + w00 P00`; the foam byte sums
`((w11 P11 + w10 P10) + w01 P01) + w00 P00` (`0x5c03cd`..`0x5c03fb`), and
that order changes 15 of 1581 foam bytes by one.

| plane-0 field | written by | becomes | value |
| --- | --- | --- | --- |
| `+0x0, +0x4, +0x8` | `FUN_005bb1e0` from the `.WAVE` line's 6th, 7th, 8th integers | colour bytes 0, 1, 2 (B, G, R of a D3D colour) | authored tint, 128 = neutral |
| `+0xc` | `FUN_005bb1e0` (9th integer), then **overwritten** by `FUN_005bbf80` | colour byte 3 (alpha) | the translucency mask, below |
| `+0x10` | `FUN_005bbf80` | the vertex's foam byte (dword 18) | the foam weight, below |

All three rows of the table are reproduced exactly by `check_wavemesh.py` on
the recorded slots (section 7).

**Translucency mask** (`+0xc`, confirmed): `0x684538` for grid points whose
row index is below marker 30's row (`0x95262c`), except row 0 and the first
and last column; `0x684534` (255) everywhere else. `0x684538` is 216 in the
image; `FUN_005bbf80` stores 0 at `0x5bc314` and, when the texture lookup
`0x5fbb60` returns 0, stores 216.0 (`0x43580000`) back at `0x5bc322`. So it
is 0 when both `CubeEnv` and `wtcnormal` load, which they do on every
recorded beach (the checker reads both names from the beach's `.ST2`). Marker 30 is
`(0, 2.3)` in every recording, so only rows 1 and 2, the flat water in front
of the wave, carry alpha 0. The lip is **not** in the mask: rows 3..11 are
255.

**Foam weight** (`+0x10`, confirmed): by the beach's foam mode, BEACHDATA
column 35 (record dword `0x70`, `0x6e9980`):

- mode 0 or 3: 0 everywhere. Teahupoo, Jaws, Pipeline, Mavericks, Cortes,
  Jefferson, JawsBig, MavBig are mode 0; Indoor, Cosmos, Currens, TeaNight,
  TeaEve, OpenSea mode 3.
- mode 1: 255 where the grid index lies in the box `marker41 ..
  marker42` (columns `trunc(0x952788)..trunc(0x9527a8)`, rows
  `trunc(0x95278c)..trunc(0x9527ac)`; `(3,3)..(7,8)` in every recording) and
  the region plane (`+0x2000`) is 1 or 9 (`FUN_005bc3c0`); 0 elsewhere.
  Sebastian, Trestles, Bells, Mundaka, Kirra, G-Land, Antarctica and their
  variants. At Sebastian and Trestles that is 30 grid points.
- mode 2 (no shipped beach): 255 on regions 1 and 9; elsewhere a band of two
  rows below `t_star` (`0x90e6a4`): `(1 - (t_star - r)/9) * 128`, times
  `1 - ((c - 0x948dbc)/4)^2` (0 beyond), doubled and clamped to 255.

`FUN_005bbf80` runs at load (`FUN_005bc3e0`) and per frame only when
`0x6841cc` is set (0 in the image), so both planes are static.

In the Teahupoo grid, region 9 is the tube floor and back wall (rows 2..5) and
region 1 the ceiling and lip (rows 6..8) of the broken columns; *inferred*:
mode 1's box is "whitewater over the part of the wave that has already
closed out". The bright white of Teahupoo's lip in the reference frames is
not from this weight (Teahupoo is mode 0; that part is read in the binary).
What it comes from instead (the colour ramp and the cube-map reflection,
section 5) is *inferred*: no Teahupoo frame or dump was compared.

## 5. Shading: the two passes and the shader

`FUN_005bbbc0` (wave) and `FUN_005b6d40` (skirt) set up the same two
materials (confirmed, read in `FUN_005b6d40`; `FUN_005bbbc0` uses the same
globals and texture names):

| pass | textures | flags set when |
| --- | --- | --- |
| 0 | `wtc` (`0x684654`), `CubeEnv` (`0x684658`), `wtcnormal` (`0x68465c`, the bump map, when DrawBumpMap `0x6845c4`) | `0x4000000` when DrawNearFar `0x6845d8`; filtering `0x1000` (`0x68457c` "BilinearFilter") |
| 1 | `FomE` (`0x684664`) when DrawFoamPass `0x6845d0`; `wtcspecular` (`0x684660`) when DrawSpecularPass `0x6845e4` (0 in the image) | `0x20000000` foam, `0x8000000` specular |

Shader constants (`FUN_005c5050`, confirmed; per beach from BEACHDATA by
`FUN_005c4b10`, record base `0x6e9910 + 0x214*level`, record dword `k` =
column `7 + k`):

| global | menu label | BEACHDATA column | passed as |
| --- | --- | --- | --- |
| `0x684590` | BumpScale | 46 | `FUN_004a82a0` |
| `0x684594..a0` | ColorNear R G B A | 47 (`0xAARRGGBB`) | `FUN_004a82b0`, RGB doubled |
| `0x6845a4..b0` | ColorFar R G B A | 48 | `FUN_004a82b0`, RGB doubled |
| `0x684600..0c` | RGBFalloff scale, offset, min, max | 49..52 | `FUN_004a8360` |
| `0x684580..8c` | BumpFalloff scale, offset, min, max | 53..56 | `FUN_004a8330` |
| `0x684564..70` | AlphaFalloff scale, offset, min, max | 57..60 | `FUN_004a8300`, max times `fade` |
| `0x6845b4..c0` | ColorSpecular | 61 | `FUN_004a8390`, RGB doubled |
| `0x68462c, 30` | SpecularFalloff scale, offset | 62, 63 | `FUN_004a83c0` |
| `0x684634..3c` | SunDirection | 64..66 | `FUN_004a83e0`, normalised |

`fade = clamp((20 - cam_y) / (20 - 10), 0, 1)` (`0x684738` = 20,
`0x684734` = 10, `cam_y` = `0x9529ec` from the camera, `FUN_005b5ca0`).

The vertex and pixel shader templates are in the file as text (confirmed,
strings at `0x666f78`, `0x667458`, `0x66755c`, `0x6676b8`, `0x667700`; the
`c[%d]` register numbers are filled in at run time). The colour part:

```text
r4   = normalize(eye - v0)              ; v0 position
r4.w = dot(r4, v2)                      ; v2 normal: cos of the view angle
r6   = clamp(r4.w * SCALE + OFFSET, MIN, MAX)     ; three falloffs at once
r1   = FAR - FAR * r6.z + NEAR * r6.z   ; lerp(far, near, r6.z)
oD0.xyz = r1 * v1.xyz                   ; v1 = the vertex colour (tint)
oD0.w   = r6.x - v1.w * r6.x            ; = r6.x * (1 - vertex alpha)
oD1.w   = r6.y
```

and the two pixel shaders:

```text
A: tex t0; tex t1; r0 = t0*v0; t1 = t1*v1; r0 = lerp(v1.a, t1, r0)
B: tex t0 (bump); texm3x3pad t1, t2; texm3x3vspec t3 (CubeEnv)
   r0 = (1 - v1.a) * t3 + v0;  r0.a = 1 - v0.a
```

Read together (*inferred*: which constant register is which component, and
which pixel shader each pass binds, are set at run time):

- **Water colour** = `lerp(ColorFar, ColorNear, clamp(cos*RGBscale +
  RGBoffset, RGBmin, RGBmax))` times the tint (`2 * tint/255`, so 128 is
  neutral), plus the bump-perturbed `CubeEnv` reflection weighted by
  `1 - specular falloff`. Teahupoo: Near `0x004470`, Far `0x263D5E`,
  RGBFalloff `(1, 0, 0, 1)`: facing the camera gives Near, grazing gives Far.
- **Translucency** = pass 0's alpha `1 - clamp(cos*Ascale + Aoffset, Amin,
  Amax*fade) * (1 - mask/255)`. With mask 255 (rows 3 and up, the whole
  wave) the alpha is 1: **the lip is drawn opaque**. With mask 0 (rows 1..2)
  the flat water in front is see-through by at most `Amax` (0.3 on most
  beaches, 0.8 at Bells), and only while the camera is below 20 units.
- **Foam** = shader A's `lerp(v1.a, FomE * v1, base)`, with `v1.a` from the
  vertex foam byte (`oD1.w = v7.x` in the template at `0x66755c`; one path of
  `FUN_004a98b0` stores its byte argument as `byte/255` in the vertex;
  that this byte is `v7` is *inferred*). So the FomE layer
  appears exactly where section 4's foam weight is non-zero.

So the "thin translucent lip" in the reference frames is not geometry and not
alpha: it is the view-angle colour ramp, the cube-map reflection through the
animated bump map, and (on mode-1 beaches) the FomE layer. *Inferred* from the
above; not measured against a frame. That includes the white streaks on
Teahupoo's lip: attributing them to the cube map and the ramp is *inferred*.

## 6. How much curl the section has (measured)

`probe` (`tools/compare/checks/wavemesh/probe`, a Rust crate on
`ksps-formats`, detached from the workspace) runs a `Session` with no input
and evaluates the section at 51 evenly spaced columns over the x knots, rows
`0..n-1` at 1/8 steps. "throw" is the largest backward step in z along the
rows; "crest" the highest y.

| beach | authored throw per x column (rows of the `.WAVE`, scaled) | built wave: columns throw > 1 / > 3 | max throw | max crest |
| --- | --- | --- | --- | --- |
| TEAHUPOO | 0 0 2.7 4.6 6.0 7.0 7.3 6.5 4.9 0.9 0 0 0 0 0 | 11..14 / 10..12 | 6.7..7.6 | 5.0..5.9 |
| PIPELINE | 0 0 1.8 4.6 5.5 6.1 6.2 5.7 4.1 0.8 0 0 0 0 0 | 13 / 10 | 6.3..6.4 | 5.2..5.4 |
| JAWS | 0 0 1.9 3.7 4.6 5.1 5.1 4.3 2.7 0.5 0 0 0 0 0 | 14 / 8..9 | 5.3..5.4 | 5.2..5.4 |
| MUNDAKA | 0 0 1.8 3.2 3.9 4.7 4.6 4.0 2.5 0.4 0 0 0 0 0 | 11 / 9 | 5.0 | 3.3 |
| SEBASTIAN | 0 0 1.5 2.6 3.0 3.2 3.2 3.0 1.5 0.1 0 0 0 0 0 | 12..14 / 4..6 | 3.2..3.3 | 3.1..3.6 |

The curl lives in authored x columns 2..8; the section shows it on the screen
columns whose breaking line lands there (Teahupoo `x` knots 2..8 =
`-35.4..11.2`). Seed 1, 30 Hz, samples every 3 s (Teahupoo, Sebastian, 60 s)
or 6 s (others, 30 s); detail in `.superpowers/lane/probe_<BEACH>.txt`.
`stage` stayed 0 in all of these runs; the build/hold/rebuild cycle is
`wphase`.

## 7. Verification

`python tools/compare/checks/wavemesh/check_wavemesh.py` (default: every
`query_*` and `takeoff_*` recording), first record with `wave2` in each:

| file | beach | rows max diff | tint differ | alpha differ | foam (mode, differ, points with foam) |
| --- | --- | --- | --- | --- | --- |
| query_sebastian_1 | SEBASTIAN | 0 | 0/225 | 0/225 | 1, 0/225, 30 |
| query_sebastian_long_1 | SEBASTIAN | 0 | 0/225 | 0/225 | 1, 0/225, 30 |
| query_trestles_1 | TRESTLES | 0 | 0/225 | 0/225 | 1, 0/225, 30 |
| query_wavehouse_1, _2 | INDOOR | 0 | 0/225 | 0/225 | 3, 0/225, 0 |
| takeoff_sebastian_1, _2 | SEBASTIAN | 0 | 0/225 | 0/225 | 1, 0/225, 30 |
| takeoff_trestles_1 | TRESTLES | 0 | 0/225 | 0/225 | 1, 0/225, 30 |
| takeoff_wavehouse_1 | INDOOR | 0 | 0/225 | 0/225 | 3, 0/225, 0 |

The tint column checks the load (plane 0 against the `.WAVE` integers), not
the bilinear vertex colour; that is checked byte for byte against the live
buffer in 7.2. The alpha prediction for interior points is 0 or 216 by
whether the beach's `.ST2` holds both `CUBEENV` and `WTCNORMAL` (all recorded
beaches do, so 0). Foam mode 0 is not exercised by any recording (Sebastian
and Trestles are mode 1, Indoor mode 3); as a control the checker also scores
each mode-1 file against the mode-0 prediction, which differs on the 30 foam
points, so the foam column can fail.

`RESULT: PASS (9 files)`. Inputs all from record N (wave2 slot planes, region
plane, row knots, marker records 30/41/42, row count), the shipped `.WAVE` and
`BEACHDATA.DAT`, and constants read from the exe. None from N+1; nothing
fitted.

### 7.2 The live vertex buffer (Sebastian)

A dump read from the running game (`captures/live/wavemesh/sebastian/`:
`0x90e718` 120,156 bytes, the five tables, and a one-record `wavemesh.snap`
of the same frame, 924976). The game was held at the frame start under the
recorder rig (fixed step, h = 1/60), rider riding (state `0x4a`), `wphase`
just entered 1 (`k` 0.000672). `check_wavemesh.py` builds and runs
`probe vertices` on it:

| quantity | predicted from the record | against the dump |
| --- | --- | --- |
| render columns `0x951088` (wave2 + `xhi`) | | 0 difference, 51/51 |
| lines `0x948dd0` (end columns `xhi`/`xlo` under `rw_flip`, else `surface::breaking_line`) | | 0 difference, 51/51 |
| rows `0x950e38` (wave2 + last knot) | | 0 difference |
| rest `0x951008` (`setup.rest` at each row) | | 0 difference |
| row segments `0x948f88` (`i` = last knot below `r`) | | 31/31 |
| positions, ring and interior (section 2) | | 0 difference, 1581/1581 |
| normals and dwords 13..17 | | max 4.2e-7 |
| dwords 9..12 = `(1, 0, 0, 0)` | | 1581/1581 |
| uv slopes `TileU/(xhi-xlo)` = 0.104002 (positive: `rw_flip` set), `TileV/(zhi-zlo)` = 0.120258 | | max 1.2e-7 (ORACLE-FED offsets, below) |
| packed colour (section 4) | | exact, 1581/1581 |
| foam byte | | exact, 1581/1581 (239 non-zero) |

Inputs from the record (N = the dumped frame): wave globals, wave2 render
columns and rows, the slot's plane 0, plus the game install. The dumped tables
are compared, not used. **ORACLE-FED**: the uv scroll offsets
`0x950e28/0x950e2c` are not recorded, so `u0, v0` come from the dumped
vertex 0; only the slopes are predicted. One frame, one beach, early in
`wphase` 1: Teahupoo was not dumped.

## 8. What the viewer needs

1. Draw `surface::cross_section` as is. Drop `soften_shoulders` and any
   geometric lip treatment: the game has none.
2. Columns: the `0x951088` table (WAVE_TIMELINE.md 5.2), `line` per column
   with the end columns pinned to `xlo`/`xhi`. Rows: the 31-value table of
   section 3, which spends about 12 of its 31 rows on the curl (rows 3..9).
3. The ring: first/last column and row at `y = 0`, `z = rest(r)`.
4. Vertex colour: bilinear plane-0 tint by `(cf, f)` as in section 4, alpha
   from the mask rule, foam byte from the foam rule.
5. Shade: `lerp(Far, Near, RGBfalloff(cos))*2*tint/255`, add the `CubeEnv`
   reflection through `wtcnormal`, alpha `1 - Afalloff(cos)*(1 - mask)`,
   FomE blended by the foam byte. Per-beach constants from BEACHDATA columns
   46..66 and 35.
6. UVs: `u = ±TileU*x/(xhi-xlo) + scroll`, `v = TileV*rest(r)/(zhi-zlo) +
   scroll`.

**Why our wave looks like a wall** (*inferred*, not measured against our
frames). The viewer already draws the section with a 6..7 unit fold at
Teahupoo-class beaches, matching section 6, so the geometry formula is not
what is missing. The likeliest cause is capture timing: in `wphase` 0 the
render columns are shifted by `W*(1-wk)` (WAVE_TIMELINE.md section 5), and
per the review of this account the fold on screen stays 0 until `wk` is about
0.9, roughly 8 s of the ~18 s cycle (that figure is the reviewer's, not
re-measured here), so a frame taken then shows a wall in the real game too. Check the `wphase` and `k` of the frames our gfx-wave comparison
used before changing geometry. Other candidates: the camera (a view along
the face hides the throw) and the shading (without section 5's ramp and
cube map the folded rows read as one flat face).

## 9. Open questions

- Which constant register each falloff component lands in, and which pixel
  shader each pass binds (`FUN_004a82b0..83e0`, `FUN_005c6950`, the shader
  builder `FUN_00600c10`). Section 5's reading of `r6.x/y/z` follows the
  menu names; it is *inferred*.
- The per-column table at `0x90cec0` (9 f32 per column, a type 0..3 and lip
  points from `FUN_005be960`) and the three attachment objects at `0x90cd5c`
  (`FUN_005c07b0`): *inferred* to place the lip spray and tube-spit effects
  along the lip; not traced to the particle code.
- `FUN_005b7f80` (bit 4 mesh) and `FUN_005b8d20` (bit 11): not traced.
- The five material slots at `0x948180`: read but not traced. (Resolved: the
  Dark/Underwater/High/Core/Trans values, `0x684668..0x68468c`, BEACHDATA columns 20-31
  via `FUN_005c2d20`, are never read by the PC renderer; LOOK_COLUMNS.md 2.)
- `0x948dbc` is compared with a column index in `FUN_005bbf80` (mode 2) and
  with `line` (an x) in `FUN_005c0030`; one of the two readings is off. Mode 2
  is unused by the shipped beaches.

## 10. Headline figures

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| render rows equal the static 30-part sample, 0 difference, 9 files | wave2 row knots, row count; exe masses `0x684178` | none | `check_wavemesh.py` |
| plane-0 tint, alpha mask, foam weight exact, 225/225 points, 9 files | wave2 slot (planes, regions), markers 30/41/42; `.WAVE`; BEACHDATA col 35; exe `0x684534` | none | `check_wavemesh.py` |
| object transform is the identity | static initialisers `0x5b9750`, `0x5b9950`, `0x5b9990`; byte scan of the exe | none | `pe.py`, read in the binary |
| live vertex buffer equals the prediction, 1581/1581 (positions 0 difference, colour and foam bytes exact) | the dump's one-record snapshot (wave globals, wave2 columns, rows, slot plane 0); game install | none (uv offsets from the dumped vertex 0: ORACLE-FED, slopes predicted) | `check_wavemesh.py` -> `probe vertices` |
| section throw up to 7.6 Teahupoo .. 3.3 Sebastian | game install, session seed 1, no input | none (no recording) | `probe` |
