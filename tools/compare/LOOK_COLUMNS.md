# LOOK_COLUMNS: the per-row look branches (plan Tasks 30-34)

Static reading of `kspsOLD.exe` (capstone sweep of `.text` and the Ghidra export in
`captures/re/`). No live session. Rows are `BEACHDATA.DAT` rows by number; column `N` is the
dword at `0x6e9910 + 4 (N - 7) + 0x214 * row` (beachdata.rs `RECORD_FIRST_COLUMN`).
`P` is the player (`*(0x6ee5d0 + 0x140 + 4 * view)`), `C` the BEACH_CAM object (CAMERA.md).
The level word is `[*0x71bff4 + 0x268]` (LEVEL_BRANCHES.md).

Every fact marked **[C]** below is a read of the binary; `checks/look/check_look.py`
re-reads the load-bearing ones (22 facts, section 9). *Inference* is marked as such.

## 0. The answer

| task | address | what it really is | what the port does | change for the port |
| --- | --- | --- | --- | --- |
| T30 | `0x4e1902` | the duck-dive camera branch is skipped on **row 6**: no tube-point eye, no look offset; the update falls through to the tube test and the rest of the chain | `ride.rs:628` builds `duck_dive` with no row test ("not applied") | `duck_dive &= row != 6`; pass the row into `CamInputs` |
| T31 | `0x5c2d4d`, `0x5b4a87` | columns 20-34 are copied to 15 globals and a debug menu, and **nothing in the PC renderer reads them**. 27 and 29 are only rewritten by the lightning flash; 32-34 are normalised into a vector nothing reads | reads none of them | none. Do not wire 20-34 to the wave or the underwater colour |
| T32 | `0x50effd`, `0x53d285` | a **lens flare** node at the world point (36, 37, 38), built from the beach's `LENSFLARE.ENT`, with a line-of-sight test against the wave every 0.2 s, a fade, and additive camera-facing sprites | no lens flare | port section 3 |
| T33 | `0x521e56` | column 42 is **the rider's outfit**, not the shadow: it picks which rider sections are hidden and which frame of the rider's `.IFL` textures is drawn (0 = first frame, 1 = second, the `_W_` wetsuit set) | `textures.rs` resolves every `.IFL` to its first frame; all rider sections are drawn | port section 4 |
| T34a | `0x5ae2c2` | the wake's material blend is **2 (SRCALPHA / INVSRCALPHA) on row 22**, 3 (SRCALPHA / ONE, additive) elsewhere; both without depth write | `spray.rs:215` draws the wake `AlphaMode::Add` on every row | `AlphaMode::Blend` on row 22 |
| T34b | `0x5b2d2a..0x5b2f4d` | on **row 0** the scene node named `northernlights` cycles: shown 25 s, fades out over 1 s, hidden 35 s, fades in over 1 s (62 s period), linear alpha | not animated (drawn as a static mesh, `level.rs:200`) | port section 6 |

## 1. T30: row 6 and the duck-dive camera (`FUN_004e1620`, export hole)

**[C]** `0x4e1723` loads the level into `edi`. The update's branch chain (CAMERA.md 3) is:

1. `P+0x34 == 4` (prone) at `0x4e172f`;
2. **duck dive** (`0x4e18db..0x4e1905`): state `P+0x2c` is `0x47` or `0x48`, **and**
   `P+0x1848 > 0.75` (`DAT_0062e408`; the test is `fcomp` with C0|C3 clear, so equality
   fails), **and** `edi != 6` (`0x4e1902`);
3. `P+0x34 == 7` (the tube, flag `[esp+0x4f]` set at `0x4e16cb`) at `0x4e1c47`;
4. `0x4e20d2` on: airborne (`FUN_004e15d0`), steer_mode 1, riding (`P+0x460 == 0`), else.

What the duck-dive branch does on rows other than 6 (`0x4e190b..0x4e1c42`), as CAMERA.md
11.3 and 11.5 give it: the tube-point eye (`FUN_004e08f0`, WAVEDATA slot 120 scale), eased by
`4.5h`, then `off.z := -0.25` if `off.z > -0.25` (`0x4e1b80..0x4e1b95`, on the scaled offset
`C+0x328..0x330` before it is normalised), the eye pinned to the target with no spring
(jump to `0x4e1f6b`, `FUN_004df3a0`), and **`bl := 1` at `0x4e1911`**, which turns on the
look offset `K = (0, 0.3 E.y, 0.3 E.z)` at `0x4e207b` (otherwise only the tube turns it on).
The store `C+0x348 := 0.8` (`0x4e1c38`) is never used.

