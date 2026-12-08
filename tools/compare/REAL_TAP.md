# The real-game telemetry tap: evidence

`tap_real.py` reads the rider out of a running `ksps.exe` under Wine through
`/proc/<pid>/mem` (read-only, root in WSL) and writes `SCHEMA.md`'s CSV.

```sh
# inside WSL (from Git Bash: MSYS_NO_PATHCONV=1 wsl.exe -d Ubuntu -- python3 ...)
python3 /mnt/c/Projs/KSPS/tools/compare/tap_real.py -o /tmp/real.csv --duration 120
# the same, and also check every demo frame against the .RPL on disk:
python3 /mnt/c/Projs/KSPS/tools/compare/tap_real.py -o /tmp/real.csv --duration 300 \
    --check-replay "/mnt/c/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data/DEMOS"
```

Options: `--frames N`, `--player 0..3`, `--pid`, `--no-zone`, `--no-input`.

To get a live ride without a human (inside WSL, as root):

```sh
cd /mnt/c/Projs/KSPS/tools/compare
python3 drive_real.py --to-freesurf        # title/attract/any pre-ride menu -> free surf
python3 tap_real.py -o /mnt/c/Projs/KSPS/captures/compare/live.csv --duration 330 &
python3 drive_real.py ride --seconds 320 --log /mnt/c/Projs/KSPS/captures/compare/live_keys.csv
```

`bash record_live.sh NAME [SECONDS] [ride options]` does those two together
and writes `captures/compare/NAME.csv`, `NAME.err` and `NAME_keys.csv`.
`ride` steers on the live telemetry by default (`--policy feedback`, see
"A ride that lasts" below); `--policy random --seed N` is the old seeded
alternation. `drive_real.py` also has `probe`, `bindings` (the registry's key
slots), `snap OUT.png`, `key K`, `down K`, `up K`, `seq "Return wait:2 Left j"`.

Besides the schema's fourteen columns the tap writes the optional trailing
columns `yaw`, `dt` and the real wave's `rw_*` (below); `--no-extra` leaves
them out.

## Which build

The installed `ksps.exe` in the Wine prefix
(`/root/kspswine/drive_c/Program Files/Aspyr/Kelly Slater's Pro Surfer/Game/ksps.exe`)
has SHA-256 `0e454e45...f5c6d`. That is the same image as the analysed
`kspsOLD.exe` and as `DISC 1/Win/.../ksps.exe`. So the addresses carry over.

Two other copies are **different images**, and nothing here applies to them:
- `Kelly Slater's Pro Surfer/Game/ksps.exe` in the repo (`5b042fe2...`)
- another exe (`a2703978...`)

The tap checks the PE timestamp `0x3f40da1b` and four 16-byte code signatures
before it reads anything. If they do not match, it stops.

## How it was established

The ground truth is the attract mode. Left at the title screen, the game
plays the three shipped demos in rotation, one after another. It did this
unattended in this session: Pipeline (`REPLAY4`), then Bells (`REPLAY8`), then
Mundaka (`REPLAY0`). The demo files are on disk, so every field that playback
drives can be compared frame by frame against the file, using the replay
object's own cursor.

**Static evidence.** Two functions name the fields:
- The replay **recorder** reads the rider's fields during live play.
- The replay **playback** writes the same fields back during a demo.

So a field that matches the file during a demo is the field the recorder
reads in live play.

| function | role | what it touches |
| --- | --- | --- |
| `FUN_004eb1a0` | records a sample | position = translation of `*(player+0x08)`'s matrix at node `+0x0c` (row 3, so `+0x3c`); second node `*(player+0xe18)` |
| `FUN_004eb2f0` | plays a sample back | same two nodes; floats 17..19 to `*(player+0x374)+0x6c`; floats 14..16 to `player+0xd54..` |
| `FUN_004eb840` | packs the frame record | word0 bits 0..6 = `player+0x2c`; word1 bit 26 = `player+0x454 & 1`; word1 bit 27 = (`player+0xdb4 == 9`) |
| `FUN_004ed3e0` | playback tick | cursor at `R+0x2c`; samples lerped at `((cursor&3) + R+0x34 / R+0x44) * 0.25` |
| `FUN_004ec5d0` | replay dispatch | mode `R+0x14`: 1 record, 2 play, 3 stopped |

Here `player = *(*(0x6ee5d0) + 0x140 + 4*i)` and `R = 0x6e3078`, a static
object, passed as `ecx` at `0x51731b`.

## Fields

### Confirmed: observed tracking the ground truth

These were checked on the live game with `--check-replay`, over all three
demos, and before that with ad-hoc probes. Totals: about 15,000 demo frames
across five runs.

- **Player pointer: `*(*(0x6ee5d0)+0x140)`.**
  Slot 0 during the demos. In live play the active slot comes from
  `*(*(0x71bff4)+0xe8)`. That rule is read from `FUN_004ec5d0`'s record arm and
  has not been seen in live play.

- **`x, y, z`: `*(player+0x08) + 0x3c`, three floats.**
  The final run covered **6256 consecutive demo frames**: 1552 of `REPLAY0`,
  3204 of `REPLAY4` and 1500 of `REPLAY8`. In every one, the position equalled
  the file's sample, interpolated the way playback does it, to below 0.001
  (max error 0.0000).

  Earlier runs left 0.2–0.3% of frames off by up to 7.8. That was the check's
  own mistake, not the tap's. Playback spreads a record over `R+0x44` engine
  frames, with a sub-frame counter at `R+0x34`. The check was ignoring that
  term, and once it was included every frame matched.

  Inside one frame, the node really does hold a stale value for about 0.1 ms
  while it is being updated. To stay clear of it, the tap:
  - reads straight after the frame counter ticks, which falls between updates;
  - requires two identical reads 0.5 ms apart.

  "Unsettled" frames, where those reads never agreed, were 0 in that run.

  This is the frame `.RPL` records: the wave grid's own frame, per `SCHEMA.md`.

- **`state`: `player+0x2c`, u32.**
  It equals the recorded state id (word0 & 0x7f) on 100% of demo frames, in
  every run.

- **`airborne`: byte `player+0x454`.**
  - It equals the recorded word1 bit 26 on 100% of frames (one frame in 3011
    differed at a transition).
  - That it means *airborne* is a strong inference. It is 1 in states
    0x01/0x0b/0x12 (air, fall) and 0 in the riding states. The rider's y
    reads p50 7.2 when it is 1 and −0.18 when it is 0.
  - It agrees with `surf.rs`'s reading of `FUN_004cdc80`, which treats
    `R+0x454 == 0` as on the water.

