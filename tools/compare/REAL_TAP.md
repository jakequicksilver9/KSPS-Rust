# The real-game telemetry tap: evidence

`tap_real.py` reads the rider out of a running `ksps.exe` under Wine through
`/proc/<pid>/mem` (read-only, root in WSL) and writes `SCHEMA.md`'s CSV.

```sh
# inside WSL (from Git Bash: MSYS_NO_PATHCONV=1 wsl.exe -d Ubuntu -- python3 ...)
python3 /mnt/c/Projs/KSP/tools/compare/tap_real.py -o /tmp/real.csv --duration 120
# the same, and also check every demo frame against the .RPL on disk:
python3 /mnt/c/Projs/KSP/tools/compare/tap_real.py -o /tmp/real.csv --duration 300 \
    --check-replay "/mnt/c/Projs/KSP/Kelly Slater's Pro Surfer/Game/Data/DEMOS"
```

Options: `--frames N`, `--player 0..3`, `--pid`, `--no-zone`, `--no-input`.

To get a live ride without a human (inside WSL, as root):

```sh
cd /mnt/c/Projs/KSP/tools/compare
python3 drive_real.py --to-freesurf        # title/attract/any pre-ride menu -> free surf
python3 tap_real.py -o /mnt/c/Projs/KSP/captures/compare/live.csv --duration 155 &
python3 drive_real.py ride --seconds 150 --seed 11 --log /mnt/c/Projs/KSP/captures/compare/live_keys.csv
```

`drive_real.py` also has `probe`, `bindings` (the registry's key slots),
`snap OUT.png`, `key K`, `down K`, `up K`, `seq "Return wait:2 Left j"`.

## Which build

The installed `ksps.exe` in the Wine prefix
(`/root/kspwine/drive_c/Program Files/Aspyr/Kelly Slater's Pro Surfer/Game/ksps.exe`)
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
  window (`"Kelly Slater's Pro Surfer"`, child of `ksp - Wine Desktop`) works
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
  vtable `+0x14` → `FUN_004a1410` → **`FUN_004a1530(control, dev+0x134)`**.
  Non-analogue ids are clamped to −1/0/1.
- The live map holds exactly the registrations of `0x4c8b80`: `0xcb` → control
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
  right" and 0x3d "turning left"; the arrow keys say the opposite. Not
  resolved here: it may be a facing/frame convention.) `stick_y = −1` (Up)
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
  columns 10–11 from row 2 to row 5 (`cargo run -p ksp-formats --example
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

## Re-validating

Run with `--check-replay` while the title screen idles. Each demo prints:
- state and airborne agreement
- how many frames the position was off by more than 0.001, with the nearest
  recorded frame that does match
- the largest momentum difference
