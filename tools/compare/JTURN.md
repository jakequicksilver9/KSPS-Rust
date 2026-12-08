# The J-turn: states `0x1d`, `0x3e` and their re-pick `0x2f`

Plan 5, task B1 (lane B, family `jturn`). Read from `kspsOLD.exe` (the Ghidra
export in `captures/re/`, function `FUN_004ce8a0`, and its disassembly) and
checked on the frame-oracle recordings by
`tools/compare/checks/jturn/check_jturn.py`. Frame order, the helpers
(bucket, lean step, steer cache, classify, turn) and the board update are
RIDER_STEP.md's; this account only says where the J-turn differs.

Ids: `0xcb` stick_x, `0xcc` stick_y (Up = -1), `0xcd` J (RIDER_STEP.md,
"Ids"). `M` = `P+0x36c`; `M+4` = `P+0x370` (17), `M+0x18` = `P+0x384`
(thrust), `M+0x34/0x38/0x3c/0x40` = `P+0x3a0/0x3a4/0x3a8/0x3ac` (45, 4, 52,
6).

**Headline** (all 20 scored recordings; every J-turn pair is in
`coverage_sebastian_1`, `coverage_trestles_1`, `coverage_wavehouse_1`):

| state | pairs | identity % (today) | next-state % | handler words exact | pos / speed / vel / rows p95 (ORACLE-FED) |
|---|---|---|---|---|---|
| `0x1d` | 656 | 45.0 | **100.0** | 100 % (607 pairs) | 0 / 0 / 0 / 0 (max 4e-6) |
| `0x3e` | 657 | 46.1 | **100.0** | 100 % (603 pairs) | 0 / 0 / 0 / 0 (max 4e-6) |
| `0x2f` | 657 | 8.4 | **100.0** | 100 % (600 pairs) | 0 / 0 / 0 / 0 (max 4e-6) |

Next state and the handler's words are predictions from record N plus the
step's own inputs. Position, speed, velocity and orientation after the board
update are ORACLE-FED (section 9).

## 1. Where the code is; the handler split

- The state-machine driver `FUN_004d6f30` dispatches **mode 5** (`P+0x34`) to
  `FUN_004ce8a0` (`call` at `0x4d7396`, jump table `0x4d740c`).
- `FUN_004ce8a0` (`0x4ce8a0..0x4cf402`) is one prologue (section 2) and a
  switch on `state - 0x1d` (`0x4ce94c`; byte table `0x4cf418`, dword table
  `0x4cf404`, range `0x1d..0x3e`) with four arms:

  | state | arm | owner (plan 5) |
  |---|---|---|
  | `0x1d` | `0x4ceee2` | jturn (this account) |
  | `0x3e` | `0x4cf148` | jturn |
  | `0x2f` | `0x4ced9e` | **jturn** (the J re-pick; the plan calls it a trick, it is not; section 4) |
  | `0x23` | `0x4ce96a` | settle (lane C) |

  Any other state in mode 5 returns without setting done (`0x4cf3fa`); not
  seen.
- **Handler split for the scout:** `0x1d`, `0x3e`, `0x2f` and `0x23` share
  `FUN_004ce8a0` and its prologue. `0x25` and `0x12` are mode 6
  (`FUN_004d48d0`), not this handler. `0x1d` and `0x3e` are one arm each but
  the same code up to the side (section 6).

## 2. The mode-5 prologue (every pass, `0x4ce8a0..0x4ce946`)

Mode 5 does **not** run `FUN_004cf580`'s prologue (RIDER_STEP.md 2). Its own,
in order:

1. `0x1950` (`jturn_clock`): if `>= 0`, `+= h` (`0x4ce8a8`; `0x62e2b0` = 0).
2. If `mode_copy 0x38 != 5` (entering mode 5, `0x4ce8cd`): `0x1950 := 0` when
   steer_mode `0xd14` is 1 or 2, else `-1`; bytes `0x460`, `0x45f`, `0x461`,
   `0x1827`, `0x15d8 := 0`.