On row 6, `0x4e1905` jumps to `0x4e1c47`, so in a duck dive:

- the eye is **not** pinned to the tube point and there is **no z cap**;
- `bl` stays 0, so `K` eases back toward 0 through its spring `C+0x2e8` (rate 0.7) as on a
  plain riding frame;
- the camera takes whichever later branch holds: the tube branch only if `P+0x34 == 7`, else
  the airborne, steer_mode and riding tests in that order. *Inference*: in a duck dive
  `P+0x460` is 0 and `P+0x34` is not 7, so the riding branch applies (`FUN_004e2770`
  offset, spring rate `col17 * 0.667 * 1.1`). LIVE_REQUEST L1 settles it.

Camera inputs that change: the row (new input), and from it `duck_dive` (false on row 6).
Nothing else in the duck branch reads the row; the only other level reads in this function
are column 7 (`0x4e1979`, `0x4e1cd3`).

**Port today.** `crates/ksps-game/src/ride.rs:628-629` computes
`duck_dive = state in {0x47, 0x48} && P+0x1848 > 0.75` and says the row test is not applied.
`chase_cam.rs:411` then runs the tube branch for it, `chase_cam.rs:343` applies the z cap,
and the look offset follows the tube branch. On row 6 all three must be off.

## 2. T31: columns 20-34 (`FUN_005c2d20` at `0x5c2d4d`; `FUN_005b46b0` at `0x5b4a87`)

**[C]** `FUN_005c2d20(copy)`: when `copy != 0` it stores `0x80` at `0x684690` and copies the
15 columns, as 32-bit words (the parser reads them as floats, column 31 as `%d`), to:

| col | global | debug-menu name (strings in the image) |
| --- | --- | --- |
| 20, 21 | `0x684668`, `0x952b40` | Dark Scale, Dark Offset |
| 22, 23 | `0x68466c`, `0x952b44` | Dark Hi Scale, Dark Hi Offset |
| 24, 25 | `0x684670`, `0x952b48` | Underwater Scale, Underwater Offset |
| 26, 27 | `0x684674`, `0x684678` | High Scale, High Offset |
| 28, 29 | `0x68467c`, `0x684680` | Core Scale, Core Offset |
| 30, 31 | `0x684688`, `0x68468c` | Trans Scale, Trans Min |
| 32, 33, 34 | `0x948d94`, `0x948d98`, `0x948d9c` | Sun X, Sun Y, Sun Z |

The copy runs at level load (`FUN_005bafd0` passes 1 at `0x5bafd8`); the texture reload
`FUN_005c3240` passes 0 and leaves the globals alone. The static default of 32-34 (and
`0x948da0 = 1.0`) is set at `0x5c2c90`.

Who reads them (every reference in `.text`, sweep and export agree):

- `FUN_005c5920` (via the thunk `0x5c67c0` from `FUN_00573dd0`) pushes their **addresses**
  into tweak-menu items (`FUN_004eebf0`, allocated with the tag `"some_xbox_func"`). A menu
  writes them; nothing draws from them.
- **Columns 27 and 29**: `FUN_005b46b0`, the lightning flash (called from `0x5b4be6` and
  `0x5b4c16` with the names `lightning_r` / `lightning_l` and the windows (1.3, 1.7) and
  (0.9, 1.3)). During a flash it sets High Offset and Core Offset to their saved values plus
  `500 * min(u, 1 - u)` (`DAT_00684008`; `u` runs 0 -> 1 across the window) and at the end restores
  them from the row's columns 27 and 29 (`0x5b4aa4`, `0x5b4aaa`). **No other code reads
  `0x684678` or `0x684680`**, so this has no visible effect on PC. (The same function's
  terrain-light and object colour changes are outside this task.)
- **Columns 32-34**: `FUN_005c4820` (from `FUN_005c47c0`) copies them to `0x90e3f8..0x90e404`
  and normalises the first three when the squared length exceeds `1e-10`. **Nothing reads
  `0x90e3f8..0x90e404`.**
