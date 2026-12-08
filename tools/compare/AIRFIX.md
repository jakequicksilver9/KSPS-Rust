# Plan 6's carried air items: what each is, the rule, the smallest fix

Plan 7, Task 4 (lane C, C1). One section per carried item, (a) to (g), plus
the slide-launch free run the live lane asked for. Each section gives the
binary's rule with addresses, the engine's current file and line (at
`e151a1a`), whether it is a defect, and the smallest fix.

Checker: `python tools/compare/checks/airfix/check_airfix.py` (about ten
minutes: it builds `examples/airfix.rs` twice against the committed crate,
once as committed and once with fix (a) applied to the copy; `build.sh`
changes nothing under `crates/`). Its 30 summary lines are the headlines
below; detail goes to `.superpowers/lane/airfix_*.txt`. Static helpers:
`pe.py` (bytes at a VA in `kspsOLD.exe`) and `disasm.py` (capstone).

| item | defect? | fix size, file |
|---|---|---|
| (a) spin-key starts | yes: play starts no spin in `0xb`/`0xc` | remove the gate: `air.rs:41-63`, `session.rs:610-613`, `flip.rs:339-347`; invert one test |
| (b) `FUN_004c8070` with `a == 0` | the premise is wrong; one real gap: the axis is zeroed on every call | one line at `flight.rs:715` (and `:748`) |
| (c) `FUN_004ab790` | no: closed by the live read (nothing in Sebastian's list can be hit), and no recording has code `0xc` | none: return no hit |
| (d) Trestles `0x59` rider node | no: a recording artefact (state written onto a wipe-out) | none in the engine |
| (e) `plan6_land_seb_steer` 18484 | no: the recording's wave-row word is wrong | the test loads the row whose tables the recording used |
| (f) `launch58` with `0x461` | not ported; no recording reaches it | move `flight.rs:658-692` into a helper and call it from `flip.rs:161` |
| (g) `FUN_005aeae0` | no: it writes effects only | none |

## (a) Spin keys: the start rule, and the gate that replaces it

**The binary.** The flip arms start spins in two functions only:
`FUN_004d6380` (`0xb` and `0xc`, FLIP.md 3.3) at `0x4d64e6` and `0x4d6539`,
and `FUN_004d6620` (state 1, FLIP.md 3.4) at `0x4d6824..0x4d68c7`. Both run
the start code only while airborne (`P+0x454`; `0x4d64aa..0x4d64b2` jumps to
the landing exit when it is clear). `FUN_004d48d0`'s `0x25` and `0x12` arms
never read controls `0xbf`/`0xbc` (no `PUSH 0xbf`/`PUSH 0xbc` before a call
of `FUN_004c8c80` or `FUN_004c8ca0` in `FUN_004d48d0`), so those states
never start a spin.

A spin starts with control `0xbf` (Spin Right, M) when both reads are
non-zero (`0x4d64e6..0x4d650d`):

1. the value read `FUN_004c8c80(0xbf)` -> `FUN_00597340`;
2. the edge read `FUN_004c8ca0(0xbf)` -> `FUN_005974f0`.

Then `FUN_004c8070(o, 0, -1)` runs (`0x4d6534`). Control `0xbc` (Spin
Left, N) is the same with `+1` (`0x4d6539..0x4d6587`), and that start skips
the steering for the pass (`0x4d658c`). The start code reads neither
`0x1878` nor the type, so a fresh press replaces a running type-4 auto-yaw
(type := 0, count += 1). The stick cancel `0x4d64b8..0x4d64e0` runs first.

Both reads go through the input manager `*(0x8cc84c)`, with device key
`P+0x19f0` (1 live). `FUN_005974f0` is `FUN_00597340` with a different
per-binding reader:

- Both look the action up in the map at `M+0x18` (`FUN_005a7860`, a plain
  find). They return 0 when the action has no bindings (`node+0x20`). Then
  they sum one reader over the bindings at `node+0x1c`.
- The device is `*(M+0x2c+4*key)` for keys 1..8, 10 and 11. Key `0xc`
  means devices 1 and 2. Other keys go through `FUN_00596dd0(key)`.
- The value read is `FUN_00597490`: the device's `vtbl+0x14` (the current
  state, `+0x134`). It is clamped to -1/0/1 unless the action's analogue
  flag `node+0x14` is set.
