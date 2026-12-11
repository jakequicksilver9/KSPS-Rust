# Snapshot file format

One file records a run of the real game, one record per game frame: the inputs
plus raw memory regions of the rider. Written by `snapshot.py`, read by
`snapshot.py` and by `crates/ksps-formats/src/snapshot.rs`. Little-endian.

## Layout

- bytes 0-7: magic `KSPSNAP1`
- u32: header length *H*; then *H* bytes of UTF-8 JSON:
  `{"pe_timestamp": int, "beach": str, "fixed_step": bool, "regions": [{"name": str, "size": int}, ...], "notes": str}`
- then records until end of file: `u32 frame, f32 clock, f32 dt, u32 flags,
  f32 stick_x, f32 stick_y, u32 buttons`, followed by each region's bytes in
  header order.

Flags: bit 0 `NO_RIDER` (the record carries no region bytes), bit 1 `DEMO` (a
replay is playing), bit 2 `PAUSED`, bit 3 `WRITTEN` (the recorder wrote to game
memory since the previous record).

A trailing partial record is ignored by readers. The reader also rejects a
file whose `pe_timestamp` is not that of the build the regions were located in
(`0x3f40da1b`).

`Writer.flush()` pushes the records written so far to the file; `snap_real.py`
calls it after every record, so a file whose recorder died reads back whole.

## Regions

Recorded by `snap_real.py`, in this order. `player` is `tap_real.player_ptr(p, 0)`,
player slot 0, `*(*0x6ee5d0 + 0x140)` (the self-test compares it with the
tap's default, the session's active player); a record is
`NO_RIDER` when that or `*(player+0x08)` is null.

| name | base | size | evidence |
|------|------|------|----------|
| `player` | `player_ptr(0)` | `0x2000` | Measured (capstone on `kspsOLD.exe`): the object is allocated with size **`0x1a54`**. The player vtable `0x633880` is stored at two places only: `0x4c93b6` inside the constructor `FUN_004c91b0`, and `0x4ca5ed` in its destructor `FUN_004ca5d0`. The constructor's only two callers, `0x521b37` and `0x52391a`, each call it on the result of `call 0x530640` (the allocator; its first argument is the size) with `push 0x1a54` (`0x521b14`, `0x5238fe`). The highest player offset in the tools so far, `0x19f0` (device key), lies inside. So `0x2000` already covers the object; the last `0x5ac` bytes (`0x1a54..0x1fff`) are past its end (heap neighbours) and mean nothing. |
| `node` | `*(player+0x08) + 0x0c` | `0x40` | The position node's 4x4 matrix (REAL_TAP.md, Fields and `yaw`); `+0x30` is the translation tap_real reads as x,y,z (self-test: equal on 600/600 records). |
| `node2` | `*(player+0xe18) + 0x0c` | `0x40` | A second node's matrix (field mapping is a later task). The constructor zeroes `player+0xe18` (`0x4c93d3`); a null pointer is recorded as 64 zero bytes (not seen in the recordings so far). |
| `body` | `*(player+0x374)` | `0x100` | The rigid body (REAL_TAP.md: `+0x00` mass, `+0x6c` momentum). A null pointer is recorded as zeros (not seen so far). |
| `wave` | globals `0x949840, 0x949698, 0x948ec0, 0x938758, 0x938754, 0x948cc8, 0x948cc0, 0x952a38, 0x952a2c, 0x90e3d4, 0x90e0b8, 0x684310, 0x952a20`, 4 bytes each, in this order | `52` | The `rw_*` wave globals (REAL_TAP.md, "The real wave"); `0x952a20` is the flag that negates the wave velocity. |
| `view` | `0x953ff0` | `0x80` | The projection at `0x953ff0` and the view matrix at `0x954030` (REAL_TAP.md, "Is the picture mirrored?", found by a memory scan in a free surf). Measured here: the recorded projection reads m00 1.376, m11 1.835, as there. |
| `wave2` | the entries below, in this order | `0x6b78` | What the surface query reads beyond `wave`: the ranges of WAVE_QUERY.md "Missing from the snapshot", in its order, then the query tap's copy of the request. Files recorded before it have no `wave2` region; readers must treat it as optional (`WaveGlobals::extra`). |
| `timers` | the entries below, in this order | `0x190` | The animation controllers of channel 0 of the rider node and of the board node (TAKEOFF.md section 3): the stand-up timer and the respawn delay. Heap objects reached through pointers. Files recorded before it have no `timers` region; readers must treat it as optional (`Frame::timers`). |

