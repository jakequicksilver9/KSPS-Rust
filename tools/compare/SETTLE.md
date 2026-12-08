# The settle state `0x23`: J held (the crouch)

State `0x23` is what the rider does while J is held on the board: PROBES.md
lists it as "Crouching". The plan calls its family "settle". It is entered
from standing (`0x4a`), from the J re-pick `0x2f` when the stick is let go,
and from the F-release jump `0xe`. It stays while J is held with the stick
centred, and on the frame J is let go it leaves for `0x25` (mode 6), `0x12`
(mode 6, nose up) or, with Up held, back to `0x4a`.

Everything here is read from `kspsOLD.exe` (the Ghidra export in
`captures/re/`, `FUN_004ce8a0` and its disassembly) and checked on the
recordings by `tools/compare/checks/settle/check_settle.py` (section 7).
Addresses are virtual addresses in `kspsOLD.exe`. `P` is the player object,
`M = P+0x36c` its motion block; offsets without a prefix are `P+`.

**`0x25` is not in this family.** It does not share `0x23`'s handler:
`0x23` is an arm of the mode-5 handler `FUN_004ce8a0`, `0x25` an arm of the
mode-6 handler `FUN_004d48d0` (section 1). Section 3 gives what `0x25` and
`0x12` do in the frame `0x23` hands them, no more.

## 1. Where it lives

- The driver `FUN_004d6f30` (RIDER_STEP.md 2) dispatches on mode `0x34`;
  mode 5 calls `FUN_004ce8a0(h)` (`0x4d6f30` switch, case 5), mode 6
  `FUN_004d48d0(h)`.
- `FUN_004ce8a0` (`0x4ce8a0..0x4cf402`) runs a prologue (2.1), then switches
  on `state - 0x1d` through the byte table `0x4cf418` and the dword table
  `0x4cf404` (`0x4ce94c..0x4ce963`). Measured from the image
  (`limits_model.exe_bytes`): four arms and a default.

  | state | arm | who |
  |---|---|---|
  | `0x1d` | `0x4ceee2` | J turn, stick left (lane B, JTURN.md) |
  | `0x23` | `0x4ce96a` | this account |
  | `0x2f` | `0x4ced9e` | the J re-pick (2.5) |
  | `0x3e` | `0x4cf148` | J turn, stick right (lane B) |
  | any other | `0x4cf3fa` | return, done not set |

  So `0x23` shares its handler function, and the prologue, with `0x1d`,
  `0x3e` and `0x2f`; its arm is its own.
- `FUN_004d48d0` (mode 6) has arms for 1, 2, `0xb`, `0xc`, `0x11`, `0x12`,
  `0x25` (`0x4d528e`), `0x58`, `0x59`, `0x5e` (switch at `0x4d496f`, tables
  `0x4d5b5c`/`0x4d5b34`). Erratum: 2 is not an arm; table `0x4d5b5c` sends
  state 2 to the default `0x4d5b17`, which returns without setting done.
- **Who sets `0x23`.** Every store of the immediate `0x23` to `P+0x2c` in the
  export (`grep "+ 0x2c],0x23"` over `captures/re/disasm`):
  - `0x4d0314`, the `0x4a` arm: J held (`FUN_004c8c80(0xcd) != 0`) -> state
    `0x23`, mode 5 (`0x4d031b`), then `jmp 0x4d30ce`, the plain return: done
    is not set, so the driver runs mode 5 in the same frame.
  - `0x4d05b0`, the `0xe` arm (TAKEOFF.md 5.4): J held -> `FUN_004c8f00`,
    state `0x23`, mode 5, the same return. *Inference* (TAKEOFF.md 5.3): the
    jump sets steer_mode 2, so this entry should take the prone branch. Not
    measured: the census's three runs entered from `0xe` (fm_demo2 frames
    17762 and 19681, fm_demo3 frame 46204) all have steer_mode 0 in both the
    `0xe` and the `0x23` record and `0x1930` unchanged, so they took the
    non-prone path (`check_settle.py --census`, last line).
  - `0x4cedba`, the `0x2f` arm: stick_x == 0 -> state `0x23` and return;
    mode is already 5, done is not set, so the `0x23` arm runs next.