3. `0x1924 := -1`, `0x1920 := -1`.
4. `FUN_004d9790`: outside zone 9, or when `FUN_004da5c0` is false (marker
   `0x28`'s z above the board node's z), clears `0x19a2`, `0x19a3`. In zone
   9, with `f` the position node's offset from marker `0x35` along the unit
   `0x35 -> 0x36` line of length `L`: `0x19a3 := 1` when `f > 0.35 L`
   (`0x66a01c`) and `0x19a2` is set and `0x19a3` clear; then `0x19a2 := 1`
   when `f > 0.15 L` (`0x66a018`) and it is clear (score `FUN_004f4300`,
   sounds `0x21` / `0x20`). No motion.
5. `mode_copy 0x38 := mode`.
6. `FUN_004cdc80`: grounded (`0x454 == 0`) in zone 7, `0x10`, 8, 2 or `0xf`,
   unless break flags (`0x474` set, `0x478` 4 or 5) and state `0xe`: state
   `0x57`, `0x15d8 := 0`, `0x1827 := 0`, `FUN_004c8f00`, mode 2, return
   (chains into mode 2).

Not in this prologue: the upside-down test, the `0x1a04` zone-exit test,
the wave-end crash, the jump test, the trick requests, `0x15b0 := 1` (the
`0x23` arm sets `0x15b0 := 1` itself, `0x4ce9d0`; the `0x1d`/`0x3e`/`0x2f`
arms do not), and the pass timer `0x1848` (measured: `sm_pass_timer` unchanged across every
mode-5 frame, 1810 pairs). The driver still zeroes thrust `P+0x384` and
`P+0x388..0x390` before each pass and `+= h` to `sm_clock` once per frame.

## 3. Entry: who sets `0x1d`, `0x3e`, `0x2f`

| from | condition | sets | address | the frame |
|---|---|---|---|---|
| `0x1c` / `0x3d` (ride) | J held (first test) | `0x1d` / `0x3e`, mode 5 | `0x4d3cb0` / `0x4d3bae` | ends there: jumps to the turning tail (steer cache, turn, done; `0x4d405d`, `0x4d3c64`) |
| `0x29` / `0x2b` (F-turn) | J held | `0x1d`, mode 5 | `0x4d1489` / `0x4d170e` | lane A's tail |
| `0x2a` / `0x2c` (F-turn) | J held | `0x3e`, mode 5 | `0x4d1304` / `0x4d15f3` | lane A's tail |
| `0x2f` (this family) | stick_x != 0 | `0x1d` / `0x3e` | `0x4ceed2` / `0x4cee9d` | chains |
| `0x32` (ride, re-pick) | class `0xe` | `0x2f`, mode 5 | `0x4d0fd6` | chains |
| `0x23` (settle) | J held, steer_mode not 1/2, stick_x != 0 | `0x2f` | `0x4cebf7` | chains |
| `0x1d` / `0x3e` | J held and a re-pick reason (section 5) | `0x2f` | `0x4cf112` / `0x4cf3cd` | ends there |

Measured entries (check_jturn.py "entered from", scored pairs): `0x1d` from
`0x2f` 284; `0x3e` from `0x2f` 212 and `0x32` 69; `0x2f` from `0x1d` 308,
`0x3e` 285, `0x4a` 6 (`0x4a` J -> `0x23` -> `0x2f` -> `0x1d` -> `0x2f`, one
frame). The `0x1c`/`0x3d` -> J entry is in the recordings only as the first
pair of a coverage trial, whose record N is the WRITTEN placement (73 `0x1c`
-> `0x1d`, 69 `0x3d` -> `0x3e`, all J held; not scored, not checked). The
F-turn entries have no recording.

## 4. State `0x2f`: the J re-pick (`0x4ced9e`)

