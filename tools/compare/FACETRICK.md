# Face and lip tricks: what mode 2 does with a trick request

A face trick is asked for like an air trick: the trick-input matcher
(TRICK.md 2) turns two button presses into a request (`trick_request`
`0x181c`, `trick_pending` `0x1827`). In the air, the `0xb`/`0xc` arms take
the request into state 1 (TRICK.md 5). On the face, mode 2 takes it: the
request check `FUN_004cf440` in the mode-2 prologue picks state `0x2e`,
`0x2e` picks one of twelve face-trick states by the stick and the board's
heading, the face-trick state plays its clip, and a ride-away state follows.
This account has:

- the double-tap rule (section 1);
- `FUN_004cf440` in the mode-2 prologue and its zone test (section 2);
- the pick state `0x2e` (section 3);
- the face-trick arms `0x14`, `0x17..0x1b`, `0x35`, `0x38..0x3c`
  (section 4), the ride-away arms `0x42..0x46` (section 5) and the
  three-key arm `0x5f` (section 6);
- every mode-2 writer of `0x1814`, `0x1818`, `0x1824`, `0x1827`, `0x15d8`
  (section 7);
- what the engine has and what it lacks, and the edit list (section 8).

Sources: `kspsOLD.exe` through the Ghidra export in `captures/re/`
(`FUN_004cf580`, the mode-2 handler, its switch tables `0x4d46c8` (byte)
and `0x4d45e4` (dword); `FUN_004cf440`; the helpers `FUN_004c8ec0`,
`FUN_004c8ef0`, `FUN_004c8f00`, `FUN_004cd070`, `FUN_004cd020`,
`FUN_004d4730`, `FUN_004d4740`, `FUN_004d4760`, `FUN_004d47a0`,
`FUN_004d47b0`, `FUN_004d47c0`, `FUN_004d47f0`, `FUN_004d4810`,
`FUN_004d4840`, `FUN_004d4870`, `FUN_004d4890`, `FUN_0040f010`,
`FUN_00406ba0`, `FUN_004b0be0`, `FUN_00416850`, `FUN_00417270`,
`FUN_00402630`, `FUN_004026c0`, `FUN_0059a1c0`, and their disassembly), and
the recordings. The checks are `tools/compare/checks/facetrick/`
(`facetrick_model.py`, `check_facetrick.py`; section 9). `P` is the player
object, `M = P+0x36c` the motion block (`M+x` = `P+0x36c+x`). Addresses are
virtual addresses in `kspsOLD.exe`.

Every statement is **measured** (read in the binary, or reproduced by a
named script on named recordings) unless it is marked *inference*.

## 1. The double tap: matcher rows, no separate timer

There is no double-tap timer in mode 2. A double tap is a matcher row with
two button keys (TRICK.md 2.2 step 7):

- The rows the face uses are ids 3..8 (two keys, `k3 = PAD_NONE`) and
  9..`0x10` (three keys). In the exe
  their type (`+0x18`) is 8 (face: the matcher's type gate needs `air`
  `0x454` clear and the mode not 7) and their flags (`+0xc`) are `0x20021`
  (3..8) and `0xa1` (9..`0x10`). The key strings and the window are
  install data (`TRICKDATA.DAT`); `check_facetrick.py` prints them at run
  time to its detail file, never to a tracked file.
- Two-button match (rule 7): the newest press in the window must be the
  row's second key and the press before it the first key. Both presses
  must lie within the window `W = window * T+0x1d0` (1/60 s per unit) of
  the matcher clock, because the backward walk `FUN_004f13d0` stops at the
  first event older than `W`. Any press counts as "the press before",
  stick directions included: a direction pressed between the two taps
  breaks the pair. A release between the taps does not (releases are
  skipped while they are inside `W`). Measured live (L3,
  `plan7_face_seb_up`): an arrow pressed on the frame of the second tap
  killed the request 12/12, since directions enter the event ring before
  buttons (TRICK.md 2.1); an arrow held from before the first tap did not
  (`plan7_face_seb_up2`, `plan7_face_tre_up`).
- Rows 3..8 have neither flag `0x10` nor `0x02`, so a match consumes both
  presses (`FUN_004f1450`): a third tap starts a new pair.
- Flag `0x20` is set on rows 3..8, and on rows 9..`0x10` too (`0xa1`): when the queue hands the row out
  (`FUN_004f1b40`), `trick_flag20` `0x15d8 := 1` (`0x4f1bec`). While
  `0x15d8` is set the queue is not drained (TRICK.md 2.4) and the
  F-release jump test is off (TAKEOFF.md 5.3). Every face-trick exit clears
  it (section 7). A double tap made during a face trick is queued and
  requested on the frame after the trick's exit, if that is within 3 s of
  its queueing (`0x62e2fc`).
- Rows 9..`0x10` carry flag `0x80`: the matcher tries them only with
  `stat_bonus_on` `0x1574` set and the unlock test `FUN_00561e60` true
  (TRICK.md 2.2 step 1). In the `plan7_face_*` trials of three-key inputs
  `0x1574` is 0 and no row 9..`0x10` was requested (`check_facetrick.py`,
  group dispatch: no request 9..`0x10`).
