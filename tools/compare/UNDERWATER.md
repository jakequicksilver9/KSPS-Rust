# UNDERWATER: the view under the water after a wipe-out

Free-surf gameplay only. Everything here is read from `kspsOLD.exe` (decompilation and
disassembly in `captures/re/`, plus capstone on addresses Ghidra left unanalysed), from the
shipped level data (read in place, nothing copied), or measured on the recordings by
`tools/compare/checks/underwater/check_underwater.py` (a detached Cargo probe on
`ksps-formats`, `checks/underwater/probe/`). Anything else is marked *inference*. Nothing is
FITTED. The camera rules themselves are WIPEBODY.md section 5; this account adds what the
picture holds once the camera is under the surface.

Recordings (all with a `view` region and screenshots):

| group | file | wipe-outs |
| --- | --- | --- |
| G | `captures/live/wipe-goofy/sebastian/wipe_goofy_seb.snap` (goofy rider) | 7 whole + 1 begun before rec 0 |
| T | `captures/live/camera/sebastian/plan8_camera_seb.snap` | 5 whole + 1 begun before rec 0 |
| L | `captures/live/camera-left/teahupoo/camera_left_tea.snap` (a left) | 1 begun before rec 0 |

## 0. The answer

1. **There is no underwater mode or timer.** Every rendered frame, per camera, the render
   pass asks the wave for the water height at the camera's eye; the camera is *under water*
   when `eye.y - water < 0.2` (and the rider's pelvis is no longer in the air). Everything
   below hangs off that one per-camera flag. In a wipe-out the flag comes on 5 to 7 frames
   after `wipe_phase` reaches 4, when WIPEOUT_CAM_2's spring has carried the eye down to
   its `water - 0.8` target, and stays on until the respawn (section 1).
2. **The camera keeps aiming at the pelvis bone** (WIPEOUT_CAM_2, unchanged; WIPEBODY.md 5).
   Under water: target = pelvis + 3.5 along the frozen flat direction, y = water at the
   previous eye - 0.8 and never higher than before, spring rate 1.8, look at the bone. No
   FOV change (section 2).
3. **The fish are three ribbon meshes of alpha-blended cards** whose fish-school texture
   scrolls along the ribbon at 0.8 texture widths per second. They are a level entity that
   follows the camera in x/z, and they are shown only while the camera is under water.
   No spawning, no schooling logic, no lifetime (section 4).
4. **The bubbles are a particle emitter pinned to the rider's spine bone** (about 21 to 30
   bubbles a second, rising 1.4 to 2.0 per second, living 3.2 to 4.0 s, moving with the
   bone), shown only while the camera is under water. A second set of 4 x 150 slow
   drifting motes fills the water (section 5).
5. **There is no fog under water.** The tint comes from a textured shell around the eye
   (teal, 63 % opaque looking up, clear looking down), a camera-centred wall ring 51 units
   out, a scrolling sea floor with an animated caustics layer, additive light shafts, the
   per-beach underwater ambient colour on lit objects, and the water surface drawn from
   below with a different material. All colours are per beach, in the level's own
   textures and one BEACHDATA column (section 6).

## 1. When the underwater view starts and ends

### 1.1 The test, `FUN_005b6230(cam)` (called by `FUN_005b5cd0`)

`FUN_005b5cd0(cam)` is called from the two render functions (`FUN_0050c740`,
`FUN_0050ca00`) that also run the world draw `FUN_00526c90`; it copies the drawn camera
entity's position `*(*(*0x71b80c + 0x10) + 0xb4 + 4 cam) + 0x3c..0x44` (the view eye; the
camera README's cams.bin note) to `0x9529e8..f0` and calls `FUN_005b6230(cam)`:

```
p      = (eye.x, eye.y + 0x9529f4, eye.z)          0x9529f4: .bss, never written: 0
water  = 0                       if eye.x/z is outside the wave's box 0x6840b4..c0
       = y of the surface query  FUN_005c0cd0 at p (retried once if it fails)
depth  = p.y - water             stored at 0x92c018[cam]          (0x5b643c)
flag   = depth < 0.2             0x948d70[cam]  (DAT_0068402c = 0.2, 0x5b6443)
flag  := 0 if *(byte*)*0x71bff4 == 0 and P+0x1910 != 0           (FUN_005b6480)
```