`base_state 0x30 := 0x2f`. Then:

- stick_x (`FUN_004c8c80(0xcb)`, unclamped) `== 0`: state `0x23`, return
  (chains into lane C's arm).
- Otherwise maneuver `0xdd4 := 1`, lean_max `0x448 := M+0x3c`, turn_scale
  `0x44c := M+0x40`, `0x15c8 := clamp(stick_x)`, lean step
  `0x15c4 := FUN_004cd220()` (with the new lean_max), a clip choice
  (`FUN_004ccc70`, `FUN_004ccdf0`; index from `0x190c`, `P+0xb4`/`P+0xd8`,
  zone `0xe`; animation only) and **`0x1d` if bucket(`0x15c8`) is -1..-3,
  else `0x3e`**. Return without done: the chosen state runs in the same frame.

`0x2f` never ends a frame by itself; a record shows `0x2f` only when
`0x1d`/`0x3e` set it after their done (section 5). It is the mode-5 twin of
`0x32` -> `0x2d`: J ignored, no class read.

## 5. States `0x1d` (side 5, stick left) and `0x3e` (side 4, stick right)

Per pass, in order:

1. `base_state 0x30 := state`; done `0x1844 := 1`; thrust
   `M+0x18 := 0.5 * M+4` (`0x669f34` = 0.5; 8.5).
2. Read J (`0xcd`) and stick_y (`0xcc`).
3. **J not held** (the release):
   - Zone in {5, `0xc`, `0xb`, 3, 0}: `r = (0,0,1)` through the board node's
     world matrix (`*(*(P+0xd24)+0x4c)`, `FUN_0059a1c0`): its row 2, the
     board's forward axis.
     - **A**: `(r.x, r.y, 0)` normalised (if its length squared exceeds
       `1e-5^2`, `0x6330e0`), dotted with `(0,1,0)`: `> 0.174` (`0x633634`, a 32-bit float,
       0.17399999; compare as `0.174f32`)
       -> **`0x12`**.
     - **B**, zones 0, 5, `0xc` only: `(r.x, 0, r.z)` normalised, dotted
       with `jump_axis` (`P+0xe0c..0xe14`): `> 0.174` (the same f32) ->
       **`0x12`**.
   - Otherwise stick_y `<= -0.95` (`0x6338e0`, double): **`0x32`, mode 2**;
     the frame ends there (done stays 1).
   - Otherwise **`0x25`**.
   - For `0x12` / `0x25`: mode 6, `FUN_004cd020()` (a clip ratio; result
     discarded), thrust `:= M+4 * 0`, done `:= 0`. The turn below still runs,
     then **mode 6 runs in the same frame** (lane C's `FUN_004d48d0`).
4. **J held**:
   - `b = bucket(0x15c8)`, the field as it stands when the arm starts
     (this arm's own refresh comes after). On a frame's first pass that is
     the stick cached the frame before; on a pass chained from `0x2f` it is
     this frame's stick, which `0x2f` has just written (with `0x15c4`), so
     only classify can exit there (measured: every `0x2f` record's exit is
     a class change, a release or a stay). The port reads the field; it
     keeps no separate previous-frame copy. `0x1d` with `b >= 0`, or `0x3e`
     with `b <= 0`: **`0x2f`**.
   - Else `FUN_004cd220() != 0x15c4` (the lean step moved): **`0x2f`**.
   - Else classify (`FUN_004cd8c0`). If class_changed `0x15c0`: `0x1d` ->
     **`0x2f`** (`0x4cf112`); `0x3e` -> **`0x32`, mode 2** (`0x4cf3ab`,
     `0x4cf3b7`). Otherwise the state stays.
   - Every re-pick exit also calls `FUN_004ccdf0(0, 0.2, 0, 0)` (clip
     blend). Done stays 1: the frame ends in `0x2f` / `0x32`.
5. **Always**: steer cache `FUN_004cd8a0` (`0x15c8 := clamp(stick_x)`,
   `0x15cc := |0x15c8|`), then `turn(side, 0x15cc, h, 4.5)` (`FUN_004aefb0`,
   side 5 for `0x1d`, 4 for `0x3e`; mode 5 takes the same branches as mode
   2, measured).

So a held J-turn alternates `0x1d` <-> `0x2f` exactly as a turn alternates
`0x1c` <-> `0x32`: each crossing of a lean step ends the frame in `0x2f`,
whose next frame re-picks and stores the new step. Measured run lengths
(check_jturn.py): `0x1d` 1:234, 2:71, 3:22, 4:12, 5:5, 7:13, 8+:4; `0x3e`
1:221, 2:84, 3:19, 4:16, 5:4, 8+:10. The "1-frame dwell" is the mode, not a
rule.

After the board update the motion is the riding one: the board update has no
J-turn branch beyond the `mode in (2, 5)` tests ride.rs already has (crash
test backwards timer, zone 4/`0xe` assist, the `FUN_004b5d40` gate); the
Python board model with the handler's thrust and turn reproduces every
in-family pair (section 11).

## 6. The mirror pair

`0x1d` and `0x3e` are one handler with a side `d` (5 or 4) and **two**
differences besides the side:

| | `0x1d` (d = 5) | `0x3e` (d = 4) |
|---|---|---|
| wrong-side test | bucket(`0x15c8`) `>= 0` | bucket(`0x15c8`) `<= 0` |
| class changed (J held) | `0x2f`, mode 5 | **`0x32`, mode 2** |
| turn | `turn(5, ...)` | `turn(4, ...)` |
| `0x2f` picks it when | bucket(clamp(stick_x)) < 0 | otherwise |

The class-change asymmetry is real code (`0x4cf112` vs `0x4cf3ab`/`0x4cf3b7`)
and measured: with `0x3e` sent to `0x2f` instead, 58 of 1970 next states
miss (11 `0x3e`, 47 `0x2f`). The J-release branch (section 5.3) means the
same in both arms but is not the same code: `0x1d` normalises through
`FUN_004025b0`/`FUN_004025e0`/`FUN_004026c0` and stores f32 components,
`0x3e` computes the same values inline on the x87; equal up to rounding.

## 7. Exits, and why next-state agreement is ~45 % today

Today the engine leaves `0x1d`/`0x3e` unported, and an unported step is the
identity, so next-state agreement is the share of pairs that stay: 45.0 %
and 46.1 %. What decides the exit (check_jturn.py, the handler's last
reason, scored pairs):

| exit | rule | `0x1d` | `0x3e` |
|---|---|---|---|
| stays | J held, no re-pick reason | 295 | 303 |
| `0x2f` | lean step moved | 264 | 258 |
| `0x2f` | cached stick on the wrong side | 31 | 27 |
| `0x2f` (`0x1d`) / `0x32` (`0x3e`) | class changed (`0x1 -> 0xe` on the first frame from a turn; `0xe -> 0xe` leaving zone `0xe`) | 13 | 11 |
| `0x25` | J released | 43 | 49 |
| `0x12` | J released, board forward axis up (test A) | 6 | 5 |
| `0x32` | J released, stick_y `<= -0.95` | 4 | 4 |

So more than half the exits are the lean step: the same integer-step
crossing that drives `0x1c`/`0x32`. Ablations (check_jturn.py `--ablate`):
no lean-step test 488 misses; no `0x12` test 14; symmetric class change 58.
Reading this frame's stick instead of the cached one gives 0 misses: the
recordings do not tell the two apart (the binary reads `0x15c8` before
`FUN_004cd8a0` refreshes it, `0x4cf0d5` / `0x4cf36e`).

From `0x2f` (657 pairs): -> `0x1d` 284, `0x3e` 212, `0x2f` 55 (picked, then
re-picked again), `0x32` 49 (picked `0x3e`, class changed), `0x23` 30
(stick 0), `0x25` 24, `0x12` 3.

## 8. Fields read and written

| | reads | writes |
|---|---|---|
| prologue | `0x1950`, `0x38`, `0x34`, `0xd14`, zone `0xdb4`, `0x454`, `0x474`, `0x478`, `0x2c`; zone 9: markers `0x35`/`0x36`, the position node | `0x1950`, `0x45f`, `0x460`, `0x461`, `0x1827`, `0x15d8`, `0x1920`, `0x1924`, `0x19a2`, `0x19a3`, `0x38`; `0x57` exit: `0x2c`, `0x34` |
| `0x2f` | stick_x, `0xd20`, `0x448` (after its write), `M+0x3c`, `M+0x40`, zone, `0x190c`, `P+0xb4`, `P+0xd8` | `0x30`, `0x2c`, `0xdd4`, `0x448`, `0x44c`, `0x15c8`, `0x15c4`, clip (`0x210` via `FUN_004ccc70`) |
| `0x1d`/`0x3e` | J, stick_x, stick_y, `M+4`, zone, board node matrix (row 2), `jump_axis` `0xe0c..0xe14`, `0x15c8` (old), `0x15c4`, `0xd20`, `0x448`, classify's reads, then turn's reads (`0xd14`, `0xdd8`, `0xdc4`, `0x44c`, `0xdd4`, zone, body momentum and mass) | `0x30`, `0x1844`, `M+0x18`, `0x2c`, `0x34` (exits), classify's writes (`0x15b8`, `0x15bc`, `0x15c0`, `0x15d0`, `0x15d4`, on change `0xdd4`/`0x448`/`0x44c`), `0x15c8`, `0x15cc`, turn's writes (`0xd14`, `0xd18`, `0xd1c`, `0xdd8`, `0xdc4`, `0xdc0`, body orientation) |

New field-map entries: `field_map.d/jturn.json` (`jturn_clock` `0x1950`;
`unk_` entries for `0x1920`, `0x1924`, `0x45f`, `0x461`, `0x1827`, `0x15d8`,
`0x19a2`, `0x19a3`; `unk_player_0460` retyped `u8`, it has only byte
stores).

## 9. Reads outside record N (ORACLE-FED) and play-time rules

- **The handler has none.** Every read is record N's player words, record
  N's board node (`node2`), the step's inputs (record N+1's stick, buttons,
  h) and record N's buttons as the previous poll (classify's edges). Play
  needs no rule for it; a session's previous buttons are its last tick's.
- The board update after the handler reads the query outputs; with no
  `wave2` region (all three J-turn recordings) the engine takes them from
  record N+1 (`query_point`, `surface_normal`, `water_velocity`, `zone`,
  `surface_point`, `query2_point`, `query_ok_flags`; RIDER_STEP.md 4). Their
  play-time rule is the ported query, unchanged by this family.
- check_jturn.py's position / speed / velocity / rows figures are ORACLE-FED
  that way, and also borrow the markers and grid box (not recorded in the
  coverage files) from the first live `wave2` record of a `query_*`
  recording of the same beach. Inputs from N: the body, node2, every player
  word, the handler's result. Inputs from N+1: the step's inputs, solved
  point `0xcfc`, normal `0xd60`, water velocity `0xd54`, zone `0xdb4`,
  surface point `0xdf4`, s2 `0xd08`, break flags. The same board model on
  9925 ported `0x1c`/`0x3d` stay pairs of the same sessions is exact
  (control row), so the J-turn rows say the handler's thrust and turn are
  right, not that position is predicted.
- A chain the family hands over: `0x25`/`0x12` (mode 6), `0x23`, `0x57`.
  Until their lane ports them the chain ends there as unported; recorded
  N+1 equals the handed-over state in all 130 `0x25`/`0x12` hand-overs
  (from `0x1d` 49, `0x3e` 54, `0x2f` 27) and all 30 `0x23`; `0x57` unseen.

## 10. What the port must do

1. **Mode 5 needs its own pass in the state-machine loop.** Today
   `ride.rs::state_machine` runs `FUN_004cf580`'s prologue for every mode
   other than 3 and 4. A mode-5 pass must instead run section 2 and then the
   family's arm; running mode 2's prologue would advance `sm_pass_timer`,
   apply the jump test and the upside-down / zone-exit / wave-end tests that
   mode 5 does not have. This touches `ride.rs` (one dispatch line, as for
   modes 3 and 4) or a family hook; the plan gives the port only
   `jturn.rs`.
2. **Port `0x2f` with `0x1d`/`0x3e`.** It is the J re-pick, 657 recorded
   steps, and a `0x1d`/`0x3e` exit leads there more than half the time.
   Left unported, a session in a held J-turn freezes in `0x2f` at the first
   lean-step crossing (unported = identity), which breaks
   `jturn_runs_without_oracle`. `0x32` -> `0x2f` (class `0xe`, mode 5)
   already chains to "unported:chain to 0x2f" in ride.rs.
3. `0x23` is in the same function but lane C's; the mode-5 prologue is
   shared: one implementation, called for every mode-5 pass, whichever
   family owns the arm.
4. The turn after a J release runs **before** mode 6's handler in the same
   frame; the thrust is 0 on that path, 8.5 on all others.
5. The board node's row 2 for test A/B is the node as record N holds it
   (`node_rows[2]`, which ride.rs builds from the body: `r[2]`).

## 11. Verification

`python tools/compare/checks/jturn/check_jturn.py` (about a minute; the
first run streams the 20 scored `.snap` files into
`.superpowers/lane/jturn_cache2/`), detail in
`.superpowers/lane/check_jturn.md`; `--ablate` for section 7's ablations.
`jturn_model.py` is the account as code (sections 2, 4, 5, 6).

Per headline figure:

- next-state 100.0 % (`0x1d` 656, `0x3e` 657, `0x2f` 657): inputs from N:
  the player words of section 8 and node2; from N+1: stick_x, stick_y,
  buttons, h (the step's own inputs; not oracle); N's buttons as the
  previous poll. check_jturn.py.
- handler words 100 % (33 words incl. turn words and the zone-9 flags,
  1810 pairs): same inputs, plus record N's position node (snapshot region
  `node`) for the zone-9 flags; compared with record N+1. check_jturn.py.
- pos / speed / vel / rows p95 0 (max 4e-6): ORACLE-FED (section 9);
  inputs from N as above, from N+1 the query outputs; markers and box
  borrowed. check_jturn.py.
- identity 45.0 / 46.1 / 8.4 %: recorded N+1 state equals N's.
  check_jturn.py (and `captures/compare/scoreboard.md`).
- run lengths, exit causes, ablations: check_jturn.py (detail, `--ablate`).
- the borrowed markers and box: `check_jturn.py --wave2-report` (box and
  marker x/z spread 0 over every extracted live record of each `query_*`
  file; marker y spread up to 0.24).

Not covered by any recording (zones and conditions seen: zones 6, `0xe`, 3,
`0xb`, 9; never airborne; h = 1/60 throughout): test B and zones 0, 5,
`0xc`; the `FUN_004cdc80` -> `0x57` exit; entries from the F-turn states;
the scored `0x1c`/`0x3d` -> J entry (only as WRITTEN first pairs); a J-turn
with a variable h; **`jturn_clock` `0x1950`**: in all 1970 pairs it is -1
after the step and steer_mode at N is never 1 or 2, so its `+= h` (once per
pass, twice in a `0x2f` -> `0x1d` frame) and its `0` on entry with
steer_mode 1 or 2 never run (the word check only sees -1 stay -1). Read
from the binary only.
