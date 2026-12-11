# WATERSURF: the water surface shader (bump, reflection, foam pass, projected shadow)

Scope: what the two water passes of the wave draw per pixel, on the path the PC game
takes when the device reports vertex and pixel shader 1.1, and how the board shadow is
rendered and combined. Everything is read from `kspsOLD.exe` (Ghidra export in
`captures/re/`, capstone on the ranges Ghidra left undefined) or measured from the beach
stashes with `tools/compare/checks/watersurf/watersurf.py`. No recordings were used.
Tags: **[C]** confirmed (read at the address given, or reproduced by the script);
**[I]** inference. Per-beach values are game data and are not copied here: run the script
(detail in `.superpowers/lane/watersurf.txt`).

Builds on WAVEMESH.md sections 2, 4, 5 (vertex record, tint, mask, foam weight, uvs) and
VISUALS.md sections 5, 6 (CubeEnv, shadow render target). Corrections to both are in
section 8.

## 0. The answer

- **[C]** Two draws per wave strip. Pass 0 binds pixel shader B (`0x6d002c`): bump frame
  on stage 0, `CubeEnv` on stage 3. Pass 1 binds pixel shader A (`0x6d0034`): the shadow
  projector on stage 0, `FomE` on stage 1 (`FUN_004a88d0`, binds at `0x4a8941..0x4a89f4`).
  **The base texture `wtc` is never bound on the shader path.** (No stash ships a `WTC`
  texture either.) The water colour is the per-vertex ramp plus the cube reflection.
- **[C]** The ripples are the cube-map reflection seen through an animated tangent-space
  normal map, `WTCNORMAL.IFL`: 110 frames `wteznormal0000..0109` on 18 beaches, 98 frames
  `wtfznormal0000..0097` on Cortes, G-Land (both), Jaws (both) and Mavericks (both). Every
  frame is a 256x256 DXT1 with no mips, in the beach's own stash (script, all 25 stashes).
- **[C]** The bump tilts the normal **only along the row tangent** (up and down the face),
  by `BumpScale * (n.x + n.y)`. The bump fades with eye distance: full strength within 26
  units, none beyond 200.
- **[C]** The sparkle is the cube map's sun. Each `CUBEENV.DDS` has one bright side face.
  Its peak luminance is 0.89 to 1.00, against a mean of 0.10 to 0.35 (Teahupoo, Sebastian,
  Pipeline; script). The reflection is **added** to the colour with weight
  `1 - BumpFalloff(cos)`.
- **[C]** **There is no specular highlight.** BEACHDATA columns 61..66 (ColorSpecular,
  SpecularFalloff, SunDirection) reach the shader constants, but neither vertex shader
  reads those registers. DrawSpecularPass (`0x6845e4`) is 0 in the file. Its only other
  writer is its debug-menu entry (`0x5c6376`, "DrawSpecularPass"); `FUN_005c4b10` does not
  set it.
- **[C]** The shadow map is drawn black: rgb 0, alpha = the intensity (1.0). The clear is
  transparent black. Pass 1 multiplies the water behind by
  `1 - 0.25 * a_shadow * max(-L.N, 0)`, so the shadow darkens the water by at most 25%.

## 1. Pass setup (`FUN_005bbbc0` wave, `FUN_005b6d40` skirt; same code)

| | pass 0 | pass 1 |
| --- | --- | --- |
| material slots (`local_124[k]`) | [1] `wtc`, [3] `wtcnormal` (the IFL itself when `0x6845ec` = 1, else its frame 0), [4] `CubeEnv` | [1] `FomE` (DrawFoamPass `0x6845d0` = 1), [4] `wtcspecular` (DrawSpecularPass = 0: null) |
| flags | `0x1001` (+`0x1000` BilinearFilter), `0x80` cube, `0x100` bump, `0x800` (`0x684578`), `0x4000000` DrawNearFar | `0x1001`, `0x10` FomE, `0x800`, `0x20000000` foam, `0x100000` (`0x684624`) |
| blend mode (material dword 14) | 2 | 2 |
| bound by `FUN_004a88d0` | stage 0 = slot 3 (bump, wrap), stage 3 = slot 4 (cube, clamp) | stage 1 = slot 1 (FomE, wrap), stage 2 = slot 4 (null), stage 0 = projector 0 (set earlier in `FUN_004a8ab0`, clamp) |
| shaders | VS `0x6d0000`, PS B | VS `0x6d0008`, PS A |