`P+0x1910` is `pelvis_in_air` (FIELD_MAP.md): set at the crash, cleared when the pelvis
point enters the water. So while the rider is still flying the view cannot go under, even
if the eye dips. The query's request (flags 0, 8 or 0xc depending on the first byte of
`*0x71bff4` and a warm-start byte `0x684060`; the per-camera record `0x951710 + 0x21c cam`;
a block `{2.0, 7.0}`) is not the camera's (`FUN_005c25d0`) and is not reproduced; the probe
uses the camera's cold query (WIPEBODY.md 4) as a stand-in and the clamp cross-check below
shows it is the same water to 0.007.

There is **no timer and no state**: the flag is recomputed every rendered frame from the
eye. `FUN_005b5bf0(cam)` returns it, gated by `FUN_004ec670`/`FUN_004700f0` (game mode).
Its readers (all read here): the underwater set's visibility (section 3), the world draw's
scene split (section 3.3), the rider bubbles and motes (section 5), the object ambient
(section 6.3), the lip spray tint (`FUN_005b4f70`), the wave's draw flags and material
(section 6.4), and the underwater sound filter (`FUN_004fa960`, sounds 0x50 and 0x5f; not
graphics).

### 1.2 In a wipe-out (measured)

WIPEOUT_CAM_2 holds the eye at `water + 1` until `wipe_phase` 4, then springs it to
`water - 0.8` (WIPEBODY.md 5). The test above, evaluated by the probe from record N alone:

| | G (7 whole) | T (5 whole) |
| --- | --- | --- |
| crash to `pelvis_in_air` clearing | 12..16 records | 5..42 |
| crash to `wipe_phase` 4 | 30..34 | 25..60 |
| phase 4 to the flag | **5..7** | **5..6** |
| depth at the first flag record | 0.05..0.18 | 0.04..0.14 |
| deepest eye (below the water at it) | 2.8..3.9 | 2.7..4.0 |
| flag off again before the run ends | 0 | 0 |
| flag on before phase 4 | 0 | 0 |
| flag on the first record after the run (respawn) | 0 | 0 |

So the underwater view lasts from about 0.1 s after phase 4 to the respawn, about 3.1 s
(G: 186..190 of the 224..228 wiped records, from the run table; seconds assume one record
per 1/60 s frame, *inference*). `pelvis_in_air` never decided it in these
recordings: while it was set the eye was 0.7 or more above the water. The view leaves the
water only at the respawn, when the manager hands back BEACH_CAM above the surface
(CAMERA.md 6); the first record after every run is above (depth >= 0.2).

## 2. The camera under water

WIPEOUT_CAM_2 (`FUN_004e3bc0`) is the only camera on every mode-3 record (G's README:
`mgr_name` on all 1806). WIPEBODY.md section 5 is complete and is not repeated; in short,
per update with `e'` the previous eye, `B` the `BIP01 PELVIS` bone, `W` the camera's query
at `e'`:

| | phases 0..3 (above) | phases 4/5 (under) |
| --- | --- | --- |
| x/z target | held crash eye, pushed to 3.0 from `B` | `B + 3.5 dir`, `dir` frozen at the last phase-0..3 update |
| y target | `W + 1.0` | `W - 0.8` |
| clamp | `y = min(y, +0x2e0)`; `+0x2e0 := y` (both) | same: the eye never rises |
| spring | `FUN_004df3e0(t, h, 1.2, 1e6)` | rate `1.2 * 1.5 = 1.8` |
| look | `B` | `B` |

- **It keeps aiming at the surfer.** Measured: the view's look passes through the
  recorded pelvis (camera.csv `pelvis_*`, which the recorder reads from the bone the
  camera reads, including the goofy `+0x50` branch) to **0.0006 deg** on all 1552 phase-4/5
  records of G and 0.0005 deg on L's 125. Phases 0..3: p50 0.0002, max 3.3 deg (blends;
  WIPEBODY.md 2.3).