- A single button is not a matcher trick: rows 1, 2 and `0x53` (one key)
  have flag `0x400` and are never tried. A single C (SQUARE) press is the
  classifier's C edge (RIDER_STEP.md 2, class `0xf`), which the re-pick
  `0x32` turns into state `0x27` (ported, `ride.rs`).
- Buttons (TRICK.md 2.1): CIRCLE is G (`buttons` bit 2), SQUARE is C
  (bit 3), TRIANGLE is F (bit 0), CROSS is J (bit 1).
- Row 5 is never requested in the recordings, and `FUN_004cf440` has no
  case for it (section 2). The arm that request 3 reaches when it is not
  the snap (`0x18`/`0x39`) reports trick id 5 to the score (section 4), so
  ids 3 and 5 are the two outcomes of one double tap. Whether row 5 can
  match at all depends on its install keys and on the list order (row 3
  comes before row 5 in all 12 surfer lists, `0x66a34c`); the checker's
  detail file prints the rows.

## 2. `FUN_004cf440` in the mode-2 prologue

The mode-2 handler `FUN_004cf580` calls `FUN_004cf440` at `0x4cfb05` on
every pass of the chain, after the first-pass flush and the F-release jump
test and before the duck-dive request test (`0x4cfb0a`), `FUN_004cdc80`
(`0x4cfd39`), the upside-down test and the `0x1a04` test (RIDER_STEP.md 2,
prologue). It is also called by the `0x11` arm at `0x4d5525` (TRICK.md
4.1; `air/flight.rs` ports that call).

`FUN_004cf440` (`0x4cf440..0x4cf576`), with `s` = state `0x2c` and `q` =
`0x181c`:

1. `ok` := the body's z (`*(P+0x374)+0x28`) is above marker `0x2b`'s z
   (`FUN_005c2470(0x2b)+8`, compared on the x87: `ok` is false when
   `z <= marker`), **and** zone `0xdb4` is one of 3, 5, 6, 9, `0xa`, `0xb`,
   `0xc`, `0xd`, `0xe`. Then `ok := false` when `s` is `0x56` or 2.
2. `0x1827` clear: return false.
3. `q` in {3, 4, 6, 7, 8} and `s != 2`: `0x1827 := 0`; then
   - `ok`: `0x1913 := 1`, **state := `0x2e`** (`0x4cf4d4`), return true;
   - else `0x15d8 := 0`, return false (the request is dropped).
4. `q` in 9..`0x10` (any state, no zone test): `0x1827 := 0`, **state :=
   `0x5f`** (`0x4cf56b`), return true.
5. Anything else (request 5, or 3..8 in state 2): return false, words
   untouched.