All the toggles in the table are static values. `watersurf.py` reads them; no runtime
writer of `0x6845e8`/`0x6845ec` exists in the export. **[C]**

Blend mode 2 (`FUN_005f8860` jump table `0x5f8af8`, decoded by the script) sets alpha
test off, blend on, `ADD`, `SRCALPHA`, `INVSRCALPHA`, Z-write off. `FUN_004a8ab0`
switches Z-write back on right after it (`0x4a8b66`), so both water passes write depth. The depth test function (`D3DRS_ZFUNC`) for the
water passes was not checked.
**[C]**

The shader path is taken when `GetDeviceCaps` reports `VertexShaderVersion` and
`PixelShaderVersion` both at least 1.1 (`0x5f71e2..0x5f7203` set `0xb7cf30`). **[C]**
Otherwise `FUN_004a98b0` lights the vertices on the CPU (not traced here).

## 2. Inputs

### 2.1 Vertex stream (declaration `0x632f58`, [C])

`FUN_004a98b0` stores the 19 generator dwords (WAVEMESH.md section 2) with the colour
moved ahead of the normal. The declaration then gives:

| reg | type | stored dwords | value (WAVEMESH dword) |
| --- | --- | --- | --- |
| v0 | FLOAT3 | 0..2 | position |
| v1 | D3DCOLOR | 3 | tint B,G,R + mask alpha (6) |
| v2 | FLOAT3 | 4..6 | normal N (3..5) |
| v3 | FLOAT2 | 7..8 | uv (7, 8) |
| v4 | FLOAT3 | 9..11 | (1, 0, 0), unused by both shaders |
| v5 | FLOAT3 | 12..14 | `T = (0, Y', Z') / L`, the unit tangent along increasing row (`(0,0,1)` on the ring) |
| v6 | FLOAT3 | 15..17 | N again |
| v7 | D3DCOLOR | 18 | foam byte in all four channels |

### 2.2 Constant registers (`FUN_004a7e60`, `FUN_00600ce0`, [C])

`c0 = (0, 0.5, 1, 2)`; `c1 = (765.0003, -200, 0.25, 0)`. The water block starts at
`R = 0x69c5e4`:

| reg | content | set by |
| --- | --- | --- |
| R | `(0, -0.15, 30, BumpScale)` | static initialiser `0x4a7ab0` (in the init table at `0x658430`); `.w` from BEACHDATA col 46 via `FUN_004a82a0` |
| R+1..R+3 | the rows of the transposed object matrix (`D3DXMatrixTranspose` at `0x5c829f` *[I] by shape*) | `FUN_004a8410` |
| R+5 | eye position | `FUN_004a8410` |
| R+7, R+8, R+9, R+10 | falloff scale, `(off-0.5)*scale+0.5`, min, max; components `.x` Alpha, `.y` Bump, `.z` RGB | `FUN_004a8410` (VISUALS.md 5) |
| R+11, R+12 | `2*ColorFar`, `2*ColorNear` | `FUN_004a82b0` |
| R+6, R+13, R+14, R+15 | view direction, specular falloff, specular colour | set under flag `0x8000000` only; **read by no shader** |

The wave's object matrix is the identity (WAVEMESH.md section 0), so the basis rows are
the identity and every vector below is in world space. **[I]** That rests on
`*param_2` in `FUN_004a8ab0` being that matrix (`FUN_005fd490(.., &0x949800, ..)` in
`FUN_005bbbc0`).

## 3. Pass 0: colour, bump and reflection

Vertex shader (`0x666ee8` + `0x666f78` + `0x667458`, text in the exe; [C]):

```text
E    = eye - P                     (not normalised; also passed to the pixel stage)
d    = |E|,  c = dot(E/d, N)
f_k  = clamp(c * scale_k + off'_k, min_k, max_k)     k = A, B, RGB   (off' = (off-0.5)*scale+0.5)
       (A's max is multiplied by fade(cam_y), WAVEMESH.md 5)
s    = BumpScale * clamp(30/d - 0.15, 0, 1)          (c[R].z/d + c[R].y, clamped by c0.x, c0.z)
oD0.rgb = (2Far*(1 - f_RGB) + 2Near*f_RGB) * tint    (tint = vertex colour bytes/255, 128 = 1.0)
oD0.a   = f_A * (1 - mask/255)
oD1.a   = f_B
basis   = columns (s*T, s*T, N)                      ("mul r2, v5" and "mul r3, v5": both from v5)
oT0     = uv
```