- **FOV does not change.** `FUN_004e3bc0` writes no projection; the projection is built
  in the world draw from global values (`FUN_00526c90`, `0x67bc94`, `0x66a25c`). Measured:
  m00 1.3764, m11 1.8352 on every record of G, T and L, wiped or not (vertical FOV
  2 atan(1/1.8352) = 57.2 deg, horizontal 72.0 deg).
## 3. The underwater set: what becomes visible

### 3.1 Which entities (`FUN_005b58c0`, at level load)

The loader finds level entities by name and keeps six of them:

| global | entity name | how it is found |
| --- | --- | --- |
| `0x9529d0` | BEACHDATA name column 5 (the floor; same name on every beach) | `0x6e98d0 + 0x214 level` |
| `0x9529d4` | BEACHDATA name column 6 (the wall ring; "capsule entity") | `0x6e98f0 + 0x214 level` |
| `0x9529d8` | the floor's ceiling | string `0x684824` |
| `0x9529dc` | the camera capsule | string `0x684814` |
| `0x9529e0` | the light shafts | string `0x684808` |
| `0x9529e4` | the fish | string `0x684800` |

Then it walks the name list at `0x684030` (floor, wall, ceiling, capsule, shafts, fish,
algae, bubbles, caustics, earth) and sets byte `+0x1e8 := 1` on every entity it finds:
that byte marks an entity as part of the underwater scene (section 3.3). The floor's
position is copied to the scroll point `0x951b48..50` (section 3.4).

### 3.2 Each frame (`FUN_005b5cd0`, render flags `0x684074 = 0x3da30` in the image)

| entity | placed | visible |
| --- | --- | --- |
| floor | at the scroll point (section 3.4) | always (not toggled) |
| wall ring | not moved here (camera-centred as a "sky" entity, 3.5) | always (bit `0x400` clear: `+0xac(1)`) |
| ceiling | not moved | never (bit `0x20` set: `+0xac(0)`) |
| camera capsule | at the eye, `+0x3c..0x44` copied each frame | only under water (bit `0x1000`) |
| light shafts | camera-centred (3.5) | only under water (bit `0x4000`) |
| fish | camera-centred (3.5) | only under water (bit `0x8000`) |

The wall ring also gets, above water / under water (bits `0x200`, `0x800`): its meshes'
bounding sphere set to centre (0, -10, 0), radius 150000 / 50000 (`FUN_00425c40`, writing
mesh `+0x30..+0x40`, which `FUN_005fd490` reads as the cull sphere: so it is never culled),
and an entity sort offset `+0x130` of -50000 / 0 with its enable byte `+0x12c` 1 / 0
(`FUN_00425df0`; `FUN_00420ef0` passes it to the draw as flag `0x400`, value at `+0x34`).
That the offset moves the wall in the transparent sort is *inference* (the consumer of
flag `0x400` was not found).

### 3.3 The scene split (`FUN_00526c90`; VISUALS.md 8.2)

Per region the world draw takes the flag. **Above water** it opens a child scene and draws
every visible entity whose `+0x1e8` differs from the flag (the underwater set) into it,
closes it, then draws the rest (`+0x1e8` 0) into the parent with the wave last: the floor
and wall are drawn first, seen through the translucent water. **Under water** there is no
child scene: entities whose byte differs (the above-water world) and then those that match
(the underwater set) all go to one scene, the wave last.

### 3.4 The floor's scroll (`FUN_005b6510`, per camera per frame from `FUN_005b64e0`)

```
v      = rider node velocity (node vtable +0xf4)     if the camera's player is in mode 3
       = wind (FUN_005c1d80) * 6, x and z only        otherwise
vel    = 0x952a04 * vel + 0x950e30 * v,  y := 0       0x952a04: .bss, never written: 0;
                                                      0x950e30 = 1 - 0x952a04 = 1 (0x5b64c0)
pos.xz += dt * vel.xz                                 bits 0x10000, 0x20000 set
pos.x, pos.z wrap from > 100 to -100, from < -100 to 100   (DAT_00684024/28)
```

So the floor slides with the rider's node while wiped (the rider does not move over it)
and with the wind otherwise, jumping by 200 when it wraps. That vtable `+0xf4` is the
node's velocity is *inference*.

