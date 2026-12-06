# How a free-surf session starts

This document gives the rider's first frame in a free-surf session, built
from the binary and the shipped files with no recording. It also gives the
default control mapping.

Everything here was read out of `kspsOLD.exe` (image base `0x400000`) and
the shipped `Start.exe` with capstone. It was checked against the recordings
in `captures/compare/snap/` (`nullrider`, `query_*` and `takeoff_*`).

Each statement carries one of these labels:

- **binary**: read in the code.
- **shipped**: read in a shipped data file.
- **measured**: seen in the recordings.
- *inference*: concluded from the evidence but not read directly.
- **FITTED**: no source was found, so the value is the one the recordings
  show.

The account as data is `tools/compare/checks/session/account.py`. Its checker
is `check_session.py`, described in section 5.

## 1. Where the first frame comes from

**The first frame is the respawn routine's output** (binary).

`FUN_00514420` starts and restarts a session. It is called at `0x457abe`
(from within `FUN_00457270`), `0x458049` (within `FUN_00457b00`) and
`0x48461f` (within `FUN_00484610`), which are the menus' "start", and at
`0x5143fd` (within `FUN_005143a0`, the retry). `ecx` is the session object
`*0x71bff4`. It does the following, in order:

1. `FUN_004a33d0` seeds the game RNG `*(0x6edea8)` with the low dword of
   `QueryPerformanceCounter`.
2. It sets the players' visibility. When the session word `+0xe4` is 1, the
   branch at `0x51447e` calls `FUN_00515440` with the player at `+0xa4` (or
   `+0xa8`). That function records it as the active player (`+0xe8`) and
   shows only that player's nodes; *inference*: this is a turn-taking
   multi-player mode. Otherwise the loop at `0x5144be` shows every player.
   Neither branch touches the rider's fields.
3. For each player slot (`+0x140`, `+0x144`, loop at `0x51453f`, in both
   cases), it calls `FUN_004b0110` (the respawn, LIMITS.md 4.1, on
   `M = P+0x36c`), then `FUN_004cbf80`.
4. `FUN_005bdd00` sets **`rw_wave` (`0x952a2c`) := 0** and runs the wave
   start `FUN_005bdd10`. The wave start draws the wave sets with the LCG
   `x*0x41c64e6d + 0x3039`. It then calls each player's vtable `+0x50`
   (`0x4ca590` → `FUN_004ae080`), which runs the respawn and `FUN_004cbf80`
   again, then `FUN_004cbf80` once more. This is the same chain as
   TAKEOFF.md 3.5, item 3.

The wave slot at the start is therefore **slot 0**. This was read in the
binary and **measured**: `nullrider.snap` records `rw_wave = 0` and wave
clock 0 from frame 4603 to 4608. The clock first ticks at frame 4609 (0.0167).

**A fresh session starts in state 5 (lying still), not state 4.**
`FUN_004cbf10`, inside the respawn, sets `state := wiped(0xd74) ? 4 : 5`.
It does this only when the state is not already 4 or 5. Two paths reach it:

- **The constructor.** It calls `FUN_004cbf10` while `wiped` is 0, so the
  state is already 5 when the session starts. The get-up clip never plays at
  a session start.
- **A respawn after a wipe-out.** The state is `0x54` and `wiped` is 1, so
  the result is state 4.

`FUN_004cbf80` first writes the label `0x210 := 0x144` (`0x4cc0a4`) and
`0x216 := 0x60` (`0x4cc0cd`). Only then does its h = 0 player update
(`0x4cc12b`) run the state's entry:

- **State 5 entry:** `0x30 := 5`, clip `0xff` and clip2 `0x59` (these
  overwrite the label), and `0x15b0 := 0` (TAKEOFF.md 2).
- **State 4 entry:** clip `0x18d4`, clip2 `0x18d8`, `0x30 := 4`. The last
  `FUN_004cbf80` call of the chain writes the label `0x144`/`0x60` again,
  and its h = 0 update finds `0x30 = 4` and starts nothing, so the label
  stays `0x144`/`0x60` whichever clip plays. (TAKEOFF.md 3.5 and the port's
  `limits.rs` `respawn()` put the label after the entry; the outcome is the
  same at a respawn, but the order is label first, then update.)

**Measured.** `nullrider.snap` is the one recording that holds a real fresh
session start (Sebastian; surfer index 3, **measured**: `P+0x1598 = 3` in
every recording, not derived):

