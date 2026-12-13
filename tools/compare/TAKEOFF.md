# The take-off: prone, paddling, the stand-up and the F-release jump

What one game frame does to the rider from the respawn to the first riding
state:

| state | mode | what |
|---|---|---|
| `0x4` | 4 | prone, just respawned: waits for its clip |
| `0x5` | 4 | prone, lying still (steers; F stands up) |
| `0x6` | 4 | paddling (steers, pushes; F stands up) |
| `0x2` | 2 | the stand-up (the take-off) |
| `0xe` | 2 | the F-release jump (entry only; see section 5) |

Plus the hidden timer that ends `0x4` and `0x2`: the animation controller.
It also times the respawn (LIMITS.md section 4.4).

Read out of `kspsOLD.exe` (PE timestamp `0x3f40da1b`) with capstone. Checked
against the four `captures/compare/snap/takeoff_*.snap` files (section 8),
which were recorded with the new `timers` region (section 3). Prose and formulas only.

Every statement is **measured** (read in the binary, and where it says so,
checked against the recordings) unless it is marked *inference*. Offsets are
into the player object `P` unless another base is named; `M = P+0x36c` is the
motion object, as in RIDER_STEP.md. The control ids are RIDER_STEP.md's:
`0xcb` stick_x, `0xcc` stick_y (Up = -1), `0xba`/`0xce`/`0xcf` F, `0xc9` G,
`0xcd` J.

## 1. Frame order

The frame order is RIDER_STEP.md section 1: input, the wave tick, the state
machine `FUN_004d6f30(h)`, the body's RK4 step, the board update
`FUN_004b2480`, then `FUN_004d7500`. Two things are added here.

1. **The state machine dispatches on the mode** `0x34` through the jump
   table `0x4d740c` (index mode - 1). Mode 2 is the riding handler
   `FUN_004cf580`; **mode 4 is the prone handler `FUN_004cdd00`**. The table
   is not in address order: 1 `0x4d9e40`, 2 `0x4cf580`, 3 `0x4d6ae0`
   (wipe-out, LIMITS.md), 4 `0x4cdd00`, 5 `0x4ce8a0`, 6 `0x4d48d0`, 7
   `0x4da5f0`, 8 `0x4d61a0`. The loop chains handlers until one sets the
   done byte `0x1844`, so a frame can run mode 4 and then mode 2 (section 2).
2. **The animation controller advances after the player update.** The world
   update calls `0x40bd20` on every scene node's controller at `0x5283d0`,
   after the player's vtable call (`0x52832e`). So a handler sees the
   controller's time of record N: a clip that ends at frame N+1 is seen as
   ended one frame later (example 4).

The step from N to N+1 uses N+1's inputs, `h` and wave globals, and N's
buttons as the previous buttons, as in RIDER_STEP.md.

## 2. The prone handler `FUN_004cdd00` (mode 4)

Every pass, in order:

- If `0x38` (mode_copy) differs from the mode: `0x18e4 := 1`, `0x1878 := 0`,
  `0x184c := 0`, the second clip channel reset, byte `*(P+8)+0x94 := 1`.
- `0x38 := mode`; bytes `0x45f`, `0x461 := 0`.
- **upside** := the board node's world row 1, `y < 0.34` (`0x669fa4`).
- maneuver `0xdd4 := 0x14`; `lean_max 0x448 := P+0x440`;
  `turn_scale 0x44c := P+0x444` (the prone lean set).
- If byte `0x1001`: `0x18e4 := 0`, `0x18dc := 0`.
- sm_clock `0x15dc := 0`.
- Dispatch on the state through the jump table at `0x4ce88c`: 3 at
  `0x4ce847`, 4 at `0x4ce7dd`, 5 at `0x4cde20`, 6 at `0x4ce1ff`, 7 at
  `0x4ce5c7`.

"Entry" below means `state != 0x30` (base_state). "Clip `c`" is
`FUN_004ccc70(c, blend, looped, 0, 0)` (section 3.2); "clip2" is
`FUN_004ccdf0`, the second channel, which nothing here reads back.

### State `0x4` (`0x4ce7dd`): waiting for the clip

- Entry: a sound unless `FUN_004db4b0`; the clip **held in** `P+0x18d4`
  (`prone_clip`; blend 0, not looped), clip2 the one held in `0x18d8`;
  `0x15b0 := 0`.
- `0x30 := state`.
- **If the clip has ended** (`FUN_004cd070`, section 3.3): state 5, and the
  handler returns *without* setting done, so state 5 runs in the same frame.
- Otherwise done.

It reads no input and runs no crash test.

**The clip of state 4 is the get-up clip.** The wipe-out handler, when its
clip `0x18fc` ends (`0x4d6dbb..0x4d6e07`), starts the end-of-wipe clip
(`0x143` after wipe clip `0x142`, else `0x146`; blend 0.3, looped; both
`ALL_W_1_*_EOS`, 0.1333 s) and stores the get-up clip for later:
`0x18d4 := 0x144` (`ALL_W_1_R_GOB`, 2.6 s), `0x18d8 := 0x60` after `0x142`;
else `0x18d4 := 0x147` (`ALL_W_1_L_GOB`, 2.3333 s), `0x18d8 := 0x5f`. The
respawn frame then runs the state-4 entry, which starts the get-up clip
(section 3.5 gives the order). So state 4 lasts until `0x144` or `0x147`
ends: **this is the hidden stand-up timer**. Measured: every
`0x4 -> 0x5/0x6/0x2` exit (68 in the first three files) is in the step after
the record whose controller time first reaches the clip's end.

What the respawn record shows (measured, all 96 respawns in the four files):
`0x30 = 4`, the label `0x210 = 0x144` and `0x216 = 0x60` whichever clip
plays, the controller playing the clip of `0x18d4` (identified by the
controller's `+0x3c`, the clip-table entry's second word) at `t = dt`, blend
0, flags `0x1211`, laps -1, and byte `0x215 = 1`. In the `0x147` case
(75 of 96) the label and `0x216` do not name the clip playing: a later
`FUN_004cbf80` call wrote them (section 3.5).

### State `0x5` (`0x4cde20`): lying still

- Entry: `0x15b0 := 0`; clip `0xff` (blend 0, looped), clip2 `0x59`; the
  board node's controller `+0x58 := 0` (`*(P+0xe1c)` channel 0).
- `0x30 := state`.
- `fwd` = `(0,0,1)` through the board node's world matrix, `y := 0`,
  normalised (when its length is above 1e-5).
- `bl` := marker `0x2b`'s z < the body's z.
- **F held** (`0xba`): **the take-off** (section 2.1); skip to the tail.
- Else, if `bl`, G held, `fwd.z > 0.707` and the session gate
  (`[*0x71bff4 + 0xe4] <= 1` or `[*0x71bff4 + 0xe0] != 0`): state 7; skip
  to the tail.
- Else, if `stick_x != 0`:
  - `FUN_004cd8a0`: `0x15c8 := clamp(stick_x)`, `0x15cc := |0x15c8|`;
  - `M+0xa68 := 0x14`; `M+0xdc := M+0xd4`, `M+0xe0 := M+0xd8`;
  - the stick clip: if `0x15c8 > 0` and `0x210 != 0x103`, clip `0x103`
    (`0x102` when `0x190c != 0`), clip2 `0x5d` (`0x5c`); if `0x15c8 <= 0` and
    `0x210 != 0x102`, clip `0x102` (`0x103` when `0x190c != 0`), clip2 `0x5c`
    (`0x5d`). Blend 0.3, looped;
  - turn(4 if `0x15c8 > 0` else 5, `0x15cc`, h, 4.5) (RIDER_STEP.md's turn,
    with the prone lean set).
- Else: clip `0xff` (blend 0.3, looped) unless `0x210` is already `0xff`;
  turn(4, 0, h, 4.5).
- After either turn: **`stick_y != 0` -> state 6** (no chain: state 6 runs
  next frame).
- Tail (`0x4ce169`): if upside, crash `0xa` (`FUN_004b0520`); else if the
  zone is 5 or `0xc`, crash `0xb`. Done.