### 3.5 "Sky" entities follow the camera (`0x51a280`)

Three of the set are typed `sky` in their entity files (fish, light shafts, wall ring; also
each beach's sun glow). Their class (`FUN_0052c0b0`, type 0xf, vtable `0x638c00`) overrides
the draw (slot `+0x3c`, `0x51a280`) to set its translation to **(camera x, own y, camera z)**
before drawing (camera = `*(*(*0x71b80c + 0x10) + 0x4c) + 0x4c + 0x30`). So these are
centred on the eye horizontally and keep their authored height. (Without this the fish
would be behind the camera: the recorded underwater eyes are at x 48..59 and the fish
mesh spans x -18..28 around its origin.)

## 4. The fish

- **What**: one level entity per beach (19 of the 25 beach stashes place it; not the two
  big-wave levels of one break, the open-sea, indoor, Cortes or Cosmos levels). Its mesh is **3 ribbons of 22 quads (44
  triangles)**, 132 triangles, 180 vertices, spanning about x -18..28, y -13..-5, z -31..22
  around the entity (one beach places it at y -11.7; one beach's ribbons sit at y -25..-17).
  Texture: a 128 x 128 fish-school image with alpha, blend 2 (alpha), material flags
  `0x209413` (bit `0x200000`: uv scroll), vertex colour alpha 0x33 (20 %).
- **How many fish**: whatever the texture paints; the screenshots show a few dozen small
  fish per ribbon. There are no fish objects.
- **Spawn / lifetime**: none; the entity exists from level load and is shown or hidden
  each frame (3.2).
- **Movement**: the material scrolls its texture at **0.8 u/s, 0 v/s** (material `+0xd8`,
  `+0xdc`; VISUALS.md 4.1 for the flag) while the ribbons' u runs -0.5..1.5: the fish swim
  along the ribbons. The whole set moves with the camera in x/z (3.5). No schooling logic.
- **Placement in view**: camera-relative x/z, world y about -13..-5, so they sit 5..13 below
  the surface around the eye; with the camera looking down 40..45 deg they appear across
  the top of the picture (shots 7438, 9838 of G; 1086451 of T).

## 5. The bubbles

### 5.1 The rider's bubbles (`FUN_005b2790`, the effects update)

- **Entity**: loaded at level start from the common stash's item folder (bubbles) by
  `FUN_005b0640` (`0x90e0bc`), hidden. Its file is the older "PARTICLE" form, so it becomes
  a particle-system entity (type table `0x65d698` index 5, `FUN_005247f0`, class vtable
  `0x639f20`, parser `FUN_005479d0`).
- **Shown** when the camera is under water **and** `0x948f48 != 0` **and** not split
  screen with the second view. Then every frame it is moved to the translation of the
  **`BIP01 SPINE` bone** (`0x684a1c`, `FUN_0056f750`, `FUN_00416880`: translation only).
  `0x948f48` is written only by a script setter (`0x5b5830` in the property table
  `0x67d85c..`); it is set in free surf: the bubbles are in every underwater screenshot.
- **Parameters** (the file's positional values, the parser's fields, and how the emitter
  tick `0x548c90` uses them; `r` uniform 0..1, LCG `0x6ed9b8`, scale `1/32768`):

| field | value | use (read in `0x548c90`) |
| --- | --- | --- |
| `+0x210` rate, `+0x214` variance | 30, 0.3 | next emission after `1 / (rate - r rate var)`: **21..30 per second** |
| `+0x218` speed, `+0x21c` variance | 2.0, 0.3 | speed `speed - r speed var`: **1.4..2.0** |
| `+0x220` off-axis | 0.3 | velocity `(sin a, cos a, 0) speed`, `a` uniform in ±0.3 rad about +y |
| `+0x224` off-plane | 0.2 | then turned by a uniform ±0.2 rotation (`0x59a360`) |
| `+0x208` life, `+0x20c` variance | 4.0, 0.2 | life `life - r life var`: **3.2..4.0 s** |
| `+0x228` off-scale | 0.2 | per-bubble scale `1 - r 0.2`: 0.8..1.0 |
| `+0x240` radius, `+0x244` height | 0.35, 2.0 | spawn offset uniform in x, z ±0.35 and y ±2.0 |
| `+0x23c` motion | 1 | share of the emitter's own velocity *removed* in local space: `v -= (1 - motion) ve`, so none |
| flags | LOCAL_SPACE (`+0x260` bit `0x10`) | bubbles are stored relative to the emitter and drawn through its current transform: the column moves with the spine |
| billboard radius | 0.8 | sprite size (*inference*: the draw `0x549f10` was not traced) |
| grow-for, fade-for, fade-in, fade-out | 0.2, 0, 0.3, 0.5 s | stored as reciprocals `+0x268..+0x274`; size ramp and alpha fades (*inference* from the names; draw not traced) |

  Texture: the beach's bubble texture (64 x 64, a ring with alpha up to 212, teal), blend 2.
  Net: a column rising about 4.5 to 8 units above the spine, moving with it (shots).
- **Rise**: straight up the emitter's local +y, which stays world +y because only the
  translation is set. No buoyancy, no drag (none read).

### 5.2 The drifting motes (4 particle records at `0x949348`, `FUN_005b0640`/`FUN_005b2790`)

Gated the same way (under water and `0x948f48`), the particle draw (`FUN_005b3290`) queues
4 records of the VISUALS.md 1.1 kind: 150 particles each, blend 2, colour `0x80ffffff`
(white, half alpha), life 10 s, the "algae" spray texture (`0x94968c`). The effects update
moves each record's origin by the wind in x/z and **+1.0 per second in y**, and resets it to
(`0x6840b4`, -5, `0x6840bc`) when its z passes `0x6840c0` (`0x5b2c3e..`). Which space these
coordinates are in is not settled (the box globals are rewritten at load, `0x5bba23`).

### 5.3 Not bubbles

The wipe-out splash (particle type 7) is the water entry, above water (VISUALS.md 1.4). No
emitter is tied to the hands or mouth under water.

## 6. Tint, fog and the surface from below

### 6.1 No fog

The underwater code sets no fog state. The only renderer fog writers are the defaults
(VISUALS.md 4.3) and the meshes of the set carry no fog bit (`0x40000`): floor `0xb412`,
caustics `0x9413`, wall `0x1413`, capsule `0x9413`, shafts `0x201413`, fish `0x209413`.

### 6.2 What makes the colour (per beach, all in the level's own data)

| piece | geometry | material | colour (Sebastian; per-beach table in the lane output) |
| --- | --- | --- | --- |
| camera capsule | a 1.4-radius shell at the eye, cut at y +0.7 | blend 2, texture with alpha 160/255 at the top falling to 0 at the bottom | teal (16, 100, 91): looking up is 63 % tinted, looking down clear |
| wall ring | radius 51, y -12.8..0 around the eye (3.5) | blend 2; vertex alpha 0 at one edge, 255 at the other | (20, 89, 94) |
| floor | 800 x 800 plane at the entity's y (-15.16 on every beach that has one) | opaque reef texture, uv ±3 | mean (57, 85, 77) |
| caustics | the same plane 0.1 higher | additive (blend 3), a 60-frame animated texture list at the global animated-texture rate (WATERSURF.md 3.2: 15 fps) | grey (45) adds light |
| light shafts | radius 50, y -12.8..0 around the eye | additive, v scroll -0.1/s, vertex colour teal with alpha 0..0x7f | vertex RGB (0, 100, 110) |
| object ambient | lit objects (the rider) | `FUN_005454c0`: under water the ambient is BEACHDATA column 83's RGB / 255 + column 85 (0 on every beach) | Sebastian `0xFF5C8E91`: (0.36, 0.56, 0.57) |
| lip spray | particle types 0..3 | `FUN_005b4f70`: colour = column 83 + 0x28 per channel, clamped | |

Beaches without a floor entity (9 of 25: the four big-wave levels, open sea, Cortes, indoor,
Cosmos and the Antarctic level) show the wall and the capsule over the deep water only; the
Cosmos level has neither wall nor capsule, the indoor level no shafts. The night variants'
sets are darker (one night beach: capsule mean (8, 36, 49), wall (11, 20, 27)): the colours
are in each beach's own capsule, wall, floor and shaft data, nothing in the code.

### 6.3 The rider under water

Only the ambient changes (column 83 for column 84's region ambient; VISUALS.md 7). The sun
term is unchanged. Above water the floor and wall stay drawn in the child scene.

### 6.4 The water surface from below

- `FUN_005bbbc0` (the wave draw) adds draw flag `0x4000` only when the camera is **not**
  under water. Its meaning is not traced (*inference*: a cull or pass flag).
- `FUN_005c44c0` (the wave material, case 5) under water: texture slots 1 and 3 take sets 1
  and 0 instead of 0 and 1; the material's blend `+0x38` is set to 0 (opaque, since
  `0x684560` = 0) and it returns before adding the flags the above-water path adds (bit 1,
  bit 2, `0x80`, ...). When this rebuild runs during play was not traced.

## 7. Verification

`python tools/compare/checks/underwater/check_underwater.py` (prints under 40 lines; full
output `.superpowers/lane/underwater.txt`, per-record detail
`.superpowers/lane/underwater/<name>.csv`).

| figure | inputs from N | from N+1 | value |
| --- | --- | --- | --- |
| flag timing table (1.2) | eye (view), wave globals, `P+0x1910`, `P+0x34`, `P+0x18c8` of N | none | phase 4 to flag 5..7 (G), 5..6 (T); 0 breaks of the rule in 14 runs |
| the stand-in water vs the camera's own | eye of M-1 (probe) | +0x2e0 of M (recorded, the checked value) | p50 0.0018, max 0.0066 (62 drops, G) |
| look through the recorded pelvis, 4/5 | view and pelvis of N | none | max 0.0006 deg (G), 0.0005 (L) |
| projection constant | view of N | none | 1.3764 / 1.8352 on G, T, L |

The flag has no recorded twin (`0x948d70` and `0x92c018` are not in the snapshot), so the
independent check is the screenshots, which show the frame through that record's view.
Predicted flag (checker) against what each shot shows (looked at):

| shot | predicted | seen |
| --- | --- | --- |
| G 4738 (phase 0) | above | above: rider diving into the face, sky |
| G 6838, 7438, 9838 (4/5) | under | floor with caustics, fish ribbons along the top, bubble column from the rider, teal haze |
| T 1085701 (phase 0) | above | above: inside the barrel |
| T 1086451 (4) | under | floor, fish at the top, bubble column |
| L 751657 (4) | under | Teahupoo's blue reef floor, bubble column, no fish in view (looking straight down) |

The other shots in phases 4/5 (G 8038, 8638, 9238, 10438; T 1083601, 1085851, 1087051,
1087651, 1088251) are predicted under and were not opened.

## 8. What the viewer must add (viewer terms)

The viewer as read (`chase_cam.rs` `WipeCam`, `level.rs`): it has WIPEOUT_CAM_2 with the
pelvis input, and it draws every level placement statically at its authored transform,
always, except the wall ring, which it skips.

1. **An underwater flag per frame** after the camera update: `depth = eye.y -
   surface_query(eye)` (the session's `surface::solve`, cold, 0 off the wave; *not* the
   drawn surface, which is up to 2.95 off; WIPEBODY.md 4), `under = depth < 0.2 &&
   raw_player[0x1910] == 0`. No timer, no hysteresis.
2. **Camera**: keep `WipeCam` aimed at the pelvis bone; apply WIPEBODY.md section 5's list
   (posed bone, query instead of drawn surface, lowest-so-far clamp in every phase,
   direction from the previous eye, rate 1.8). Do not change the FOV.
3. **The underwater set**, from the level's own placements by name:
   - fish, light shafts, wall ring: each frame set translation to (eye.x, authored y,
     eye.z);
   - camera capsule: translation = eye each frame;
   - fish, light shafts, capsule: visible only while `under`;
   - wall ring and floor: always drawn (draw them; stop skipping the wall); the ceiling:
     never;
   - floor: translation x/z = a scroll point that integrates the rider node's velocity
     (x, z) while wiped and wind * 6 otherwise, wrapped at ±100 (3.4).
   - render order: above water draw the set before the water (it is seen through it);
     under water one pass, water last.
   - materials as authored: uv scroll from material `+0xd8/+0xdc` (fish 0.8 u/s, shafts
     -0.1 v/s), the caustics texture list animated at the global rate, additive shafts and
     caustics, alpha-blended capsule, wall and fish.
4. **Bubbles**: one particle emitter at the `BIP01 SPINE` bone's world translation, visible
   only while `under`, with the parameters of 5.1, particles kept in the emitter's local
   space. Plus, optionally, the 4 x 150 drifting motes of 5.2.
5. **Lighting**: while `under`, the rider's ambient = BEACHDATA column 83 RGB / 255 (+ column
   85), in place of the region ambient + column 84.
6. **Water surface from below**: when `under`, draw the wave with the underside material
   (6.4): opaque blend, slots 1/3 swapped, no extra passes.
7. **No fog** to add; turn off any distance fog while `under` if the viewer has one.

## 9. Not settled

- The game's own water request in `FUN_005b6230` (flags 8/0xc, the `{2, 7}` block, the
  per-camera record) is not ported; the cold camera query stood in (to 0.007 where both
  are known).