The mode-2 prologue ignores the return value. The pass goes on: the
duck-dive test (`0x15d8` clear, `0x1827` set, request `0x15`, state
`0x47`: `FUN_004c8ec0(0x15)`, `0x1827 := 0`, state `0x48`), then
`FUN_004cdc80` (grounded in zones 7, `0x10`, 8, 2, `0xf`: state `0x57`; the
zones of step 1 never meet these, but `0x5f`'s can), then the switch, which
runs `0x2e` or `0x5f` in the same pass.

**The zone condition.** "Near the lip" in the PC binary is the zone list of
step 1 plus the marker test. Marker `0x2b` is the take-off marker that the
prone arm also tests (EXTRA.md 1); it is constant through each
`plan7_face_*` recording. The test is along z (a horizontal axis; up is y,
`0x6e7030`), not a height. In the recorded trials the rider passed it
both at the lip (zone `0xb`) and away from it (zone `0xe`, several units
of z nearer the marker):
`check_facetrick.py`, group dispatch, `plan7_face_{seb,tre}_{lip,away}`,
`plan7_face_seb_pilot`. The drop branch (step 3, `ok` false) is in
`plan7_face_tre_highmarker`, where the live lane wrote marker `0x2b`'s z
(`0x9527d8` = `0x952270 + 32 * 0x2b + 8`, the float `FUN_005c2470(0x2b)+8`
reads) to 30: every double tap there set only `0x181c` (the request) and
left the state, `0x1814`, `0x15d8` (set by the dequeue and cleared by the
drop in the same frame) and `0x1913` as they were (section 9). The live
notes call this bound a height; it is the marker's third coordinate, the
same axis as the body's `+0x28`.

`0x1913` is cleared by the driver at the start of every frame
(`0x4d6f6b`) and by the classifier `FUN_004cd8c0` (class 7 when set,
RIDER_STEP.md 2), and read by `0x4a` (it leaves the stand state when set).
Set with state `0x2e` it changes nothing else in these chains (no
classifier runs between `0x2e` and the face-trick state).

## 3. The pick state `0x2e` (`0x4d1c50..0x4d20e8`)

Base `0x30 := 0x2e`. `steer_cached` `0x15c8 := clamp(stick_x, -1, 1)`
(`FUN_004c8cd0(0xcb)`). `M+0xa74` (`P+0xde0`) := minus the board node's
row 2 (`0x4d1ca6..0x4d1cb1`). Then by `0x15c8` and the request `q`:

| `0x15c8` | side | `q`=4 | 6 | 7 | 8 | any other (3) |
|---|---|---|---|---|---|---|
| `< 0` | turn dir 5 | `0x17` | `0x19` | `0x1a` | `0x1b` | `0x14` if snap, else `0x18` |
| `> 0` | turn dir 4 | `0x38` | `0x3a` | `0x3b` | `0x3c` | `0x35` if snap, else `0x39` |
| `= 0` | by the board | dir 4 when `X . e <= 0`, else dir 5 | | | | |

- "the board": `X` is `(1,0,0)` (`0x6e6814`) through the board node's
  matrix (`FUN_0059a1c0`: the node's row 0), `e` is `P+0xe0c..0xe14`
  (`jump_axis`, TAKEOFF.md 5.3); `0x4d1e82..0x4d1ec3`. The dot is summed on
  the x87 stack in the order `X.x*e.x + X.z*e.z + X.y*e.y` (`0x4d1e9a..0x4d1ec0`, no
  store between) and compared with `0x62e2b0`. The port keeps that order:
  recorded dots come as close to 0 as -0.0047 (`plan7_face_seb_lip`, the
  `0x2e:` notes in the checker's detail), so the side flips on a
  rounding difference. The checker sums in float64 in the same order and
  prints `X.e` in its `0x2e:` notes.
- "snap" (`0x4d1d19`/`0x4d1dbd`, then `0x4d1dfb..0x4d1e68` or
  `0x4d1fe8..0x4d2057`): zone is 5, `0xc`, `0xb`, 2 or 0 (2 and 0 cannot
  occur: `FUN_004cf440`, the only writer of `0x2e`, rejects those zones, so
  the snap zones in practice are 5, `0xb`, `0xc`), and the node's
  row 2 with its up part removed (`(0,1,0)`, `0x6e7030`), normalised
  (`FUN_00402630`, skipped when the squared length is at most
  `9.9999994e-11`), has a dot with `e` above 0.342 (`0x6338ec`). A zone not
  in the list goes straight to `0x18`/`0x39`.
- The node: `FUN_004d4740` and `0x2e` read `*(M+0x9b8)` (`P+0xd24`) and its
  matrix pointer at `+0x4c`. `P+0xd24` equals `P+0xe18` (the `node2`
  pointer) on all 426 records of `plan7_face_seb_pilot` (scratch read of the
  player region); that the matrix at `+0x4c` is the one the `node2` region
  records (`+0x0c`) is *inference* (`ride.rs` takes the same).
- `0x2e` then (only for `0x14`/`0x35`) attaches an effect at the bone
  `BIP01 R FOOT` (`FUN_0059e450`, `FUN_005b42b0`); no rider word.
- `0x2e` does not set done: the chain runs the picked state in the next
  pass of the same frame (`FUN_004d6f30` loops while `0x1844` is clear).
  So a record never shows `0x2e`; the frame that takes the request ends in
  the face-trick state (`check_facetrick.py`, group dispatch).

## 4. The face-trick arms

`alt` is `clip_alt` `0x190c`. Clip `a+` means `a + alt`, `a-` means
`a - alt` (`FUN_004ccc70(id, blend, 0, 0, 0)`; clip2 through
`FUN_004ccdf0(id, blend, 0, 0)`). "Event" is the id passed to
`FUN_004c8ec0`. Maneuver `k` is `FUN_004d4840(k)`: `0xdd4 := k`,
`lean_max 0x448 := M+0x34+8k`, `turn_scale 0x44c := M+0x38+8k` (the `0x3x`
arms store the three words inline).

| state | handler | from `q` | side | maneuver | clip / clip2 | blend | event | `0x1828` | exit |
|---|---|---|---|---|---|---|---|---|---|
| `0x14` | `0x4d38b0` | 3 (snap) | dir 5 | 7 | `0xe1+` / `0x3b+` | 0.2 | 3 | no | `0x4a` |
| `0x35` | `0x4d2bfc` | 3 (snap) | dir 4 | 7 | `0xe2-` / `0x3c-` | 0.2 | 3 | no | `0x4a` |
| `0x17` | `0x4d2ef2` | 4 | dir 5 | `0xd` | `0xe7+` / `0x41+` | 0.1 | 4 | yes | `0x42` or `0x4a` |
| `0x38` | `0x4d20ed` | 4 | dir 4 | `0xd` | `0xe8-` / `0x42-` | 0.1 | 4 | yes | `0x42` or `0x4a` |
| `0x18` | `0x4d3162` | 3 | dir 5 | `0xa` | `0xe3+` / `0x3d+` | 0.1 | 5 | yes | `0x43` |
| `0x39` | `0x4d23a8` | 3 | dir 4 | `0xa` | `0xe4-` / `0x3e-` | 0.1 | 5 | yes | `0x43` |
| `0x19` | `0x4d335f` | 6 | dir 5 | 9 | `0xeb+` / `0x45+` | 0.1 | 6 | yes | `0x44` |
| `0x3a` | `0x4d263f` | 6 | dir 4 | 9 | `0xec-` / `0x46-` | 0.1 | 6 | yes | `0x44` |
| `0x1a` | `0x4d34e1` | 7 | dir 5 | `0xc` | `0xef+` / `0x49+`, then `0xf1+` / `0x4b+` | 0.1 | 7 | yes | second clip, then `0x4a` |
| `0x3b` | `0x4d282d` | 7 | dir 4 | `0xc` | `0xf0-` / `0x4a-`, then `0xf2-` / `0x4c-` | 0.1 | 7 | yes | second clip, then `0x4a` |
| `0x1b` | `0x4d36e3` | 8 | dir 5 | `0xb` | `0xf3+` / `0x4d+` | 0.1 | 8 | yes | `0x46` |
| `0x3c` | `0x4d2a63` | 8 | dir 4 | `0xb` | `0xf4-` / `0x4e-` | 0.1 | 8 | yes | `0x46` |

Every arm, in order:

1. `0x1844 := 0` (done clear); `0x1828 := 1` except in `0x14`/`0x35`.
2. **First pass** (base `0x30 != state`): a sound (`FUN_004d4880(0x22)`, or
   `0x24` in `0x1a`/`0x3b`, through `FUN_0058b230`) and a draw of the
   game's generator `FUN_004d4890(100)`; below 40 a second sound is chosen
   (6 or 7 by the surfer's `+0x294` row) and kept in a local for step 6
   (*inference*: a voice line); the maneuver; the clips; except in
   `0x14`/`0x35`, `P+0x1968..0x1970 := ` the node's row 2 and
   `FUN_005aeaa0(1)` (dir 5) or `(0)` (dir 4) on `*(P+0x28)` (writes
   outside the player; *inference*: the camera or the effects);
   `0x1a`/`0x3b` also `0x3c := ` base (`0x4d357b`, `0x4d28bf`) and
   `0x3b` calls `FUN_00505620`; `0x50 := ` zone; `FUN_004c8ec0(event)`;
   `FUN_004c8ef0` (`0x1814 := 0x181c`). Then base `:= ` state.
3. **Clip not ended** (`FUN_004cd070` false): the push, then
   `FUN_004aefb0(dir, 1.0, h, 4.5)` (`0x4d3082`/`0x4d29ba`), done `:= 1`.
   The pushes (`e` is the axis `A` = `P+0xe00`, RIDER_STEP.md 3.2; `Z` is
   `(0,0,1)`, `0x6e91e0`; `F` is `P+0x1968`; `N2` the node's row 2):
   - `0x14`, `0x35`: none.
   - `0x17`, `0x38`: when `F . A > 0.866` (`0x633664`): extra force
     `0x388 := 32 F` (`FUN_004d47f0`).
   - `0x18`, `0x39`: when `F . A > 0.866`: extra force `:= -21 F + 5 N2`
     (`FUN_004d47f0` then `FUN_004d4810`).
   - `0x19`, `0x3a`: momentum `*(P+0x374)+0x6c := 0` (`0x6e9768`; zero,
     CARRIED.md).
   - `0x1a`: thrust `0x384 := 0.75 * M+4` (`0.5` at `0x669f2c` times 1.5,
     `FUN_004d4730`); dir 5 while the first clip plays, dir 4 on the second
     (`0x4d3642`).
   - `0x3b`: first clip: thrust `0.75 * M+4`, dir 4; second clip: thrust
     `2.0 * M+4` (0.5 times 4.0, `0x62e328`), dir 5 (`0x4d2970..0x4d29b6`).
     The two sides differ here: `0x1a` keeps 0.75 on its second clip.
   - `0x1b`, `0x3c`: momentum `:= (0, 0, -6)` (`-6 Z`, set, not added).
4. **Clip ended** (`FUN_004cd070` true; the first pass never ends: the clip
   was just set):
   - `0x1a`/`0x3b` on their first clip: set the second clip (blend 0.1),
     done `:= 1`, stay.
   - otherwise: `turned` `0xdc4 := 0`, `turned_abs` `0xdc0 := 0`
     (`FUN_004d4870`),
     `0x15d8 := 0`, `FUN_004c8f00` (`0x1814`, `0x1818 := -1`), and when
     `0x50 != 9` and the zone is now 9, event `0x3f` (`FUN_004f4300`, the
     score). Then:
     - `0x14`, `0x35`: momentum `+= 5 N2` (`FUN_0040f010` on body `+0x6c`),
       state `0x4a`, maneuver 1;
     - `0x17`, `0x38`: `0x42` when `(momentum/mass) . N2 < 0`
       (`0x4d3142`, `0x62e2b0` = 0), else `0x4a`;
     - `0x18`, `0x39`: `0x43`; `0x19`, `0x3a`: `0x44`;
     - `0x1a`, `0x3b` (second clip ended): `FUN_004d4870`, `FUN_004c8f00`,
       the zone-9 event, `0x15d8 := 0`, state `0x4a`;
     - `0x1b`, `0x3c`: momentum `:= (0, 0, -10)` first, then `0x46`.
   The exit leaves done clear: the next state runs in the same frame.
5. Step 6 of every pass (`0x4d308e`): when step 2 kept a second sound,
   play it with `FUN_004d4890(0x14) + 0x1e` (a second draw of the
   generator) as a volume or delay (*inference*). No rider word.

`FUN_004cd070` is the clip-ended test of channel 0 (LIMITS.md 3.4;
`limits_model.clip_finished`): not looped, time at or past the end, and the
blend (flag `0x800`) over. The face clips are not looped (flags `0x1a11` on
every recorded face-trick track).

**Dead arms.** `0x15`, `0x16` (`0x4d3a43`, `0x4d3ae4`) and `0x36`, `0x37`
(`0x4d2d80`, `0x4d2e3d`) are clip-ratio arms (`FUN_004cd020 < 0.25` or
`< 0.5`: turn, else `0x4a`) with no constant store of their ids anywhere in
the exe (`MOV [reg+0x2c],0x15` etc.: 0 hits in `captures/re/disasm`), and
`0x45` has no store either (the `0x1a`/`0x3b` exits go to `0x4a`). Port them
only for completeness.

## 5. The ride-away arms `0x42..0x46` (`0x4d412b..0x4d43fc`, tail `0x4d4488`)

| state | after | clip / clip2 when base was the dir-5 state | otherwise |
|---|---|---|---|
| `0x42` | `0x17`/`0x38` | `0xe9+` / `0x43+` | `0xea-` / `0x44-` |
| `0x43` | `0x18`/`0x39` | `0xe5+` / `0x3f+` | `0xe6-` / `0x40-` |
| `0x44` | `0x19`/`0x3a` | `0xed+` / `0x47+` | `0xee-` / `0x48-` |
| `0x45` | (none) | `0xf1+` / `0x4b+` | `0xf2-` / `0x4c-` |
| `0x46` | `0x1b`/`0x3c` | `0xf5+` / `0x4f+` | `0xf6-` / `0x50-` |

First pass (base `!= ` state): the clips, blend 0.3. Then base `:= ` state,
and in order:

1. the board faces the break (the `0x4a` rule: node row 2's x sign against
   the beach's break flag `0x6e9910[level]`), `FUN_004cd270` (zone not
   `0xa`/4; zone 9 only with marker `0x28`'s z at most the node's z) and
   `stick_y` (`0xcc`) `> 0.85`: state `0x47`, return (done clear: the duck
   dive runs next);
2. `stick_x` (`0xcb`) `!= 0`: state `0x32`, return (the re-pick runs next);
3. clip ended: state `0x4a` (chains);
4. otherwise done `:= 1`.

No turn, no push, no word besides base and the clips.

## 6. The three-key arm `0x5f` (`0x4d44ae..0x4d45a0`)

First pass (base `!= 0x5f`): clip := the row's clip (`0x66c8e4 + 0x58 q`),
clip2 := the row's clip2 (`0x66c8e8 + 0x58 q`; -1 becomes 0), both blend
0.3; `0x50 := ` zone; `FUN_004c8ec0(q)`; `FUN_004c8ef0`; base `:= 0x5f`.
Every pass: `0x1828 := 1`, done `:= 1`; when the clip ended: state `0x4a`,
done `:= 0`, `0x15d8 := 0`, `FUN_004c8f00`, `steer_mode` `0xd14 := 0`
(`FUN_004d47b0(0)`), the zone-9 event. Always last:
`FUN_004aefb0(4, 0, h, 4.5)` (amount 0: `steer_mode` and `turn_rate`
zeroed). No recording reaches `0x5f` (section 1: rows 9..`0x10` are
locked behind flag `0x80`).

## 7. The mode-2 writers of the request words

`FUN_004c8ec0(id)`: when `id != 0x1814`: `FUN_004f3fc0(id)` (the score),
`0x1824 := 1`, `0x1818 := id`. `FUN_004c8ef0`: `0x1814 := 0x181c`.
`FUN_004c8f00`: `0x1814`, `0x1818 := -1`. `0x181c` itself is written only
by the matcher's `FUN_004c8e40` and `FUN_004c8f10` (TRICK.md 4.2): no
mode-2 arm writes it.

| site | in | writes |
|---|---|---|
| `0x4cf5e8`, `0x4cf5ef` | prologue, mode-change first pass | `0x15d8`, `0x1827 := 0` (with the flush) |
| `FUN_004cf440` (`0x4cfb05`) | prologue | `0x1827 := 0`, `0x15d8 := 0` (drop), `0x1913 := 1` |
| `0x4cfb31`, `0x4cfb36` | prologue, `0x47` with request `0x15` | `FUN_004c8ec0(0x15)`, `0x1827 := 0` |
| `0x4cfdb0..0x4cfdcc` | prologue, `0x58` entry | `0x15d8`, `0x1827 := 0`, `FUN_004c8f00` |
| `0x4cfdee`, `0x4cfdf5` | prologue, `0x1a04 -> 0x24` | `0x15d8`, `0x1827 := 0` |
| `0x4cfa89` | prologue, the F-release jump | `FUN_004cd4a0` (`0x1814 := 0x40`, `0x1827`, `0x15d8 := 0`) |
| `0x4d05ab`, `0x4d05f2`, `0x4d0695` | `0xe` | `FUN_004c8f00` (TAKEOFF.md) |
| `0x4d0b7a` | `0xf` | `FUN_004c8f00` (LEFTOVER.md) |
| `0x4d13d1`, `0x4d1582`, `0x4d16c1`, `0x4d17d1` | `0x2a`, `0x29`, `0x2c`, `0x2b` first passes | `FUN_004c8ec0` (FTURN.md) |
| entry `FUN_004c8ec0` + `FUN_004c8ef0` | `0x38` `0x4d224c`, `0x39` `0x4d2507`, `0x3a` `0x4d2788`, `0x3b` `0x4d2934`, `0x3c` `0x4d2b6f`, `0x35` `0x4d2cdc`, `0x17` `0x4d2ff8`, `0x18` `0x4d3269`, `0x19` `0x4d3466`, `0x1a` `0x4d35ee`, `0x1b` `0x4d37e9`, `0x14` `0x4d398a`, `0x5f` `0x4d4519` | `0x1818`, `0x1824`, `0x1814` |
| exit `0x15d8 := 0` + `FUN_004c8f00` | `0x38` `0x4d2317`, `0x39` `0x4d2619`, `0x3a` `0x4d27f8`, `0x3b` `0x4d2a2c`/`0x4d2a54`, `0x3c` `0x4d2bf0` + `0x4d3880`, `0x35` `0x4d2d13`, `0x17` `0x4d30f2`, `0x18` `0x4d3328`, `0x19` `0x4d34aa`, `0x1a` `0x4d36ac`/`0x4d36d0`, `0x1b` `0x4d3860` + `0x4d3880`, `0x14` `0x4d39cf`, `0x5f` `0x4d4554` | `0x15d8`, `0x1814`, `0x1818` |

That is 17 `FUN_004c8f00` calls in `FUN_004cf580` (`0x4cfdcc` and the 16 of
TRICK.md 4.2). Outside `FUN_004cf580`: `FUN_004cdc80` (`0x57`),
`FUN_004cd4a0`, the driver's clears of `0x1824`, `0x1828` and `0x1913`.

Measured in the recordings (`plan7_face_seb_pilot`, `_lip`, `_away`): the
entry frame shows `0x181c = q`, `0x1814 = q`, `0x1818 = event`,
`0x1824 = 1`, `0x1827 = 0`, `0x15d8 = 1`, `0x1913 = 1`; the frames after
it `0x1824 = 0`, `0x1913 = 0`; the exit frame `0x1814 = 0x1818 = -1`,
`0x15d8 = 0`, `0x181c` kept (`check_facetrick.py`, groups dispatch and
arms).

## 8. The engine: what is ported, what is missing

Ported:

- The matcher and the request (`engine/trick.rs`, TRICK.md): a double tap
  in mode 2 produces `0x181c`, `0x1827 = 1` and, for rows 3..8,
  `0x15d8 = 1`.
- `FUN_004cf440` exists only inside the `0x11` arm (`air/flight.rs`,
  `cf440`, private).
- `0x27` (the single-C carve) and the re-pick (`ride.rs`).

Missing, which is why a double tap does nothing in the engine:

- The mode-2 prologue (`ride.rs`, `Sim::prologue`) never calls
  `FUN_004cf440`: the request stays pending, and since `0x15d8` stays 1 the
  queue stays stalled and the F-release jump test (`takeoff.rs`, which
  needs `0x15d8 == 0`) stays off until something clears it: a mode-change
  flush, or the `FUN_004cdc80` block of the prologue (`ride.rs`: state
  `0x57` in zones 7, `0x10`, 8, 2, `0xf`, `0x15d8 := 0`; the mode stays 2)
  (*inference* from the engine code).
- No handler for `0x2e`, the twelve face-trick arms, `0x42..0x46`, `0x5f`:
  the chain would end with "unported:chain to 0x2e".

Proposed edits (one new family file, `engine/face.rs`, `pub mod face` in
`engine/mod.rs`, `face::FAMILY` in `step::FAMILIES`):

1. Move `cf440` from `air/flight.rs` to `face.rs` as `pub(super) fn
   cf440(&mut self) -> bool` (the `0x11` arm calls it unchanged), and move
   or expose `air_marker` (`air/flight.rs`), which `cf440` calls for
   marker `0x2b`.
2. `ride.rs`, `Sim::prologue`, right after `prologue_takeoff()` (the jump
   test) and before the `FUN_004cdc80` block: `self.cf440();`.
   Deferred (carried): the `0x47`/`0x15` rule of section 2 (`0x4cfb0a`).
   It sets `0x48`, the duck dive, which no family handles yet (`ride.rs`
   marks it unported); port it together with `0x48`. Until then a
   request `0x15` stays pending in the engine, as now.
3. `face.rs`: `STATES = [0x14, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x35, 0x38,
   0x39, 0x3a, 0x3b, 0x3c, 0x42, 0x43, 0x44, 0x46, 0x5f]`, `chain_only:
   &[0x2e]` (a record never shows it); `chain` maps each to its handler:
   `pick` (section 3), `face_arm` (section 4, table-driven from the rows
   of the section-4 table), `ride_away` (section 5), `arm_5f` (section 6).
   Reuse `set_clip`/`set_clip2` (`takeoff.rs`), `clip_finished(Fallback::
   None)` and `clip()` (`limits.rs`), `turn` (`ride.rs`), `c8f00`
   (`leftover.rs`), the trick row (`Sim::trick_row`), `can_duck`,
   `node_rows`, `markers.lip28`, `beach.breaks_right` (`ride.rs`).
   Add `c8ec0(id)` and `c8ef0()` beside `c8f00`.
4. Words: `0x1913` (`p::B1913`), `0x50`, `0x3c`, `0x1968..0x1970`,
   `0xde0..0xde8`, extra force `0x388`, thrust `0x384`, the body momentum;
   new names in `field_map.d/facetrick.json`.
5. Tests: from each `plan7_face_*` trial's first record with recorded
   inputs only, the state sequence of `check_facetrick.py`'s free run
   (entry frame, exit frame, the ride-away state and its end).
6. Not for the engine: the sounds, the effect of `0x14`/`0x35`,
   `FUN_005aeaa0`, the score calls `FUN_004f3fc0`/`FUN_004f4300` (the score
   lane), and the generator draws `FUN_004d4890` (see section 10).

## 9. Verification

`python tools/compare/checks/facetrick/check_facetrick.py` (all recordings
under `captures/compare/` and `captures/compare/snap/`; at most 40 lines;
detail in `.superpowers/lane/facetrick_detail.txt`, which also lists the
install rows 3..`0x10`).

Prediction inputs: record N (matcher object and trick words, state,
base, mode, `mode_copy`, airborne, break `0x474`/`0x478`, zone, `clip_alt`,
body z, momentum and mass, `node2` rows 0 and 2 and translation, `e` =
`P+0xe0c`, track 0 of the timers region); the step's own inputs from
record N+1 (stick, buttons, body step h) and the wave markers `0x28`/`0x2b`
from N+1's `wave2` (the wave ticks first). 140 recordings, including
`plan7_face_seb_{pilot,lip,away}`, `plan7_face_tre_{lip,away,highmarker}`
(L2), `plan7_face_seb_{up,up2,row1574,row1574b}` and `plan7_face_tre_up`
(L3: request 3 riding up the face, stick neutral or an arrow held from
before the first tap; rows 9..`0x10` with `0x1574` written).
`plan7_face_seb_below` has no records.

| group | result |
|---|---|
| dispatch | 1153 / 1153 pairs where a request reaches the mode-2 prologue: state and words at N+1 as predicted. 102 requests 3/4/6/7/8 enter `0x2e` and end the frame in the state `0x2e` picks (50, 7, 12, 26, 7 by request); 32 are dropped (all in `tre_highmarker`); 1019 are request `0x15`, left to the duck dive (14 of them change state through another family; their words are not scored). Stick neutral: 82 entries, the side as the node's `X . e` predicts (the closest to 0 was -0.0047, `plan7_face_seb_lip`). Stick held: 10 left (8 `0x14`, 2 `0x18`), 10 right (9 `0x35`, 1 `0x39`). The snap: 31 entries (`0x14` 18, `0x35` 13), every one with a snap dot above 0.342; 7 request-3 entries in a snap zone had a dot at or below it and took `0x18`/`0x39`; 12 request-3 entries outside the snap zones took `0x18`/`0x39` with no test |
| negative | 220937 mode-2 pairs with no request reaching the prologue: no family state at N+1 |
| arms | 6101 pairs in a family state: 6098 scored, all right (6024 stay, 74 leave: `0x18`/`0x39` -> `0x43` 8/11, `0x19`/`0x3a` -> `0x44` 3/8, `0x1b`/`0x3c` -> `0x46` 3/3, `0x17` -> `0x4a` 4, `0x38` -> `0x42` 1 and -> `0x4a` 2, `0x14` -> `0x4a` 18, `0x35` -> `0x4a` 13; the `0x1a`/`0x3b` second clip is a stay); 3 pre-empted by the `0x24` exit of the prologue (`0x1a04`, ORACLE-FED). Words: base, maneuver, clips, `0x50`, `0x3c`, `0x1828`, and the request words |
| freerun | 404 trials of the eleven `plan7_face_*` files with records, 31856 frames: all clean (matcher object, request words, family states and words); the 102 entries and the 40 exits out of the family on the recorded frames. The clip end comes from the model's own timer (the clip length read from the recording, RECORD-FED); 54 frames re-read the request words after another family's arm wrote them (the duck dive, mode 5) |

`plan7_face_*` trials are 80 records each, so most end inside the
face-trick or ride-away state; the 40 recorded exits out of the family
are `0x14`/`0x35`/`0x17`/`0x38` -> `0x4a` and the ride-away states' ends.

## 10. Not settled

- `0x5f` is binary only: no recording reaches it. Writing `0x1574 := 1`
  before every step (`plan7_face_seb_row1574`, `plan7_face_seb_row1574b`,
  L3) made no request from rows 9..`0x10`, and `0x1574` read 0 in every
  following record; whether the game clears it before the matcher reads it
  is not measured. (The snap branch and `0x2e`'s stick branches are now
  recorded: section 9.)
- For the recorded surfer only rows 9, 10 and 11 can start `0x5f`: its
  list (exe `.data`, TRICK.md 2.2) holds no other of rows 9..`0x10`. The
  matcher gates them on the full byte `0x1574` and then the unlock test
  (TRICK.md 12.3, `0x4f167b..0x4f16c6`); plan 10's play switch skips the
  meter test only. After a match their third key is not consumed in the
  recorded sessions but one (TRICK.md 12.2: the byte read for row 10 is
  `0x4d`; for rows 9 and 11 it comes from the player's address, a pressable
  key only for row 9 in one recorded session), so the first key's press
  stays in the ring.
- Face row 5 is never requested for the recorded surfer: row 3 comes
  before it in the list with the same type, flags and, in the shipped
  install, the same keys and window, and the matcher returns on the first
  match (TRICK.md 12.6; `check_trick.py`, group `rows`). `FUN_004cf440`'s
  request-5 branch (section 2) is dead for this surfer; nothing to port.
- The drop branch is recorded only with the marker moved (section 2); a
  drop with an unmodified marker (the body at or below marker `0x2b`'s z,
  or a zone outside the list) is not recorded. No riding start at
  Sebastian was below the marker (`plan7_face_seb_below` has no records).
- The snap threshold 0.342 (`0x6338ec`) is read in the binary; the
  recordings only bracket it: the lowest recorded snap dot that snapped is
  0.519 and the one that did not is 0.319 (`plan7_face_seb_up2`).
- `FUN_004d4890` steps the generator through the pointer `0x6ed9b8`. The
  wave's break rolls use the pointer `0x6edea8` (WAVE_TIMELINE.md). Both
  are stored at `0x50b973`/`0x50b979` from different registers (`EDI`,
  `EAX`) and at `0x50bf40`/`0x50bf48` from the same one (`ESI`). In a
  running session they differ: `0x6ed9b8` = `0x1d4bdf4`, `0x6edea8` =
  `0x1d4bdf8`, adjacent dwords, the same after a restart (measured live,
  L3 `rngpeek.py`, LIVE_NOTES.md plan-7 face section). `FUN_004d4890`
  writes only the dword its pointer names (`0x4d48a5`), so a face-trick
  draw does not change the wave's generator word (*inference* from the two
  measured pointers; no draw was seen in the 40 frames read, so that the
  pointers keep these values through a ride is not measured).
- That the node matrix read through `*(P+0xd24)+0x4c` is the `node2`
  region's matrix: *inference* (the pointers are equal, measured).
- `P+0x1968`, `P+0xde0`, `P+0x3c`: written here; other readers not traced.

## 11. Constants

| address | value | use |
|---|---|---|
| `0x6338ec` | 0.342 | the snap test (`0x2e`) |
| `0x633664` | 0.866 | the push test of `0x17`/`0x38`/`0x18`/`0x39` |
| `0x62e2b0` | 0.0 | the `0x17`/`0x38` exit test |
| `0x669f2c` | 0.5 | thrust factor base (`0x1a`, `0x3b`) |
| `0x62f8b0`, `0x62e328` | 1.5, 4.0 | its multipliers |
| `0x62e360` | 40.0 | the second-sound draw bound |
| `0x3dcccccd`, `0x3e4ccccd`, `0x3e99999a` | 0.1, 0.2, 0.3 | clip blends |
| `0xc1a80000`, `0x42000000`, `0x40a00000`, `0xc0c00000`, `0xc1200000` | -21, 32, 5, -6, -10 | push and momentum scales |
| `0x6e91e0`, `0x6e6814`, `0x6e7030` | Z, X, up | axes |

## 12. Headline figures: what comes from where

One line per figure: inputs from record N; inputs from record N+1; the
script (`tools/compare/checks/facetrick/check_facetrick.py`, all
recordings).

- dispatch 1153/1153: N's matcher object, trick words, state, base, zone,
  body z, node rows, `e`, track; N+1's stick, buttons, h, markers (the
  step's own), and N+1's state only to skip frames another family
  pre-empts (none here); group dispatch.
- 102 entries in the state `0x2e` picks (31 snaps, 20 with the stick
  held), 32 drops: same inputs; group dispatch.
- negative 220937: N's words and matcher; N+1's inputs; group negative.
- arms 6098/6098: N's family state, base, clip ids, track 0
  (`FUN_004cd070`), momentum, mass, node rows, zone; N+1's inputs; the
  state after a chain out of the family is N+1's (ORACLE-FED, scored only
  as "not a family state"); 3 pairs pre-empted by `0x24`, read from N+1
  (ORACLE-FED); group arms.
- freerun 404/404 clean, 102/102 entries and 40/40 exits on the recorded
  frame: the trial's first live record; per frame the other families'
  words, state while outside the family, physics (zone, body, node) from
  record k (RECORD-FED); the clip length from the recording (RECORD-FED);
  N+1's inputs; N+1's state after a chain out (ORACLE-FED); group freerun.
  Outside the family the run re-reads state, base, clips, maneuver, `0x50`,
  `0x3c` and `0x15c8` from record k (RECORD-FED, `check_facetrick.py`
  freerun loop), so each entry is in effect seeded from its own record;
  the frames another family pre-empts (`0x24`, `0xe`, `0x58` exits of the
  prologue) and crashes (mode 3) are found from N+1's state and mode
  (ORACLE-FED, `pre_empted`). The free run therefore
  tests the family's own frames, not the states before an entry: the
  port's Session test must produce zone, body z against marker `0x2b`,
  node rows 0 and 2, `e`, the clip lengths and the pre-entry states
  itself.
- FITTED values: none.