- **`vx, vy, vz`: momentum `*(player+0x374)+0x6c`, divided by mass
  `*(player+0x374)+0x00`.**
  - The momentum equals the file's interpolated floats 17..19 on all 6256
    frames (max difference 0.0000).
  - The mass read 1.0 live.
  - That the result is a velocity in units per second of game time is
    **inferred**, from a check against the tap's own position and `t`:
    differentiate position (central difference over two rows) and fit it as
    `d(pos)/dt = k * v`.
    - It gives **k = 0.936–0.952** over three runs (2324, 1020 and 6246
      frames).
    - The per-frame residual is p50 1.1–1.3 and p90 2.5–3.0 units/s.
    - So it is the right quantity and the right units, but about 5–6% larger
      than the derivative of the logged position, and not exactly equal to it.
  - Two possible causes, neither tested:
    - momentum is sampled at a different point in the step from the node;
    - the node is not the body's centre of mass.
  - If the diff needs exact consistency with position, differentiate the
    position.

- **`t`: game clock `0x71c074` (float, seconds).**
  - `FUN_00577840` adds the step to it. The step is a fixed 1/60
    (`0x3c888889`) when `0x71c088` bit 0 is set, otherwise the argument.
  - During a demo, playback sets it to the recording's time. It equalled the
    track's time field exactly.
  - Under Wine the game ran at roughly 15–25 frames per wall-clock second, so
    game time runs slower than wall time. That is why `t` is game time.
  - `t` is accumulated across clock resets, between demos and rides.

- **`frame`: `0xb7cf88`.**
  - `FUN_005f7a10`, the start of a rendered frame, increments it.
  - During demos it advanced 1:1 with the replay cursor (Δ123 vs Δ123).
  - It counts rendered frames. It is not a simulation-step count.

- **Beach: `*(*(0x71bff4)+0x268)`.**
  This is the `BEACHDATA.DAT` row (the order is in `SYSTEM.ST2`; the table is
  in the script). It read row 8 = PIPELINE during `REPLAY4`, 1 = BELLS after
  `REPLAY8`, and MUNDAKA2 during `REPLAY0` ("Mundaka Cloudy"). Three of three
  agree. Note that the career table at `0x6683a8` is indexed differently: do
  not use it for this.

### Live play: zone, stick, buttons (added with `drive_real.py`)

These were established in live free-surf sessions at **Sebastian** (Bells is
locked on this install's new profile; only Sebastian, Wave House and Trestles
are open), with keys injected by `drive_real.py` as the ground truth. The
first live recording is `captures/compare/real_sebastian_live1.csv` (6745
rows, 155 s of game time, 11 take-offs, 11 wipe-outs) with the injector's own
key log beside it (`..._keys.csv`: wall time, frame, down/up, key).

#### Input injection — confirmed

- **XSendEvent reaches the game; XTEST does not** (here). Under WSLg the X
  input focus is `None` unless the Windows-side window is active, and
  `XSetInputFocus` to the Wine desktop did not stick, so XTEST key events go
  nowhere. `XSendEvent` of KeyPress/KeyRelease straight to the game's X
  window (`"Kelly Slater's Pro Surfer"`, child of `ksps - Wine Desktop`) works
  with the window unfocused: the menus respond, and the bytes of the
  DirectInput keyboard state inside the game's device object change (below).
  No package was installed (libXtst was already present).
- **F stands the rider up.** The prompt `PRESS @T TO STAND` (SYSTEM.ST2) is
  drawn on PC as "PRESS [F] TO STAND", and tapping F in state 0x05 moved the
  rider to 0x02 (take-off) then 0x4a, every time. F is registry slot `k0_5`.
  No numpad key is needed.
- **WASD does nothing for player 1** in these sessions. W held while prone
  gave the same states as no key (`04 → 05 → 02`), Up gave `04 → 06 → 02`,
  two trials each. W/A/S/D are the *second* key set (`k1_0..3`), which belongs
  to device 2 (below). The arrows are player 1's direction keys.
- **The game pauses itself** sometimes (pause menu, clock stops, frames keep
  coming), apparently when its window is deactivated. `drive_real.py ride`
  detects the stopped clock and presses J (CONTINUE). Menu taps shorter than
  ~0.3 s are sometimes dropped.
- **Return to Boat from the pause menu hung the game once** (LOADING forever,
  no CPU). It was restarted with `wineserver -k` + `launch_real.sh`.

#### The input path — confirmed in live play

Static reading (capstone on the analysed image), then checked against memory:

- Rider code asks `FUN_004c8c80(id)` (value) / `FUN_004c8ca0(id)` (edge) with
  device key `player+0x19f0` (= 1 live). Both call into the manager
  `M = *(0x8cc84c)`: `FUN_00597340` looks `id` up in the map at `M+0x18`
  (MSVC tree, head `*(M+0x1c)`, node key `+0xc`, analogue flag `+0x14`,
  binding list head `+0x1c`, count `+0x20`; binding = devnum `+8`, control
  `+0xc`, index `+0x10`). The value comes from device `*(M+0x2c+4*key)`,
  vtable `+0x14` → `FUN_004a13e0` (corrected, plan 7: it answers control `0x16` itself and calls `FUN_004a1410` otherwise; vtable `0x632f88`) → **`FUN_004a1530(control, dev+0x134)`**. Also `+0x18` = `0x4a1370` (the previous state `+0x344`), `+0x1c` = `0x4a13b0`, and the poll `+0x24` = `0x4a1f70` copies `+0x134` → `+0x344` (`0x4a1fed..0x4a2003`).
  Non-analogue ids are clamped to −1/0/1.
- The live map holds the registrations of `0x4c8b80` and two more
  (erratum: not exactly `0x4c8b80`): `FUN_00513730` registers `0xbc` -> control
  `0x10` and `0xbf` -> `0x11` on device 1 (`PUSH 0xbc` at `0x51386b`, `PUSH 0xbf`
  at `0x51389b`) before calling `FUN_004c8b80` (Spin Left N, Spin Right M;
  LIVE_NOTES.md). `0x4c8b80`'s own: `0xcb` → control
  2 (analogue), `0xcc` → 3 (analogue), `0xc8/0xc9/0xca/0xd0` → 0x0b,
  `0xcd` → 0x0a, `0xce/0xcf` → 0x0e, `0xd1` → 0x0d, `0xd2` → 6, `0xd3` → 0x10,
  `0xd4` → 0x11, `0xd5` → 0x13, `0xd6` → 0x12.