- **Frame 4603** is the constructed player: state 5, base 0, clip 0.
- **Frames 4605–4608** are the session start, shown for four records (4603
  to 4607 paused): state 5, base 5, mode 4/4, clip `0xff`/`0x59`, momentum
  0, body h 0. The position is `(7.09795, -0, -8.54996)`. The flip flag
  `0x952a20` is 0 in 4603/4604 and 1 from 4605: the wave start sets it.
- **Frame 4609** is the first step.

The other recordings never start at a session start:

| file group | first rider record | instead |
|---|---|---|
| `query_*` | a mid-session respawn record (state 4, `rw_wave` 1 or 2) | |
| `takeoff_sebastian_2`, `takeoff_trestles_1`, `takeoff_wavehouse_1` | state `0x54`, mid-wipe | the checker uses their respawn records |
| `takeoff_sebastian_1` | state 5, with momentum | |

The position x and z at the session start match the respawn point computed
from the shipped files alone for wave slot 0 (section 5: x 1.7e-7, z 2.8e-7).

**What the first frame needs that is not in the shipped files:**

- **The RNG seed** (`QueryPerformanceCounter`). It picks the wave sets
  (WAVE_TIMELINE.md, Task 1), not anything in the rider's frame. The respawn
  point at Sebastian is the same in slots 0, 1 and 2 (measured), so the
  rider's frame does not depend on it there. The same holds at Trestles and
  Wave House: `session_wave` gives the same x, z and axis words for slots
  0, 1 and 2 (only the marker y changes), and they match all 145 respawns.
- **The matrix at `0x6e6668`.** It is .bss and was read live as the identity
  (TAKEOFF.md 3.5).
- **The up vector `0x6e7030`.** It is `(0, 1, 0)` (`FUN_004cbf80` copies it
  to `0x182c..0x1840`; measured).