### State `0x6` (`0x4ce1ff`): paddling

- Entry: clip `0x100`, clip2 `0x5a` if `clamp(stick_y) < 0` (Up); else clip
  `0x101`, clip2 `0x5b`. Blend 0.3, looped.
- `0x30 := state`.
- **F held**: the take-off (section 2.1), and `M+0x18 := 0`; skip to the
  tail.
- Else the G branch of state 5 (state 7).
- Else the turn of state 5 **without the stick clips** (state 6 sets no clip
  here).
- Then:
  - `stick_y != 0`: `0x15c8 := clamp(stick_y)`; the push
    `M+0x18 := +0.25 · M+4` for Up (`stick_y < 0`), `-0.25 · M+4` for Down.
    `M+4 = 17`, so ±4.25.
  - `stick_y == 0`: `M+0x18 := -0.25 · M+4` (-4.25), clip `0xff` (blend 0.3,
    looped), clip2 `0x59`, `0x15b0 := 0`, state 5, `0x30 := 5`.
- Tail (`0x4ce525`): if `[0x6ecfdc] != 0`, done (0 in the image); else the
  tail of state 5.

The push goes through the board update (section 4) as `c · M+0x18`, `c` the
heading.

### States `0x3` and `0x7` (read, not recorded)

- **`0x3`** (`0x4ce847`): entry clip `0xa` (blend 0.3); when it ends, state
  5. Not seen in the recordings.
- **`0x7`** (`0x4ce5c7`, from the G branch): timer `0x195c` and clips
  `0xf7`, `0xf8`, `0xf9`, then back to 5 with clip `0xff`. Not ported; not
  seen in the recordings (the steering never holds G prone).

### 2.1 The take-off (`0x4cde9f..`, `0x4ce25f..`)

On F held in state 5 or 6:

- `0x2c := 2`, `0x34 := 2`;
- `0x168 := trunc(3 · ratio)` (`FUN_004cdc10`), `0x16c := (0x168 >= 5)`
  (`0x669fa0` = 5);
- if `0x168 < 5`, the score call `FUN_004cd2a0(0)`.

The handler then sets done. The stand-up handler first runs in the next
frame; this frame's board update already runs in mode 2 (example 3).

**The ratio** `FUN_004cdc10`:

```
sp   = surface_point (P+0xdf4..0xdfc)
d    = max(0, sp.z - node.z)            node = the board node's world translation
v    = sp.z - marker[0x11].z            (doubled when the level index is 6)
ratio = d / v
```