- Columns 20-26, 28, 30, 31 and the `0x80` at `0x684690`: written only.

So on PC the wave's and the underwater view's colours do not depend on columns 20-34 at all.
The wave colour comes from WAVEMESH.md 4-5 (palette, falloffs, columns 47-60); the
underwater tint from the level's own meshes and lights (UNDERWATER.md 6.2). *Inference*:
these columns drive a console build's wave shader that the PC renderer does not have.

**Port today.** `crates/ksps-game/src/look/` reads none of columns 20-34. No change; the
`// TUNED` palette constants in `gamemesh.rs` and `water.rs` are not stand-ins for them.

## 3. T32: the lens flare (columns 36-38)

### 3.1 Creation (`FUN_0050e2b0`, `0x50efd9..0x50f2c0`, at session setup)

**[C]** All of these must hold:

- `[*0x71bff4 + 0xdc] != 2` (`0x50efdf`; *inference*: a session-type field);
- the byte `[*0x71bea8 + 0x56] != 0` (`0x50eff2`; *inference*: a display option; no
  writer found by the sweep, LIVE_REQUEST L2);
- at least one of columns 36, 37, 38 is non-zero (`0x50f042..0x50f06f`).

Then it loads `levels\<column 1>\ENTITIES\lensflare.ent` (the beach stash's `LENSFLARE.ENT`),
constructs a 0x2ec-byte flare node named `LENSFLARE` (`FUN_0053ca80`, vtable `0x639220`),
adds it to the scene (`FUN_00529790`, `FUN_0055d690`) and sets its local translation
(`+0x3c, +0x40, +0x44`) to **(col 36, col 37, col 38)** (`0x50f216..0x50f223`), then
updates its world matrix from its parent. *Inference*: the parent is the scene root with an
identity transform, so the flare sits at the columns' point in world space (the occlusion
test below uses the raw columns, which agrees). The columns are a point thousands of units
away, not a direction (VISUALS.md 4.4).

**RNG.** `FUN_0053c960` (`+0x2e4 = rand15 * 6.1037e-6`) and the parser's end (`0x53cfb2`:
`+0x2e4 = rand15 * losfreq / 32767`) each step the shared LCG at `*0x6ed9b8`
(`x = x * 0x41c64e6d + 0x3039`, `rand15 = (x >> 16) & 0x7fff`). A row that builds a flare
consumes **two draws** at session setup.

### 3.2 The file (`FUN_0053ca80`)

Tokens (whitespace separated, `//` comments): a header, then until `chunkend`:

| key | field | default (`FUN_0053c960`) |
| --- | --- | --- |
| `speed f` | `+0x1f0` fade rate, per second | none (every shipped file sets it) |
| `losfreq f` | `+0x2e8` line-of-sight period, s | **0.2** (no shipped file sets it) |
| `farrange f` | `+0x1f4` | none (every shipped file sets it) |
| `nflares n` | `+0x200`; more than 8 is an error | 0 |
| `lensflare`, `node x` | accepted and skipped | |