- The edge read is `FUN_00597640`. With the analogue flag clear (as for
  `0xbf`/`0xbc`, whose bindings `FUN_00513730` makes on device 1, controls
  `0x10`/`0x11`), it reads `prev = vtbl+0x18` and `cur = vtbl+0x14`. Each
  is quantised at ±0.75 to -1/0/1 (constants `0x63cc04` = 0.75,
  `0x63cc00` = -1, `0x63cbf8` = 1, `0x63cbfc` = 0). The result is
  `sign(q(cur) - q(prev))`. With the flag set it returns `vtbl+0x1c`, a
  delta that is 0 for every control but `0x16`.
- The device vtable is at `0x632f88` (stored by the constructor
  `FUN_004a0bf0`). `+0x14` is `0x4a13e0`, which calls
  `FUN_004a1530(control, dev+0x134)`; `+0x18` is `0x4a1370`, which calls
  `FUN_004a1530(control, dev+0x344)`.
- The previous state `+0x344` is written in one place, the device poll
  `0x4a1f70` (`vtbl+0x24`) at `0x4a1fed..0x4a2003`. It copies `+0x134`
  into `+0x344`, clears `+0x134`, then fills it from `GetDeviceState`.
  In play the poll runs once per frame: `FUN_00574810` calls
  `FUN_005972e0` before the update calls that follow it. Taking
  `FUN_005f80d0` to be the world update is *inference*. The only other
  caller, `FUN_00514d80`, is a menu handler, also *inference*. So the
  edge is 1 on the first frame a key is down and 0 after.

`FUN_004c8ca0` returns `edge != 0` (`0x4c8cb9..0x4c8ccd`), so a release
edge (-1) also passes it. The value read is then 0, so a release starts
nothing.

**The rule in the engine's terms.** In `0xb`, `0xc` and state 1, while
airborne: a spin starts on a frame where the bit (`BTN_SPIN_RIGHT` or
`BTN_SPIN_LEFT`) is set in this frame's `buttons` and clear in the
previous frame's. Nothing else gates it: not a controller, not the
auto-yaw, not the session. `0x25` and `0x12` never start one. A key that
goes down in `0x25` or `0x12` and is held into `0xb`/`0xc` starts nothing.
This is the rule `flip.rs:341-347` already codes (`held && pressed`).