- Device object: `+0xc` pad index, `+0x10` → key table (dwords: 14 DIK codes,
  then joystick sources at `+0x48..+0x7c`), `+0x134` current state (0x110-byte
  DIJOYSTATE2 + 256-byte DIK keyboard array at `+0x110`), `+0x344` previous
  state, `+0x574` lost/disabled. Device 1's table at `0x6bfd00` is registry
  `k0_*` (arrows, J F G C, KP7 KP9 KP0, Esc, N M); device 2's at `0x6bfd80` is
  `k1_*` (WASD, K I L, U O P, `, Q E). Joystick sources are all zero here.
- **Confirmed:** holding D set byte `0x80` at `dev1+0x134+0x110+0x20`, F at
  `+0x21`, J at `+0x24`, each back to 0 on release, and nothing else in the
  0x210 bytes changed. So the array is the whole DirectInput keyboard (both
  devices see every key; each only *uses* the keys in its own table).
- `FUN_004a1530` (keyboard path): gates `byte 0x6e2200` (all inputs off),
  `dev+0x574`, and a two-player gate on `*(0x71bff4)+0x9c == 2`. The "owner"
  of the hard-wired keys is computed from `*(0x6a8ad4 or 0x6a8ad0)+0x3c`
  (flags 1 live → owner 0 = device 1's pad index). With `byte 0x6e21e8` set
  (it is) the owner also gets arrows, Enter/NumEnter (control 0x0a) and Esc
  (0x0b); a non-owner skips Esc/Enter/arrows in its own table for those
  controls. Control 0: Left/slot2 → −1, Right/slot3 → +1; control 1: Up/slot0
  → −1, Down/slot1 → +1; control 2/3 = whichever of control 0/1 and the
  joystick axis 4/5 has the larger magnitude (joystick 0 here); buttons:
  0x0a slot4 J, 0x0b slot6 G, 0x0d slot7 C, 0x0e slot5 F, 0x10 slot12 N,
  0x11 slot13 M, 0x12 slot8 KP7, 0x13 slot9 KP9; controls 6, 7, 8, 0x0c,
  0x0f, 0x15 always read 0 on this device type.

#### `stick_x`, `stick_y`, `buttons` — confirmed (keyboard only)

`tap_real.InputModel` re-evaluates that keyboard path every row from the
player's device state (read-only). If the device had joystick sources
configured it would leave the columns empty rather than guess; it also leaves
them empty during demo playback.

- **Every injected key event shows up in the field**, 0–2 frames after the
  event was sent (150 s run: Left down 39/39, Right down 34/34, Up down
  11/11, F down 77/77 and up 77/77; a key release immediately followed by the
  opposite key goes straight from −1 to +1, so no 0 row is expected). With
  no key held, all three read 0.
- **The rider acts on them.** While standing, `stick_x = −1` (Left) gave state
  0x1c on 871 rows against 0x3d on 20; `+1` (Right) gave 0x3d on 673 against
  0x1c on 21; 0 gave 0x4a. (The rebuild's `state.rs` labels 0x1c "turning
  right" and 0x3d "turning left"; what each does in the grid's coordinates
  is measured in "Left and Right" below.) `stick_y = −1` (Up)
  turns lying (0x05) into paddling (0x06), see WASD above. Button bit0 (F)
  is what starts the take-off.
- **Button names: inferred.** Only bit0 is tied to a PlayStation name, through
  the PC drawing `@T` as F; the header calls it `triangle`, which is the
  rebuild's reading of `@T` (`pad.rs`). The other bits carry their PC key
  names, so the rebuild's input replay ignores them. Which control is `@X`,
  `@S`, `@C` was not tested.
- Timing is **inferred**: the row holds the device state as read just after
  the frame counter ticked, which the next update consumes; the 0–2 frame
  spread above is the injector-to-poll latency, not measured further.

#### `zone` — confirmed while on the board

`player+0xdb4` (the surface query's out-parameter, `FUN_004b50e0` →
`FUN_005c25d0`/`FUN_005c0cd0`) now fills `zone` by default (`--no-zone` to
turn off; empty during demos, where it is frozen at 4).

- Paddling straight in from the spawn, it read 14 → 6 → 3 → 11 as the rider
  crossed the face, which is exactly SEBASTIAN.WAVE's authored zones going up
  columns 10–11 from row 2 to row 5 (`cargo run -p ksps-formats --example
  zonemap -- <data> SEBASTIAN.WAVE`).
- Over the 150 s run and a 45 s run, **every one of the 243 zone changes
  outside a wipe-out was between cells that are neighbours in the authored
  grid** (8-neighbourhood); the only non-neighbour changes are during state
  0x54 or at the respawn teleport. Values seen: 0–3, 5–11, 14 (grid ids),
  plus 15 and 16 (`0xf`, `0x10`), which are not in the grid and appear only
  in state 0x54 (wiped out). Their meaning is **inferred** (an engine-assigned
  "off the board / under water" id).
- Not done: a cell-by-cell check against the grid at the logged position
  (the live wave is warped and moving, so that needs the rebuild's surface).

#### `--to-freesurf` — run end to end

From a freshly launched game it reached a rider in 79 s: Return (repeated
until a menu hint bar shows and no demo plays; this also skips the intro
and the demos) → boat opens on CAREER → Left (FREESURF, INFINITE TIME
highlighted) → J → surfer select → J → beach map → J (highlighted beach;
Sebastian on this profile) → board select → J → loading → rider. Each step
waits on the screen (the purple "J SELECT" glyph in the hint bar, its x
position, and whether the beach map is showing) and retries the key if the
screen does not change; the end waits on memory (rider in state 4/5/6,
clock running, not a demo) and prints the beach from `*(0x71bff4)+0x268`.
Started mid-way (surfer or beach select) it resumes from there. It assumes
the boat opens on CAREER (seen every time here) and does not choose the
beach; selecting Bells would first need it unlocked.

#### Other live-play observations

- In live play the step is **not** a fixed 1/60: `0x71c078` read 0.024–0.039 s
  (the game's real frame time under Wine), and `0x71c088` bit 0 is evidently
  clear. Replay mode `R+0x14` reads 1 (recording) during a free surf.
- Still unknown: which logical ids beyond F the rider reads in which state
  (J, G, C, N, M, KP7, KP9 were not exercised while riding); the meaning of
  zones 15/16; the joystick half of `FUN_004a1530` (no joystick under Wine).

## Optional columns: `yaw`, `dt`, `rw_*`

Static reading below was done with capstone on `kspsOLD.exe` (the analysed
image); everything marked confirmed was then checked on the running game.

### `yaw` — the board's heading

`yaw = atan2(nose_z, nose_x)` with **nose = −(row 0)** of the same node
matrix whose row 3 is the position, `*(player+8)+0xc` (row-major 4x4; rows
0..2 are the node's local X, Y, Z axes in the grid frame). In code:
`atan2(-m[2], -m[0])`.

Which axis, and which sign:

- **The two rider nodes turn together.** `*(player+8)` and `*(player+0xe18)`
  (the replay's two transforms) have rotation rows related by a fixed
  permutation (`b0 = a2`, `b1 = a1`, `b2 = −a0`) on every one of 6952 demo
  rows sampled across all three demos and every state (to 0.05; 4 rows in
  state 5 missed). So there is one orientation to choose an axis from.
- **The long axis is node 1's local X.** While riding (states 0x1c, 0x1d,
  0x2f, 0x32, 0x3d, 0x3e; demos, |v| > 5), −X lies within ~15° of the
  horizontal direction of travel: per-state medians of the heading error
  −9° to +6°, median |error| 13–17°. Node 1's ±Z (= node 2's ±X) sits ~80–90°
  off travel, and +X ~150–160° off. Live (`real_sebastian_live2_6dp.csv`,
  on the water, |v| ≥ 5): riding straight with no stick (0x4a, 2834 rows)
  the heading is median +4.4° off travel, median |error| 10.5°, p90 31°;
  turning (0x1c under Left, 0x3d under Right) the medians are −6° and −14°
  (median |error| 14° and 19°).
- **The sign: −X is the nose.** The shipped board mesh (`BIP_BOARD.XBMESH`
  from `BIP_AUX.ST2`, exported with `tools/xbmesh.py`) runs x −1.36..0.58,
  and its width across z narrows to 0.04 at the −x end (0.18 at x −1.2,
  0.49 at x −0.3): the pointed end is −X. That a pointed end is the nose is
  inference (surfboard shape), but it agrees with travel being along −X.
- **Self-consistency with the demo files (`--check-replay`).** The yaw read
  equals −X of the replay's recorded quaternion (floats 6..9; the nearest
  of the two samples; the check now nlerps them, and was not re-run) within 10° on 4559/4936 frames of REPLAY0, 501/511 of REPLAY4 and
  4136/4195 of REPLAY8, reading the quaternion as `(w, x, y, z)` in column
  form (the row form gives 7%). This only shows the tap reads the transform
  playback writes; it is not separate evidence for the axis.
- **Prone is the exception, and that is expected.** Lying and paddling
  (states 4, 5, 6) and the take-off (2) point the nose ~90–160° away from the
  travel. At Sebastian the rider spawns with yaw −90° (nose toward −z, down the
  face, i.e. shoreward) while the water carries him toward +z at ~5–7 units/s
  with no input (`real_sebastian_live1.csv` rows 1–3: stick 0, v ≈ (4.9, 5.5)).
  So heading and travel genuinely differ there. That the drift is the water
  is inferred, not checked in the engine.

Confidence: the axis and sign — high (three independent agreements: travel,
mesh shape, rigid node pair). That node 1 *is* the board (rather than the
rider's root, which turns with the board) — not established, and not needed
for a heading.

### `dt` — confirmed

The game step global `0x71c078` (written by `FUN_00577840`: 1/60 when
`0x71c088` bit 0 is set, else the argument), read with the row. On
consecutive frames it equals the row's clock advance: `rw_clock` advanced by
exactly `dt` (to 2e-5) on 9985 of 10086 consecutive-frame pairs in a 330 s
live run (`real_sebastian_live2_6dp.csv`), and `t` on all but the same rows
once the clock's float rounding (~1e-4 at t ≈ 300) is allowed for. The rest
(~1%) advanced by **1.9–2.1 × dt** between two consecutive frame counts: two
clock steps per rendered frame. Then `dt` is only the last of the two and
the row's Δt is their sum; the first step's length is not recoverable. Seen
live: 0.0175–0.064 s. During a demo it is the recording's own step. (In
`live3`, where `rw_clock` runs 270→600, only 9487/10461 pairs match to 2e-5:
the float32 clock's own rounding at that size is ~3e-5.)
Written with `%.9g`, which round-trips a float32.

### The real wave: `rw_*` columns

The wave module is a set of plain globals. `FUN_005bae00` / `FUN_005baea0`
save and restore exactly this set as one block (clock, phase tables,
accumulators, velocities, phase and stage ids, life bounds), which is how the
list was found and is the best static evidence that it is the wave's whole
state. The per-tick update is `FUN_005bb5d0` (live) / `FUN_005bb650` (replay
playback): `0x949840 += dt`, then `FUN_005bf230`, `FUN_005beac0` (velocity
and the accumulators), `FUN_005bece0` (life phase and stage machine), ...

| column | address | what (static) | live / demo check |
| --- | --- | --- | --- |
| `rw_clock` | `0x949840` f32 | wave clock. `FUN_005bdd10` (wave start) calls `FUN_005bafc0`, which sets it to 0, and sets the life bounds `0x952a34 = 0`, `0x952a38 = life` (the per-wave table at `0x90e424 + 20*i`, floored at 15) | **confirmed**: += `dt` every tick (above); resets to 0 at each respawn after a wipe-out (6 of 6 in live2_6dp, 3.7 s after state 0x54 began) |
| `rw_life` | `0x952a38` f32 | end of this wave's life on `rw_clock` | reads **1000** in every free-surf (infinite time) and demo row seen; never reached |
| `rw_wave` | `0x952a2c` u32 | index into the beach's per-wave table `0x90e420 + 20*i` | cycles 0, 1, 2, 0, ... one step per respawn |
| `rw_wphase` | `0x949698` u32 | life phase 0 building / 1 standing / 2 closing; `FUN_005bdf00` lays out durations 5, life−10, 5; `FUN_005bdfb0` steps it | **confirmed**: 0 for the first 5 s after each reset, then 1 |
| `rw_wphase_k` | `0x948ec0` f32 | `(clock − start[ph]) / dur[ph]` | **confirmed**: equals `rw_clock/5` in phase 0 (max error 6e-7, 986 rows) and `(rw_clock−5)/990` in phase 1 (5e-5, 9344 rows) |
| `rw_stage` | `0x90e3d4` u32 | break stage machine 0..5 (`FUN_005bece0`, `FUN_005beec0`) | live2, wave 1: 0 until `rw_clock` 35.0, 1 until 45.0, 2 until 47.50, then 3 and 4 for one frame each (zero-length stages), 5 until the respawn. Wave 2 then sat in stage 0 for 270 s with `rw_stage_k` going *negative* (≈ −1 per second: −10 at clock 11.5, −232 at 238); not understood. Not checked against the `.BREAK` schedule |
| `rw_stage_k` | `0x90e0b8` f32 | progress through the stage: `(clock − stage_start) / dur` | rises 0..1 within a stage |
| `rw_mode` | `0x684310` u32 | installed break mode index (`0x684508` table, `FUN_005bd8d0`) | 0 and 4 seen at Sebastian |
| `rw_phase` | `0x938758` f32 | phase accumulator, `+= dt * 0x948cc8` in `FUN_005beac0`; the rebuild's `wave_phase` | **confirmed**: Δ = `dt * rw_rate` (to 1e-3) on 9989/10086 consecutive pairs live. In demos it lies within the `.RPL` wave track's interval for that frame (playback lerps the track into it at `0x4ee03a`) on 4935/4936, 511/511, 4195/4195 frames. **Not reset when a wave starts** (only `FUN_005baf80`, session/replay start, zeroes it); live it ran −2018 → −3516 across six waves |
| `rw_phase_z` | `0x938754` f32 | second accumulator, `+= dt * 0x948cac` | advances; consumer not traced |
| `rw_vel` | `0x948cc0` f32 | wave velocity by life phase (`FUN_005beac0`: base `0x951bc0`, ease `0x6841d8`; negated when the break-direction flag `0x952a20` is set — it is 1 at Sebastian); + `0x92bcbc / stage_dur[5]` in stage 5 | −0.572 standing at Sebastian |
| `rw_rate` | `0x948cc8` f32 | `rw_vel / 0x92bcbc`: what `rw_phase` advances at per second | **−5.5** standing at Sebastian (−5.6 in stage 5), ramping from 0 over the 5 s build (−1.04 at 0.68 s, −3.33 at 2.4 s, −4.79 at 4.0 s) |

What this means for a replay seeded from a real row (inference, for the
rebuild's side to check): `rw_clock` is the counterpart of `Timeline::clock`
(both 0 at a wave start, both += dt), and `rw_phase` of `Timeline::phase` —
but the real phase is **not** zeroed at a wave start, and its rate at
Sebastian is negative (the break-direction flag). The ramp's shape was not
fitted against `WaveVelocity::at` here.

Not established: the `.BREAK` keyframe schedule (which break, when) beyond
the installed mode index and stage; what `0x952a18` (a second, wrapped
phase advanced by `0x6840dc` per tick) and `0x938764`/`0x93875c` (the
accumulators' wrapped fractional parts, also in the saved block) feed; why
life is 1000 (an infinite-time session would explain it, not checked).

## Left and Right, in the grid's coordinates

From the live recordings with `yaw`, standing on the water (not prone, not
wiped out, not airborne), |v| ≥ 5, consecutive frames; "facing +x" means
`cos(yaw) > 0`. Numbers from `real_sebastian_live2.csv` + `live3.csv`
(650 s); `real_sebastian_live2_6dp.csv` and `trial1..3.csv` (the
controller's tuning runs) give the same signs and rates within ~0.7 rad/s.

| stick_x | facing | rows | yaw rate, median | path turn (velocity heading rate), median | states |
| --- | --- | --- | --- | --- | --- |
| −1 (Left) | +x | 2447 | **+3.14 rad/s** (89% > 0) | +2.24 rad/s (99% > 0) | 0x1c 2057, 0x32 390 |
| −1 (Left) | −x | 2943 | **+2.36 rad/s** (92% > 0) | +2.28 rad/s (99% > 0) | 0x1c 1857, 0x32 1085 |
| 0 | +x | 2065 | +0.02 | −0.29 | 0x4a 1658 |
| 0 | −x | 3544 | +0.07 | +0.01 | 0x4a 2916 |
| +1 (Right) | +x | 2317 | **−2.99 rad/s** (7% > 0) | −2.34 rad/s (5% > 0) | 0x3d 1369, 0x32 943 |
| +1 (Right) | −x | 2734 | **−3.13 rad/s** (14% > 0) | −3.19 rad/s (5% > 0) | 0x3d 2204, 0x32 519 |

So, confirmed for this rider:

- **Left raises `yaw` = atan2(z, x)**: the nose turns from +x toward +z, from
  +z toward −x, from −x toward −z. The path curves the same way. **Right
  lowers it.** About 3 rad/s either way.
- **It does not depend on which way along the wave he is going.** Going +x
  Left turns him toward +z (up the face at Sebastian, where the face rises
  with z); going −x, Left turns him toward −z (down the face). In both cases
  Left gives state 0x1c and Right 0x3d.
- Whether "yaw increasing" is a left or a right turn for the rider depends on
  the frame's handedness, which is not established here (0x32 shows up under
  both keys, so it is not a turn-direction state): with y up, +x→+z is
  counter-clockwise seen from above in a left-handed frame (a left turn) and
  clockwise in a right-handed one (a right turn). **Settled since**: the game
  projects left-handed, and on its screen Left turns the rider to the
  player's left (see "Is the picture mirrored?" below).
- **Stance (regular/goofy) was not tested**: every run used the surfer select
  screen's default surfer. A goofy rider might differ; that needs another
  surfer chosen in `--to-freesurf`.

## Is the picture mirrored? Yes: the real game draws the grid left-handed

Evidence files are under `captures/compare/mirror/` (gitignored). Tools:
`view_scan.py`, `mirror_live.py`, `demo_snaps.py`, `cam_scan.py`.

**The camera, read from memory (confirmed).** `view_scan.py` scans the
writable mappings for a D3D view matrix (orthonormal upper 3x3, column 3 =
0,0,0,1) whose implied eye `E = -t R^T` is near the rider, and for perspective
matrices. In a free surf at Sebastian it found one view matrix at static
`0x954030` (copies at `0x9544c0` and on the heap): eye 5.56 units from the
rider, 0.11 up (`main.rs`'s reading of the camera code predicts 5.63), and the
projection right before it at `0x953ff0`: m00 1.376, m11 1.835 (4:3), m22
1.000, **m23 = +1**, m32 −0.2, m33 0. m23 = +1 is the
`D3DXMatrixPerspectiveLH` form: view-space **+z goes into the screen**; m00 > 0,
so view-space +x is screen right. (The engine's matrices are row-vector, `v' =
v . M`, as `demo.rs` established.)

**They are the matrices that drew the picture (confirmed).**
`mirror_live.py` grabbed the window 40 times during 8 live turns and projected
the rider's position and a point 2 units along his board's nose through
those two matrices (`*_marked.png`: white cross = rider, red = nose point).
The rider lands at the screen centre (320, 240) in 33 of 40 grabs and within
22 px in the rest (the camera looks at him), on the rider in every picture
looked at, and the red cross lies along the drawn board's nose direction
(e.g. `live/0034094_r0_Left_d+1_0pre_marked.png`,
`0034121_..._h0.45_marked.png`, `0034128_..._h0.60_marked.png`).

**What that means.** In all 40 grabs the camera's world-space screen-right
axis (the view's column 0) equals `Y x L` = `(L.z, 0, -L.x)`, with `L` the look
direction (column 2), to within 0.03 (`live/marks.csv`, `cam_right_*`,
`cam_look_*`). A right-handed renderer such as Bevy, given the same eye,
target and up, puts screen-right along `L x Y` = `(-L.z, 0, L.x)`: the
**opposite** direction. Everything else (vertical, depth) agrees. So **for the
same grid coordinates and the same camera, the rebuild's picture is the real
game's mirrored left-to-right** (a reflection about the screen's vertical
centre line). This is a property of the projection, so it holds for every
camera, the demos' replay cameras included, not just the in-ride one.

**What the player sees at Sebastian (confirmed from the frames).** The in-ride
camera stays on the shore side of the rider looking up the face: the look
direction's z component was +0.49..+0.92 in 35 of 40 grabs (the last trial's
five looked along +x, z −0.08..+0.06). With
L near +z, screen right is +x: travelling +x the rider goes right across the
screen (the wake trails left), travelling −x he goes left, with the pier at
the −x end on the left (`live/0034240_r0_Left_d-1_0pre_marked.png`). Left,
which raises yaw = atan2(z, x):

- going +x (rightward), turns the nose toward +z, **up the face, away from
  the camera**: `live/0034094..0034128_r0_Left_d+1_*` show the board going
  from pointing down-right to right to up-right;
- going −x (leftward), turns it toward −z, **down the face, toward the
  camera**: `live/0034240..0034268_r0_Left_d-1_*`, board from left to
  down-left.

Both are counter-clockwise on screen: **Left turns the rider to the player's
left**, whichever way he is going. (Measured as the projected nose
direction's screen angle over a 0.6 s hold, the turn was counter-clockwise in
4/4 Left trials, +38..+146°, and clockwise in 3/4 Right trials; the fourth
Right trial had the camera looking along +x with the nose pointing almost at
it, where the projected angle is meaningless.)

**Implication for the rebuild (inference, from the above).** A rebuild that
matches the real yaw in grid coordinates and draws the grid as-is in Bevy will
show the mirror image: the wave breaking the other way on screen, and Left
turning the rider to the player's *right*. To match the picture the viewer has
to mirror the world on one horizontal axis before rendering (e.g. draw grid z
as −z, or x as −x, with the camera built in the same mirrored space), or
equivalently flip the projection's x (and then the triangle winding /
culling). Which of x or z to negate is a free choice; the picture comes out
the same up to the camera's own placement, which then has to be mirrored with
it.

**The camera's bearing flips (observed, not explained).** The look direction
was (−0.67..−0.83, 0.50..0.81) in the first four trials and
(+0.33..+1.00, −0.08..+0.92) in the last four, i.e. the camera swung from the
rider's +x side to his −x side between rounds (`live/marks.csv`). `main.rs`'s
`BEACH_CAM` yaw of ±35° with a sign flipped by the break direction would fit a
change of the wave's break direction between rides; that was not checked.

**Rights and lefts: one global mirror, the per-beach flag is separate and
agrees.** The user reports the real game's waves are rights and the
rebuild's (Bells and Sebastian alike) lefts. What was measured:

- *The break-direction flag per beach (confirmed, runtime).* `0x952a20` read
  1 at Sebastian (with `rw_rate` −5.5 / −4.3) and 1 throughout REPLAY8
  (Bells), 0 throughout REPLAY0 (Mundaka Cloudy) (`real_demo2/index.csv`,
  `break_flag`). The per-beach table it is loaded from (`0x6e9910 + 532*row`,
  `beachdata.rs`) read, by `BEACHDATA` row: **0 (left) for GLAND, MUNDAKA,
  PIPELINE, TEAHUPOO, GLAND2, MUNDAKA2, TEANIGHT, TEAEVE, OPENSEA; 1 (right)
  for every other row** (ANTARCTICA, BELLS, CORTESBANK, JAWS, JEFFERSONBAY,
  MAVERICKS, SEBASTIAN, TRESTLES, INDOOR, COSMOS, CURRENSPOINT, BELLSNIGHT,
  JAWSBIG, KIRRA, KIRRA2, MAVBIG). That is the rebuild's `BEACHDATA` column 7
  (`breaks_right`) on every beach its corpus test names. So the real game does
  have genuine lefts, and the rebuild already knows which they are.
- *Where the break is along grid x, real game (confirmed, through the game's
  own matrices).* `demo_snaps.py` now projects points along grid x through
  each demo frame's rider (`real_demo2/*_marked.png`; red = x−12 … blue =
  x+12, white = rider). Bells, flag 1, `REPLAY8_t0015.98_c0955_marked.png`:
  rider in the tube travelling −x, the blue (+x) marks sit in the curl behind
  him: **the break is on his +x side, it travels −x**. Mundaka, flag 0,
  `REPLAY0_t0031.60_c1160_marked.png`: rider leaving the barrel travelling +x,
  the red/purple (−x) marks sit at the curl behind him: **break on his −x
  side, travelling +x**. So the flag reverses the break's direction along grid
  x, as `FUN_005be2b0`'s `(b4 + b8) − x` reflection would. Live at Sebastian
  (flag 1) `grid/seb_*_marked.png` show the same projection (+x to the right
  on screen).
- *The rebuild (inferred from its code and frames, not measured through its
  matrices).* The viewer applies the same flag to the same grid
  (`WarpState::mirrored = breaks_right`), and in its Bells demo frames at the
  same replay time (`ours_bells_13/frame_02.png`, `frame_03.png`, t 15–16 s,
  rider tube-riding −x) the broken water is on screen-left. Its chase camera
  at Bells (`main.rs`, yaw −35°, eye at (+0.57, ·, −0.82)·5.6 from the rider)
  looks along (−0.57, 0, +0.82), and Bevy's screen-right for that is
  (−0.82, 0, −0.57): +x is screen-**left**. So the broken water is on the
  rider's +x side there too — the same grid geometry as the real game — and
  it lands on the opposite side of the screen.

Conclusion: **what is mirrored is the rendering, globally, not the wave
geometry and not the break direction.** The real game draws the grid through
a left-handed projection; the viewer draws the same grid right-handed. Both
cameras sit on the shore side looking toward +z, where the real game shows +x
to the right and the viewer shows +x to the left, so every wave changes hand
on screen: Sebastian and Bells (flag 1, rights in the game) come out as lefts
in the viewer, and the flag-0 beaches (Pipeline, Mundaka, Teahupoo, G-Land,
Open Sea) would come out as rights. One global mirror of the viewer accounts
for both beaches; the per-beach flag must stay as it is.

What the viewer has to change (inference): render the world through a
reflection, e.g. a root transform with scale (1, 1, −1) (or (−1, 1, 1)) over
the wave, terrain, scenery, rider, spray and camera target — keeping the
simulation, telemetry and `.RPL` positions in grid coordinates — or the
equivalent flip of the projection's x. A negative-determinant transform
reverses triangle winding, so face culling and normals have to be checked
(or the culling mode flipped); a projection flip mirrors any text drawn in
the 3D pass but not the 2D overlay. The camera's ±35° bearing must then be
applied in the mirrored space, so that it keeps the shore-side view. Not
tested here: nothing in `crates/` was changed.

**The demos are not a clean pairing.** `demo_snaps.py` grabbed the real
attract-mode demos by replay time (`mirror/real_demo/`, 120 frames, index with
position and state) and the viewer was captured on REPLAY8 from 13.5 s
(`mirror/ours_bells_13/`). The real demos use replay cameras (tube cams,
fly-bys) that do not match the viewer's chase camera, so a frame-by-frame
side/direction comparison cannot be judged from them; e.g. at 15.35–16.75 s
(REPLAY8, rider in the tube going −x) the real curl is on the right of the
picture and the viewer's broken water on the left, which fits the mirror but
is not proof with different cameras. The matrix test above does not depend on
the camera.

## A ride that lasts: `drive_real.py ride` (feedback)

A heading controller on the tap's own fields, not a physics model:

- Prone: hold Up, tap F every 0.4 s (as before).
- Standing: a direction along the crest (±x); a desired heading tilted toward
  +z when below `--z-target` (5.8) and toward −z above it (gain 0.5/unit, at
  most 0.7 rad); full climb in zone 0xe below z_target−2, full drop in zone 5.
  Hold Left if the heading error is above 0.12 rad, Right if below −0.12. The
  direction reverses past x 20 (going +x) and x −1 (going −x), and the turn
  is never taken through yaw = +π/2 (straight up the face, over the lip), so
  every reversal is a cutback through −z.
- Air, wipe-out: let go.

What the geometry looked like (from the runs, at Sebastian, wave grid frame):
the face rises with +z (zones 0xe z≈0, 6 ≈4, 3 ≈5.4, 0xb ≈6.3, 5 ≈7); the
rideable face spans about x −9..31; past x ≈31 is zone 9 and past it zone
0xa (z down to −8.7), where every wipe-out of the tuned controller happened.
Two failure modes seen while tuning: overshooting the right end at speed
(~17–21 units/s) into zone 9, and a stall: at |v| ≈ 3 in state 0x32 facing
yaw −90° the arrows stopped rotating the board for seconds at a time
(trial2.csv, t 9–25 s, held Left/Right alternately, yaw stayed −89..−95°).

Ride lengths, take-off (state 2) to wipe-out (0x54), game seconds:

| recording | z_target | rows | rides |
| --- | --- | --- | --- |
| `real_sebastian_live2_6dp.csv` (first take, dt/rw written to 6 decimals only) | 5.8 | 10330 | 49.5, 39.1, 79.1, 45.7, 35.6, 40.9 (last cut by the end of the run) |
| `real_sebastian_live2.csv` | 5.8 | 6967, 325 s | 46.7, then 265.8 still riding at the end |
| `real_sebastian_live3.csv` | 5.5 | 10497, 330 s | one ride for the whole file: it is the live2 ride continuing (live3 started ~15 s after live2 stopped, the rider coasting unsteered in between; row 0 is state 0x4a) |

So the second live2 ride ran about ten minutes of game time without a
wipe-out. The six wipe-outs in these files: five at the right end (zone 9 /
0xa, after overshooting x ≈ 31 at speed or after a cutback there), one bogged
in the flat (0x53, zones 9/0xe). What limits a ride is the right-hand reversal:
`--x-max` 20 leaves ~11 units for a 180° cutback at 15–20 units/s. Each file starts with a `# yaw/dt/rw_*`
comment block; key logs are `..._keys.csv` (`wall,frame,event,key`).

## Stepping and writing: `gamectl.py`

`gamectl.Game` holds the running game at every frame boundary and writes to
its memory. Everything it changes lives in the process's memory, so a restart
of the game undoes it. `backup_profile()` (`gamectl.py --backup`) copies what
a restart does not undo — `/root/kspswine/*.reg` (the profile and the key
bindings are in the registry), the game's `savegame/` and `config.cfg`, and
the prefix's `Saved Games/` — to `/root/kspswine-backups/<YYYYMMDD-HHMMSS>/`;
call it before any write that touches those.

```sh
python3 /mnt/c/Projs/KSPS/tools/compare/gamectl.py --selftest --frames 10000
python3 /mnt/c/Projs/KSPS/tools/compare/gamectl.py --recover   # after a crash of gamectl
python3 /mnt/c/Projs/KSPS/tools/compare/gamectl.py --backup
```

```python
g = Game().attach()          # refuses any build but 0x3f40da1b
g.set_fixed_step(True)
frame = g.step()             # held: every thread stopped until the next step()
g.read(addr, n); g.write(addr, data)
g.detach()                   # breakpoint out, fixed-step byte back as found
```

### Which mechanism: ptrace (the SIGSTOP fallback is not used)

A software breakpoint, `0xCC` on the first byte of `FUN_005f7a10` (frame
begin; `8b 0d 88 cf b7 00` = `mov ecx, [G_FRAME]`, then `inc ecx` and the
store). ptrace works on the Wine process, so the fallback was not needed:

- `ksps.exe` is a 32-bit i386 ELF (the Wine preloader) with 41 threads in a
  free surf. A 64-bit Python tracer (Python 3.10 in WSL, kernel 5.15) `PTRACE_SEIZE`s every thread in
  `/proc/<pid>/task` with `PTRACE_O_TRACECLONE` (threads created later are
  attached by the kernel), and reads eip from `rip` of the 64-bit
  `user_regs_struct`.
- On the trap (SIGTRAP, eip = `0x5f7a11`) it `PTRACE_INTERRUPT`s every other
  thread and waits until all have stopped; writes the original byte back;
  sets eip to `0x5f7a10`; single-steps that thread; puts `0xCC` back. The
  game then stays held until the next `step()`. Every other signal a thread
  stops with is handed back to it on resume (Wine uses signals).
- A trapped thread's eip is put back on `0x5f7a10` the moment the trap is
  seen, before anything else can fail: left at `0x5f7a11` it would execute
  the tail of `mov ecx,[G_FRAME]` as `or eax, 0xb7cf88` and leave the
  instruction stream. Any failure inside a step other than "no frame in 5 s"
  (including a single step that does not come back, which would leave the
  breakpoint out) makes the helper reply `error`, detach and exit; the
  caller raises `RuntimeError`. SIGTERM to the helper is held off until the
  current step is finished. `GAMECTL_FAULT=after-trap` (a test hook) makes
  every step fail right after the trap; 20 such runs in a row against the
  live game left it running with the original byte, untraced (measured).
- So when `step()` returns, the trapping thread has executed only `mov ecx,
  [G_FRAME]`: `G_FRAME` still holds the old value (the increment comes
  next), the previous frame's simulation is finished, and this frame's
  render has not begun. `step()` returns that value; it rises by exactly 1
  per call (below).
- Measured speed: about 48–56 steps/s (wall), with fixed step on. Left
  alone after a self-test, the game drew 51–63 frames/s here.

**Kill safety (measured, see below).** The ptrace side runs in a helper
process, `gamectl.py --tracer PID`, which `attach()` starts in its own
session; reads and writes are done by the caller through `/proc/<pid>/mem`.
A `kill -9` of the caller closes the helper's command pipe, and the helper
then stops every thread, removes the breakpoint and detaches — the game
carries on without `--recover`. If the helper dies, the caller sees its pipe
close and writes the original byte back itself. `detach()` is registered with
`atexit` and on SIGINT/SIGTERM. If both are killed at once, the kernel releases the threads with the
breakpoint still in place, the game's next frame hits the `int3` with no
tracer, and Wine's crash handling takes the game (measured, below: it had to
be restarted). `--recover` re-attaches,
restores the byte if it finds `0xCC`, clears the fixed-step bit if it was
left set, detaches and sends SIGCONT. It refuses if something is still
tracing the game (`TracerPid`).

### The fixed-step bit: `0x71c088` bit 0 (static, then confirmed live)

`FUN_00577840` (the clock step, capstone on `kspsOLD.exe`):

```
00577840  test byte ptr [0x71c088], 1
00577847  je 0x577855
00577849  mov dword ptr [0x71c078], 0x3c888889   ; G_DT = 1/60
00577853  jmp 0x57785e
00577855  mov eax, dword ptr [esp + 4]           ; else G_DT = the argument
00577859  mov dword ptr [0x71c078], eax
0057785e  fld [0x71c074]; fadd [0x71c078]; fstp [0x71c074]   ; clock += G_DT
```

Its only caller is `0x5174be` in the session update, followed directly by
the wave tick `FUN_005bb5d0` (`0x5174c6`), which adds `G_DT` to the wave
clock. The paused branch of that update (`0x5174ee`) calls `FUN_00577890`,
which sets `G_DT = 0`. `0x71c088` appears as an absolute operand exactly once
in the whole image (this `test`), so nothing in the code writes it by address;
it reads 0 in live play. `set_fixed_step(True)` sets the bit; with it set, the
self-test read `G_DT` = 1/60 on 10000 of 10000 held frames and the wave clock
advanced by exactly that (below).

### Self-test (measured)

`--selftest --frames N`: attach, fixed step on, then N times: `step()`, read
`G_DT` and the wave clock `0x949840`. It prints one line per check with
counts and exits non-zero on any failure. Checks: the frame counter rises by
exactly 1 per step; `G_DT` = 1/60 (±1e-6); the wave clock equals
`float32(previous + G_DT)` exactly, or is exactly 0 (a new wave:
`FUN_005bafc0` zeroes it at each respawn, which the prone, unsteered rider
reaches every ~8 s); every thread of the process is in a tracing stop while
held (sampled every 500 steps); after `detach()` the byte at `0x5f7a10` is
the original `8b`; and the frame counter rises on its own in each 0.5 s of
the next 2 s. Before every step it writes 0 to the rider's idle timer
(below), so the game does not pause itself.

Two passing 10000-frame runs at Sebastian, in a free surf with the rider
prone and unsteered. The second is the committed code; the first (on a freshly
launched game) and an earlier passing run (185.8 s) came before two small
fixes that the runs never reached: the helper's exit on a broken pipe, and
re-stepping when a signal arrives during the single step. The kill tests below
also predate the second fix.

```
10000 steps in 208.8 s wall (47.9 steps/s), 41 threads
PASS 10000/10000  frame counter +1 per step
PASS 10000/10000  G_DT == 1/60 (+-1e-6) with fixed step on
PASS 10000/10000  wave clock 0x949840 advanced by exactly G_DT (float32 add), or was set to 0 by a new wave (25 times)
PASS 20/20  every thread in a tracing stop while held (sampled every 500 steps)
PASS 1/1  byte at 0x5f7a10 after detach is 8b, original 8b
PASS 4/4  frame counter rose unaided in each 0.5 s of 2 s after detach (14773 -> 14875)

10000 steps in 202.3 s wall (49.4 steps/s), 41 threads
PASS 10000/10000  frame counter +1 per step
PASS 10000/10000  G_DT == 1/60 (+-1e-6) with fixed step on
PASS 10000/10000  wave clock 0x949840 advanced by exactly G_DT (float32 add), or was set to 0 by a new wave (24 times)
PASS 20/20  every thread in a tracing stop while held (sampled every 500 steps)
PASS 1/1  byte at 0x5f7a10 after detach is 8b, original 8b
PASS 4/4  frame counter rose unaided in each 0.5 s of 2 s after detach (31416 -> 31513)
```

So no rendered frame ran more than one clock step with fixed step on (the
~1% of double steps seen in free-running play, under `dt` above, did not
occur in 30000 held frames). After the 185.8 s run, holding Up (injected with
`drive_real.py down Up`) read `stick_y` −1 and moved the rider from state 5 to
6 (paddling) within 0.6 s: the game still took input.

Kill safety, `--selftest --frames 100000` killed after 15 s (state read 0.5 s
after the kill, then after `--recover`):

| killed (`kill -9`) | after the kill | after `--recover` |
| --- | --- | --- |
| the caller | helper had detached by itself: byte `8b`, `TracerPid` 0, 47 frames/s, clock running; fixed-step bit still set | nothing to restore; fixed-step bit cleared; 63 frames/s |
| the helper | caller restored the byte, raised `RuntimeError`, and its `atexit` detach cleared the fixed-step bit; 58 frames/s | nothing to restore |
| both at once | byte `cc`, 0 frames/s: the frame thread hit the `int3` untraced and Wine started `winedbg --auto` | byte restored, but the game stayed frozen in Wine's crash handling; it had to be killed (`wineserver -k`) and relaunched |

So `--recover` cannot save a game whose `int3` has already been hit with no
tracer; it is for the case where the byte is found before the next frame.

**The game pauses itself when `player+0x18e0` reaches 180 (measured).** Two
earlier 10000-frame runs failed `G_DT` from step 276 and step 5225 on: the
pause menu was up, `G_DT` = 0, the clock stopped, frames kept coming. That is
not the stepping: with the game free-running and no stepping, a breakpoint on
the pause routine `FUN_00510800` (it sets bit 0x10 of `*(0x71bff4)+0xf6`,
which sends the session update to the paused branch above) was hit twice
unattended, 154.8 s and 178.6 s of wall time after it was armed (the second
time armed right after J closed a pause menu). Both times the call came from
`0x483ff7` (a menu opener reached through a vtable); the second time the stack
also held `0x4cc4bd`, the return into `FUN_004cc400`, a rider update:

```
004cc42f  mov al, [esi+0x1001] ; test al, al ; je 0x4cc445
004cc439  mov dword ptr [esi+0x18e0], 0            ; byte set: timer = 0
004cc445  fld [esp+0x10] ; fadd [esi+0x18e0] ; fstp [esi+0x18e0]   ; else += step
004cc460  fld [esi+0x18e0] ; fcomp [0x669f78]      ; 180.0
004cc475  ... *(0x71bff4)+0xa0 == 1, or beach row (+0x268) == 12 ...
004cc48b  mov dword ptr [esi+0x18e0], 0 ; ... call [vtable+0x24](-1, 1)
```

Live, `player+0x18e0` read 0 while the pause menu was up, and afterwards rose
1.0 per second of game clock (0.80, 1.79, 2.79 against clock 1035.84, 1036.82,
1037.83). So the self-test writes 0 to `player+0x18e0` before every step (a
write a restart undoes); with that, a 10000-frame run (185.8 s) that started with the
timer at 28.5, which would otherwise have reached 180 around step 9100, passed.
Not established: what sets `+0x1001` — holding Up for 1.2 s while prone did
*not* stop the timer (15.19 → 17.51 over 2.3 s of clock), so it is not simply
"any input"; and whether `+0xa0 == 1` means free surf (it read 1 in this free
surf). A first guess, `0x6e2a68+0xc` (seconds counted by the input-idle
object `FUN_004b68a0` updates; it read 180.02 at both hits), did not stop the
pause when zeroed every step. `drive_real.py ride` and `probe_real.py` press J
when the clock stops, which closes this pause menu.

## Re-validating

Run with `--check-replay` while the title screen idles. Each demo prints:
- state and airborne agreement
- how many frames the position was off by more than 0.001, with the nearest
  recorded frame that does match
- the largest momentum difference