- **The beach-row flag `0x6e9910 + row*0x84`.** It gives the sign of
  `M+0xaa0`. *Inference*: it is BEACHDATA.DAT column 7 (the break flag,
  `beachdata::breaks_right`, the engine's `0x952a20`). Every recorded beach
  has the flag set, so the other sign is untested.
- **The surfer table's run-time columns** (section 2, `0x1dc`) and the
  stats tables `0x66a568..` and `0x6a7460`, which hold 0 in the file. The
  value at `0x19f8` (0.93) is the recorded one (FITTED, section 2).
- **The h = 0 update's outputs.** These are the surface query's results and
  the settle of the orientation and position y. The port computes them from
  the shipped wave tables (section 3, STEP).
- **The FITTED words** (section 3, LEFTOVER). They are uninitialised heap in
  the game.

## 2. Construction and level-load initialisation

These are the writers, in order. All were read in the binary.

1. **The player constructor `FUN_004c91b0`.** It allocates `0x1a54` bytes at
   `0x521b14` and `0x5238fe` during the level load. **The heap is not
   zeroed**: words the constructor does not write hold ASCII garbage (frame
   4603 of `nullrider`). The constructor:
   - zeroes `0x170..0x1c8`, `0x15e8..0x15f0`, `0x182c..0x1840`,
     `0x1894..0x18b4`, `0x18e0`, `0x190c`, `0x19cc` and the byte `0x1824`;
   - sets the u16 `0x210 = 0xff`, the u16 `0x216 = 0x59`, the byte
     `0x15b0 = 1` and `0x1ec = 0.2`;
   - calls `FUN_004cbf10`, which gives state 5;
   - sets `0x190c = 1` only when the stance byte `0x1dc` is set.

   It does **not** write `0x18d4`/`0x18d8`: `FUN_004cbf80` sets them to
   `0x144`/`0x60` (`0x4cc098`, `0x4cc09e`) only when `0x18d4` is 0
   (step 5).
2. **The motion object `M = P+0x36c`.**
   - Its constructor, `FUN_004ad940`, sets `M+0xe8`/`0xe9 = 1` and
     `M+0xec = -1` (`P+0x458`). It sets `M+0x9ac`, `M+0xa2c`, `M+0xa40` and
     `M+0xa70` to 1.0 and `M+0xa84 = 7.0`. It allocates the body `0xa4`
     bytes at `M+8` (`FUN_004efcf0`).
   - Its init, `FUN_004adb50`, sets the body's mass to 1 and `body+4 = 1`,
     `M+4 = 17`, `M+0xf8..0x100 = (0, 0, 1)`, `M+0xc..0x14 = (0, 0, 1)` and
     `M+0x18 = 0`. It also fills the preset table `M+0x34..0xe4`
     (section 3, "The preset table").
3. **The surfer, `FUN_004cba60`.** It walks a cursor `esi` from `0x66a4c4`
   in steps of `0x28c` up to `0x66c86c` (14 entries), comparing the surfer's
   name (`stricmp` `0x60a640`) with the strings at `esi-0x20` and `esi`. On
   a match it sets:
   - `P+0x1598 :=` the index (it starts at -1);
   - the stance byte `0x1dc := [esi+0x94] != 0`;
   - the clip bases from `[esi-0x18c]`, `[esi-0x188]`, `[esi-0x184]`,
     `[esi-0x180]` and `[esi-0x17c]`.

   After the loop it sets `P+0x54..0x68 := base + i` for six stand clips,
   with base `[esi-0x18c]` of the match (`0x16a` for index 3, static .data).
   **With no match**, `0x1598` stays -1, the stance byte is not written and
   the base is 0, so the stand clips are `0..5`. Which surfer is ridden is
   **measured** (index 3 in every recording); the 14 entries line up with
   the 14 rows of SURFERDATA.DAT, where row 3 is Kelly Slater.

   The static .data holds 0 in the name and stance columns of all 14
   entries, so *(inference)* they are filled at run time (from
   SURFERDATA.DAT, also inference; the stance column was not traced).
   `FUN_004cb740`, which `FUN_004cba60` calls (`0x4cbc7a`), sets
  `0x19f4..0x1a00`. `0x19f8 = 0.85 + 0.15·(a + b)/30`
  (`[0x669f58]` = 0.85, `[0x62f948]` = 1/30), with `a` from the surfer's
  stats (`0x66a568 + 0x28c·i`, plus 6 or a profile bonus) and `b` from a
  board row of `0x6a7460` (or `0x6a8788`) picked by the profile
  (`[0x71bff4]`). Both tables hold 0 in the file (filled at run time), so
  0.93 is the recorded value, **FITTED**.
4. **Level setup, `FUN_004add10`.** It copies the beach row (`0x6e991c..`)
   into the globals `0x6682a4..0x66a274`.
5. **The session start, section 1.** This runs the respawn `FUN_004b0110`,
   `FUN_004cbf10` and `FUN_004cbf80`. `FUN_004cbf80` writes:
   - `0x184 = 0.86`, `0x188 = 4.0`, `0x18c = 0.35`, and 0 at `0x190..0x1c8`;
   - `0x15e8..0x15f0 :=` the globals `0x6e9768..0x6e9770`;
   - `0x182c..0x1840 :=` up, twice;
   - the bytes `0x1910..0x1912 := 1`;
   - if `0x18d4` is 0: `0x18d4 := 0x144`, `0x18d8 := 0x60` (`0x4cc098`,
     `0x4cc09e`);
   - the u16 `0x210 := 0x144` (`0x4cc0a4`) and `0x216 := 0x60` (`0x4cc0cd`),
     before the h = 0 update;
   - `0x18c8 := 0`, `0x1d8 := 0.001`, `0x15dc := 0` and `0x208 := 0`;
   - the bytes `0x1a50`, `0x1a51` and `0x1a04 := 0`;
   - `0x19d0..0x19ec := 0`.

   Then it runs the h = 0 update (`0x4cc12b`). `FUN_004ae080` (the wave start) sets
   `M+0xa94` and `M+0xaa0`.

## 3. Every field the engine reads, at the session start

**Which fields the engine reads** was measured, not assumed. A seed record
was perturbed word by word (bytes `0↔1`, `x·1.5 + 0.37`, `+3`) and the
engine's rebuild was rerun over 400–2500 recorded steps. A word counts as
read if its perturbation changes anything else. The seeds were two per file
in the four `takeoff_*` files and one per file in `query_sebastian_1`,
`query_trestles_1` and `query_wavehouse_1`.

The union is **79 words** (66 player, 13 body). The list overcounts. A
word-level hit can come from a byte write in the same word rather than a
read. A byte-level rerun on 21 words showed this for the high bytes of
`0x16c`, `0x180`, `0x15b0` and `0x18e4`. The table below therefore lists
fields at the engine's own widths, from `ride.rs`, `limits.rs` and
`takeoff.rs`.

"fresh" is the session start and "respawn" is a respawn after a wipe-out.
The kinds are as follows:

- **EXACT**: bit-exact in both.
- **POS** and **AXIS**: computed from the shipped files alone (the `.WAVE`
  grid's marker points, WAVEDATA.DAT, BEACHDATA.DAT) by `session_wave`
  (section 5), for the record's wave slot (slot 0 at a session start).
- **STEP**: the routine's value, moved by the h = 0 update (and, in a respawn
  record, by the frame's own board update).
- **LEFTOVER**: no write before the first read.

### Body

| offset | field | fresh | respawn | kind | source |
|---|---|---|---|---|---|
| `0x00` | mass | 1.0 | = | EXACT | M init `FUN_004adb50` (binary) |
| `0x20`, `0x28` | position x, z | respawn point | = | POS | `FUN_004b0110`: marker `0x33` (column 9.2, row 4) + `(∓3.5·wd10, 0, 3.5·wd14)`, x `∓5`, clamped 5 inside the grid box (LIMITS.md 4.1). Shipped: the marker from the `.WAVE` grid (`WaveSetup::marker_point`), `wd10`/`wd14` = WAVEDATA columns 6/7 (`speeds[0..1]`), the box from the grid, the flag BEACHDATA col 7 |
| `0x24` | position y | 0 | surface | STEP | marker y (0.306 at Sebastian) settled to the surface by the h = 0 update (measured 0 ± 5e-11) |
| `0x3c..0x54` | orientation rows 1, 2 | Ry(π): `(0,1,0)`, `(0,0,-1)` | tilted | STEP | `FUN_004b0110`: `R := Ry(π)·[0x6e6668]` (identity); fresh within 3e-6 |
| `0x6c..0x74` | momentum | 0 | one force step | STEP | `FUN_004b0110 := 0`; a respawn record holds the frame's mode-4 force step (TAKEOFF.md 3.5, 2.9e-2) |

### Player

| offset | width | fresh | respawn | kind | label | source |
|---|---|---|---|---|---|---|
| `0x2c` state | u32 | 5 | 4 | EXACT | binary | `FUN_004cbf10`: wiped ? 4 : 5 |
| `0x30` base | u32 | 5 | 4 | EXACT | binary | `FUN_004cbf10 := 0`; the state entry in the h = 0 update |
| `0x34` mode | u32 | 4 | 4 | EXACT | binary | `FUN_004cbf10` |
| `0x38` mode_copy | u32 | 4 | 4 | EXACT | binary | `FUN_004cbf10 := 0`; the prone handler's `0x38 := mode` |
| `0x54..0x68` | u32 ×6 | `0x16a..0x16f` | = | EXACT | binary, for surfer 3 (measured) | `FUN_004cba60`: `[cursor-0x18c] + i` |
| `0x1dc` stance | u8 | 0 | = | EXACT | **FITTED** | `[cursor+0x94]`, filled at run time |
| `0x19f8` | f32 | 0.93 | = | EXACT | **FITTED** | `FUN_004cb740`: `0.85 + 0.15·(a+b)/30` from run-time stats (section 2) |
| `0x370` | f32 | 17 | = | EXACT | binary | `M+4` |
| `0x3a0..0x450` | f32 ×45 | the preset table | = | EXACT | binary | `M+0x34..0xe4`, below |
| `0x458` fallback | u32 | `0xffffffff` | = | EXACT | binary | `M+0xec := -1`; the respawn |
| `0x464..0x46c` forward_local | f32 ×3 | (0, 0, 1) | = | EXACT | binary | `M+0xf8..0x100` |
| `0x454`, `0x455` airborne | u8 | 0 | = | EXACT | binary | respawn |
| `0x470` tube_refused, `0x474` break_active | u8 | 0 | = | EXACT | binary | respawn (and the break copy, 0 at the start) |
| `0xd18` steer_amount, `0xd20` lean | f32 | 0 | = | EXACT | binary | respawn |
| `0xd74` wiped | u8 | 0 | = | EXACT | binary | respawn |
| `0xda4`, `0xda8`, `0xdb0` timers | f32 | 0 | = | EXACT | binary | respawn |
| `0xddc` lean_integral | f32 | 1 | = | EXACT | binary | respawn |
| `0x1a04` zone_exit | u8 | 0 | = | EXACT | binary | respawn, `FUN_004cbf80` |
| `0x182c` | f32 | 0 | = | EXACT | binary | `FUN_004cbf80`: up |
| `0x1830`, `0x1834` | f32 | 1, 0 | ≈ | STEP | binary | up, then the h = 0 surface normal (≤ 1.4e-7) |
| `0x1910` pelvis_in_air | u8 | 1 | = | EXACT | binary | `FUN_004cbf80` |
| `0x1824` | u8 | 0 | = | EXACT | binary | constructor |
| `0x190c` clip_alt | u32 | 0 | = | EXACT | binary | constructor (1 only with the stance set) |
| `0x210` clip | u16 | `0xff` | `0x144` | EXACT | binary | `FUN_004cbf80`'s label `0x144` first, then fresh: the state-5 entry's clip `0xff`; respawn: the last call's update starts nothing |
| `0x15b0` | u8 | 0 | = | EXACT | binary | the state-4/5 entry |
| `0x18e4` | u8 | 1 | `1 - [0x1001]` of the last `0x54` record | EXACT | binary + measured | the prone handler `FUN_004cdd00`: its mode change sets it, and byte `0x1001` clears it (TAKEOFF.md 2) |
| `0xcf8`, `0xcf9` ok | u8 | 1, 1 | ≈ | STEP | measured | respawn `:= 0`, then the h = 0 query (`0xcf9 = 0` in 7 of 145 respawns) |
| `0xdb4` zone | u32 | `0xe` | = | STEP | measured | respawn `:= 4`, then the h = 0 query |
| `0x6b8`, `0x6bc` render col/row | u32 | 4, 1 | 4, 0–1 | STEP | measured | the h = 0 query |
| `0x48c` query2_t, `0x6a8` query_t | f32 | 0.834, 0.877 (Sebastian) | per point | STEP | measured | the h = 0 query: computed by the port, not by the account |
| `0xe00` | f32 | per beach | = | AXIS | shipped | `FUN_004ae080`: `M+0xa94 :=` unit(m1d − m17 minus its up part), x; markers `0x17` (11, 9) and `0x1d` (13, 9) from the `.WAVE` grid |
| `0xe14` | f32 | per beach | = | AXIS | shipped, sign *inference* | `M+0xaa0 := ±(M+0xa94 × up)`, z; minus when the break flag is set |
| `0x18e0` idle_timer | f32 | 0 | left over | LEFTOVER | binary | constructor; not reset by the respawn |
| `0x19cc` stand index | u32 | 0 | left over | LEFTOVER | binary | constructor; not reset by the respawn |
| `0xdd8` turn_rate | f32 | 0 | left over | LEFTOVER | measured | 0 at `nullrider`'s start |
| `0x16c` takeoff_late | u8 | 0 | left over | LEFTOVER | **FITTED** | written at the take-off before the stand-up reads it |
| `0x180`, `0x181` | u8 | 0, 1 | left over | LEFTOVER | **FITTED** | the take-off prologue / the mode change |
| `0x218`, `0x460`, `0x15d8` | u8 | 0 | 0 | LEFTOVER | **FITTED** | the take-off prologue writes them |
| `0x45c` | u8 | 0 | 0 | LEFTOVER | **FITTED** | `M+0xf0`: no writer found in the constructors |
| `0x1001` | u8 | 0 | 0 | LEFTOVER | **FITTED** | no writer found in the constructors |
| `0x15b8` input_class | u32 | 1 | left over | LEFTOVER | **FITTED** | the ride's class update |
| `0x15d4` class_zone | u32 | 9 | left over | LEFTOVER | **FITTED** | the ride's class update |
| `0x1810` pelvis_warm | u8 | 1 | 1 | LEFTOVER | **FITTED** | set by the wipe-out's pelvis query |

### The preset table

`FUN_004adb50` (`0x4adbc1..0x4add08`) fills `M+0x34..=0xe4`
(`P+0x3a0..=0x450`) with immediates (`edx` = 0; `eax` = 3, then 20;
`esi` = 9.5). Every recording holds this table, constant. The pick states
and the lean sets copy a pair into lean_max / turn_scale (`M+0xdc`/`0xe0`,
`P+0x448`/`0x44c`). The port reads the pairs marked "read".

| `M+` | `P+` | lean_max | turn_scale | read by |
|---|---|---|---|---|
| `0x34` | `0x3a0` | 45 | 4 | `0x33` (maneuver 0); the limits' lean set 0 |
| `0x3c` | `0x3a8` | 52 | 6 | `0x2d` (maneuver 1) |
| `0x44` | `0x3b0` | 50 | 9.5 | `0x26` (maneuver 2, Grab Turns) |
| `0x4c` | `0x3b8` | 60 | 6.5 | |
| `0x54` | `0x3c0` | 3 | 12 | `0x30` (maneuver 4) |
| `0x5c` | `0x3c8` | 3 | 12 | `0x31` (maneuver 5) |
| `0x64` | `0x3d0` | 3 | 8 | |
| `0x6c` | `0x3d8` | 0 | 9.5 | |
| `0x74` | `0x3e0` | 65 | 12 | |
| `0x7c` | `0x3e8` | 0 | 13 | |
| `0x84` | `0x3f0` | 0 | 9.5 | |
| `0x8c` | `0x3f8` | 0 | 11 | |
| `0x94` | `0x400` | 0 | 11 | |
| `0x9c` | `0x408` | 0 | 9.5 | |
| `0xa4` | `0x410` | – | – | no writer in `FUN_004adb50` or the constructor `FUN_004ad940`: LEFTOVER, heap text in the recordings (`'WINDOW'`-like bytes), 0 in `fm_demo` |
| `0xac` | `0x418` | 59 | 7.5 | `0x27` (maneuver `0xf`, Carve/Snaps) |
| `0xb4` | `0x420` | 8 | 2.5 | lean set `0x10` (`0x47`, the duck dive) |
| `0xbc` | `0x428` | 8 | 3 | |
| `0xc4` | `0x430` | 16.5 | 15 | |
| `0xcc` | `0x438` | 33 | 16 | |
| `0xd4` | `0x440` | 20 | 5 | lean set `0x14` (`0x24`); the prone lean set |
| `0xdc` | `0x448` | 45 | 11 | the live lean_max / turn_scale (the h = 0 update's prone set makes them 20 / 5) |
| `0xe4` | `0x450` | 20 | | |

Until plan 4's final review the port wrote only the eight words the account
then listed, so `0x26`, `0x27`, `0x31` and the duck dive copied a lean_max
of 0: Square and Circle turns barely leaned.

### Constant in the recordings, not read

Every recording holds these player words at one constant value, and
`fresh_rider` leaves them 0. No ported state reads them: the session test
`unread_words_do_not_change_play` sets them all to junk and plays 6000
ticks on Sebastian and Trestles identically. A later port that reads one
must source it from the binary first.

- `0x104..0x160` (24 words: 8, 1, 2, 20, 16, 2, 4, 40, 10, …), `0x21c..0x278`
  (24 words, all 1.0), `0x28c..0x358` (a tuning table: 2.5, 0.1, 0.5, 10, …;
  `0x2ec..0x2f8` hold heap garbage, so they are not part of it),
  `0x1860..0x186c` (0.4, 0.96, 1.44, 1.92): writers not traced.
- `0xd30`, `0xd40` (1.0; `M+0x9c4`, `M+0x9d4`), `0xff8` (-1), `0xffc`
  (1/60), `0x15a0` (-1), `0x1920` (-1), `0x19f0` (1): writers not traced.
- `0x19f4`, `0x19fc`, `0x1a00`: `FUN_004cb740`'s other stats words (section
  2). Constant per surfer: 0.7, 0.634, 0.5 for surfer 3; 0.667, 0.532,
  0.333 (and `0x19f8` = 0.895) in `fm_demo`, surfer 6.
- Body `0x68` (1.0).
- Past the objects (player `0x1a54` bytes, body `0xa4`): player `0x1a74`,
  `0x1cb4` and body `0xa4..` are other heap. Player `0x0`, `0x28`, `0x36c`,
  `0x1008`, `0x1568` and body `0x78`, `0x84` are pointers.

**The FITTED values** are the commonest value in the respawn records.

At `nullrider`'s session start, six of them hold heap garbage instead:
`0x16c` (`0x20`), `0x180`/`0x181` (`0x0d`/`0x0a`), `0x15b8` (`'IGHT'`),
`0x15d4` (`'TCAT'`) and `0x1810` (`0x48`). A port cannot reproduce garbage,
so it uses the FITTED value. *Inference*: until the first take-off,
`0x16c`, `0x180`, `0x181` and `0x15d8` are written before they are read.
For `0x15b8`, `0x15d4` and `0x1810` the first read may see the FITTED value
rather than the garbage the real game had.

## 4. The default control mapping

**Where the bindings live.** `ksps.exe` reads `Game\config.cfg` in
`FUN_004a2490`. It parses `keyset=`, `kN=`, `padset` and `gp`, and has no
`RegSetValue`. The shipped launcher `Start.exe` (an MFC "KSPS Configuration
Utility") writes `config.cfg` from
`HKCU\Software\Aspyr Media\Kelly Slaters Pro Surfer\Settings`, values
`k%i_%i` and `gp%i_%i`. Its defaults are `GetProfileInt` defaults taken from
**the table at `0x426658`** (binary, Start.exe).

**What each slot is called.** The slots map to the dialog's edit controls
through the DDX at `0x40307f`. The dialog's labels name each slot, and the
bitmaps beside them name the button. Those bitmaps are the in-game glyphs
of `Data/interface`:

- `IGO_ICON_X` = J
- `IGO_ICON_triangle` = F
- `IGO_ICON_circle` = G
- `IGO_ICON_square` = C
- `left_1` = L, `right_1` = R
- `start` = PAUSE

**From slot to `buttons` bit.** `FUN_004a1530` reads each control through the
switch at `0x4a1be0` (binary; REAL_TAP.md). For example, control `0x0a`
reads slot 4, and also Enter and keypad Enter. The `buttons` bit is the
tap's (`tap_real.py`, `BUTTON_CONTROLS`).

| slot | Start.exe label | PlayStation | control | `buttons` bit | default set 0 | default set 1 | live install (`drive_real.py`) | pad default |
|---|---|---|---|---|---|---|---|---|
| 0 | Speed Up | up | stick | — | Up | W | Up | axis |
| 1 | Stall/SuperStall | down | stick | — | Down | S | Down | axis |
| 2 | Turn Left | left | stick | — | Left | A | Left | axis |
| 3 | Turn Right | right | stick | — | Right | D | Right | axis |
| 4 | Jump | **Cross** (J glyph) | `0x0a` | **1** | **KP2** | K | J | button 0 |
| 5 | Floater | **Triangle** (F) | `0x0e` | **0** | **KP8** | I | F | button 1 |
| 6 | Grab Turns | **Circle** (G) | `0x0b` | **2** | **KP6** | L | G | button 2 |
| 7 | Carve/Snaps | **Square** (C) | `0x0d` | **3** | **KP4** | J | C | button 3 |
| 8 | Camera Mode | — | `0x12` | 6 | KP7 | U | KP7 | — |
| 9 | Rear View | — | `0x13` | 7 | KP9 | O | KP9 | — |
| 10 | Cash In Combo | — | `0x09` | — | KP0 | P | KP0 | — |
| 11 | Pause | Start | `0x14` | — | Esc | `` ` `` | Esc | — |
| 12 | Spin Left | **L1** | `0x10` | 4 | Del | Q | N | — |
| 13 | Spin Right | **R1** | `0x11` | 5 | PgDn | E | M | — |

The DIK codes of set 0 at `0x426658` are `c8 d0 cb cd 50 48 4d 4b 47 49 52
01 d3 d1`. The gamepad defaults at `0x4266c8` are `2, 2, 1, 1, 0xb, 0xc,
0xd, 0xe`, then 0. Joystick sources `0xb..0x27` are `rgbButtons[src − 0xb]`
(`FUN_004a1d90`).

**The keypad diamond matches the PlayStation face buttons.** KP2 (bottom) is
Cross, KP8 (top) is Triangle, KP6 (right) is Circle and KP4 (left) is
Square. This agrees with the icons, though it was not used to derive them.

**The live install is not the default.** Its `config.cfg` and registry hold
set 0 = `Up Down Left Right J F G C KP7 KP9 KP0 Esc N M`, and `k1_7 = -1`.
These are the keys `drive_real.py` and `tap_real.py` drive.

**The fallback without `config.cfg`.** `ksps.exe` has a different set 0 at
`0x4a24b7`: `W S A D KP2 KP8 KP6 KP4 KP7 KP9 Up Esc Left Right`.

**Inside the game, the glyph CStrings** at `0x6a7360` were read live
(read-only): `%U %D %L %R %Q %W %K %V %C %X %T %S %Y %Y %H %H RELEASE LAUNCH
%C %A`. `FUN_0043e280` maps `@A`, `@B`, `@C`, `@S`, `@T` and `@X` to them.

pad.rs's tutorial-text reading agrees with this table on four buttons:

- Square is the carve and Circle the grab turn.
- Cross is "hold to launch", the jump.
- Triangle is the stand-up. The take-off is F held (TAKEOFF.md 2): bit 0,
  Triangle, which Start.exe calls Floater.

It differs on one point: pad.rs makes Cross also the speed button. In the
binary, Speed Up is slot 0, the stick or arrow up, and has no `buttons` bit.

## 5. The check

```
bash tools/compare/checks/session/build.sh [WORKDIR]      # builds examples/session_wave.rs
SESSION_WAVE=WORKDIR/target/release/examples/session_wave \
  python tools/compare/checks/session/check_session.py [files...] [--shipped FILE.jsonl] [--verbose]
cd tools/compare/checks/session && python3 -m unittest test_session
```

**How the frame is built.** Every value comes from `account.py` or from the
shipped files; nothing is read from the record being compared:

- EXACT and STEP values are the account's (the binary's writers);
- POS and AXIS come from `session_wave` (`examples/session_wave.rs`, built
  against the crate by `build.sh`). For each beach and wave slot it loads the
  shipped wave (`WaveSetup::load`) and computes the marker points `0x33`,
  `0x17` and `0x1d` from the `.WAVE` grid (`marker_point`, the arithmetic of
  `FUN_005bcda0` that `ride.rs`'s test `markers_match_the_recorded_ones`
  checks against `wave2`), WAVEDATA `+0x10`/`+0x14` (`speeds[0]`,
  `speeds[1]`), the grid box and BEACHDATA's break flag, then the respawn
  point and the axis words. A session start uses slot 0.

**How records are selected, and what that leaves out.**

- **Session starts** are selected on the record flags and the wave clock
  only: the last record of a run of clock-0 records that follows a no-rider
  record in the file, the clock ticking in the next frame. No player or body
  field takes part, so every field is compared. A start shown over several
  records counts **once**.
- **Respawns** are selected on the state word (`0x54 → 4`, consecutive
  frames). `0x2c` is therefore not counted for them.
- **First rider records** are listed for every file; those in state 4
  (selected on `0x2c`) are compared as respawns and counted separately.

**What counts.** Only fields whose value comes from the binary or the
shipped files (label BINARY or SHIPPED: 76 EXACT, 11 STEP, 2 POS, 2 AXIS)
count towards the pass. Fields whose value was read off the recordings
(MEASURED or FITTED, 22 fields, among them `0x19f8`, `0xdd8`, the h = 0
query outputs and the stance) are reported separately as a consistency
check: comparing them with `nullrider` is circular, since that is where
their values came from.

**The result on all ten files:**

```
distinct session starts: 1 (rw_wave at the start: [0])
session starts: independent fields (BINARY/SHIPPED) match in 1/1; recording-derived fields (MEASURED/FITTED) agree in 1/1
respawns: independent fields match in 145/145 records (0x2c is the selection); recording-derived agree in 145/145
first rider records in state 4: independent fields match in 5/5
```

**What this proves, and what it does not.**

- There is **one** recorded session start (`nullrider` frame 4608). On it,
  the 91 binary- and shipped-derived fields match. Among them are the state
  5 / base 5 / clip `0xff` branch, the zero momentum, `Ry(π)` (within
  2.9e-6), and the position x, z and axis words computed for slot 0 from
  the shipped files (within 3e-7). The selection uses the wave clock alone,
  so state 5 at the start is a result here, not an input. It is still one
  start at one beach.
- The wave slot at that start is 0, read from the wave region and not from
  the account.
- The 145 respawns (three beaches) check the same routine's respawn branch:
  every BINARY/SHIPPED EXACT field, and POS/AXIS from the shipped files at
  the record's slot (POS within 3.7e-6, AXIS 6.3e-8). Their STEP fields
  hold the frame's own board update and are only reported.
- The MEASURED/FITTED fields prove nothing about the source; they show the
  account agrees with the data it was taken from.
- At the start, `0x16c`, `0x180`, `0x181`, `0x15b8`, `0x15d4` and `0x1810`
  (LEFTOVER, FITTED) differ: the game has heap garbage there (section 3).

## 6. What free run's seed still copies from a recording

`freerun.rs` seeds a run with `pred: c.rider.clone()`, the whole recorded
`RiderState` (`raw_player`, `raw_body`). It takes the controller from the
record's `timers` region, or by rule at a respawn (`respawn_timers`,
TAKEOFF.md 3.6).

With this account, the following are still copied from the recording at a
respawn seed:

- the STEP words the frame's own update moves (the momentum, with its
  unexplained 2.9e-2 residual, TAKEOFF.md 3.5; position y; the orientation
  tilt; the query outputs);
- the LEFTOVER words: `0x16c`, `0x180`, `0x181`, `0x15b8`, `0x15d4`, `0x18e0`,
  `0x19cc`, `0xdd8` and `0x1810`, which carry the previous ride's values;
- every word the engine does not read.

At a session start, every read word comes from the account. The only
exceptions are the h = 0 query outputs, which the port computes.

## 7. Not covered

- **Goofy stance and other surfers.** The stance column of the surfer table
  and the names are filled at run time; SURFERDATA.DAT is the likely source
  (inference), but the column was not traced. `0x19f8` = 0.93 is FITTED
  (recorded for surfer 3 only), and the surfer index itself is measured.
- **Task 3 must compute at the start:** the marker points `0x33`, `0x17`,
  `0x1d` at slot 0 (`WaveSetup::marker_point`), WAVEDATA `+0x10`/`+0x14`,
  the grid box, the break flag, and the h = 0 board update's outputs (query
  outputs, position y, orientation settle). `session_wave` shows the first
  four are all in the shipped files.
- **The sign of `M+0xaa0` when the break flag is clear.** Every recorded
  beach has the flag set.
- **No new recording was made.** The fresh-start evidence is `nullrider.snap`
  alone, at Sebastian.