Pixel shader B (`0x667700`; [C]):

```text
n    = 2*bump(uv).rgb - 1                         (t0_bx2; DXT1, not renormalised)
N'   = s*(n.x + n.y)*T + n.z*N                    (texm3x3pad x2: basis * n)
R    = 2*N'*dot(N',E)/dot(N',N') - E              (texm3x3vspec)
rgb  = oD0.rgb + (1 - f_B) * CubeEnv(R)
a    = 1 - oD0.a  =  1 - f_A*(1 - mask)
```

`oD0` is saturated to [0,1] before the pixel stage, and the output is saturated again
(ps.1.1). **[C]** for the shader text. That the interpolators clamp is standard D3D8
behaviour, **[I]** here.

Notes for the port:

- The bump has no x component. `n.x` and `n.y` both scale the same tangent, so the
  ripples tilt the normal up and down the face only. Along the wave (x) the reflection
  does not change. That is in the shader text (`0x666f78`); do not "fix" it.
- Tilt size, measured on frame 0 of each set: `(n.x+n.y)/n.z` has rms 0.34 (wtez) and
  0.25 (wtfz), and the 5..95% range is about -0.6..0.5 and -0.45..0.39. The angle is that
  times BumpScale times the distance fade.
- Bump fade: 1 for `d <= 30/1.15 = 26.1`, linear in `1/d` down to 0 at `d = 200`.
- Reflection weight `1 - f_B` is small facing the camera and large at grazing angles,
  with the per-beach Bump falloff (BEACHDATA 53..56). It acts like a Fresnel term.
- The bump map and `FomE` share the wave's uv (`v3`): `u = 0x92bcbc*x + 0x950e28`,
  `v = 0x92bcb8*rest(r) + 0x950e2c` (WAVEMESH.md 2). See 3.1 for tiling and scroll.

### 3.1 Tiling and scroll (`FUN_005bbb30`, `FUN_005beac0`; [C])

```text
du/dx  = 0x92bcbc = TileU / (xhi - xlo)   (negated unless rw_flip 0x952a20)   TileU = 0x6842e4 (menu 0x5babbc)
dv/dz  = 0x92bcb8 = TileV / (zhi - zlo)                                       TileV = 0x6842e8 (menu 0x5babfa)
base   0x952a10 = -0x952960 * du/dx ;  0x952a14 = -0x952964 * dv/dz
speed  0x951bc0 = 0x6842bc * du/dx ;   0x951bb8 = 0x6842c0 * dv/dz            (uv per second)
ease   phase 0: speed * (Boost*(1-k) + 1) * k ;  phase 1: speed ;  phase 2: speed*(1-k)
       BoostU = 0x6841d8 (menu 0x5ba78a), BoostV = 0x6841dc (menu 0x5ba7c8); k = rw_wphase_k
vel_u  = 0x948cc0 (negated under rw_flip; + 0x92bcbc/stage_dur in stage 5), vel_v = 0x948cc4
each tick: frac_u = frac(frac_u + G_DT*vel_u)  (0x938764; +1 if negative); same for v (0x93875c)
offset 0x950e28 = 0x952a10 + frac_u ;  0x950e2c = 0x952a14 + frac_v
```

The world offset `0x938758 += G_DT*vel_u/du/dx` is the same motion in world units.
The ripple and foam pattern therefore travels with the wave at its own speed. **[C]**

### 3.2 Animation (`FUN_005c4b10`, `FUN_005f84a0`, `FUN_005fbf70`; [C] except the clock)

- `FUN_005c4b10` sets the global IFL rate `0x69c5f0` to 15.0 (`0x5c4d66`) when CubeEnv
  and wtcnormal both load (every beach). The static value is 30.
- Each scene draw computes `frame = round(rate * scene_time)` (`scene + 0x17c` ->
  `scene + 0x180`). `FUN_005fbf70` binds `frames[frame % count]` for a type-5 (IFL)
  texture. The same counter drives `FomE` (51 frames) and every other IFL in the scene.