**What made the live N/M test start nothing.** The binary gives one
explanation that fits LIVE_NOTES.md's plan-6 line. The keys went down in
`0x25` or `0x12`, where no start code exists. In `0xb`/`0xc` they were
held, which gives no edge. *Inference*: that log does not record which
frame the key went down on. Plan 7's live lane re-measured it with
fresh presses (the coordinator's summary of the L1 report):

- `0xc`: a spin starts 12/12;
- `0xb` after the auto-yaw is cleared: it starts 12/12;
- `0xb` with the auto-yaw still running (`0x1878` = 1, type 4): it starts
  4/4 (`plan7_spinkeys_seb_bany`, LIVE_NOTES.md on `tricks` `c0ed706`);
- `0x25`: nothing starts, 12/12;
- a key held over from `0x25` starts nothing, 6/6.

These are the rule's predictions.

**The defect.** `Session::step` closes the starts on every tick
(`session.rs:610-613` -> `air::hold_spin_starts(false)`, `air.rs:41-63`),
so play never starts a spin. Measured (`check_airfix.py`, free runs from
each trial's S with recorded inputs only, nothing from N+1):

| recording | presses | game starts | engine at `e151a1a` | engine, gate removed |
|---|---|---|---|---|
| `plan7_spinkeys_seb_c` (`0xc`) | 12 | 12 | 0 | 12 |
| `plan7_spinkeys_seb_b3` (`0xb`) | 12 | 12 | 0 | 12 |
| `plan7_spinkeys_seb_25` (`0x25`) | 12 | 0 | 0 | 0 |

In every free run the engine is in the recorded state on each press frame
(0 of 36 differ). `plan7_spinkeys_seb_bj3` and `_bl3` cannot be free-run:
their S, `plan7_land_seb_12b` frame 47911, does not seed a session
(`Timeline::from_wave`: "no keyframe gives the recorded starts 0, 65").
One step from record N gives the start on all 8 of their presses (4 + 4,
all in `0xb`); on those, record N's `0x1878` is 0 with type 4 left over.
`plan7_spinkeys_seb_bany` (same S, so one step only) has every press made
with the auto-yaw running (`0x1878` = 1, type 4 at record N): the game
starts a spin 4/4 (type 4 -> 0, count 0 -> 1) and so does the one-step
engine, 4/4. That is the binary's "a fresh press replaces the auto-yaw",
recorded.

**The smallest fix** (port lane, about 30 lines removed):

1. Delete `SPIN_STARTS`, `hold_spin_starts` and `spin_starts_open`
   (`air.rs:41-63`) and the three lines at `session.rs:610-613`. In
   `flip.rs:339-347` drop `starts &&`. That also closes the carried item
   "`hold_spin_starts` is not panic-safe".
2. The state-1 arm (lane A, `FUN_004d6620` `0x4d6824..0x4d68c7`) uses the
   same edge rule.
3. Tests:
   - `spin_keys_start_no_spin_in_0xb_under_auto_yaw` (`air/tests.rs:444`)
     asserts the opposite of the binary. It becomes "a fresh press in
     `0xb` starts a spin": count 1, type 0, active.
   - Parts 1 to 3 of `spin_keys_start_no_spin_under_auto_yaw`
     (`air/tests.rs:363`: `0x12` and `0x25`) stay true.
   - `spin_starts_match_recordings` (`:605`) is unchanged.
   - Add `spin_keys_follow_the_action_read` (Review Focus 4): free runs of
     the three recordings above, asserting the 36 outcomes.

## (b) `FUN_004c8070` with `a == 0`: the premise, and the axis

The carried note says `a == 0` "runs the `0x4c8148` tail". It does not.

- **Prologue, every call** (`0x4c8073..0x4c8097`): `o+0x34..0x3c` (the
  axis, `P+0x1880..0x1888`) := `*0x6e9768..0x6e9770`. That global is the
  zero vector: `.bss`, written only by the static initialiser
  `0x4a9ea0..0x4a9eb4` with 0. Found by a capstone scan of every
  instruction that names the address: one store per word.
- **Types 0..3** (`t < 4`, `0x4c809a`): `a == 0` takes `0x4c80b1`. It
  copies the axis to the return slot and returns (`RET 0x1c`): nothing but
  the zeroed axis changes. `a != 0` runs the set-up and then the tail
  `0x4c8148`. The count was just incremented, so the `count == 0` branch
  `0x4c814d` is skipped, and the tail only zeroes `o[2]` (`0x4c8162`).
- **Type 4**: `v.z < 0` returns at `0x4c81cf` (axis zero, nothing else).
  Otherwise the set-up runs, then `0x4c83cf` (count := 0, rate := 0 when
  `T == 0`), then `0x4c814d`: `o[1] := 0`, active := 1,
  `FUN_004af740(0)`, `o[2] := 0`.
- **Type 5** (the `0x57` arm's level-out): reaches `0x4c814d` through
  `0x4c86a4` or `0x4c86cf`. `FUN_004da280` calls it with `a = 0`
  (`0x4da3d8..0x4da3e7`); that is the only `a == 0` caller.
- **Type ≥ 6** is the only path to `0x4c8148` itself (`JNZ` at `0x4c83ef`).
  No caller passes it: the callers pass 0 and ±1 (`0x4d6534`, `0x4d6587`,
  `0x4d6873`, `0x4d68c7`), 4 (`0x4d4f3c`), and 5 (`0x4d0b5e`, `0x4d0c21`,
  `0x4da3e7`).

`FUN_004af740(0)` turns the rows by a 0-degree rotation about world up
(`FUN_0059a5d0(&up, 0)` and an identity multiply). That leaves them
bit-equal, *inference* (x·1 + y·0 + z·0 is exact for finite values).

**The gap.** The engine writes the axis only when it sets a rotation
up. The type-4 early return (`flight.rs:715`) and the `a == 0` return
(`flight.rs:748`) leave record N's axis where the game has zeroed it.
Nothing in the image reads `P+0x1880..0x1888`: no `+0x1880/0x1884/0x1888`
operand in the export, and no `o+0x34` read in `FUN_004c7e90`. The
callers discard the returned copy (for example `0x4d4f41` after the
type-4 call). So the gap is visible only in the snapshot field. Measured
(`check_airfix.py`, "axis": one step from record N into each first `0x12`
pass, coverage/query/takeoff and plan7 recordings):

- 111 of 111 auto-yaw starts have the engine's axis equal to the record's;
- 5 of 5 passes without an auto-yaw where the record's axis became zero
  have the engine's axis differ.

**Fix** (one line each): write `ROT_AXIS := [0; 3]` at the top of
`auto_yaw` and of `spin_start`, before their early returns. Type 5 belongs
to lane B's `0x57` port, which should call one `FUN_004c8070` with this
prologue.

## (c) `FUN_004ab790`: the airborne collision with level objects

**Where it runs.** `FUN_004b0dd0` (the crash test, RIDER_STEP.md's
"airborne" row) calls it at `0x4b114b`, and `FUN_004b50e0` (the jump's
board update) at `0x4b5878`. The arguments are `ECX = *(0x6e8d60)` (the
level-object manager), `P` and `M+0xa0c` (the rider's own object, which
it skips). After the call, `*(P+0x1a30)+0x314 :=` the result.

**What it reads.**

1. The board's bounding sphere. The `BOARD` node of the rider's model
   (`FUN_0056f750` on `*(P+0xe1c)`) gives a centre (`node+0x4c` matrix
   translation `+0x30..0x38`) and a radius (`vtbl+0x68`). If the radius
   is under 0.01, it falls back to the child's `+0x18`, then
   `vtbl+0x138` (`+0x30..0x38` offset, `+0x40` radius).
2. The list `mgr+0x29c` (linked through `+4`). An entry is considered
   when its byte `+0x16` is set (`FUN_004aa5f0` sets it when the entry's
   break `+0xc` is the current one `mgr+0x2a0`, or -1), its byte `+0x18`
   is set, and its object `+0x1c` says yes to `vtbl+0xa8`. The list is
   built from the beach's `<beach>.beach`/`.break` scripts by
   `FUN_004aa730`/`FUN_004ab0f0`, through `FUN_004aa6e0` (push front).
3. For each such entry: a sphere test with the same radius fallbacks, then
   `FUN_0052afb0(board, obj, 0, 0)` (the mesh test).

**On a hit.**

- It calls the entry's `vtbl+0x18(board, dir)`.
- With the entry's byte `+0x15` set (a trigger), it stores the object at
  `mgr+0x2a8` and returns 0: no crash.
- Otherwise it classifies the hit by `d . R0` (the board's row 0):
  `> 0.7071` -> 0, `< -0.7071` -> 1, else 2 or 3 by the sign of `d . R2`.
  It calls `FUN_004b0520(code, 0)` on `P+0x36c` (`0x4abb36`), negates the
  body's momentum (`+0x6c..0x74`) and returns the object.
- `FUN_004b0dd0` then sets `M+0xa34 := 0xc` (`0x4b11a6`) and returns 1,
  a crash. `FUN_004b50e0` calls `FUN_004b0520(0xc, 0)` (`0x4b58cf`).
- Both callers notify `FUN_00500ee0(0x6e5328, ...)` for the stored
  trigger and the hit.

So a hit ends as crash code `0xc`.

**Which beaches have something to hit.** The scripts sit inside the
beach `.ST2` archives. A scan of the archives' plain text finds timed
spawns of a cameraman entity at Sebastian, Kirra, Mundaka, Jeffreys and
Antarctica, and none at Trestles or the Wave House; billboards appear on
several beaches.

**Live read (LIVE_REQUEST 1, answered;
`captures/compare/plan7_levelobj_seb_2.log`, Sebastian free surf).** The
list holds 23 entries, with `mgr+0x2a0` (current break) 0 and
`mgr+0x2a8` 0:

- 11 have no object (`+0x1c` = 0); their `+0x18` is 0.
- 12 have an object of vtable `0x62e6c8`, whose `+0xa8` is `0x41b020`:
  `mov eax,[ecx+0x70]; shr eax,9; and al,1` (bit 9 of `obj+0x70`, checked
  with `disasm.py`). 11 of them have `+0x16` and `+0x18` set but bit 9
  clear (`obj+0x70` = `0x20010103`); the twelfth has bit 9 set
  (`0x14300`) but `+0x18` clear.
- `+0x15` is 0 on all 23.

So no entry passes the three tests (`+0x16`, `+0x18`, `vtbl+0xa8`) and
FUN_004ab790 cannot hit anything there: it always returns 0.

**Measured** (`collide.py`, every recording, at the time of the fix
round): 92511 consecutive airborne pairs, 76 crashes from them (codes
0..7), and **0 with code `0xc`**.

**Port: closed.** Return no hit. The live list has no entry that can be
hit, and no recording has code `0xc`. `ride.rs:1764`'s
`note("unported:FUN_004ab790")` can become a comment citing this
section. If a later beach or mode shows an entry with `+0x16`, `+0x18`
and bit 9 of `obj+0x70` all set, the sphere and mesh tests come back.

## (d) The Trestles `0x59` rider node at `node2` with no offset

**Measured** (`node59.py`, no step). Across every recording, `0x59`'s
rider node (`node`, `*(P+8)+0xc`) sits at `node2 + (0, 0.61922, 0)` in
`node2`'s frame (the median), as on riding frames (RIDER_STEP.md 3.5).
The exceptions are 2386 records of `coverage_trestles_1`, where it sits at
`node2` exactly. They are all on clip `0x105`/`0x61` with `0x461` clear,
the same clip as every other `0x59`. Split by how each run of `0x59`
records began:

| run entered from | WRITTEN entry | runs | runs with records at node2 |
|---|---|---|---|
| `0x58` (natural) | no | 154 | 0 |
| `0xb` | yes | 120 | 1 |
| `0x54`, mode 3 (a wipe-out) | yes | 40 | 40 |

The 40 runs are `coverage_real`'s writes of state `0x59` onto a rider in
a wipe-out. They repeat every 155 frames from frame 192306, 59 records
each, starting two records after the write. Play never goes from `0x54`
to `0x59`: `0x54` leaves only through the respawn (LIMITS.md 4).

**What writes it.** Not the rider update. The `0x59` arm writes only the
body rows (`FUN_004b0750` at `0x4d4e10`/`0x4d4e26`). The rider node's
offset is the skeleton's, a child of the board node set by the animation
system (RIDER_STEP.md 3.5, FITTED 0.61922). In those 40 runs the
wipe-out's pose is still in force after the write, *inference*.
`coverage_trestles_1` has no `timers` region, so the controller cannot be
read. The one run written from `0xb` is *inference* too (not traced).

**Fix:** none in the engine. A scorer of the rider node in `0x59` should
skip runs entered by a WRITTEN record from mode 3.

## (e) `plan6_land_seb_steer` frame 18484: the touchdown the engine never makes

**Measured** (`check_airfix.py`, "contact" and "rows": one step from record
18484 against record 18485).

- At 18484 the game touches down and crashes: record N+1 is `0x54`, code 3.
- The engine's query at the same point (x, z equal to 1e-6) solves y
  1.167382 against the game's 1.228824. Its height is 0.064284, so no
  contact.
- The cause is the recording, not the query or the landing code.
  `plan6_land_seb_steer`'s wave-row word (the 9th wave global, `0x952a2c`,
  `wave.raw[32]`) reads 0. The game was running on row 1's tables: row 1
  reproduces the recorded surface point on 25 of 26 sampled records, row
  0 on 1 (the S record).
- With row 1, the engine's solved y equals the record's (1.228824), the
  height is 0.002843, and the step crashes with code 3, as recorded.
- *Inference*: `land.py`'s write-back of S restores the wave words,
  including the row word 0, but not the tables the game loaded for the
  row it had reached.

Same check on other files:

- With a wrong row word: `plan6_land_seb_sm2b` (row 2), `_spin`,
  `_trick_cup`, `_trick_g`, `_spin12` and `_jumps12_long` (row 1), and
  `_trick12_gdown` (row 2).
- Right: `plan6_land_seb_jumps` (S itself) and `_jumps12` (row 0), and
  `plan7_slide_seb_1` (word 1, row 1).

The same scan on `query_sebastian_1` and `plan7_slide_seb_1` gives 0
records off by more than 0.01.

**What the wrong row does to the Session tests.**
`slide_launch_sets_landing_ref` (`air/tests.rs:654-692`) free-runs
`plan6_land_seb_sm2b`, whose word is 0 while the game ran on row 2.

- Its `landing_ref_dir` assert at the launch (`:683`) does not depend on
  the row: the value is a copy of `0x1934`.
- Its touchdown check (`:687`, within one record) runs the Session on row
  0's tables against a game on row 2. The one-record tolerance, put down
  to S's `wave2`, may be covering the row error, *inference*.

The same holds for any `run_trial` on the eight files.

**Fix:** none in the engine. The fix belongs in `land_trials`
(`air/tests.rs:498`), so that every test built on it gets the right
tables. For each file, take the row whose tables reproduce the record's
`surface_point` (`airfix rows`: steer 1, sm2b 2, and so on) and write it
into the seed's row word before `Session::from_frame`. *Inference*:
that the Session takes its row from that word; check `Timeline::from_wave`.
Then `air_landing_clean_in_play` (`landing_tests.rs:303-307`) loads the
same row. Its allowance of one "contact" miss should drop to 0, and the
touchdown tolerance in `slide_launch_sets_landing_ref` should be tried at
0.

## (f) `launch58` with `0x461` set

`FUN_004af8d0` (decomp lines 63-70):

- With state `0x58` and `M+0xf5` (`P+0x461`) clear, it scales the
  momentum and jumps to the tail `0x4b00e5`.
- With `0x461` set, `0x4af9ed` jumps straight to `LAB_004afece`. That is the same code the `0x12` launch reaches with
  steer_mode 1|2 or `0x461`:
  - steer_mode 1|2 or `M+0xf4` (`P+0x460`): the slide branch
    (`0x4b0070..0x4b00e0`), which sets
    `landing_ref_dir := P+0x1934..0x193c`, momentum y `+= 12`, z `-= 4.5`,
    steer := 0, y `*= 0.8`, and calls `FUN_005aeae0`;
  - otherwise, since `0x461` is set: the "back" branch (`0x4afefe..`),
    which sets z `*= 0.65`, y `+= [0x6ecee0]`, z `+= [0x6682ec]`, z
    clamped ≤ 0, y to 0.9 when below 0.9 and to 5 when above, and x
    `*= 0.6`.

  The zone/nose terms (`bVar7`, `bVar8`) only matter when `0x461` is
  clear, so they do not apply here.
- Then the same tail `0x4b00e5`.

**Engine.** `flip.rs:154-163` notes `unported:0x58 launch with 0x461 set`.
`flight.rs:658-692` (`air_launch`'s `if generic` block) is exactly this
code. **Fix** (about 15 lines): move that block into a helper on `Sim`
that takes the momentum, `steer`, `b460`, `b461`, `b7`, `nose` and the
zone (`fn launch_generic(&mut self, mo: V, ...) -> V`). `air_launch` calls
it as now; `launch58` calls it when `0x461` is set, with record N's
steer_mode and `0x460`. `flight.rs:604-608` (`0x58 => note(...)`) is never
reached, because flip.rs owns the `0x58` launch, and can go.

**Reachability.** 249 of 249 recorded `0x58` records have `0x461` clear.
FLIP.md 3.1 explains why: mode 2's prologue clears it every pass. The
only setter named so far is the `0x57` arm, which launches into `0x12`,
not `0x58`. No recording or play path is known to reach the branch, so
the fix is for completeness. A test can only force it (seed `0x58` with
`0x461 := 1`).

## (g) `FUN_005aeae0` in the launch: effects only

The three calls in `FUN_004af8d0` are `0x4afc55` and `0x4afe88` (the two
`0x12` face branches, after `landing_ref_dir := heading`) and `0x4b00e0`
(the slide branch). Each passes `*(P+0x28)` as `this` and the body
position `*(M+8)+0x20`. The callee ignores `ECX`. Its whole body
(`0x5aeae0..0x5aeaf6`) is the call `FUN_005b4c20(0xd, pos, 1.0)`.

`FUN_005b4c20` advances the ring index `0x9529c4` (mod 100). It copies
`pos` into the record at `0x949888 + 200 i`, calls
`FUN_005b2f80(0xd, record, 1.0, 1.0)`, and sets the record's `+0xc0` to
`*0x949674` and clears bit 0 of `+0xc4`. `FUN_005b2f80` writes only into
the record. It reads the effect table `0x94e6c4 + 0xd*...`, takes the
sines and cosines of `FUN_005b05b0`, and uses no random number. Its
absolute stores are none; the decomp shows writes through `param_2` only.

No rider, body, wave or RNG state is touched. **Not a defect**; nothing
to port (a renderer may spawn splash effect `0xd` at the board).

## Slide launches, free run (the live lane's request)

`plan7_slide_{seb,tre,ind}_1` are natural slide launches: the F release
from `0xe` with steer_mode 2, then J and `0x23`, released into `0x25`
with `0x460` set. Each trial is free-run from its first record with the
recorded inputs only, and each recorded touchdown is compared with the
engine's.

Measured (`check_airfix.py`, "slide"):

| recording | touchdowns | same record | same outcome | same grade (clean) and code |
|---|---|---|---|---|
| `plan7_slide_seb_1` | 18 | 18 | 18 | 18 |
| `plan7_slide_tre_1` | 18 | 18 | 18 | 18 |
| `plan7_slide_ind_1` | 8 | 8 | 8 | 8 |

That is 25 clean and 19 crashes, the live lane's counts. The same 44 of
44 also hold when the checker is built at `fbbb47d`, before C0's slide-ref
fix. These touchdowns take `FUN_004b11f0` (`0x460` set), which rebuilds
the ref from `0xe00` (the live lane's reading), so the ref copied at launch does not decide them.
C0's fix matters for a slide launch without `0x460`. No recording has one
yet, and `slide_launch_sets_landing_ref` only forces one. The port can add
these 44 to `air_landing_clean_in_play` as free runs.

## Headline figures: what comes from where

| figure | inputs from N | inputs from N+1 | script |
|---|---|---|---|
| spin starts 0/24 at HEAD, 24/24 gate removed, 0/12 in `0x25` | trial seed (S), then the engine's own state | recorded inputs per tick; the record's start only to score | `check_airfix.py` (`airfix spin`, HEAD and OPEN_SPINS builds) |
| spin starts 12/12 one-step (`bj3`, `bl3`, `bany`) | record N | inputs, wave; ORACLE-FED only for the step's clip-end reads (World `oracle` = N+1, `airfix.rs` spin); the record's start to score | `check_airfix.py` (`spin1`) |
| axis 111/111 equal, 5/5 differ | record N | inputs, wave, `wave2`; the query outputs for the step's query (ORACLE-FED only where the step is) | `check_airfix.py` (`airfix axis`) |
| 0 of 76 airborne crashes are code `0xc` (92511 pairs) | records only | records only | `collide.py` |
| 2386 records at node2, 40/40 written runs from `0x54` | records only | records only | `node59.py` |
| 18484: height 0.064284 (row 0), 0.002843 and crash code 3 (row 1) | record N | inputs, wave, `wave2`; ORACLE-FED only for the step's clip-end reads (World `oracle` = N+1, `airfix.rs` contact) | `check_airfix.py` (`airfix contact`) |
| wrong row word on 8 `plan6_land_*` files | records only | records only | `check_airfix.py` (`airfix rows`, 1 record in 25) |
| slide 44/44 free run | trial seed | recorded inputs; the record to score | `check_airfix.py` (`airfix slide`) |

## Errata for other docs

- **FLIP.md 3.3 step 5.** "Neither control is bound on the PC … both read
  0" is wrong: `FUN_00513730` binds them (`0x51386b`, `0x51389b`; AIR.md
  6.2 already says so). The start needs the value read and the edge read
  (`0x4d64e6..0x4d650d`), and it does not test `0x1878`.
- **LIVE_NOTES.md (plan 6).** "start no spin in 0x25/0xc/0x12/0xb" holds
  only for keys that went down outside `0xb`/`0xc`. Plan 7's L1 report
  measures starts in `0xc` and `0xb`.
- **LIVE_NOTES.md (plan 7 L1, first version).** "In 0xb the type-4
  auto-yaw blocks it until cleared" was a driver artefact: the driver
  waited for `0x1878` to clear and so never pressed while it was set. The
  binary has no `0x1878` test before the start (`0x4d64e6..0x4d6587`),
  and `plan7_spinkeys_seb_bany` starts 4/4 with it set. Corrected on
  `tricks` at `c0ed706`.
- **AIR.md 6.2.** "`a` == 0 sets nothing": add that the prologue
  `0x4c8073..0x4c8097` zeroes the axis `0x1880` on every call. Plan 6's
  carried "`a == 0` runs the `0x4c8148` tail" is wrong: `0x4c8148` is
  reached only for `t ≥ 6` (`0x4c83ef`), and `0x4c814d` for `t` 4 and 5.
- **REAL_TAP.md, the input path.** "vtable `+0x14` → `FUN_004a1410`" goes
  through `0x4a13e0`, which answers control `0x16` itself and calls
  `0x4a1410` otherwise (vtable `0x632f88`). Also: `+0x18` = `0x4a1370`
  (the previous state `+0x344`), `+0x1c` = `0x4a13b0`, and the poll
  `+0x24` = `0x4a1f70` copies `+0x134` -> `+0x344` (`0x4a1fed..0x4a2003`).
- **`air.rs:44-56`.** The doc comment's live inference is superseded:
  see (a).
- **`landing_tests.rs:303`.** "the engine's height stays above 0.05" is
  caused by the recording's wave-row word, not the query: see (e).
- **`air/tests.rs:498` (`land_trials`).** Besides `wave2`, the write-back
  leaves the row word at S's 0 while the game runs on row 1 or 2's tables,
  on the eight files listed in (e).
- **TAKEOFF.md 5.4 item 12.** `FUN_004ab790` itself raises the crash first,
  with a direction code 0..3 (`0x4abb36`). The caller's `0xc`
  (`0x4b58cf`) follows it.

## Live requests

Both are answered.

1. The level-object list at Sebastian (`plan7_levelobj_seb_2.log`): no
   entry can be hit; see (c).
2. A press in `0xb` with the auto-yaw running (`plan7_spinkeys_seb_bany`):
   the spin starts 4/4; see (a).