- Inputs (TAKEOFF.md 2, REAL_TAP.md): `FUN_004c8c80(id)` is the current poll
  of a control, `FUN_004c8cd0(id)` the same clamped to [-1, 1]; `0xcb`
  stick_x, `0xcc` stick_y (Up = -1), `0xcd` J. The current poll is the
  step's own input, recorded in record N+1's header.

## 2. The mode-5 handler as `0x23` sees it

### 2.1 Prologue, on every pass in mode 5 (`0x4ce8a0..0x4ce94a`)

The mode-5 prologue is lane B's: JTURN.md section 2 (`0x1950` jturn_clock,
the mode-entry resets, `0x1924`/`0x1920 := -1`, `FUN_004d9790`,
`mode_copy := 5`, the `FUN_004cdc80` gate to `0x57`). Read again here
from `0x4ce8a0..0x4ce94a`; **no disagreement**. Two notes for `0x23`:

- JTURN.md lists `0x15b0 := 1` as "not in mode 5". True of the prologue;
  the `0x23` arm itself sets it (`0x4ce9d0`, 2.2 item 2). `0x1d`, `0x2f`
  and `0x3e` do not.
- The driver runs the handler once per pass, so a frame that chains
  `0x23 -> 0x2f -> 0x1d` runs the prologue three times (`0x1950 += h` each
  time while `0x1950 >= 0`; it is -1 on every `0x23` record, so this was
  not observed). The `FUN_004cdc80` gate was not reached from `0x23` (no
  `0x23` record in zones 7, `0x10`, 8, 2, `0xf`).

### 2.2 The `0x23` arm, before the inputs (`0x4ce96a..0x4cea2b`)