- **NOT RESOLVED: which clock `scene + 0x17c` holds** during the ride, but narrowed.
  - `FUN_00517340` writes `G_CLOCK * (1/60)` (`FUN_005fb370`).
  - `FUN_00574810` writes the performance-counter time (`FUN_0050fee0` ->
    `FUN_004a3480`) when the mode at `+0x9c` is 2.
  - `FUN_00574810` writes `G_CLOCK` only when `0x6be139` is set. `0x6be139` is bss, and
    the file has no direct writer of it: a byte scan of `.text` finds 49 references, none
    a store; the only store nearby is the byte write to `0x6be138` at `0x5170b5`. So that
    branch (`0x5748a3`) does not run. **[C]** for the scan; an indirect write is not
    excluded.
  - That leaves two candidates: `G_CLOCK/60`, where the 110-frame loop would last 440 s,
    or the performance-counter time in mode 2, where it would last 7.33 s.
  - Port: keep the rate a setting, default `round(15 * t)` with `t` in seconds, marked
    **[I]** until LIVE_REQUEST 1.
- Filtering: min/mag linear (BilinearFilter 1), mip linear, but the frames have no mips.

## 4. Pass 1: foam and shadow

Vertex shader (`0x666ee8` + `0x666f58` + `0x66755c` + `0x667588`; [C]):

```text
oT1.xy = uv                                  (vsf_map 1)
oD1    = (c0.z, c0.z, c0.z, v7.x) = (1, 1, 1, foam/255)
oT0.xy = s0 * (dot(P, row0), dot(P, row1))   (projector 0: rows c[0xa6ad28], scale c[0xa6ad48].x)
oD0.a  = max(dot(L, -normalize(N)), c0.x) * c1.z  = 0.25 * max(-L.N, 0)   (L = c[0xa6ad2c])
oD0.rgb not written
```

Pixel shader A (`0x6676b8`; [C]):

```text
S    = shadowmap(oT0)            (stage 0: clamp, linear, TEXTURETRANSFORMFLAGS 0 -> no divide)
F    = FomE(uv)                  (stage 1: wrap)
r0   = foam * (F * (1,1,1,foam)) + (1 - foam) * (S * oD0)
```

There is no perspective divide: `D3DTSS_TEXTURETRANSFORMFLAGS` is 0 on the projector stage
(`FUN_004a8ab0`, also `FUN_005fa9a0`), and the vertex shader writes only two coordinates.
**[C]** Who fills the projector records (`0xa6ae40`, `0x44` bytes each: two rows, `L`,
the scale at `+0x30`) is **not traced**. VISUALS.md 6 gives the light camera's perspective
(fov 3.0 rad) for drawing the map; how its matrix becomes the two rows is not traced.
See LIVE_REQUEST 2.

With the shadow map's rgb = 0 (section 5), blend mode 2 gives:

```text
no foam (foam = 0):   dst' = dst * (1 - 0.25 * S.a * max(-L.N, 0))
foam = 1:             dst' = F.rgb * F.a + dst * (1 - F.a)
in between:           src.rgb = foam*F.rgb,  src.a = foam^2*F.a + (1-foam)*0.25*S.a*max(-L.N,0)
                      dst' = src.rgb*src.a + dst*(1 - src.a)
```

The foam byte is 255 on the mode-1 box and 0 elsewhere (WAVEMESH.md 4). Fractional values
occur only where the bilinear tint mix blends across the box edge. `FomE` is 128x64 DXT5,
51 frames, on 11 of 25 beaches (script). Where `FomE` is absent, the stage is null and the
foam weight is 0 (foam modes 0 and 3), so only the shadow term remains. **[I]** That this
holds on every beach without `FomE` follows from WAVEMESH.md 4's mode list.

## 5. The shadow map

- **[C]** Clear: the whole 256x256 target to (0,0,0,0), then the inner 254x254 to
  (0,0,0,0) as well, because `0x684628` = 1 (VISUALS.md 6).
- **[C]** The silhouette draw is `vtable + 0x40` of the board and the surfer. That is
  `FUN_00421550`. It sits in the slot right after `FUN_00420ef0` in each of the 24 entity
  vtables that hold `FUN_00420ef0` (e.g. `0x62e708`, `0x633968`; script). It returns with
  `ret 0x14`, which matches the 5-argument call in `FUN_005c3c00`. Taking that slot to be
  `+0x40` assumes the vtables start at `0x62e6c8` etc. **[I]** Called with `(ctx, 1.0, flags 3 | 0x100, intensity 0x6846ac, 1.0)`, it sets render
  flags `|1 |0x40 |0x2800`. The colour is `(k, k, k, intensity)`, with `k` read from
  `0x952b90` (`0x421626`). The scale is `(1,1,1,1)`, from argument 5. Then it calls
  `FUN_005fd490`.