The level-6 branch (`0x4cdc27..0x4cdc42`, read from `kspsOLD.exe`):
`0x4cdc27` loads the pointer `[0x71bff4]`, `0x4cdc33` reads its word `+0x268`
(the level index: the level table's row number, the port's
`WaveSetup::level`), `0x4cdc3d` compares it with 6 and, when equal,
`0x4cdc42` multiplies `v` (still on the x87 stack, after the `FSUBR` at
`0x4cdc39`) by the f32 at `0x669f90`, which is `0x40000000` = 2.0 in both
`kspsOLD.exe` and `ksps.exe` (read from the files' `.rdata`). No other level
is tested. Ported in `engine/takeoff.rs` `takeoff_ratio` (plan 11, B2-6).
None of the recorded beaches is level 6, so the 67 take-offs below do not
exercise it; `tests/census_takeoff.rs` `row_6_first_takeoff_rides` does
(row 6 under the census carve: class 8, late, before; class 4, riding,
after; no other row's census changes).

Both callers truncate `3 · ratio` with `__ftol` (`0x607c74`: `FISTP` to a
64-bit integer under chop rounding, the low 32 bits returned), then compare
signed with 5 (`JL`). An infinite or NaN ratio (`v` = 0) therefore gives
the 64-bit integer indefinite, whose low half is class 0, not late; a finite
`3 · ratio` at or above 2^31 gives its low 32 bits. The port's
`(ratio * 3.0) as i32` saturates to `i32::MAX` (late) in both cases: not yet
matched (inference from the code; the plan 11 census shows class
`i32::MAX` on row 24's tick-1 take-off).

Measured: `0x168` predicted on 67/67 take-offs (Sebastian 19, Wave House 24,
Trestles 24), values 0..6.

## 3. The hidden timer: the animation controller

### 3.1 Where it lives

Channel 0 of the rider node's animation:

```
node       = *(P+0x08)
controller = *(node + 0xdc)              FUN_00422af0(node, 0)
```

`FUN_00422af0` returns null unless bit 4 of byte `controller+4` is set. Fields
(LIMITS.md section 4.4 has the same list):

| offset | meaning |
|---|---|
| `+0x48` | time `t` |
| `+0x4c` | the last step `dt` |
| `+0x50` | the clip's end `dur` |
| `+0x54` | speed (1.0 in every record) |
| `+0x58` | blend duration |
| `+0x5c` | elapsed |
| `+0x60` | flags: 4 looped, 2 reverse, `0x400` wrapped this step, `0x800` blend check, `0x40` frozen |
| `+0x64` | laps left (i16, -1 = endless) |

The board has its own node `*(P+0xe1c)`, with a controller at the same
place; state 5 writes its `+0x58`.

It is on the heap, outside every earlier region. **The `timers` region**
(SNAPSHOT.md) records both controllers at each stop: `node_ptr`,
`track_ptr`, the controller's `0xc0` bytes, then the same for the board.

**The respawn delay** is not a separate timer. `wipe_timer` (`P+0xda8`)
counts up while wiped, and `wipe_limit` (`P+0xdac`) is 50 from the crash
until `FUN_004b04f0` zeroes it when the last wipe clip ends (LIMITS.md
section 4). So the delay is the wipe-out clip chain on this same
controller. Both counters are in the player region.

### 3.2 What sets it: `FUN_004ccc70(id, blend, looped, a4, a5)`

- `P+0x210 := id` (the clip id; u16), byte `0x214 := 1` (`-1` when `a5`),
  byte `0x215`;
- `FUN_00422850` loads clip `*(0x669f24) + id·8` into channel 0. That sets
  `t := 0`, `elapsed := 0`, `dur` from the clip, and the flags.
- The blend duration `+0x58` (measured: equal to `blend` after every set).

Measured, after every set in the recordings:

- flags = `0x1211`, `| 4` when looped, `| 0x800` when `blend > 0`;
- laps -1, looped or not (every record of the four files has laps -1);
- byte `0x215 = 1` when `blend <= 0.01` (`0x62e2cc`), or when there is no
  controller, or when the byte `0x6ecef9` is set.

**The durations come from the shipped clip data.** The chain is:

1. The clip id indexes the clip table `*(0x669f24)` (`0x6e7078` live), 8
   bytes per id. The entry's second word is what the controller keeps at
   `+0x3c` (measured live: it tells the clips apart, section 2).
2. `FUN_00422850` creates the controller for that clip through `FUN_0040b280`,
   which takes `dur` from the animation: `fld [eax+0x10]` at `0x40b2cf`. It
   also sets speed 1.0 and the default blend 0.3.
3. The id names the clip through manifest 0 of `REPLAY8.RPL`
   (`replay::clip_name`, LIMITS.md), e.g. `0x144` `ALL_W_1_R_GOB`.
4. That name is an `.ANMX` file in the `.ST2` archives; its header word at
   `+0x10` is the length (docs/anmx-format.md).

Measured: the `.ANMX` header `+0x10` equals the recorded `dur` bit for bit on
every clip set in the recordings: 79 (id, length) pairs over the four files,
the 37 ids of Wave House among them (`checks/takeoff`, `takeoff_clips`). 885
ids of manifest 0 get a length this way.

docs/anmx-format.md notes that the header length and the per-track lengths
differ in 53 files. None of the recorded clips is one of them, so the
recordings cannot tell which one the loader reads. *Inference*: it reads the
header, since `anim+0x10` is read directly with no loop over tracks.

The clips of this document (from the data; each also seen in the
recordings):

| clip | name | dur | where |
|---|---|---|---|
| `0x144` | `ALL_W_1_R_GOB` | 2.6 (`0x40266667`) | state 4 after wipe clip `0x142` |
| `0x147` | `ALL_W_1_L_GOB` | 2.3333 (`0x40155556`) | state 4 otherwise |
| `0xff` | | 7.0 | state 5 (looped) |
| `0x100` | | 2.3333 | paddling Up (looped) |
| `0x101` | | 1.1667 (`0x3f955556`) | paddling Down (looped) |
| `0x102`, `0x103` | | 1.0 | state 5 steering (looped) |
| `0x106` | | 1.3333 (`0x3faaaaab`) | stand-up, `0x168 >= 3` |
| `0x107`, `0x108`, `0x109` | | 1.0 | stand-up, `0x168` 2 / below 2 |
| `0x16a`..`0x16f` | | 1.0, except `0x16d` 2.3333 | the stand clips after the take-off (looped) |

### 3.3 What advances it: `0x40bd20(dt)`

Called from the world update (`0x5283d0`) once per frame with `h`, after the
player update:

- `dt := h` (`+0x4c`); `elapsed += h`; flags `&= ~0x400`.
- Unless `flags & 0x40`, or `FUN_0040c7d0`, or `dur <= 0.01`:
  - forward (`flags & 2` clear): `t += h · speed`. If looped and `t > dur`
    and laps is -1 or above 0: `t -= dur` while `t > dur`; `flags |= 0x400`;
    laps `-= 1` when above 0;
  - reverse: `t -= h · speed`, wrapping at 0 (not seen).
- When `+0x70` is not null, a second track at `+0x88` (the same layout:
  `t` `+0x88`, `dt` `+0x8c`, `dur` `+0x90`, speed `+0x94`, elapsed `+0x9c`,
  flags `+0xa0`) is advanced the same way (`0x40be7d..`). *Inference*: the
  clip being blended. `+0x70` is null in every record of the four files.

The step is scaled by the node's time-scale object at node`+0xc4`. It was
null when probed live, so the factor is 1 (*inference* for the recordings:
the controller's time is predicted exactly on every pair with factor 1).

### 3.4 "The clip has ended": `FUN_004cd070`

On channel 0 (`FUN_00422af0(P+8, 0)`):

- no controller: ended;
- looped and laps -1 or above 0: **not** ended (an endless loop never ends);
- forward: ended when `t >= dur`; reverse: when `t <= 0`;
- with `0x800`: also needs `elapsed >= blend`.

### 3.5 The respawn frame: the controller and the momentum

**The order of calls.** The respawn runs inside the wiped board update
(LIMITS.md section 1, item 3), after the frame's state machine and body
step:

1. `FUN_004b0110` (LIMITS.md section 4.1): the respawn point, `momentum :=
   0`, `R := Ry(π)` times the matrix at `0x6e6668`, and `FUN_004cbf10`:
   `0x30 := 0`, clip 0 on both channels, state 4, mode 4, `0x38 := 0`.
2. `FUN_004cbf80(P)` (`0x4b25cb`):
   - `0x18d4`/`0x18d8 := 0x144`/`0x60` only if `0x18d4` is 0 (never in the
     recordings: the wipe-out handler set them);
   - the label `0x210 := 0x144` and `0x216 := 0x60`, always (`0x4cc0a4`,
     `0x4cc0cd`);
   - the player update, vtable slot 1 (`0x4cc3d0`), **with `h = 0`**
     (`0x4cc12b`). It runs the state machine, so the state-4 entry starts the
     get-up clip of `0x18d4` (blend 0, so byte `0x215 := 1`) and its clip2,
     and sets `0x30 := 4`. Then come the body step and the board update, both
     with `h = 0`. The body's `+0x80` (the record's `h`) is 0 in every
     respawn record for this reason;
   - `0x40bd20` with step 0 on the rider's controller (`0x4cc142`), and on
     the board's (`0x4cc17a`) with step 0.3 when the state is 5, else 0.
3. `FUN_005bdfd0(1)` (`0x4b2603`, single player). Its gate is three words
   (`0x6841f4`, `0x684294`, `0x6841f0`) at 0 and the byte `0x71c084` set,
   read live as 0, 0, 0 and 1. Through `0x5be040` and `0x5bdd10` it calls
   each player's vtable slot 20 (`+0x50`, `0x5bdd91`). That is `0x4ca590`:
   the motion object's slot 5 (`0x4ae080`), which sets `M+0xa94`/`M+0xaa0`
   from markers `0x17` and `0x1d` and calls `FUN_004b0110` and
   `FUN_004cbf80`, then `FUN_004cbf80` again (`jmp` at `0x4ca5a5`). The
   second `FUN_004b0110` gives the same point; its `FUN_004cbf10` zeroes
   `0x30`, so the h = 0 update runs the state-4 entry once more. The last
   `FUN_004cbf80` writes the label `0x144`/`0x60` after it, and its h = 0
   update finds `0x30 = 4` and starts nothing.
4. The board update goes on to the steer_mode dispatch with steer_mode 0 and
   mode 4: the general path with the frame's `h` (the momentum, below).
5. The world update advances the controller by `h` (section 1): `t = dt`.

Measured, on all 96 respawns of the four files: the clip playing is the one
`0x18d4` holds (`0x144` after wipe clip `0x142`, else `0x147`), at `t = dt`,
`elapsed = dt`, blend 0, flags `0x1211`, laps -1; `0x30 = 4`;
`0x210 = 0x144`; `0x216 = 0x60`. In the 75 `0x147` respawns, `0x18d8` is
`0x5f` but `0x216` is `0x60`. Only `FUN_004cbf80` writes `0x60` there (the
writers of `0x216` are `0x4c9459`, `0x4cc0cd` and clip2 `0x4ccdff`), so a
`FUN_004cbf80` call follows the state-4 entry. The call path in item 3 is
read in the binary and its gate words are read live. *Inference*: the gate
holds at every respawn; the recordings agree with that on all 96.

**The controller is predicted** from the last `0x54` record: the clip is
`0x144` if that record's `0x18fc` is `0x142`, else `0x147`. Its length comes
from the data (3.2). `t = elapsed = dt = h`, speed 1, blend 0, flags
`0x1211`, laps -1. This is exact on all 94 respawns with a next record
(`takeoff_trace` with `RESPAWN=1`).

**The momentum.** LIMITS.md section 4.1 leaves open why the respawn record
has momentum (Sebastian `(2.064, 0, 0.064)`) when the respawn sets it to 0.
It is **one mode-4 force step from zero momentum**, item 4 above:

1. The query at the new point gives the water velocity `w`, and section 4's
   mode-4 force applies with `v = 0`, so `vr = -w`, **without** the
   `+0.5 w.x` of mode 2 (`[0x6ecee8]` is 0), and with keel and drag factors
   **5**.
2. The momentum is `h · 0.6045 · F`, then projected on the surface.

With `R` exactly `Ry(π)` the heading is `c = (0, 0, -1)`. Then:

```
keel  = 7.2 · 5 · (w.x, 0, 0)          (vr minus its part along c)
drag  = 0.25 · 5 · w
F.x   = (36 + 1.25) · w.x,   F.z = 1.25 · w.z
mom   = F · 0.6045 / 60
```

Sebastian, `w = (5.5, 0, 5.0)`: `mom = (2.0641, 0, 0.0630)`. Recorded
(frame 896026): `(2.064725, 0, 0.06298178)`. Wave House and Trestles:
`(4.1292, 0, 0.1562)` and `(4.1036, 0, 0.1058)`, recorded `(4.12919, 0,
0.16174)` (frame 3826) and `(4.10403, 0, 0.10579)` (frame 4781).

Measured: the port's frame from the respawn record, with the momentum
zeroed, `R := Ry(π)` and the record's `dt` as the step, gives the recorded
momentum to within 2.9e-2 on all 70 respawns of the first three files
(Sebastian 2.45e-2, Wave House 2.80e-2, Trestles 2.90e-2;
`takeoff_respawn`, `RY=1`). The record's own `h` cannot be used: it is
0 (item 2). Task 1's estimate, ten times too small, matches leaving out the
factor 5 on keel and drag.

The residual is not explained. What was ruled out:

- **The matrix at `0x6e6668`.** Read live (read-only, after
  `gamectl.check_build`): the identity. So `R` is exactly `Ry(π)` when the
  force is computed.
- **The h = 0 passes.** Running one or three port frames with `h = 0` first
  (`PRE=1`, `PRE=3`) changes nothing with `R = Ry(π)`.
- **State left over from the wipe-out.** Each player and body word of the
  last `0x54` record that differs from the respawn record was put in, one at
  a time, on all 25 Wave House respawns (`SCAN=1`). None lowers the
  total error by more than 5e-8.

The prediction is the same at every respawn of a beach (Wave House
`(4.1292, 0, 0.15624)`), and the recorded momentum is not: Wave House
`(4.12919, 0, 0.16174)`, `(4.12851, 0, 0.16007)`, `(4.14923, 0, 0.13783)`.
So the missing input changes from one respawn to the next. *Inference*: it
is outside the player and body regions.

### 3.6 Running without the `timers` region

Only states 4 and 2 (and `0xe`, 3) read whether their clip has ended. States
5 and 6 play looped clips, which never end (3.4); they only compare the label
`0x210` (in the player region). So the controller needs a seed only where
a clip's end will be read, and the seed follows from the last clip set:

- **From a respawn**: the rule of 3.5 (the get-up clip from the last `0x54`
  record, `t = dt`). `takeoff_trace` with `RESPAWN=1` builds the controller
  from zeros and reads nothing of `timers`. On 94 respawns (Sebastian 19,
  Wave House 25, Trestles 25, `takeoff_sebastian_2` 25) the seed is exact.
  Every cycle then lands each state on its real frame (section 8).
- **From any record after a clip set**: if the start is `k` frames after the
  frame that set the clip (`t := 0`, then advanced by `h` in the same frame),
  `t` and `elapsed` are `h` added `k + 1` times in f32, as 3.3 does; the
  rest is from 3.2.
  The recording itself shows where the set was: the label `0x210` changes or
  the state enters 2, 4 or 5.
- **From a record inside state 4 or 2 with no clip set in view**: `t` is not
  in the player or body regions. It must come from an oracle, here the
  `timers` region. In the one-step pairs of section 8 that is every pair in
  state 4 (2759, 3562, 3621) and in state 2 (1453, 1868, 1882). In
  states 5 and 6 it is none.

## 4. The board update in mode 4

The board update is RIDER_STEP.md section 3, with these differences when the
mode is 4 (each read in `FUN_004b2480` and checked by the one-step results
of section 8):

| term | mode 2 | mode 4 |
|---|---|---|
| gravity `g` | beach row (61 at Sebastian) | **5** (`0x62e410`); the lift `|u.y| · g` uses it too |
| push factor `k_push` | 3 / 4.5 when `bl` | 1 |
| boundary push | yes | none |
| `vr.x += k · w.x` | `k = 0.5` | `k = [0x6ecee8]`, 0 in the image (bss) |
| keel `L74`, drag `L60` | ramp / 0.22 | **5** (`0x668310`, `0x668314`), doubled when `bl` (zone `0xa`, or zone 9 with marker `0x28` ahead) |
| clamps on `L60`, `L74` | yes | the same |
| pump | yes | none |
| forward assist | zones 4, `0xe` / upright | none |
| the lip routine | yes | gated off (also in states 2 and `0xe`) |

The query, the placement, the orientation rebuild, the node mirror and the
lean are unchanged. The lean target uses the prone lean set (`0x440`,
`0x444`) that the handler copied.

## 5. Mode 2 on the way up

### 5.1 The prologue's resets when the mode changes (`0x4cf5c2..0x4cf638`)

On the first mode-2 pass after mode 4 (`0x38 != 2`):

- `FUN_004f1c80(P+0x120c)`;
- if `0x30 != 0x11`: `FUN_004f10a0(P+0xe2c)`, `0x15d8 := 0`, `0x1827 := 0`;
- bytes `0x180`, `0x181 := 1`; `0x17c := 1.0`; `0x1848 := 10.0`;
- steer_mode `0xd14 := 0` unless the state is `0xe` or `0xd`;
- `0x18dc := 0`, byte `0x18e4 := 0`, byte `0x218 := 0`.

Then, on every pass: `0x15b0 := 1`; bytes `0x45f`, `0x460`, `0x461 := 0`;
the jump test (5.3); the rest of RIDER_STEP.md's prologue.

### 5.2 State `0x2` (`0x4cfe88`): the stand-up

- Entry: a sound; the clip by `0x168`: `>= 3` -> `0x106` (clip2 `0x62`); 2 ->
  `0x107` (`0x63`); else `0x109` (`0x65`) when the board node's world row
  2 `z >= 0`, `0x108` (`0x64`) otherwise. Blend 0.3, not looped.
- Every frame: `0x30 := state`; turn(4, 0, h, 4.5);
  push `M+0x18 := 0.05 · M+4` (0.85); done.
- **When the clip has ended**:
  - if `0x16c` and `trunc(3 · ratio) >= 5` (ratio recomputed now): state
    `0x56`, done cleared, chain. Not seen; `0x56` is not read.
  - else, if `0x16c`, the score call `FUN_004cd2a0(1)`;
  - `FUN_004f10a0(P+0xe2c)`; state `0x4a`, mode 2, `0x15b0 := 1`;
  - **the stand clip** `FUN_004db360` (blend 0.3, looped), clip2 0.

**The stand clip `FUN_004db360`**: `0x19cc := 0x19cc + 1`, wrapping to 0
past 2. Then:

- zone 9 with marker `0x28` at or below the node: a per-beach choice through
  the session table `0x6e9994 + 0x214·level` (`0x6d` or `0x74`, else
  `P+0x68`). Not seen; not ported;
- zone 5, `0xc`, `0xb`, 3 or 0: `P[0x60 + 4·i]`;
- else `P[0x54 + 4·i]`.

`i` is the new `0x19cc`. `P+0x54..0x68` hold `0x16a..0x16f` in every record.

The stand-up exits seen, all predicted: `0x2 -> 0x4a` (64), `0x2 -> 0x53`
(1, Sebastian) and `0x2 -> 0x54` (2, Trestles), the last two from the board
update's crash test (LIMITS.md).

### 5.3 The jump test (`0x4cf6bd..0x4cfab6`)

Locals, from N+1's buttons and N's buttons:

- `J`, `F`, `G` held; `Fc` = F changed (`FUN_004c8ca0`);
- `cl` = `FUN_004b2250`: `(node - (m17 + 1.0·(m1c - m17))) · A < 0` and
  `(node - m14) · A > 0`. `A` = `P+0xe00`, `m*` the markers `0x17`, `0x1c`,
  `0x14`; the 1.0 is `[0x668304]`;
- `bl` = `(momentum / mass) · e > -1.1`, with `e` = `P+0xe0c..0xe14`;
- `b1b`, only on an F release (`Fc` and not `F`): with `u` the board node's
  world row 1, `n = normalise(e - (u·e) u)`; true when
  `(node - surface_point) · n > -2.5` and the zone is 0, 3, 5, `0xb` or
  `0xc`.

Then:

1. State `0xe` and not `cl`: state `0xf`, an impulse `-2 · (0,0,1) · mass`
   (`FUN_0040f010`), `0xd14 := 0`, `0x1924 := -1`.
2. Else, if `bl`, `b1b`, `cl`, not F, not G, not J, `0x15d8 == 0`, `Fc`,
   and the state is not 2 or `0x57`: **state `0xe`**. If `0xd14 != 2`:
   `0x1924 := -1`, `FUN_004cd4a0(P, (1,0,0))`, `FUN_004f10a0`,
   `FUN_004b5ed0(M, 0)`, `0x194c := 0`. Then `0xd14 := 2`.
3. Else `0x1958 += h` when the state is not `0x35`/`0x14` and `b1b`, `cl`,
   and none of F, G, J; otherwise `0x1958 := 0`.

Measured: over the F releases outside the prone states (Sebastian 35, Wave
House 35, Trestles 33), the test predicts `0xe` on every pair that goes to
`0xe` (3, 1, 1) and on no other. A small sample: the steering taps F while
riding, and most releases fail `cl` or `b1b`.

### 5.4 State `0xe` (read with capstone; ported in `engine/takeoff.rs`)

**The entry**, from the jump test (5.3) when steer_mode `0xd14` is not
already 2: `0x1924 := -1`, then:

`FUN_004cd4a0(P, (1,0,0))` (`ret 0xc`; the vector argument is not read):

- `v` = momentum / mass; `0x1914..0x191c := w` (the water velocity,
  `P+0xd54`); `d = v - 0.28 w` (`0x669f44`).
- The axis `A` (`0x1934..0x193c`) `:= X` if `d · X >= 0`, else `-X`, with
  `X` the `.bss` vector `0x6e6814`, read live as `(1, 0, 0)`.
- `fwd` = the `.bss` vector `0x6e91e0` (read live: `(0, 0, 1)`) through
  the matrix of `*(P+0xd24)+0x4c` (`FUN_0059a1c0`), `y := 0`, normalised
  when its squared length is above `1e-10`.
- `B` (`0x1940..0x1948`) := `normalise(up × A)`, `up` = `0x6e7030`
  (`(0, 1, 0)` live), so `B = (0, 0, -A.x)`.
- `FUN_004c8ec0(0x40)` (not read); `0x1814 := 0x40`.
- Since `0x1924` is -1, the jump clip pair by `a = fwd · A` and
  `b = fwd · B` (0.707 is `0x633658`, -0.707 `0x633654`):

  | test | `0x1924` | `0x1928` |
  |---|---|---|
  | `a > 0.707` | `0x43` | `0xa3` |
  | `a < -0.707` | `0x44` | `0xa2` |
  | else `b > 0.707` | `0x41` | `0xa4` if byte `0x1dc`, else `0xa5` |
  | else | `0x42` | `0xa5` if byte `0x1dc`, else `0xa4` |

- `0x1930 := min(2, 0.2 · |d| + 0.5)` (`0.5 · 2 · 0.2` from `0x669f8c`,
  `0x669f88`, `0x62e47c`; the cap 2 is `0x669f88`).
- State `0xe`, mode 2, steer_mode 2; bytes `0x1827`, `0x15d8 := 0`.
- Clip `0xe0` (blend 0.3, not looped), clip2 `0x3a` (blend 0.3).
- `0x1954 := 0`, `0x1960 := 0`, `0x1964 := 1.0`, byte `0x15b0 := 1`; a
  sound (`0x25`), its handle to `0x159c`.

Then `FUN_004f10a0(P+0xe2c)` (not read), then `FUN_004b5ed0(M, 0)`:

- with a nonzero argument, `M+0xa84 := 7.0`;
- with 0, as here: `M+0xa84 := 2.5 · |(m.x - 0.28 w.x, m.z - 0.28 w.z)|`,
  where `m` is the body's momentum (not divided by the mass) and `w` is
  `M+0x9e8`/`M+0x9f0` (= `P+0xd54`/`P+0xd5c`). 2.5 is `0x633684`.

Then `0x194c := 0` and `0xd14 := 2` (5.3).

**Each frame in `0xe`**, the handler at `0x4d04e3` (read with capstone;
`FUN_004f4570(P+0x1008, 3, h, 0)` and `FUN_004c8f00` are not read and
write nothing the rider's motion uses):

1. Clip `0xe0` ended (`FUN_004cd070`) -> the clip held in `0x1928`
   (blend 0.3, **looped**), clip2 0.
2. J held -> state `0x23`, mode 5 (no further work this frame).
3. The stick timer `0x1954` reads **stick_x only**, and is tested
   *before* it grows:
   - `0x1954 > 0.15` and stick_x != 0: the impulse `-4 · (0,0,1) · mass`
     (`.bss` `0x6e91e0`, `FUN_0040f010`), then state `0x30` with class
     `0x15b8 := 4` if F is held (not newly pressed), else state `0x32`;
   - `0x1954 <= 0.15` and stick_x != 0: `0x1954 += h`;
   - otherwise `0x1954 := 0`.
4. The end test (`0x4d0745`): the window (5.3) holds and either
   `floor <= 0x1930` or (the body is within 5 of marker `0x15`, squared
   distance < 25, and `v · A < 0`). `floor` is -5.5 when the break is
   active with the break mode 4 or 5, else 0. If it holds,
   `0x1930 -= h` and `FUN_004cd410` decides: when the body is past marker
   `0xd` along the direction marker `0xd` -> marker `0xe` (dot > 0) the
   call returns true and the state becomes `0xf` (call `0x4d089d`; `JZ
   0x4d411f`, stay, is taken when false; true falls to `0x4d08aa`, state
   `0xf`). Otherwise (either test failing) the state also becomes `0xf`, the impulse
   `-2 · (0,0,1) · mass`, steer_mode `0xd14 := 0`.
5. done is set.

Markers in `wave2` sit at `0x4d74 + 32 · idx` (`(col, row)` at `+0`,
`+4`, the point at `+8`). The earlier reading was wrong in two places: the timer
reads stick_x only, and "clip ended -> `0x4a`" (`0x4d0b6b`) belongs to the
next handler, which starts at `0x4d0b63` (its own `P+0x30 := P+0x2c`), not
to `0xe`.

**The board update with steer_mode 2: `FUN_004b50e0(h)`** (`0x4b50e0..
0x4b58e3`), taken instead of the general path while grounded (LIMITS.md
section 1). In order:

1. `M+0xc..0x14 := R · M+0xf8` (`FUN_0059a1c0`).
2. The query `FUN_005c25d0` at the body position, no request offset, with
   verify = the ok byte `M+0x98d` and the previous point `M+0x990..0x998`
   as the warm start when it is set (the same distance arguments as the
   main query: `d1 = |pos - prev| + 1`, `d2 = d1` warm, else 1 and 0). It
   writes `M+0x98d`, `M+0x990..`, the normal and the water velocity;
   `FUN_005c22b0` gives the surface point `M+0xa88`. A range list decides
   whether the surface point replaces the query point `p`: it is at
   `0x90cd38 + 0x80 k` (`k` = 0 when the session word `+0x268` is 6, else
   2; items of `0x18` bytes, the count at `+0x24`), a run-time table that is
   not recorded. **Taken as empty** (*inference*): `p` is the query point,
   which reproduces every recorded `0xe` frame. The query record
   `M+0x338` is copied to `M+0x11c` (`0x87` words); `M+0x98c := M+0x98d`.
3. `A := P+0x1934`.
4. **The speed**: `M+0xa84 -= 0.6 · 0.5 · h` (`0x6682c0`, `0x6682c4`);
   if it is then above 7 (`0x63367c`), `:= 7`.
5. **The momentum** `:= M+0xa84 · A · mass`, replacing what was there.
6. **The pull towards the surface point.** `e = M+0xa88 - p`;
   `U = 30 · h · 6 · (e - (e·A) A)` (6 is `3 + 3`, `0x66834c`; 30 is
   `0x62f8c8`), plus the `.bss` vector `0x6e9768` (read as 0). **The
   part of `U` across the normal** `n = M+0x9f4` is added to the momentum:
   `momentum += U - (U·n) n`. (The earlier text said the part *along*
   the normal; the disassembly subtracts it.)
7. The orientation settle `FUN_004d5bc0(1, h, [0x669f48])` (LIMITS.md
   section 3.5; unread, ORACLE-FED as `jump_settle`).
8. **The body position and the board node go to `p`** (`0x4b5653..`), with
   no offset (the general path's node offset is not applied).
9. The lean: `M+0x9b4 := (-M+0x9b4 · M+0x9b0) · h + M+0x9b4`, then a
   rotation about the body axis `M+0xf8` by it (`FUN_0059a5d0`) into the
   node.
10. The turn rate `M+0xa6c := 0`; **zone `M+0xa48 := 5`**.
11. `FUN_005c2760(min, max, 1, 1)`: outside the grid box inset by 1 on
    each side, both query ok bytes `M+0x98c`, `M+0x98d := 0`.
12. A collision test `FUN_004ab790` (`*0x6e8d60`): on a hit, crash `0xc`
    (`FUN_004b0520(0xc, 0)`). Corrected (plan 7): `FUN_004ab790` itself
    raises the crash first, with a direction code 0..3 (`0x4abb36`); the
    caller's `0xc` (`0x4b58cf`) follows it. Not read; no recorded `0xe` frame crashes.

Measured, on the 0xe records of `takeoff_sebastian_1` (two jumps, 20
records): the axis is `(1, 0, 0)`, `momentum.x` equals `M+0xa84` exactly,
`M+0xa84` falls by 0.005 a frame (0.3 h), the zone is 5, the first jump
starts at the cap 7.0, and `0x1930` falls by `h` a frame. The port
reproduces every recorded `0xe -> 0xe/0x32` pair to within 3.8e-6 with the
settle fed (507 pairs over the four `takeoff_*` files and the older
recordings, section 8).

## 6. Fields read and written

| state | reads | writes |
|---|---|---|
| mode-4 pass | `0x34`, `0x38`, `0x1001`, `0x440`, `0x444`, the board node's world rows | `0x38`, `0x45f`, `0x461`, `0xdd4`, `0x448`, `0x44c`, `0x15dc`; on a mode change `0x18e4`, `0x1878`, `0x184c` |
| `0x4` | `0x30`, `0x18d4`, `0x18d8`, the controller | `0x30`, `0x2c`, `0x15b0`, `0x210`, the controller |
| `0x5` | F, G, stick, `0x30`, `0x190c`, `0x210`, marker `0x2b`, body z, the board node | `0x30`, `0x2c`, `0x34`, `0x15b0`, `0x15c8`, `0x15cc`, `M+0xa68`, `M+0xdc`, `M+0xe0`, `0x210`, `0x168`, `0x16c`, the controllers, turn's writes |
| `0x6` | as `0x5`, plus `M+4` | as `0x5`, plus `M+0x18` |
| `0x2` | `0x30`, `0x168`, `0x16c`, `0x19cc`, `P+0x54..0x68`, zone, the controller, `M+4` | `0x30`, `0x2c`, `0x34`, `0x15b0`, `0x19cc`, `0x210`, `M+0x18`, turn's writes |
| jump test | J, F, G, `0xe0c..0xe14`, `0xe00`, `0x15d8`, markers `0x14`, `0x17`, `0x1c`, zone, `surface_point` | `0x2c`, `0xd14`, `0x1924`, `0x194c`, `0x1958` |

## 7. Reads outside the snapshot (ORACLE-FED)

| what | where | holds | here |
|---|---|---|---|
| the animation controller | `*(*(P+8)+0xdc)` | the stand-up timer and the respawn delay | **now recorded** (`timers` region) |
| clip lengths | `*(0x669f24) + id·8` | `dur` on every clip set | **from the shipped data** (3.2): manifest 0 of `REPLAY8.RPL`, then the `.ANMX` header |
| `0x6e6668`, `0x6e6814`, `0x6e91e0`, `0x6e7030` | `.bss` | the respawn matrix; the `0xe` axes | read live: identity, `(1,0,0)`, `(0,0,1)`, `(0,1,0)` |
| the respawn gate | `0x6841f4`, `0x684294`, `0x6841f0`, byte `0x71c084` | the second `FUN_004cbf80` (3.5) | read live: 0, 0, 0, 1 |
| marker `0x11`, `0x2b`, `0x14`, `0x17`, `0x1c` | `wave2` `markers` | the ratio, `bl`, `cl` | in the snapshot |
| session words | `*0x71bff4 + 0xe0`, `+0xe4` | state 7's gate | single player: not read |
| `[0x6ecee8]`, `[0x6ecfdc]` | `.bss` | mode-4 `vr.x`; state 6's tail | 0 |
| the score `FUN_004cd2a0` | | the take-off score | no effect on the rider |

## 8. Verification and worked examples

### The recordings

`coverage_real.py --takeoff` drives the rider round respawn -> prone ->
stand-up -> riding -> wipe-out with `TakeoffSteer`. Prone, it draws a random
plan of one or two segments, each 10..90 frames of nothing, Up, Up+Left/Right,
Left, Right or Down, then F for 1..30 frames. Standing, it holds random keys
(nothing, Left, Right, Up, J, F). Riding, it holds random arrows with F taps,
then Down with a turn until the wipe-out. It records every stop in the
take-off states, the 20 stops after them and the last 30 of each wipe-out.
Nothing is placed or written apart from the idle-timer reset and the pause
menu's J.

| file | records | respawns | respawn -> stand-up cycles | size (NTFS-compressed after) |
|---|---|---|---|---|
| `takeoff_sebastian_1.snap` | 7457 | 19 | 18 | 274 MB |
| `takeoff_wavehouse_1.snap` | 8175 | 25 | 24 | 300 MB (cap) |
| `takeoff_trestles_1.snap` | 8181 | 26 | 24 | 300 MB (cap) |
| `takeoff_sebastian_2.snap` | 8179 | 26 | 25 | 300 MB (cap) |

The first Sebastian run was cut short (the machine restarted under it) at
18 cycles, below the 20 asked; `takeoff_sebastian_2` (seed 4) has 25. Every
record has `wave2` and `timers`. The one-step and chain tables below are the
first three files;
`takeoff_sebastian_2` gives the same picture: one step, all 6542 pairs on
the right state (position max 2.9e-6, momentum 1.7e-6, controller exact),
`0x168` 25/25, the jump 38/38 (2 jumps); chains of 60, 119 chains, 6535
steps, no state mismatch, momentum max 3.7e-5; whole cycles 25/25 to `0x4a`
on the real frame, 24 with momentum under 1e-4 (one paddling cycle reaches
9.0e-4); respawn momentum within 2.5e-2.

### What is predicted, and what is fed

The scratch port steps record N to N+1. It is `ride.rs` plus this document's
handlers, kept as `checks/takeoff/ride_takeoff.patch` (below), not in
`crates/`. It reads:

- record N: the player, body and node regions, and the controller from
  `timers`;
- record N+1: inputs, `h`, the wave globals (`wave`, `wave2`);
- N's buttons as the previous buttons;
- the wave query run by the port (`surface.rs`) from `wave2`, **no oracle**;
- the clip lengths from the shipped data (3.2).

Nothing else is read from N+1. Pairs: consecutive frames, state(N) in 2, 4,
5, 6.

**One step** (record N reloaded at every step):

| beach | state | pairs | next state | position max | momentum max | orientation max | lean | controller `t` |
|---|---|---|---|---|---|---|---|---|
| Sebastian | `0x2` | 1453 | 1453 | 1.9e-6 | 2.1e-6 | 8.8e-7 | exact | exact |
| | `0x4` | 2759 | 2759 | 1.4e-6 | 4.4e-16 | 5.5e-12 | exact | exact |
| | `0x5` | 521 | 521 | 1.2e-6 | 1.5e-6 | 1.4e-8 | exact | exact |
| | `0x6` | 685 | 685 | 9.5e-7 | 1.7e-6 | 1.9e-6 | exact | exact |
| Wave House | `0x2` | 1868 | 1868 | 3.8e-6 | 2.1e-6 | 4.2e-7 | exact | exact |
| | `0x4` | 3562 | 3562 | 1.9e-6 | 2.3e-13 | 7.3e-12 | exact | exact |
| | `0x5` | 646 | 646 | 1.4e-6 | 1.4e-6 | 6.7e-8 | exact | exact |
| | `0x6` | 733 | 733 | 3.8e-6 | 1.4e-6 | 8.4e-8 | exact | exact |
| Trestles | `0x2` | 1882 | 1882 | 3.1e-6 | 2.2e-6 | 1.6e-6 | exact | exact |
| | `0x4` | 3621 | 3621 | 3.8e-6 | 1.7e-13 | 1.5e-11 | exact | exact |
| | `0x5` | 160 | 160 | 1.9e-6 | 6.7e-7 | 6.2e-9 | exact | exact |
| | `0x6` | 998 | 998 | 2.9e-6 | 2.1e-6 | 1.9e-6 | exact | exact |

Transitions, all predicted: `0x4 -> 0x5`, `0x4 -> 0x6` (4, 5 and 6 in one
frame), `0x4 -> 0x2` (4, 5, then F), `0x5 -> 0x2`, `0x5 -> 0x6`, `0x6 ->
0x2`, `0x6 -> 0x5`, `0x6 -> 0x54` (the tail's crash), `0x2 -> 0x4a`, `0x2
-> 0x53`, `0x2 -> 0x54`. `0x168` at the take-off: 67/67.

**Multi-frame.** Everything is carried from the prediction: the player,
body and node fields and the controller (time, end, blend, elapsed, flags,
laps; a new clip takes its length from the data). Only N+1's inputs, `h` and wave
globals are read.

- Chains of 60 (disjoint, from every record in 2, 4, 5, 6, ending when the
  real rider leaves those states): Sebastian 101 chains, 5417 steps; Wave
  House 123 chains, 6753 steps; Trestles 122 chains, 6654 steps. **No state
  mismatch.** Sebastian and Wave House: position max 1.5e-5, momentum max
  5.7e-5. Trestles: position max 9.0e-4, momentum max 6.6e-3, from the one
  stand-up below (p95 2.7e-6 and 3.8e-6).
- **Whole cycles**, from the respawn record (state 4) to the first `0x4a`
  record, 98..374 steps each, 68 cycles. Every state is on the real frame
  in every cycle. Sebastian: 17 reach `0x4a`, 1 `0x53`, 1 crashes `0x6 ->
  0x54`. Wave House: 24 reach `0x4a` (the 25th runs off the file's end).
  Trestles: 22 reach `0x4a`, 3 crash to `0x54` (the crash step itself is
  LIMITS.md's and is not scored). Lean and the controller's time are exact
  throughout.

  | | Sebastian | Wave House | Trestles |
  |---|---|---|---|
  | cycles to `0x4a` with momentum max < 1e-4 | 15 / 17 | 19 / 24 | 20 / 22 |
  | median of the per-cycle momentum maxima | 9.6e-6 | 1.1e-5 | 7.7e-6 |
  | prone part (4, 5, 6): position / momentum max | 2.2e-5 / 2.4e-5 | 1.1e-5 / 1.9e-5 | 2.4e-5 / 5.3e-5 |
  | stand-up (2): position / momentum max | 6.0e-5 / 1.7e-4 | 7.1e-5 / 2.2e-4 | 8.1e-4 / 8.6e-3 |

  The error grows in the stand-up (mode 2, `g = 61`, 80 frames on the face
  with no steering), not in the prone part. The large Trestles figure is
  **one step of one cycle** (respawn at frame 7724), found with
  `takeoff_trace` `V=1`. Up to frame 8006 the error grows smoothly (position
  1.99e-4, momentum 8.2e-5). The step to 8007 jumps to position 8.07e-4,
  momentum 8.55e-3, and the next step falls back to 2.1e-3. That step is
  where the rider enters zone 5 (zone 11 at 8006), in both the prediction
  and the recording. It is a **discontinuity of the wave query**, not a
  missing term:
  - from the *recorded* 8006 the port's step is exact (0 error);
  - moving that record's `x` by the chain's own error (-1.98e-4) gives the
    same jump (8.68e-3);
  - the jump is a threshold, not a slope. Shifts of `x` by -0.5e-4 and -0.9e-4
    give momentum errors of 3.2e-5 and 6.1e-5; -1e-4 and -2e-4 give 8.7e-3. The
    shifts +1e-4 and +2e-4, and the same shifts at 8005, stay below 4e-5;
  - between -0.9e-4 and -1e-4 the query's surface point moves by 9.3e-4 in
    `z` for 1e-5 in `x`. *Inference*: the solve (`surface.rs`) changes
    branch there, for example an iteration count or a cell;
  - so a chain whose position is 1e-4 off at that point jumps with it.

  Every other cycle to `0x4a` of the first three files stays under 2.2e-4.
- **Whole cycles from the respawn itself** (`RESPAWN=1`). The chain starts
  from the respawn record with its momentum replaced by the prediction of
  3.5 and its controller built from the rule of 3.5. Nothing of `timers` is
  read, and the recorded momentum is not read. The position and the other
  fields are the record's; LIMITS.md section 4.1 predicts the position.
  The chain then goes on through state 4, paddling and the stand-up to
  `0x4a`. The crash exits are LIMITS.md's.

  | | Sebastian | Wave House | Trestles | Sebastian 2 |
  |---|---|---|---|---|
  | respawns: controller exact | 19 / 19 | 25 / 25 | 25 / 25 | 25 / 25 |
  | respawns: momentum error max | 2.45e-2 | 2.80e-2 | 2.90e-2 | 2.52e-2 |
  | cycles: ends | 17 `0x4a`, 1 `0x53`, 1 `0x54` | 24 `0x4a`, 1 file end | 22 `0x4a`, 3 `0x54` | 25 `0x4a` |
  | states on the real frame | all | all | all | all |
  | to `0x4a`: position / momentum max | 3.1e-2 / 3.2e-2 | 2.0e-2 / 3.7e-2 | 3.1e-2 / 2.1e-1 | 3.1e-2 / 8.8e-2 |
  | median of the per-cycle momentum maxima | 8.0e-3 | 4.7e-3 | 1.6e-3 | 3.3e-3 |

  The respawn's momentum residual (3.5) is carried through the cycle. It
  does not move any state change off its frame: the hidden timer, the
  take-off and the stand-up exit are all on time. The Trestles 2.1e-1 is the
  cycle from 7724 again: the query discontinuity above, met with a larger
  offset. The next largest, 1.5e-1 (Trestles, respawn 6667), was not
  examined.

### The checkers (`tools/compare/checks/takeoff/`)

`bash build.sh [WORKDIR]` builds them. It takes `crates/ksps-formats/src` at
commit `f7b6a61` (`BASE=` to change it) into WORKDIR and applies
`ride_takeoff.patch` to its `ride.rs`. The patch holds this document's
handlers and the data clip lengths (`load_clip_durs`). Then it builds the
examples. Nothing under `crates/` changes. The examples read the game data
from the install path.

| file | does |
|---|---|
| `examples/takeoff_onestep.rs` | one step from every record in 2, 4, 5, 6 (`CHAIN=60` for the chains; `JUMP=1` the jump test) |
| `examples/takeoff_trace.rs` | `FILE FRAME [STEPS]`: one chain, carried (`V=1` every step, `SUM=1` the summary, `RESPAWN=1` from the predicted respawn, `PERT=` a start offset) |
| `examples/takeoff_respawn.rs` | the respawn momentum (`RY=1` `R := Ry(π)`, `PRE=k` h = 0 passes, `SCAN=1` the field scan) |
| `examples/takeoff_clips.rs` | the data clip lengths against every clip set recorded |
| `takeoff_respawns.py` | the respawn frames of a file |
| `takeoff_cycles.sh`, `takeoff_cycsum.py` | every cycle of a file, and the summary of the tables above |

### Worked examples

All from `takeoff_sebastian_1.snap`; `h = 0.016666668` (the fixed step);
`m = 1`; `stat · S = 0.93 · 0.65 = 0.6045`; `M+4 = 17`. Numbers are the
recorded float32 values. Every output below equals the recorded one exactly.

**Example 1: the hidden timer ends, `0x4 -> 0x6`, frames 900510 -> 900511.**

Record N (900510): state 4, `0x30 = 4`, mode 4; the controller
`t = 2.3499985`, `dur = 2.3333335` (the get-up clip `0x147`
`ALL_W_1_L_GOB`, held in `0x18d4`; the label `0x210` says `0x144`, section
2), flags `0x1211`, laps -1 (not looped, so laps is not read). N+1's input: stick `(1, -1)` (Right+Up),
no buttons. The previous record had `t = 2.3333318 < dur`, so state 4 held
there.

- State 4: the clip has ended (`2.3499985 >= 2.3333335`) -> state 5, no
  done.
- State 5, entry: clip `0xff` (blend 0, looped), `0x15b0 := 0`.
  `stick_x = 1`: `0x15c8 := 1`, so the stick clip: `0x210 = 0xff != 0x103`,
  `0x190c = 0` -> clip `0x103` (blend 0.3, looped). Turn(4, 1).
  `stick_y = -1 != 0` -> state 6. Not upside, zone 14: done.
- The controller after the frame: clip `0x103`, `t = 0.016666668`,
  `dur = 1.0`, blend 0.3, flags `0x1a15`. Recorded: the same.
- Board update, mode 4: push 0 (state 6 has not run yet);
  `g = 5` and `lift = 5` cancel; `vr = (-0.0508399, 0, -2.3725502)`;
  keel `(-0.6547656, 0, 0.0190544)` and drag `(0.0635499, 0, 2.9656878)`,
  both with `L = 5`. Sum `(-0.5912157, 0, 2.9847422)`, times 0.6045 =
  `(-0.3573899, 0, 1.8042766)`.
- Momentum `(3.2002697, 0, 3.569669)` + h F = `(3.1943133, 0, 3.5997403)`.
  Recorded: `(3.1943133, -7.65e-9, 3.5997403)`.
- Lean `0 -> 0.026179943` (the turn's first step); `0x30 = 5`, state 6.
  Recorded: the same.

**Example 2: paddling, `0x6 -> 0x6`, frames 900520 -> 900521.**

Record N: state 6, stick `(1, -1)`. `pos = (11.552128, -6.79e-9,
-4.506298)`, `momentum = (2.7449389, -7.68e-9, 3.5801225)`, `R2 =
(-0.28680784, 0, -0.95798814)`, lean 0.18899046, `0x15c8 = -1`, clip `0x100`
at `t = 0.15`.

- State 6: no F, no G. Turn(4, 1) with the prone lean set.
  `stick_y = -1`: `0x15c8 := -1`; push `M+0x18 := 0.25 · 17 = 4.25`.
- Board update: the heading `c = (-0.3145493, 0, -0.9492411)`; push
  `c · 4.25 = (-1.3368345, 0, -4.0342746)`; `vr = (-0.6925597, 0,
  -2.5448747)`; keel `(-4.8895082, 0, 1.6202344)`; drag `(0.8656996, 0,
  3.1810932)`. Sum, with gravity and lift, `(-6.244494, -0.1764708,
  1.0316653)`; times 0.6045 = `(-3.7747965, -0.1066766, 0.6236417)`.
- Momentum after integration `(2.6820257, -0.001778, 3.5905166)`, projected
  on `n = (0, 1, 0)` keeping the speed: `(2.6820261, -7.68e-9, 3.590517)`.
  Recorded: `(2.6820261, -7.683412e-9, 3.590517)`.
- Position `(11.597877, -6.92e-9, -4.4466295)`, lean 0.20099612, controller
  `t = 0.16666667`. Recorded: the same.

**Example 3: the take-off, `0x5 -> 0x2`, frames 897050 -> 897051.**

Record N: state 5, `0x168 = 1`, `0x16c = 0`, clip `0x103` at `t = 0.05`;
N+1's input: F, stick 0.

- State 5: F held -> the take-off. `ratio = d / v` with
  `d = 14.2847013`, `v = 6.8386269`: `2.0888259`; `0x168 := trunc(6.2665)
  = 6`; `0x16c := 1`; no score call (`0x168 >= 5`). State 2, mode 2. The
  tail: no crash. Done.
- The board update runs in **mode 2**: `g = 61`, `L60 = L74 = 1`, push 0.
  Force `(-9.8681698, -0.1950586, 3.3338974)`; momentum
  `(3.0965192, 4.66e-10, 3.7176356)`. Recorded: the same.
- `0x30` stays 5 (state 2's handler has not run); the controller keeps clip
  `0x103` (`t = 0.06666667`). Recorded: the same.

**Example 4: the stand-up ends, `0x2 -> 0x4a`, frames 900619 -> 900620.**

Record N: state 2, `0x16c = 1`, `0x19cc = 0`, zone 6; the controller clip
`0x106`, `t = 1.3499994`, `dur = 1.3333334`. The record before had
`t = 1.3333328`, just short of the end.

- Prologue (mode 2): no jump (no F release).
- State 2: turn(4, 0); push 0.85; done. The clip has ended: `0x16c` set, the
  ratio again `3.2518845 / 5.8697586 = 0.554`, `trunc(1.66) = 1 < 5`, so the
  score call and state `0x4a`, mode 2, `0x15b0 := 1`. Stand clip:
  `0x19cc := 1`; zone 6 is not in {5, `0xc`, `0xb`, 3, 0}, so
  `P[0x54 + 4] = 0x16b`; clip `0x16b`, blend 0.3, looped.
- Recorded N+1: state `0x4a`, clip `0x16b`, `0x19cc = 1`, the controller
  `t = 0.016666668`, `dur = 1.0`, flags `0x1a15`; position
  `(13.93449, -0.10942386, 5.2088)`, momentum `(1.8098433, 1.006239,
  5.733081)`: all equal to the prediction.

**Example 5: one whole cycle, frames 900370 -> 900620 (250 steps).**

From the respawn record 900370 (state 4, the get-up clip `0x147` at
`t = 0.016666668`), carried forward with nothing reloaded:

- 140 steps in state 4 (the controller runs from 0.0167 to 2.3499985);
- the exit to 6 at 900511 (example 1);
- 27 steps paddling (Up+Right), F at 900538 (`0x168 = 5`, `0x16c = 1`);
- 82 steps of stand-up, clip `0x106` from 900539;
- `0x4a` at 900620 (example 4).

Every state is on its real frame. Position error 0 on all 250 steps;
momentum max 1.6e-6; lean and the controller's time exact.

## 9. Not covered

- **`0xe`, the parts left open.** The range list at `0x90cd38` is taken as
  empty and the `.bss` vector `0x6e9768` as 0 (both run-time values, not
  recorded); the settle `FUN_004d5bc0` is ORACLE-FED; the collision test
  `FUN_004ab790` is not read. The `0xe -> 0xf` exit is ported but state
  `0xf`'s force is not, nor `0x23`, `0x30` and `0x56`.
- **States `0x3`, `0x7`, `0x56`**: read (`0x3`, `0x7`) or only named
  (`0x56`); none occurs in the recordings.
- **The clip length source**: header or per-track. The loader reads
  `anim+0x10`. The 53 `.ANMX` files whose two lengths differ include none of
  the recorded clips (3.2).
- **The respawn momentum** is predicted to within 2.9e-2, not exactly. The
  missing input changes between respawns and is not in the player or body
  regions (3.5). The respawn position is LIMITS.md's (section 4.1).
- **The respawn's second `FUN_004cbf80`**: the call path is read and its
  gate words were read live once. That the gate holds at every respawn is
  *inference*, though it agrees with all 96 records.
- **The wave query's discontinuity** at Trestles frame 8006 (section 8) is
  located but not explained inside `surface.rs`.
- **The session gate** of state 7 (two players) is not read.
- **The zone-9 stand clip** (session table) is not ported.
- **The port** lives in `crates/ksps-formats/src/engine/takeoff.rs` (states
  `0x4`, `0x5`, `0x6`, `0x2`, `0xe`); the old patch
  `checks/takeoff/ride_takeoff.patch` is superseded. A limits clip set
  (`controller:limits clip`) restarts the carried controller but keeps its
  flags and blend, an approximation of `FUN_004ccc70` for the limits states.