- The draw of the particle entity (`0x549f10`): billboard size, grow and fade timing.
- The meaning of wave draw flag `0x4000` and of entity draw flag `0x400` (the sort offset),
  and when the wave material rebuild `FUN_005c44c0` runs.
- The space of the 4 mote records (5.2).
- The node's vtable `+0xf4` (taken as its velocity) for the floor scroll.
- Who sets `0x948f48` (a script property); its value in play is shown only by the
  screenshots.
- LIVE_REQUEST (optional, to verify the flag directly): in a Sebastian free surf, wiped
  out twice, record per frame at the frame-begin stop: byte `0x948d70` (flag, camera 0),
  f32 `0x92c018` (depth), u32 `0x948f48`, f32 `0x951b48..0x951b50` (floor scroll point). Output: a CSV keyed by frame beside the usual snapshot with the
  `view` region.

## 10. Errata for other docs

- WIPEBODY.md 4 calls `DAT_006840b4..c0` (-2, 2, -2, 2) the grid box "in grid units". The
  image values are defaults: they are rewritten at load (`0x5bba23` writes `0x6840b4`,
  `0x5bba64` writes `0x6840c0`, in `FUN_005bb870`) and both `FUN_005c25d0` and
  `FUN_005b6230` (`0x5b627e`) compare them with world x/z directly. *Inference*: the
  runtime box is in world units (the underwater eyes at x 48..59 query on the wave).