- **[C]** `0x952b90` is bss. The file has exactly three references to it, all loads
  (`0x421626`, `0x5709d9`, `0x570a84`; script), so `k = 0`. **The silhouette is black,
  alpha = intensity = 1.0.**
- **[C]** Intensity `0x6846ac`: `FUN_005c3c00` computes it from the height fade
  (`0x5c3d5c..0x5c3dc1`), then resets it to `0x684730` = 1.0 because `0x68472c` = 1. The
  file has one reference to `0x68472c` and no writer (byte scan), so the intensity is
  always 1.0.
- **[I]** Render flag 1 forces blend mode 2 on opaque materials (`FUN_004a8ab0`,
  `FUN_005fa9a0`: `(flags & 1) && !(material & 1)` -> mode 2). The target's alpha then
  becomes about 1 where the board covers it and stays 0 elsewhere. This assumes the
  override colour multiplies the board texture, whose alpha would be about 1.
- **[C]** The 1-texel border stays (0,0,0,0) and the stage clamps, so texels outside the
  map add no shadow.
- **[C]** The `FUN_00425dd0` path (which puts the target in an object's slot 1) is gated
  by `0x684074` bit `0x40000`. The image holds `0x0003da30`, so that bit is clear. The wave
  receives the map only as projector 0 in `FUN_004a8ab0`. How the projector list
  (`param_2[5]`) gets the shadow is **[I]**: the projector system, not traced.

## 6. Bevy recipe

One custom material on the wave and skirt mesh, two draws (or one draw with the composite
below):

1. Vertex attributes: position, normal `N`, tangent `T` (row direction, section 2.1), uv,
   colour (tint rgb + mask alpha), foam weight.
2. Uniforms: `2*Near`, `2*Far`, the three falloff vec4s, BumpScale, the fade constants
   `(-0.15, 30)`, eye position, `fade(cam_y)`, bump frame index, foam frame index,
   projector rows, `L`, scale.
3. Load the frames as a texture array (110 or 98 layers, 256x256). Use repeat addressing,
   linear filtering and **no mipmaps**: DXT1 without mips gives the crisp, aliased
   sparkle. The index is `round(15*t) % count` (section 3.2).
4. Fragment, pass 0: `n = 2*tex - 1`, `N' = s*(n.x+n.y)*T + n.z*N`,
   `R = reflect(-E, normalize(N'))`. This equals the vspec formula. Sample the beach cube
   map, using the cube orientation the viewer already uses for CubeEnv. Then
   `c0 = saturate(saturate(ramp*tint) + (1 - f_B)*cube)`, `a0 = 1 - f_A*(1 - mask)`.
5. Pass 1: `a1 = foam^2*F.a + (1-foam)*0.25*S.a*max(-L.N, 0)`, `rgb1 = foam*F.rgb`.
6. One draw with premultiplied alpha:
   `out.rgb = c0*a0*(1 - a1) + rgb1*a1`, `out.a = 1 - (1 - a0)*(1 - a1)`.
   This is exact for the two src-alpha blends.
7. No specular term and no `wtc` base texture. The shadow is a 25%-max darkening, not a
   dark decal.

## 7. LIVE_REQUEST

1. **IFL clock.** At Sebastian while riding (state `0x4a`), read at each frame start for
   300 frames: `G_CLOCK 0x71c074`, `PTR 0x69c5ec`, and for the scene at `0xa54200` its
   `+0x17c` (f32) and `+0x180` (i32). Read `+0x180` again after `FUN_005f84a0` has run, if
   the rig allows it. Output CSV: `frame, clock, ptr, t17c, f180`. Expected:
   `f180 == round(15*t17c)`. The question is whether `t17c` equals `clock`, `clock/60` or
   a wall-clock time.
2. **Projector 0.** Same rig, one riding frame: 17 f32 from `0xa6ae40`, the count byte
   at `projector_list + 0x16`, the light eye offset `0x930d88..90`, the board world
   position, and 3 vertices of the wave buffer `0x90e718` with their positions. Output
   JSON. That gives `u = s*row0.P`, `v = s*row1.P` against the light camera.
3. Optional: the 256x256 shadow render target `0x952b68`, read back once, to confirm the
   alpha-only silhouette (section 5, [I] part).

## 8. Errata for other docs

- **VISUALS.md 5:** the bump distance fade is clamped to `[c0.x, c0.z] = [0, 1]`, not to
  `[c.x, c.z]` of the bump register. The template's `min`/`max` take register index `0xa6c998`
  = c0 (`FUN_004a7ca0` arguments; c0 set in `FUN_00600ce0`). The bump register holds
  `(0, -0.15, 30, BumpScale)` from the static initialiser `0x4a7ab0`, so
  `fade = clamp(30/d - 0.15, 0, 1)`.
- **VISUALS.md 6, "NOT TRACED: the silhouette colour":** it is `(0,0,0,intensity)`, from
  `FUN_00421550` (vtable `+0x40`), whose rgb comes from bss `0x952b90`, which is never
  written (section 5).
- **VISUALS.md 6, "how the wave's pixel stage combines it":** pass 1, pixel shader A, as
  projector 0. The darkening is `0.25*S.a*max(-L.N,0)` (section 4). The `FUN_00425dd0`
  path is gated by `0x684074 & 0x40000`, which is clear in the image (not `0x40000`
  of `0x6840b0`).
- **VISUALS.md 6, Bevy note:** the shadow is not a dark decal. It darkens the water by
  at most 25%.
- **WAVEMESH.md 5, the pass table:** on the shader path pass 0 binds only `wtcnormal`
  (stage 0) and `CubeEnv` (stage 3), not `wtc` (`FUN_004a88d0`, `0x4a8941..0x4a8957`).
- **WAVEMESH.md 5, "Foam = lerp(v1.a, FomE*v1, base)":** the `r0` that the foam lerps over
  is `shadowmap * oD0` (projector 0 of pass 1), not the water base colour. The water
  colour is pass 0's output, already in the frame buffer.
- **WAVEMESH.md 5, "weighted by 1 - specular falloff":** the weight is
  `1 - BumpFalloff` (`oD1.w = r6.y`), as VISUALS.md 5 already says.
- **WAVEMESH.md 9, first open question:** resolved. Pass 0 binds PS B and pass 1 binds
  PS A (`FUN_004a88d0`: `0x6d002c + 8*pass`). The falloff registers are R+7..R+10, with
  `.x` A, `.y` B, `.z` RGB (`FUN_004a7e60`).
- **REAL_TAP.md, `rw_vel 0x948cc0`:** it is in **uv units per second** (base
  `0x951bc0 = SpeedX*0x92bcbc`, `0x5bbb97`). The world-space rate is `0x948cc8 =
  0x948cc0/0x92bcbc`.

## 9. Headline figures

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| bump fade `clamp(30/d - 0.15, 0, 1)` | exe initialiser `0x4a7ab0`, `c0` in `FUN_00600ce0` | none (no recording) | `watersurf.py` (checks "bump fade constants", "c[0]...") |
| tilt only along T, `(n.x+n.y)` | exe shader text `0x666f78`, declaration `0x632f58` | none | `watersurf.py` ("vertex declaration", "bump VS uses v5") |
| bump frames 110 (wtez) / 98 (wtfz), 256x256 DXT1, no mips; tilt rms 0.34 / 0.25 | beach stashes | none | `watersurf.py` (inventory, normal statistics) |
| cube sun peak luminance 0.89..1.00 vs mean 0.10..0.35 | CUBEENV of Teahupoo, Sebastian, Pipeline | none | `watersurf.py` (CUBEENV brightness) |
| no specular term | exe: fragment-builder operands, `0x6845e4` | none | `watersurf.py` ("specular registers unused", "toggles") |
| water passes blend SRCALPHA/INVSRCALPHA, z-write on | jump table `0x5f8af8`; `0x4a8b66` read in the binary | none | `watersurf.py` ("blend mode 2") + this account |
| silhouette black, shadow darkening <= 25% | `0x952b90` refs; `c1.z = 0.25`; PS A text | none | `watersurf.py` ("0x952b90 only read", "c[0]... c[1].z") |
| IFL rate 15 (scene-time source unresolved) | `0x69c5f0`, `0x5c4d66` | none | `watersurf.py` ("IFL rate"); clock: LIVE_REQUEST 1 |

Nothing here is FITTED, and nothing is ORACLE-FED: no figure reads a recording. The
cube-map luminance and the tilt rms are statistics derived from the game textures by the
script, not values copied from the data.