### The `wave2` region

Offsets are within the region. "Ptr" entries record the object a pointer
points to, read through the pointer at each stop (zeros when it is
null). Everything named here is from WAVE_QUERY.md (read from
`kspsOLD.exe`); the evidence column says what was measured live for this
region. Later accounts read more of the same bytes; those uses are cited in
the rows (WAVE_TIMELINE.md, WAVEMESH.md, CAMERA.md, VISUALS.md).

| offset | name | base | size | what, evidence |
|--------|------|------|------|----------------|
| `0x0` | `c` | `0x948cac` | 4 | across-wave water speed (f32) |
| `0x4` | `iter_cap` | `0x68455c` | 4 | Newton iteration cap (25, then 37 after the first bisection) |
| `0x8` | `render_cols` | `0x951088` | `0xc8` | render column table, 50 f32 of its 51 (the 51st is `xhi`). Built by `FUN_005bf230` (WAVE_TIMELINE.md 5.2); the x of the drawn wave's columns (WAVEMESH.md 3) |
| `0xd0` | `render_cols_n` | `0x6840c4` | 4 | its count |
| `0xd4` | `render_rows` | `0x950e38` | `0x78` | render row table, 30 f32 of its 31 (the 31st is the last row knot, `n-1`). Static (WAVEMESH.md 3) |
| `0x14c` | `render_rows_n` | `0x6840c8` | 4 | its count |
| `0x150` | `wave_index` | `0x90e428` | `0x3c` | per-wave index table, 3 waves x 5 dwords (`+0` slot index, `+4` WAVEDATA record) |
| `0x18c` | `ripple_enable` | `0x684200` | 4 | what `*(0x948a88)` points at |
| `0x190` | `grid_box` | `0x6840b4` | `0x10` | `xlo, xhi, zlo, zhi` |
| `0x1a0` | `slot_ptr` | `0x6840f4` | 4 | pointer to the wave slot |
| `0x1a4` | `slot` | ptr `[0x6840f4]` | `0x2808` | the wave slot (`0x930db0 + i*0x2808`): planes at `+0x1400/+0x1800/+0x1c00/+0x2000`, rows `+0x2800`, columns `+0x2804`. `+0x0..+0x13ff` is the colour plane the wave is drawn with: `+0x140*column + 0x14*row`, five f32 (tint B, G, R; `+0xc` the translucency mask; `+0x10` the foam weight; WAVEMESH.md 4). The pointer is into the static slot array, not the heap |
| `0x29ac` | `x_knots` | `0x949848` | `0x40` | |
| `0x29ec` | `row_knots` | `0x951b78` | `0x40` | |
| `0x2a2c` | `row_cubics` | `0x94ee00` | `0x2000` | per-row cubics and z rows (`[0x684520]`) |
| `0x4a2c` | `rest_spline` | `0x9496a0` | `0x100` | |
| `0x4b2c` | `index_spline` | `0x9385c8` | `0x100` | |
| `0x4c2c` | `ride_knots` | `0x949078` | `0x40` | marker-1 ride line |
| `0x4c6c` | `ride_count` | `0x92c654` | 4 | |
| `0x4c70` | `ride_coeffs` | `0x951178` | `0x100` | |
| `0x4d70` | `t_star` | `0x90e6a4` | 4 | |
| `0x4d74` | `markers` | `0x952268` | `0x740` | 58 marker records of 32 bytes: column and row parameter at `+0`, `+4`, the grid point at `+8` (WAVE_QUERY.md). Beyond the query's: marker 30's row bounds the translucency mask and markers 41, 42 box the foam (WAVEMESH.md 4); markers `0x24`, `0x25`, `0x28` are the camera's curl test (point `wave2 + 0x4d7c + 32k`, CAMERA.md 4) |
| `0x54b4` | `ripple` | `0x948a58` | `0x254` | the ripple object |
| `0x5708` | `mode_obj` | `0x92c368` | 4 | installed break-mode object pointer |
| `0x570c` | `mode_ptrs` | `0x684508` | `0x18` | the six mode-object pointers |
| `0x5724` + `0x2f0*m` | `mode_0` .. `mode_5` | ptr `[0x684508 + 4*m]` | `0x2f0` each | the six break-mode objects. Not heap objects: measured live, the six pointers are the static addresses WAVE_QUERY.md names (`0x92bcd8, 0x90d5f0, 0x92c370, 0x951fd0, 0x951bf8, 0x90e0d0`, in the image's `.data`, `0x658000..0xcdc8d8`), and each object's `+0x30` points at the enable word listed next, in order. Size `0x2f0` is WAVE_QUERY.md's `+0..+0x2ef`; the highest field the query reads is the Tongue second shape's constants, `+0x2d4..+0x2eb`. The closest two objects are `0x3d8` apart (`0x951bf8`, `0x951fd0`), so the ranges do not overlap |
| `0x68c4` | `mode_enables` | `0x684204, 0x6841e0, 0x684208, 0x6841e4, 0x68420c, 0x6841e8` | `0x18` | the six enable words, 4 bytes each, in this order (mode 0..5) |
| `0x68dc` | `wavedata` | `0x92c6e8 + 0x248*b`, `b = [0x90e42c + 20*rw_wave]` | `0x248` | the `WAVEDATA.DAT` record of the current wave, read at each stop. Zeros if `rw_wave > 2` or `b > 64` (not seen). Slots 2, 3 are TileU, TileV (WAVEMESH.md 2); slots 22..111 are the particle emitter rows of types 0..2 (VISUALS.md 1.1) |
| `0x6b24` | `veto_flag` | `0x6e9998` | 4 | the per-player word of the zone-16 veto, player 0 (`0x6e9998 + 532*player`) |
| `0x6b28` | `request` | `0xcddf00` (the tap's copy) | `0x50` | the query tap (below): `+0x00..+0x43` the request block of the main query call (P at `+0`, `d1` `+0x1c`, `d2` `+0x20`, `R*(0,0,0.2)` `+0x24`, the WAVEDATA index `+0x30`, body y `+0x34`, ...), `+0x44` `warm`, `+0x48` `on_water` (low bytes of the call's arguments 2 and 3), `+0x4c` the number of main query calls since the tap went in |

**The request point is not in any other region.** WAVE_QUERY.md: the query
point is `P = pos + R*(0,0,0.2)` with `pos` the body position between the
body step and a later write to `body+0x20` in the same board update. Measured
on `fm_ride.snap` (13726 riding records with a rider before them): `query_x`
against the *previous* record's `position.x + 0.2*row2.x` has median error
0.167 and is never within 1e-5; against the same record's, median 2.8e-5,
within 1e-5 on 4231 (31%). Only `P.x` survives the query (`query_x`); `P.y`
and `P.z` are overwritten by the solve. A scan of the game's writable memory
at a held stop found no copy of `P` (the board update's stack block is
reused by then). So the recorder takes it at the call.

**The query tap** (`snap_real.QueryTap`). The main query call at `0x4b2b08`
(`e8 c3 fa 10 00`, `call 0x5c25d0`, arguments on the stack: the block
pointer, `warm`, `on_water`, 1, 0, -1, -1) is redirected to a 192-byte stub
at `0x62dc00`, in the zero padding of `.text` (virtual size `0x22c322`, so
`.text` ends at `0x62d322`; `.rdata` starts at `0x62e000`). The stub copies
the block's 17 dwords and the two arguments to `0xcddf00`, in the zero
padding of `.data1` (virtual size `0x8e0`, page to `0xcde000`), increments
the call count at `0xcddf4c`, restores `eax`/`ecx` and jumps to
`0x5c25d0`. Code is patched only while every thread is held:
`snap_real.record()` and `coverage_real.Rig` install the tap (and the step
pin) after the first held step, before the first record. On detach, a
gamectl detach hook puts the call site back (one 5-byte write, held). A
signal that arrives mid-step is deferred until the step returns, so the
detach runs held. The stub and its copy are left in place: nothing reaches
them once the call is back, and the next tap accepts them. If the tracer is
gone (game running), the hook writes nothing and says so. `gamectl.py
--recover` (and `coverage_real.py --unpin`, which now calls it) stops every
thread before it puts the call site and the clamp back. A restart undoes it
all. A record's request is that frame's only when the count
went up by exactly 1 since the previous record; airborne and off-grid frames
do not make the main call.

Measured (`coverage_real.py --summary`, `query_sebastian_1` /
`query_wavehouse_1`): the count went up by exactly 1 on 14753/15359 and
8397/8581 record pairs and never went down; on every riding record with a new
request (6056/6056, 3738/3738) the copied `P.x` is bit-equal to the recorded
`query_x` (`player+0x6a4`). The copied `P` against the same record's
`position + 0.2*row2` differs by a median of 0.0017 / 0.0052 in its largest
component (p90 0.012 / 0.017, max 0.061 / 0.066, within 1e-5 on 4 / 2
records), so the recorded body does not stand in for `P`.

**Stability (measured, `snap_real.py --wave2-check`, Sebastian, h pinned,
random arrows).** Read twice at one held stop, and again after a 1 s
wall-clock pause: byte-equal. Over 1200 and 600 held steps, the entries that
changed from one stop to the next:

- every step: `render_cols` (49 of 50 words; 1155/1200 and 599/600 steps),
  `request` (the tap, whenever the main query ran);
- in the building phase only: `c` (622/1200, 264/600 steps; constant in
  phase 1, as WAVE_QUERY.md's ease factor `f = 1` predicts);
- at a new wave only (the step into phase 0, 1 or 2 steps): `slot_ptr`,
  `slot` (174 words), `row_cubics` (789 words), `markers` (54 words),
  `mode_obj`, and `mode_3` (`+0x2a4, +0x2c4, +0x2e4`);
- every step, in the break-mode objects, words outside the fields
  WAVE_QUERY.md says the query reads: Rush (`mode_0`) `+0xc..+0x1c` and 24
  words in `+0x270..+0x2ec` (599/600 steps), Surge (`mode_2`)
  `+0x298..+0x2a0`, BigRush (`mode_1`) `+0x25c, +0x2ac, +0x2cc`.
  Most of these are not the mode objects' own words. The non-Tongue objects
  end well before `+0x2f0` (only Tongue has the second shape out to
  `+0x2eb`), so the fixed `0x2f0` window takes in neighbouring globals:
  Rush `+0x270` is `0x92bf48`, Surge `+0x298` lies in a separate object at
  `0x92c5d8`, BigRush `+0x25c` is `0x90d84c`. Each of those addresses occurs
  as an absolute operand in `.text` (raw byte search of `kspsOLD.exe`:
  `0x92bf48` at `0x5c3312`, `0x5c39b8`, `0x5c3fbe`; `0x92c5d8` at
  `0x5c33d2`, ...; `0x90d84c` at `0x5b11a7`, `0x5b2bb8`, ...). Rush
  `+0xc..+0x1c` are the object's own fields: `FUN_005c23e0` reads them to
  build the player's break-state copy (`break_*`, FIELD_MAP.md). Neither
  group is a query input. The region is unchanged: a reader takes only the
  fields WAVE_QUERY.md lists.

Never changed in those runs: `iter_cap`, both counts, `render_rows`,
`wave_index`, `ripple_enable`, `grid_box`, the knots and splines,
`ride_*`, `t_star`, `ripple`, `mode_ptrs`, `mode_4`, `mode_5`,
`mode_enables`, `wavedata`, `veto_flag`. `rw_stage` stayed 0 in both runs.

### The `timers` region

| offset | name | base | size | what |
|--------|------|------|------|------|
| `0x0` | `node_ptr` | `*(player+0x08)` | 4 | the rider node |
| `0x4` | `track_ptr` | `*(node+0xdc)` | 4 | its channel-0 animation controller (0 if `node_ptr` is 0) |
| `0x8` | `track` | `[track_ptr]` | `0xc0` | the controller: `+0x48` time, `+0x4c` step, `+0x50` end, `+0x54` speed, `+0x58` blend duration, `+0x5c` elapsed, `+0x60` flags, `+0x64` laps (TAKEOFF.md 3.1). Zeros when the pointer is 0 |
| `0xc8` | `board_ptr` | `*(player+0xe1c)` | 4 | the board node |
| `0xcc` | `board_track_ptr` | `*(board+0xdc)` | 4 | its channel-0 controller |
| `0xd0` | `board_track` | `[board_track_ptr]` | `0xc0` | as `track` |

The controller is what `FUN_004cd070` ("the clip has ended") reads, so it
times state 4, the stand-up, the wipe-out phases and the respawn (TAKEOFF.md,
LIMITS.md section 4.4). The world update advances it after the player update
(`0x40bd20` from `0x5283d0`), so a record holds the time after the frame's
advance. Measured on the three `takeoff_*_1.snap`: both pointers non-null and
the rider controller active on every record; a port that carries the
controller forward from one record predicts the next record's time exactly
on every take-off pair (TAKEOFF.md section 8). The `0xc0` size covers the
fields read (to `+0x65`) with margin; the bytes past them are not used.

### What a record means (`snap_real.py`)

Measured: the recorder holds the game with `gamectl` at the frame-begin
breakpoint, fixed step on. A record is taken at a stop: the previous frame's
simulation is finished, this frame's render has not begun. `frame` is
`G_FRAME` before this frame's increment (consecutive in every recording so
far); `clock` is `G_CLOCK` (`0x71c074`), `dt` is `G_DT` (`0x71c078`), the step
the previous frame took. `stick_x`, `stick_y`, `buttons` are
`tap_real.InputModel` on the player's device state at the stop (0 with no
rider; during a demo this is the keyboard, not what the demo plays).

