# Snapshot file format

One file records a run of the real game, one record per game frame: the inputs
plus raw memory regions of the rider. Written by `snapshot.py`, read by
`snapshot.py` and by `crates/ksp-formats/src/snapshot.rs`. Little-endian.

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