1. **The crouch push.** `f = 0.5` (`0x669f34`) when zone `0xdb4 == 0xa`;
   otherwise `f = 0.5 * (r . (0,0,1)) + 0.05`, where `r = (0,0,1)` (the
   `.bss` vector `0x6e91e0`, not file-backed; read live as `(0,0,1)`,
   TAKEOFF.md 7 and RIDER_STEP.md 4) turned by
   the board node's world matrix (`FUN_0059a1c0` with `ECX =
   *(*(P+0xd24)+0x4c)`, `0x4ce97b..0x4ce98e`), i.e. `f = 0.5 * row2.z + 0.05`
   of the board node; 0.05 is `0x62e5ac`. Then `M+0x18 := f * M+4`
   (`0x4ce9c1..0x4ce9cd`; `M+4` = 17, push_scale). The board update applies
   `M+0x18` as the push along the heading `c` (RIDER_STEP.md 3.2 item 3), so
   the force is `17 (0.5 c.z + 0.05) c`, whose z part is
   `17 c.z (0.5 c.z + 0.05)`: positive for `c.z > 0` and for `c.z < -0.1`,
   negative for `-0.1 < c.z < 0` (*inference* from the formula, taking the
   heading `c` equal to the node's row 2).
2. `0x15b0 := 1` (unk_player_15b0, `0x4ce9d0`); maneuver `0xdd4 := 1`
   (`0x4ce9d7`); lean_max `0x448 := M+0x3c` (52), turn_scale `0x44c :=
   M+0x40` (6) (`0x4ce9e1..0x4ce9ed`).
3. If base_state `0x30 != 0x2c` (first pass in `0x23`): `FUN_004ccdf0(0,
   0.2, 0, 0)` and `FUN_004ccc70(7, 0.2, 1, 0, 0)`: clip 7, looped, blend
   0.2 (LIMITS.md 3.6). No effect on state or motion.
4. base_state `0x30 := 0x23` (`0x4cea2b`).
5. `J = FUN_004c8c80(0xcd) != 0` (`0x4cea24..0x4cea44`);
   `sy = FUN_004c8c80(0xcc)` (`0x4cea46..0x4cea52`).

### 2.3 The branches (`0x4cea56..0x4ced9b`)

"prone" below means steer_mode `0xd14` is 1 or 2.

**J held, not prone** (`0x4cebd4`):

- stick_x `FUN_004c8c80(0xcb) != 0` (`0x4cebde..0x4cebf5`): **state `0x2f`**,
  return without done (`0x4cebf7`): the `0x2f` arm runs next (2.5).
- otherwise: `FUN_004aefb0(5, 0, h, 4.5)` (`0x4cec17..0x4cec27`; the turn,
  RIDER_STEP.md 2 helpers) with amount 0: amount `0xd18 := 0`, `0xd1c :=
  4.5`, turned `0xdc4` and `0xdc0 := 0` when steer_mode was not 5, then
  steer_mode `0xd14 := 0`, turn_rate `0xdd8 := 0`. **Stays `0x23`**, done
  (`0x4cec2c`).

**J held, prone** (`0x4cec07` -> `0x4cec3c`). No turn call.

In this order: the `-0.5` test comes before the decrement.

- `jump_time 0x1930 < -0.5` (`0x6322bc`, `0x4cec3c..0x4cec4d`): **the kick**
  (`0x4cec53..0x4ceccd`): state `0xf`, mode 2, body momentum `+= -2 (0,0,1)
  mass` (`0x669fa8` = 2, mass `*body`), steer_mode `:= 0`, done.
- otherwise `0x1930 -= h`, skipped when break_active `0x474` is set with
  break_mode `0x478` 4 or 5 (`0x4cecdc..0x4ced00`); then `FUN_004cd410()`:
  true when `(body.pos - marker 0xd) . (marker 0xe - marker 0xd) > 0`
  (markers through `FUN_005c2470`, body position at `body+0x20`): **the
  kick** again (`0x4ced15..0x4ced8f`). Neither kick stores `M+0x18`, so
  the push of 2.2 reaches the mode-2 board update. False: **stays `0x23`**, done
  (`0x4cebc4`).

**J released** (`0x4cea5c` falls through). The target starts as `0x25`.

1. Not prone and zone in {5, `0xc`, `0xb`, 3, 0} (`0x4cea64..0x4cea92`):
   with `v = r` from 2.2,
   - **nose up**: `a = normalise(v.x, v.y, 0)`; `a . (0,1,0) > 0.174`
     (`(0,1,0)` is the `.bss` vector `0x6e7030`, read live; RIDER_STEP.md 4)
     (`0x633634`, `0x4ceaa2..0x4ceaf0`) -> target `0x12`;
   - else, zone in {0, 5, `0xc`} only: `b = normalise(v.x, 0, v.z)`;
     `b . e > 0.174` with `e` the jump axis `0xe0c` (`0x4ceb0a..0x4ceb4a`)
     -> target `0x12`.
   `normalise` is `FUN_00402630`: unchanged when the squared length is at
   most 1e-10.
2. Target `0x25` and `sy <= -0.95` (Up held; the double at `0x6338e0`,
   `0x4ceb9e..0x4cebb4`): **state `0x4a`, mode 2, done** (`0x4cebb6..
   0x4cebc4`). `M+0x18` keeps the push of 2.2 (no store on this path).
3. Otherwise (`0x4ceb51..0x4ceb8e`): `FUN_004cd020()` (clip progress; the
   result is popped, `0x4ceb58`), `M+0x18 := M+4 * 0`, `0x460 := 1` and
   `0x45f := 1` when prone, **state := target (`0x25` or `0x12`), mode 6,
   done := 0**: the mode-6 handler runs in the same frame (section 3).

So the `0x12` test comes before the Up test: nose up with Up held still
goes to `0x12` (measured: 8 of the 24 `0x23 -> 0x12` pairs had Up held,
`check_settle.py` detail).

### 2.4 How a frame that starts in `0x23` ends

| inputs (record N+1) | path in the frame | record N+1 | board update |
|---|---|---|---|
| J, stick_x == 0, not prone | `0x23` (turn 5, 0) | `0x23`, mode 5 | general path |
| J, stick_x != 0, not prone | `0x23 -> 0x2f -> 0x1d`/`0x3e` (2.5) | `0x1d`/`0x3e`, or `0x2f`/`0x32` | general path |
| J, prone | `0x23` timer, or the kick | `0x23` or `0xf`, mode 2 | steer_mode 2: `FUN_004b50e0` (TAKEOFF.md 5.4); after the kick, steer_mode 0 |
| no J, Up, no nose-up | `0x23` | `0x4a`, mode 2 | general path |
| no J, nose up (zones 5, `0xc`, `0xb`, 3, 0) | `0x23 -> 0x12` (mode 6) | `0x12`, mode 6 | not the general path (section 3) |
| no J, otherwise | `0x23 -> 0x25` (mode 6) | `0x25`, mode 6 | not the general path |
| zone 7, `0x10`, 8, 2, `0xf`, grounded | prologue -> `0x57` (mode 2) | per the mode-2 `0x57` arm | (not read) |

The `0x4a` exit sets done: the `0x4a` arm does not run in that frame.

### 2.5 The pieces of the same handler a `0x23` frame runs through

`0x2f` (the J re-pick, `0x4ced9e`) and the J-held branch of `0x1d`
(`0x4ceee2`) / `0x3e` (`0x4cf148`) are lane B's: JTURN.md sections 4 and 5.
`0x23` enters and leaves through them in the same frame, so the checker
models them too (`settle_model.arm2f`, `arm1d3e_j`), read independently from
the same addresses; **no disagreement** with JTURN.md, including the
class-change asymmetry (`0x1d -> 0x2f`, `0x3e -> 0x32` mode 2; JTURN.md 6).
Measured: making `0x1d` act like `0x3e` drops the `0x2f` group from
628/628 to 573/628 and the entries from 17/17 to 11/17
(`check_settle.py --ablate sym1d`).

What matters for `0x23`: `0x2f` with stick_x == 0 sets `0x23` and returns
without done (`0x4cedba`), so the `0x23` arm runs next in the same frame.
In a frame entered from `0x23` the J-held `0x1d`/`0x3e` lean-step and
bucket tests cannot fire (`0x2f` has just stored `FUN_004cd220()` from the
same lean and lean_max, and chose the arm by that bucket), so classify
decides.

## 3. The mode-6 arms `0x23` hands over to

Not part of this family; read only for what happens in the frame `0x23`
leaves. Mode-6 prologue (`FUN_004d48d0`): `0x38 := 6`, `FUN_004d6110`,
`0x15b0 := 1`, `0x19c8 := 0`, the `0x1827`/`0x181c == 0x27` test.

- **`0x25`** (`0x4d528e`): `0x1960 := 0`, `0x1964 := 0.5` (settle_clock,
  settle_time), maneuver `:= 0x12`, lean_max `:= M+0xc4` (16.5,
  lean_max_mode6), turn_scale `:= M+0xc8` (15, turn_scale_mode6); on its
  first pass `FUN_004c8f10` (`0x4d52d0`), `FUN_004f10a0(P+0xe2c)`
  (`0x4d52db`), the clip calls (clip `0x113`), `FUN_004af8d0`, `0x200 := 0`,
  `FUN_0058b230`; base_state `:= 0x25`; then `FUN_004cd070()` (the clip has
  ended, TAKEOFF.md 3.4): false -> done; true -> `FUN_004f48a0`, state `0xc`,
  `0x1e0 := 2 FUN_004b5e80()`, `0x1e4 := 0`, no done. Then the `0x200`
  timer and `FUN_004cdb30`.
- **`0x12`**: the same words with `0x1964 := 1.0`; first pass: clip `0x10e`
  and the crash-like calls (`FUN_004af8d0`, `FUN_004f10a0`, `0x1e0 :=
  0xd70`, ...); then `FUN_004cd150()` (the clip is blending: flag `0x800`
  with blend `+0x58` > elapsed `+0x5c`): returns 0 -> done; else state
  `0xb`, no done.
- In the frame `0x23` hands over, the clip was set on that pass, so both
  tests say "not yet" and the frame ends in `0x25`/`0x12`. *Inference*,
  confirmed on all 79 such pairs (`check_settle.py`: next state and the
  arms' writes exact).
- The board update for states `0x12` and `0x25` does not take the general
  path (WAVE_QUERY.md, call tree: "state not 0x58/0x12/0x25"); not read
  here. LIMITS.md 3.2 counts both among the states that may stay airborne.

## 4. The board update in a `0x23` frame

The general path of RIDER_STEP.md 3 (`FUN_004b2480`), as for `0x4a`, with
what the handler left:

- push `p = M+0x18` from 2.2 (`k_push` 1, or 3 when zone `0xa` / zone 9
  behind marker `0x28`);
- maneuver 1 (keel `L74` 1), lean_max 52, steer_mode 0, amount 0, `0xd1c`
  4.5: the lean target is 0, so the lean decays as `lean += (0 - lean) 4.5 h`;
- mode 5: every mode test of the general path that names mode 2 also
  names mode 5 (forward assist `+5 z` in zones 4/`0xe`, the backward crash
  test, the marker-`0x2f` crash test), so the path is the same as mode 2's.
  Measured: momentum, orientation and lean exact (section 7) with
  `limits_model.board_general`, which treats modes 2 and 5 alike.

With steer_mode 2 (entered from `0xe`) the board update is
`FUN_004b50e0` (TAKEOFF.md 5.4; takeoff.rs `jump_board`). Not recorded.

## 5. Fields read and written

| piece | reads | writes |
|---|---|---|
| driver, each pass | | `M+0x18 := 0`, `0x388..0x390 := 0` |
| prologue 2.1 | `0x1950`, `0x38`, `0xd14`, zone `0xdb4`, `0x454`, `0x474`, `0x478`, state `0x2c` | `0x1950`, `0x460`, `0x45f`, `0x461`, `0x1827`, `0x15d8` (mode entry), `0x1924`, `0x1920`, `0x38`, (`0x57`: `0x2c`, `0x34`) |
| `0x23` arm | zone, board node world matrix (`*(*(P+0xd24)+0x4c)`, row 2), `M+4`, `M+0x3c`, `M+0x40`, `0x30`, `0x2c`, J, stick_x, stick_y, `0xd14`, `0xe0c..0xe14`, `0x1930`, `0x474`, `0x478`, markers `0xd`/`0xe`, body position, mass, momentum (kick); the turn's reads | `M+0x18` (`0x384`), `0x15b0`, `0xdd4`, `0x448`, `0x44c`, `0x30`, `0x2c`, `0x34`, `0x1844`, `0x1930` (prone), body momentum (kick), `0xd14` (kick), `0x460`/`0x45f` (prone, mode 6); the turn's writes (`0xd18`, `0xd1c`, `0xd14`, `0xdd8`, `0xdc4`, `0xdc0`) |
| `0x2f` arm | stick_x, lean `0xd20`, `0x448`, `M+0x3c`, `M+0x40`, `0x190c`, `M+0xb4`, `M+0xd8`, zone | `0x30`, `0x2c`, `0xdd4`, `0x448`, `0x44c`, `0x15c8`, `0x15c4`, clip |
| `0x1d`/`0x3e`, J held | J, `0x15c8`, `0x15c4`, lean, `0x448`, classify's reads, `M+4`, stick_x | `0x30`, `0x1844`, `M+0x18`, `0x2c`, `0x34` (`0x3e`), classify's writes, `0x15c8`, `0x15cc`, the turn's writes |

Not read by `0x23` (contrast with the mode-2 prologue): the upside-down
test, the `0x1a04` test, the jump test, the wave-life test and `0x1848`.
`0x1848` does not grow in a mode-5 pass.

## 6. Reads outside the snapshot (ORACLE-FED) and play-time rules

The `0x23` arm, `0x2f` and the J-held `0x1d`/`0x3e` branch read **nothing
from record N+1** except the step's own inputs (J, stick_x, stick_y, the
buttons for classify, `h`). Everything else is record N's: zone (the
previous query's output, as RIDER_STEP.md 4 says of every handler), the
board node (node2 of record N; local = world, RIDER_STEP.md 4), the jump
axis `0xe0c` (constant per session, written by session.rs), timers, class
words, body position, markers `0xd`/`0xe` (level data; takeoff.rs
`marker_rec`). So the state adds **no ORACLE-FED read and needs no
play-time rule** of its own.

The board update that follows is the ported one (ride.rs) with its own
oracle reads and play-time behaviour (RIDER_STEP.md 4): record N+1's solved
point, normal, water velocity, zone, surface point and `s2`.

The exits into mode 6 end the frame in `0x25`/`0x12`, whose arms and board
path are not ported. Play-time rule for the port (a statement of what the
port must do, not a measurement): the step that leaves `0x23` for
`0x25`/`0x12` applies section 2.3 item 3 and the arm writes of section 3,
sets state and mode, and goes to the session's "not ported" path for the
rest of the frame; nothing in `0x23` waits on an oracle.

## 7. Verification and worked examples

### The recordings

`check_settle.py --census` over every recording: `0x23` appears only in
`coverage_sebastian_1` (420 records), `coverage_trestles_1` (567),
`coverage_wavehouse_1` (582) and the attract-mode demos `fm_demo` (2),
`fm_demo2` (109), `fm_demo3` (94). Demo records carry no inputs and are not
consecutive live pairs (`frame_ok`), so only the three coverage recordings
are scored. Run lengths of `0x23` (all files): 77 runs of 15 frames, 30 of
13, a tail from 2 to 33. **The "15-frame dwell" is the coverage driver's
key hold** (`KEY_HOLD = 15`, `tools/compare/coverage_real.py`), not a timer
in the game: the `0x23` arm has no counter (2.3). Entries (state before a
run): `0x4a` 70, `0x2f` 50, `0x32` 12, `0xe` 3, `0x14` 3, `0x11` 1; exits:
`0x25` 58, `0x4a` 32, `0x12` 31, `0x1d` 7, `0x3e` 6, `0x2f` 3, `0x32` 2.
The `0x32`, `0x14` and `0x11` entries end a frame in `0x23` through a chain
(`0x32 -> 0x2f -> 0x23` by RIDER_STEP.md's `0x32` table; *inference* for
`0x14`/`0x11`: through `0x4a`).

The coverage recordings have no `wave2` region, so the board update's
markers and grid box are borrowed from the same level's query recording
(`settle_model.borrow_wave`: `query_sebastian_1`, `query_trestles_1`,
`query_wavehouse_1`). Measured there: the grid box and the x and z of every
marker are the same in every record; only the y of markers `0x35..0x39`
moves (by < 0.11), and none of those y values enters a `0x23` frame
(`0x38`/`0x39` give x and z bounds; `0xd`/`0xe` only in the prone branch).

### What is predicted, and what is fed

Pairs N -> N+1, consecutive, both live, three groups: record N in `0x23`
(mode 5); record N in `0x2f` (mode 5); record N in `0x4a` (mode 2) with J
held in N+1 and stick_y <= 0.85 (the `0x4a` arm's `0x47` test cannot fire).

- From record N: state, mode, mode_copy, steer_mode, zone, node2 rows, the
  jump axis, `0x1930`, `0x1950`, the class words `0x15b8..0x15d4`,
  break_active/break_mode, body position, momentum, orientation, lean, the
  turn's words. From the step (record N+1's header): J and the buttons,
  stick_x, stick_y, `h`; record N's buttons as the previous poll.
- **Predictions** (nothing else from N+1): next state and mode, and the
  handler fields listed in `check_settle.FIELDS`. "Exact on all" mixes
  fields the step changes with fields it passes through; the checker prints
  both lists per group. In the `0x23` group the fields that change from N
  to N+1 on some pair are `0x30`, `0xdd4`, `0x448`, `0x44c`, `M+0x18`,
  `0x38`, `0x1960`, `0x1964` (the mode-6 exits and entries) and the lean
  `0xd20` (board update). Everything else is the same in N and N+1 on every
  `0x23` pair: steer_mode, turn rate, `0x15b0`, `0x1950` (-1 throughout),
  amount, `0xd1c`, turned, `0x15c4..0x15d4`, `0x1924`/`0x1920` (-1),
  `0x1930`. Those are checked only as "not disturbed". In the `0x2f` and
  entry groups the turn and class words do change (the checker's lists).
- **ORACLE-FED** (through the board update only): position, momentum
  (speed), orientation and lean also use record N+1's query outputs
  (solved point, normal, water velocity, zone, surface point, `s2`, break
  flags). Position in particular is the placement on record N+1's solved
  point (RIDER_STEP.md 3.3), so its error says nothing about this handler;
  speed is the figure that tests the push (ablation below).

### Results (`python tools/compare/checks/settle/check_settle.py`)

| group | pairs | next state and mode | handler fields | general-path pairs: \|dp\| p95 / max | speed error p95 / max | orientation max |
|---|---|---|---|---|---|---|
| `0x23` | 1569 | 1569 / 1569 | exact on all | 1490: 1.9e-6 / 3.8e-6 | 1.2e-7 / 2.4e-7 | 6.9e-6 |
| `0x2f` | 628 (+29 not modelled) | 628 / 628 | exact on all | 628: 2.1e-6 / 3.8e-6 | 1.2e-7 / 2.1e-7 | 7.4e-6 |
| entry (`0x4a`, J) | 17 | 17 / 17 | exact on all | 17: 9.7e-7 / 9.7e-7 | 9.5e-8 / 1.2e-7 | 1.9e-6 |

- `0x23` pairs by outcome: stay 1458, `-> 0x25` 55, `-> 0x12` 24 (all by
  the nose-up test), Up `-> 0x4a` 32. The 79 pairs into `0x12`/`0x25` are
  scored on state and fields only (section 3).
- `0x2f` outcomes: `0x1d` 284, `0x3e` 212, `0x2f` 55, `0x32` 47, `0x23` 30.
  The 29 not modelled reach `0x1d`/`0x3e` with J released (JTURN.md); they
  end in `0x25` (24), `0x12` (3) and `0x32` (2).
- Entries: `0x4a -> 0x23` 4, `0x4a -> 0x2f` 6, `0x4a -> 0x32` 7 (the last
  two through `0x23 -> 0x2f -> 0x1d`/`0x3e` in one frame).
- Branches never reached in the recordings: prone (steer_mode 1/2, the
  `0x1930` timer and the kick), the jump-axis `0x12` test (zones 0, 5,
  `0xc`), the zone-`0xa` push, the `0x57` gate, `0x23 -> 0x2f` from a
  record that starts in `0x23` (reached only from entries). `0x23` records
  occur in zones 3, 4, 6, 9, `0xb`, `0xe`.

### Ablations (`--ablate NAME`): the recordings tell the alternatives apart

| ablation | what changes | result |
|---|---|---|
| `push0` | `0x23` stays with `M+0x18 = 0` | `M+0x18` wrong on 1458 pairs; speed error p95 1.4e-2, max 2.9e-2 |
| `push_const` | `M+0x18 = 0.55 M+4`, no `row2.z` term | `M+0x18` wrong on 1458; speed p95 3.1e-2, max 6.8e-2 |
| `no_up` | no stick_y test | `0x23` 1537/1569 (the 32 Up exits) |
| `no_nose` | no nose-up test | `0x23` 1545/1569 (the 24 `0x12` exits) |
| `sym1d` | `0x1d` like `0x3e` on a class change | `0x2f` 573/628, entries 11/17 |

### Worked examples

From the detail file (`example` lines; coverage_sebastian_1, Sebastian,
`h` = 1/60):

1. **Entry and stay**, frame 129021 -> 129022: record N `0x4a`, zone 6,
   steer_mode 0, board node row 2 = (0, -0.0266754, -0.9996442); J held,
   stick centred. `0x4a` -> `0x23` (mode 5, prologue with mode_copy 2:
   `0x1950 := -1`) -> push `f = 0.5 (-0.9996442) + 0.05 = -0.4498221`,
   `M+0x18 = 17 f = -7.646976` (f32: -7.6469750; recorded -7.6469750) ->
   J held, stick 0 -> turn(5, 0) ->
   stays `0x23`.
2. **Release**, frame 129027 -> 129028: record N `0x23`, zone 6 (not in the
   nose-up zones), no J, stick_y 0 -> target `0x25`, `M+0x18 := 0` ->
   mode 6, `0x25`: `0x1964 := 0.5`, maneuver `0x12`, lean_max 16.5,
   turn_scale 15. Recorded `0x25`, mode 6.
3. **Release with Up**, frame 129492 -> 129493: zone 6, no J, stick_y -1 ->
   `0x4a`, mode 2, done; `M+0x18` keeps -7.6450343 (row2.z -0.9994158;
   recorded -7.6450343).
4. **Nose up**, frame 135320 -> 135321: zone `0xb`, row 2 = (-0.7800929,
   0.4887122, 0.3906602); `a = normalise(-0.7800929, 0.4887122, 0)`,
   `a.y = 0.4887122 / 0.920543 = 0.5309 > 0.174` -> `0x12`, mode 6
   (recorded).

## 8. For the port

Ruling (controller, plan 5): the port of `0x23` goes with the jturn
family (lane B), since it is an arm of the same handler.

- **The push must be checked exactly; the finish line cannot see it.**
  Position is placed on record N+1's solved point, so `|dp|` is the same
  with no push at all (`--ablate push0`: p95 1.9e-6, as with it); the speed
  error without the push is p95 1.4e-2, under the 2 % line. A port that
  drops or mis-scales the push passes the scoreboard row. The port's gate
  for `0x23` must require `M+0x18` (`P+0x384`) exact on every pair
  (`check_settle.py` prints it on its own line, 1569/1569), or must show
  that the `push0` ablation fails it.

- One mode-5 prologue for `0x23`, `0x2f`, `0x1d`, `0x3e`, run on every
  pass; the mode-entry resets only when `mode_copy != 5`.
- The exit to `0x4a` sets done (the `0x4a` arm does not run that frame);
  the exits to `0x25`/`0x12` do not: the mode-6 arm runs in the same frame
  and its writes (section 3) are in record N+1. Those states and their
  board path are out of plan 5.
- `M+0x18` is not cleared on the `0x4a` exit (2.3 item 2) nor on the kick
  to `0xf` (2.3, prone), so the 2.2 push reaches the mode-2 board update in
  both; it is cleared on the mode-6 exits.
- The push reads the board node's row 2 as it is before the step (node2 of
  record N); read it before the board update rewrites it.
- The prone branch (steer_mode 1/2; *inference*: entered from `0xe`) is
  read but has no recording; with steer_mode 2 its board update is the
  jump's (`FUN_004b50e0`, takeoff.rs `jump_board`).

## 9. Not settled

- The prone branch (*inference*: entered from `0xe` with J; the three
  recorded `0xe` entries had steer_mode 0): read, not recorded. Its
  timer differs from `0xe`'s end test (TAKEOFF.md 5.4): no window, no
  marker-`0x15` test, `0x1930 < -0.5` as the floor, and the decrement is
  skipped while break_active with break_mode 4/5.
- The jump-axis `0x12` test and the zone-`0xa` push: read, not recorded.
- What `0x25` and `0x12` do after the first frame, and their board path.
- Steer_mode 1 is accepted by the prone tests, but no path into `0x23` with
  steer_mode 1 was found (the three writers give 0 or 2): *inference*.