Which record drives a step: the step from record N to N+1 uses the inputs and
step length `h` (body+0x80) recorded in N+1, not N. Measured: 4a->1c has
`stick_x` 0 in N and -1 in N+1 in 735 of 760 transitions, 4a->3d 0 then +1 in
380 of 404; `h` is stored during the step, and the body-position residual
median is 0.0056 with N+1's `h` against 0.0081 with N's. `census.py` and the
rebuild's `engine::step(state_N, inputs_N+1, h_N+1)` follow this.

Flags as the recorder sets them:

- `NO_RIDER`: the player pointer or `*(player+0x08)` is null. Measured in a
  recording started at the title screen and driven to a free surf: the first
  4467 records were `NO_RIDER`, none after the first rider record, and every
  rider record's node matrix had a unit first row.
- `DEMO`: the replay object's mode, `*(0x6e3078+0x14)`, is 2 (playing).
- `PAUSED`: bit `0x10` of `*(*0x71bff4 + 0xf6)` set and bit `0x04` clear --
  the test at `0x51743a..0x517446` that sends the session update to its
  paused branch (`0x5174ee`, which sets `G_DT` to 0); the pause routine
  `FUN_00510800` sets `0x10`. It is read at the stop, so it governs the *next*
  frame's update while `dt` is the previous one's: in that recording 70 of
  71 `PAUSED` records had `dt` 0; the other directly followed a single
  unpaused record, so its `dt` is that unpaused frame's. At the title screen,
  with no session update running, `dt` reads 0 without `PAUSED`.
- `WRITTEN`: the recorder wrote to game memory since the previous record.
  The first record always carries it (the fixed-step bit was set before it).
  The only other write: when the idle timer `player+0x18e0` has passed 170 s
  (the game opens its pause menu at 180 s), it is set to 0 after that
  record, and the next record is `WRITTEN`.

Keys (`--keys`, lines `<frame-offset> <down|up> <key>`, X keysym names, sent
with `drive_real.Injector`): an event at offset *k* is sent at the stop of
record *k*, after the record is written. Measured: `Up` down at 20 and up at
80 showed as `stick_y` -1 from record 21 to record 80, i.e. the first record
that can show a key is the next one.