`nflares` is followed by `n` blocks `flare ... chunkend`, each filling a 28-byte record at
`this + 0x204 + 28 i`: `offset f` (`+0`), `size f` (`+4`), `texture name` (`+8`, an object
from `FUN_005399e0` / `FUN_00539b10`), `color r g b` (`+0xc..+0x14`); `+0x18` is fixed at
**0.5** (the record's alpha, from the initialiser at `0x53cad8`; no key sets it). Defaults:
offset 0, size 0, colour (1, 1, 1). Each texture's material gets blend mode **3**
(`FUN_0053a0f0(3)` at `0x53ce37`: SRCALPHA / ONE, no depth write, sorted). Measured
(`check_look.py --data`): 20 stashes carry the file; at most 6 flares; 7 colour components
exceed 0.5.

### 3.3 Update, every frame (vtable slot `+0x38`, `0x53d400`, argument `dt`)

```
acc += fmod(dt, losfreq)                                  (+0x2e4; fmod at 0x60862a)
if acc >= losfreq:
    target = (not occluded()) and zone(P_view) != 9 ? 1 : 0   (+0x1fc; zone = P+0xdb4, 9 = tube)
    acc -= losfreq
I += clamp(target - I, -dt * speed, +dt * speed)          (+0x1f8)
mark the node drawable (vtable +0x78(1): bit 0x20000 of +0x70)
```

`P_view` is `*(0x6ee5d0 + 0x140 + 4 * [*0x71bff4 + 0xe8])`. `I` and `target` start at 0, so a
flare appears no sooner than its first check (a random fraction of `losfreq` in). The block
at `0x53d403..0x53d49f` (a counter at `0x71b4c4` every 210 calls rebuilding `0x6a7084` from
`0x6a6088`) does not touch the flare; *inference*: an unrelated check inlined here (the
camera update has the same kind at `0x4e163a`). The port can leave it out.

### 3.4 Occlusion, `FUN_0053d220` (true = hidden)

```
S = (col36, col37, col38);   if S == 0: return true
cam = translation of the session camera node *( *0x71bff4 + 0xb4 + 4 * [*0x71bff4 + 0xe8] ) + 0x3c
D = S - cam;  if |D|^2 > 1e-10: D = D / |D|
t = (M(0x2e).z - cam.z) / D.z                  (M(k) = marker point 0x952270 + 32k, x/y/z at +0/+4/+8)
X = cam.x + t D.x;   Y = cam.y + t D.y
return Y < M(0x2e).y  and  X strictly between M(0x2c).x and M(0x2d).z   (either order)
```

The three markers' static parameters (column, row), from the initialiser's calls to
`FUN_005b9fd0` at `0x5b9eb7`, `0x5b9ecb`, `0x5b9edf` (row pushed first, column last):
`0x2c` = (1.0, 9.0), `0x2d` = (13.0, 9.0), `0x2e` = (10.0, 9.0). **[C]**, read for the port
(`look/flare.rs` `M_2C..M_2E`); the same call pattern gives `0x28` = (4.6, 9.0), which the
chase camera already uses.

The line toward the sun is cut by the plane `z = M(0x2e).z`; the flare is hidden when the cut
point is under the marker's height and inside the x window. **The window's second bound is
`M(0x2d)`'s z (`[eax+8]` at `0x53d260`), not its x.** *Inference*: a slip in the original;
the port must use it as read. No guard on `t < 0` or `D.z = 0`.

### 3.5 Draw (vtable slot `+0x3c`, `0x53d9f0`), only when `I > 0`

`I` only gates the draw; it does not scale anything. With the render camera
`Cam = *0x6eebb0` (position `+8..+0x10`, forward `F` at `+0x20..+0x28`) and the node's world
position `P = *(this+0x4c) + 0x30`:

```
V = P - Cam.pos;   d = dot(F, V);   c = d / (|F| |V|)        (c: cosine off the view axis)
(d is the raw dot product, 0x53dad9 stores it before the divisions; only c divides by |F|.
 They agree when F is a unit vector, *inference* for the render camera's forward.)
skip if d <= 0.2  or  d >= farrange + 1
b   = c > 0.5 ? (pow(11, 2c - 1) - 1) * 0.2 : 0              (size gain; 2.0 on axis)
f   = max(0, 1 - 4 (1 - c))                                   (colour gain; 0 below c = 0.75)
k   = 0.201 / d                                               (pull to just past the near plane)
rot = cos(c)  (radians; the same for every element)
Q   = Cam.pos + F d                                           (the view axis at the flare's depth)
for each record i:
    E      = P + offset_i (Q - P)                             (along the line from the sun through the centre)
    centre = Cam.pos + k (E - Cam.pos)
    w = h  = (offset_i + 1) size_i k b
    colour = trunc(255 f (r_i, g_i, b_i, 0.5))                (R, G, B, A; __ftol truncates)
    one quad, FUN_0053d580(1, record, texture_i)
```

`FUN_0053d580` draws a camera-facing quad of extents `w`, `h` along the view's axes rotated
by `rot` (*inference*: half-extents, from its `±a ± b` corner sums), uv corners (0,1), (0,0),
(1,1), (1,0), through `FUN_005c68f0(4, texture + 4)`, i.e. the texture's material, blend 3.
Its vertex colour is packed as `(A << 25) | (B << 17) | (G << 9) | (R << 1)` (`0x53d6e1..
0x53d710`): read as a D3DCOLOR that is red and blue **swapped** and every channel **doubled**
(a channel at or above 128 wraps, its ninth bit landing in the next channel's low bit). Other
callers of the same vertex emitter (`FUN_0053b320`, the wake) pass a D3DCOLOR unchanged.
How it looks on screen is LIVE_REQUEST L2.

So the flare is drawn only within about 41 degrees of the view axis (`c > 0.75`), and grows
and brightens toward the centre.

**Port today.** No lens flare anywhere in `crates/ksps-game/src/look/` (`sky.rs` has none).

## 4. T33: column 42 is the rider's outfit (`FUN_00520bf0` at `0x521e40..0x521ffb`)

**[C]** After the rider model and its `shadow` mesh are loaded (the shadow load at
`FUN_0051fb90(... "shadow" ...)` is unconditional), with `R` the rider entity (`edi`):

```
v = [*0x71bea8 + 0x190];  if v == -1: v = col42[row]          (0x521e40..0x521e66)
mesh = R->vtbl[0x138]()                                         (the entity's model)
if v == 0:  hide sections whose material id (+0xcc) is 0x5c, 0x5d
            frame := 0   (only if [session + 0x29c + slot] == 0 and surfer field != 0)
if v == 1:  hide sections whose material id is 0x63, 0x5f, 0x5e
            frame := 1   (same condition)
```

- "Hide" is `R+0x8c |= 1 << index` with `index = FUN_005fd8a0(mesh, id)` (the first section
  whose material `+0xcc` equals `id`). The draw (`FUN_00420ef0`) passes `R+0x8c` with flag
  `0x200`, and `FUN_005fd490` skips section `i` when bit `i` is set. Two quirks, as read: an
  index of 0 is treated as not found (never hidden), and not found (-1) sets bit 31.
- "frame" is `R+0x90`. The entity constructor sets it to **-1** (`0x41c3f4`). The draw
  (`FUN_00420ef0`) passes it with flag `0x80` **only when it is >= 0** (`test; jl` at
  `0x421057..0x421059`); `FUN_005fa2e0` then puts it in `0xb7cf8c`, and a type-5 texture
  (an `.IFL` list) binds frame `0xb7cf8c mod count` (`0x5fbf97`, `0x5ff818`). Without flag
  `0x80` the frame is the global IFL clock (`[*0x69c5ec + 0x180]`). So when the surfer-field
  or alternate-model condition fails, `R+0x90` stays -1 and the rider's `.IFL` textures
  **run on the global clock** (cycling through their frames), not frame 0. The shipped rider
  `.IFL`s list a `_T_` then a `_W_` texture (`textures.rs:15-18`), so 1 is the wetsuit set.
- The surfer field is the dword at `0x66a5a8 + 0x28c s` (filled at load; the surfer table,
  LIVE_NOTES.md); `[session + 0x29c + slot]` is the alternate-model flag that
  `FUN_005152e0` sets in a career mode. `FUN_005228f0` (`0x523bf5`, the other riders) does
  the same without the two conditions.
- `0x50e763` (`FUN_0050e2b0`, case `0xe` of its setup switch) uses column 42 to pick the alternate model
  name for the background riders (`FUN_005152e0(1, col42 != 0)`); not in free surf.

Rows where column 42 is 1 get the second outfit; the others the first, provided the
condition holds (else the global clock, above).

**Port today.** `textures.rs:173` resolves every `.IFL` to its first frame, so every row
shows frame 0; all rider sections are drawn; `look/shadow.rs` correctly has no column-42
case. Port: per row, pick IFL frame `v` for the rider's type-5 textures when the condition
holds, else run them on the global IFL clock (`wave.rs:781`, rate 15), and drop the
sections whose material id is in the row's hide list (the ids are the model file's
per-section material ids, `+0xcc` of the engine material). LIVE_REQUEST L3 for `R+0x8c`,
`R+0x90` (including its value at spawn when the condition fails) and the override.

## 5. T34a: the wake's blend on row 22 (`FUN_005ae1f0`, `0x5ae2ba..0x5ae2c9`)

**[C]** The wake's material (224 bytes on the stack, flags `0x1011`, texture `0x94967c`)
gets `+0x38 = (row != 22) + 2`. `FUN_005c68f0 -> FUN_005fefb0` copies the material into the
draw section, and the section's draw `FUN_005fa9a0` passes `+0x38` to the blend setter
`FUN_005f8860` (jump table `0x5f8af8`) unless the frame's flag 1 is set on a material
without bit 0 (the wake has bit 0). The two cases set the same D3D states except the
destination factor:

| mode | ALPHATESTENABLE | ALPHABLENDENABLE | BLENDOP | SRCBLEND | DESTBLEND | ZWRITEENABLE |
| --- | --- | --- | --- | --- | --- | --- |
| 2 (row 22) | 0 | 1 | ADD | SRCALPHA | **INVSRCALPHA** | 0 |
| 3 (other rows) | 0 | 1 | ADD | SRCALPHA | **ONE** | 0 |

The vertex colour is `alpha << 24 | 0xffffff` (white), so on row 22 the wake is a white
translucent trail that can lighten and **cover** what is under it, where elsewhere it only
adds light. Everything else about the wake (VISUALS.md 3) is the same on every row.

**Port today.** `look/spray.rs:215` makes the wake material `AlphaMode::Add` on every row.
Row 22 needs `AlphaMode::Blend` (depth write off, as Bevy's blend does).

## 6. T34b: the row-0 sky node (`FUN_005b2790`, `0x5b2d2a..0x5b2f5d`)

**[C]** Each frame of the effects update on row 0:

```
once per process (mask 0x1, bit 0, of 0x949658):  t := 25.0          (DAT_00683fd0)
find the first scene entity whose name equals "northernlights" (_stricmp, 0x60a640;
     entities from *(0x6ee5d0)+0x88..+0x8c, each visited once per frame via +0xd0)
if found, by state s (0x683fd8, initial 1 in the image):
  s 0: t >= 0: colour = (alpha trunc(255 (1 - t)), rgb ffffff)
       t <  0: colour = 0xffffffff; s := 1; t := 25.0
  s 1: t <  0: s := 2; t := 1.0
  s 2: t >= 0: colour = (alpha trunc(255 t), rgb ffffff)
       t <  0: hide (vtbl+0xac(0)); colour = 0x00ffffff; s := 3; t := 35.0  (DAT_00683fd4)
  s 3: t <  0: show (vtbl+0xac(1)); s := 0; t := 1.0
t -= step                                                      (0x71c078, the game step, even if not found)
```

Timeline from the first row-0 frame: shown at its loaded colour for 25 s, alpha 255 -> 0
linearly over 1 s, inactive (not drawn) for 35 s, active again with alpha 0 -> 255 over
1 s, then `0xffffffff` and 25 s shown again: a **62 s cycle**. `t` is tested before it is
stepped, so each phase lasts its length plus up to one frame. The colour is the entity
colour `+0x1cc` (VISUALS.md 7.1): `FUN_00420ef0` turns a colour other than `0xffffffff`
into a tint (r, g, b, a) / 255 and sets render flag 1, so the fade multiplies the node's
alpha, and a material without bit 0 is then drawn in mode 2 (alpha blend). "Hide" and
"show" are the entity's active bit (OBJECTS.md 2.3).

Nothing resets `s`, `t` or the once-bit: they persist for the process. Leaving row 0 freezes
the cycle; coming back resumes it; only the first visit sets `t = 25`.

**Port today.** No code reads these; `level.rs:200` mentions the node only in the material
classification. Port: drive the node's alpha and visibility by the cycle above, from the
game step; keep the state across rides of row 0.

## 7. Port differences, by file

| file:line | today | should be |
| --- | --- | --- |
| `crates/ksps-game/src/ride.rs:628-629` | `duck_dive` ignores the row | `&& row != 6` (row passed in) |
| `crates/ksps-game/src/chase_cam.rs:192-194, 343, 411, 445` | duck dive runs the tube eye, z cap and look offset | unchanged; they follow `duck_dive` |
| `crates/ksps-game/src/look/` (wave, water) | no columns 20-34 | unchanged (the PC does not use them) |
| `crates/ksps-game/src/look/sky.rs` | no lens flare | section 3 (`LENSFLARE.ENT`, node at 36-38, 0.2 s LOS on markers `0x2c..0x2e`, fade `speed`, additive sprites) |
| `crates/ksps-game/src/textures.rs:173` | `.IFL` -> first frame | the rider's `.IFL`: frame = column 42 (or the override) when the surfer field is non-zero and the alternate-model flag is clear; otherwise the global IFL clock (`R+0x90` = -1, `0x41c3f4`, gate `0x421059`) |
| rider mesh build | every section drawn | hide material ids `{0x5c, 0x5d}` (col 42 = 0) or `{0x63, 0x5f, 0x5e}` (col 42 = 1) |
| `crates/ksps-game/src/look/spray.rs:215` | wake `AlphaMode::Add` everywhere | `AlphaMode::Blend` on row 22 |
| `crates/ksps-game/src/level.rs` (row 0 sky) | `northernlights` static | the 62 s cycle of section 6 |

## 8. Live requests

- **L1 (T30).** Row 6, a duck dive (state `0x47`/`0x48` with `P+0x1848 > 0.75`), every
  frame: `P+0x34`, `P+0x460`, `P+0x45c`, `P+0xd14`, `C+0x348`, the camera eye. Expect
  `P+0x460 == 0` and `C+0x348` = the beach rate (riding branch). Output: CSV per frame.
- **L2 (T32).** A row with non-zero columns 36-38, free surf: the byte `[*0x71bea8 + 0x56]`,
  `[*0x71bff4 + 0xdc]`, and on the node `*0x6ee568`: `+0x1f0`, `+0x1f4`, `+0x1f8`, `+0x1fc`,
  `+0x200`, `+0x2e4`, `+0x2e8`, and `*(+0x4c) + 0x30..0x38` (world position; expect the
  columns). One screenshot with a non-grey flare element in view, to settle the red/blue
  swap of section 3.5. Output: one line of values per frame for 2 s, plus the PNG.
- **L3 (T33).** One row with column 42 = 0 and one with 1, after spawn: the rider entity's
  `+0x8c` and `+0x90`, `[*0x71bea8 + 0x190]`, and the dword `0x66a5a8 + 0x28c s` for the
  chosen surfer `s`; also `R+0x90` at spawn on a surfer whose field is 0 (expect -1, the
  global-clock case). Output: one line per row.
- **L4 (T34b).** Row 0, 70 s from the first frame: per frame `0x683fd8`, `0x950ec4`, the
  `northernlights` entity's `+0x1cc` and its active bit (`+0x70` bit 9). Output: CSV.

## 9. Headline figures: provenance

All are static reads; no figure comes from a recording, so none is ORACLE-FED.
`python tools/compare/checks/look/check_look.py [--data]` reproduces each (detail in
`.superpowers/lane/look_check.txt`).

| figure | inputs from N | inputs from N+1 | reproduced by |
| --- | --- | --- | --- |
| row 6 skips the duck-dive branch (`cmp edi, 6` at `0x4e1902`, threshold 0.75) | binary | none | check_look.py, fact T30 |
| columns 20-34: every reference is the copy, the menu, the lightning flash (27, 29) or the sun normaliser (32-34); the normalised sun is never read | binary | none | check_look.py, facts T31 (7: references, loads, base+offset sites, data pointers) |
| flare: columns 36-38 read only at creation and in the occlusion test; markers `0x2c..0x2e`; constants 0.5, 0.2, 0.201, 4, 255, 11; losfreq 0.2; blend 3; zone 9 | binary | none | check_look.py, facts T32 (6) |
| 20 shipped `LENSFLARE.ENT`; none sets `losfreq`; at most 6 flares; 7 components > 0.5 | install stashes | none | check_look.py --data |
| column 42 hide lists `{0x5c, 0x5d}` / `{0x63, 0x5f, 0x5e}`, override at `+0x190`, frame via flag `0x80` | binary | none | check_look.py, facts T33 (3) |
| wake blend `(row != 22) + 2`; mode 2 = SRCALPHA/INVSRCALPHA, mode 3 = SRCALPHA/ONE | binary | none | check_look.py, facts T34 |
| row-0 cycle 25 s / 1 s / 35 s / 1 s, initial state 1, never reset | binary | none | check_look.py, facts T34 |