- level.rs's comment calls the camera capsule "a 2.3-radius marker the game places at the
  surfable area" and the viewer frames the level on it: in the game it is a 1.4-radius
  tint shell that the render pass moves to the eye every frame and shows only under water
  (`FUN_005b5cd0`, `0x9529dc` block). Its authored position (the origin on every beach) is
  not a camera hint.
- level.rs skips the wall ring as "never shown"; the game draws it always (`0x684074`
  bit `0x400` clear), camera-centred (`0x51a280`), in the underwater scene.

## 11. Headline figures

| figure | inputs from N | inputs from N+1 | script |
| --- | --- | --- | --- |
| flag: `eye.y - water(eye) < 0.2`, off while `P+0x1910` | binary (`0x5b6434..0x5b646c`) | | read |
| flag on 5..7 records after phase 4, on to the respawn | eye, wave, player of N | none | `check_underwater.py` (G, T) |
| stand-in water = camera's water, max 0.0066 | eye M-1 | `+0x2e0` of M (checked) | `check_underwater.py` (G) |
| look through the pelvis, max 0.0006 deg | view, pelvis of N | none | `check_underwater.py` (G, L) |
| FOV constant 1.3764 / 1.8352 | view of N | none | `check_underwater.py` |
| fish: 3 ribbons x 44 triangles, scroll 0.8 u/s | level data | | lane scratch reader (not committed: reads game data) |
| bubbles: 21..30/s, 1.4..2.0 up, 3.2..4.0 s, spine bone | binary + the entity file | | read (`0x548c90`, `0x5b2b42..`) |
| underwater ambient = column 83 | binary (`FUN_005454c0`) | | `checks/visuals/beachcols.py 83-85` |
