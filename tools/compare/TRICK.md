# The trick input and state 1: `FUN_004f1c30`, `FUN_004f1b40`, `FUN_004c8e40`, `FUN_004d6620`

A trick is asked for with a button and a stick direction. The game turns the
keys into a trick id with a matcher that runs every frame before the state
machine. The id goes to the player as a request (`trick_request` `0x181c`,
`trick_pending` `0x1827`). The air arms `0xb`/`0xc` turn a pending request
into state 1, the trick state of mode 6. This account has:

- the matcher `FUN_004f1c30` and its parts (section 2);
- the trick table it reads, and where its keys come from (section 3);
- the flush of the matcher, and every store of the request words outside
  the matcher in modes 5 and 6, at the transitions and at the mode-2 flush
  sites; the writers inside the mode-2 and mode-7 arms are named and left
  out of scope (section 4);
- the entry into state 1 (section 5), the state-1 arm (section 6) and its
  exits (section 7), with the touchdown of LANDING.md 3-4.

Sources: `kspsOLD.exe`, through the Ghidra export in `captures/re/`
(`FUN_004f1c30`, `FUN_004f1210`, `FUN_004f1100`, `FUN_004f1190`,
`FUN_004f15c0`, `FUN_004f13d0`, `FUN_004f1450`, `FUN_004f1370`,
`FUN_004f14a0`, `FUN_004f1b40`, `FUN_004c8e40`, `FUN_004f1000`,
`FUN_004f10a0`, `FUN_00502a50`, `FUN_00502680`, `FUN_00513730`,
`FUN_004d6620`, `FUN_004d6380`, `FUN_004c8e80`, `FUN_004c8ef0`,
`FUN_004c8f00`, `FUN_004c8f10`, `FUN_004cd020`, `FUN_004cd070`,
`FUN_004cd150`, `FUN_004cf440`, `FUN_004cbf80`, the `0x11`/`0x5e` arm
`FUN_004d48d0` and the mode-2 arm `FUN_004cf580` at the sites named, their
disassembly), and the recordings. The checks are
`tools/compare/checks/trick/trick_model.py` and `check_trick.py`
(section 10). Addresses are virtual addresses in `kspsOLD.exe`. `P` is the
player object. **`T` is the matcher object `P+0xe2c`**; `T+x` is `P+0xe2c+x`.
Offsets with no prefix are `P+`.

Every statement is **measured** (read in the binary, or reproduced by a named
script on named recordings) unless it is marked *inference*.

## 1. Where it runs

- The player update `FUN_004cc400` calls `FUN_004f1c30(h)` with
  `ECX = P+0xe2c` at `0x4cc4de`, **unless the mode `0x34` is 3, 8, 4 or 1**
  (`0x4cc4c4..0x4cc4d5`). It runs after the idle timer and before the state
  machine `FUN_004d6f30(h)` (PRIMER frame order). The mode tested is the one
  the previous frame left (record N's).
- The idle timer just before it reads `P+0x1001` = `T+0x1d5` ("a trick key is
  down"): when set, the idle clock `0x18e0` is zeroed instead of advanced.
  That byte is the previous frame's (the matcher clears and sets it after).
- `FUN_004f1c30` (`0x4f1c30..0x4f1c7b`), in order:
  1. `T+0x1d4 := 0`, `T+0x1d5 := 0`;
  2. `FUN_004f1210`: read the keys, append the changes to the event ring
     (2.1);
  3. `FUN_004f15c0`: match the event ring against the surfer's trick list;
     queue at most one trick (2.2, 2.3);
  4. `FUN_004f1b40`: take at most one trick off the queue and request it
     (2.4);
  5. clock `T+0x1b4 += h` (float32, `0x4f1c54..0x4f1c66`): events of this
     frame carry the clock **before** the add;
  6. when `T+0x1d4` is set: `T+0x1cc := -1` (`0x4f1c6e`).
- The object is built by `FUN_004f1000` (called from `FUN_004c91b0`): all
  zero, scale `T+0x1d0 := 0x3c888889` (1/60), `T+0x1cc := -1`, `T+0x1d8 :=
  P`. In every recorded pair `T+0x1d8 = *(P+0xd2c)` and the scale is
  1/60 (`check_trick.py`, group matcher).

## 2. The matcher

### 2.0 The object `T = P+0xe2c`

| `T+` | `P+` | what |
|---|---|---|
| `0x000` | `0xe2c` | event ring, 32 x 8 bytes: key u8, down u8, 2 bytes not written, time f32 (`+4`) |
| `0x100` | `0xf2c` | queue, 10 x 16 bytes: row pointer (`0x66c8e0 + id*0x58`), key u8 (`+4`), time f32 (`+8`), queued-at f32 (`+0xc`) |
| `0x1a0 + key` | `0xfcc + key` | the last value seen for each key 1..`0x10` |
| `0x1b4` | `0xfe0` | clock f32 |
| `0x1b8` | `0xfe4` | queue count (max 10) |
| `0x1bc` | `0xfe8` | queue head (mod 10) |
| `0x1c0` | `0xfec` | next event slot (mod 32); the newest event is `index - 1` |
| `0x1c4` | `0xff0` | hold time f32 (the trick button's press time) |
| `0x1c8` | `0xff4` | hold key u8 (the trick button) |
| `0x1cc` | `0xff8` | the id queued last (-1: none) |
| `0x1d0` | `0xffc` | window scale f32 (1/60) |
| `0x1d4` | `0x1000` | "a row was accepted this frame" |
| `0x1d5` | `0x1001` | "a key is down this frame" |
| `0x1d8` | `0x1004` | the player |

The keys (names from the strings of `FUN_00502680`, `0x502680..`): 1 `PAD_U`,
2 `PAD_D`, 3 `PAD_L`, 4 `PAD_R`, 5 `PAD_UL`, 6 `PAD_UR`, 7 `PAD_DL`, 8
`PAD_DR`, 9 `PAD_CIRCLE`, 10 `PAD_CROSS`, `0xb` `PAD_TRIANGLE`, `0xc`
`PAD_SQUARE`, `0xd..0x10` `PAD_L1`, `PAD_L2`, `PAD_R1`, `PAD_R2`; `0xff`
`PAD_NONE`, `0x11` `PAD_RELEASE`, `0x12` `PAD_LAUNCH`. Keys `0x11`, `0x12`
and `0xff` are never written to the ring (2.1), so a row that needs one never
matches.

### 2.1 Reading the keys: `FUN_004f1210`

1. `d = FUN_004f1100()`, the stick direction:
   - action `0xc2` (control 3, `stick_y`, Up = -1): `< -0.4` sets bit 1,
     `> 0.4` bit 2;
   - action `0xc3` (control 2, `stick_x`, Left = -1): `< -0.4` sets bit 4,
     `> 0.4` bit 8;
   - `d` = dword table `0x66c7a0[bits]` = (0, U, D, D, L, UL, DL, DL, R, UR,
     DR, DR, R, UR, DR, DR). The thresholds are `0x637500` (-0.4) and
     `0x62f8e8` (0.4), compared on the x87 against float32.
2. `FUN_004f1190(k, d == k)` for k = 1..8.
3. `FUN_004f1190(9, action 0xb9 != 0)`, `(0xc, 0xbb)`, `(0xb, 0xba)`,
   `(10, 0xb8)`, then `FUN_004f1190(k, 0)` for k = `0xd..0x10`.
   `FUN_00513730` registers the actions on device 1 (`0x51382b..0x51385b`):
   `0xb8` control `0x0a` (J), `0xb9` `0x0b` (G), `0xba` `0x0e` (F), `0xbb`
   `0x0d` (C). So **G is CIRCLE, C is SQUARE, F is TRIANGLE, J is CROSS**;
   the recordings' `buttons` bits are F 0, J 1, G 2, C 3.

`FUN_004f1190(k, v)`: when `v`, `T+0x1d5 := 1`. When `T+0x1a0+k != v`:
store `v` there, write the event `(k, v, clock)` at slot `T+0x1c0`, and
advance the slot mod 32. A key that does not change writes nothing.

### 2.2 Matching: `FUN_004f15c0` (`0x4f15c0..0x4f1b3c`)

**The list.** With the byte `*(0x71bea8)+0x5d` clear, the rows tried are the
70 ids of the surfer's list, in order: dword `0x66a34c + 4 (163 s + j)`,
j = 0..69, where `s = *(*(0x71bff4) + 0x294 + 4 P[0x1594])`. The list is
the surfer table's field `+0x14` (the table of SESSION_START.md 2, stride
`0x28c` = 163 dwords); it is static `.data`. With the byte set, the rows
tried are table rows 0..`0x5e` in order (95). That `s` equals `P+0x1598`
(the surfer index, 3 in every recording) is *inference*; the two rows the
recordings request are in surfer 3's list, and no recorded frame offered a
second row with the same keys, so the order was not tested.

**Each row, in list order** (`R` = row `0x66c8e0 + id*0x58`; `flags` =
`R+0xc`, `type` = `R+0x18`, keys `k1 k2 k3` = `R+0x1c..0x1e`):

1. Flags bit 7 (the byte `R+0xc` negative): skip unless `FUN_004f6e00`
   (byte `0x1574`, `stat_bonus_on`) is set **and** `FUN_00561e60(s, id, 0)`
   is true (an unlock test on `0x7100bc`, not traced). With the cheat byte
   set only `FUN_004f6e00` is asked.
2. Skip when `k1 == 0xff` or `flags & 0x400`.
3. Type gates (`0x4f16fb..0x4f17c3`), with `air` = `0x454`:
   - type 6: needs `air` and `0x462`;
   - type 4: needs `*(*(P+0xd2c)+0x34) == 7` (P's mode is the tube);
     every other type needs it `!= 7`;
   - type 1: needs state `0xd` or `0xe`, or `air`, or `0xd78 != 0`;
   - types 8, 4, 5: need `air` clear; types 0, 9: need `air` set.
4. Two keys when `k3 == 0xff`: `A = k1`, `B = k2`. Three keys otherwise:
   `A = k2`, `B = k3`, `C = k1`.
5. `W = float32(int(R+0x50) * T+0x1d0)` (`0x4f1811..0x4f1835`), the
   window in seconds. `s0` = the newest event slot.
6. **Direction + button** (two keys, `1 <= A <= 8`, B not a direction):
   - `e1` = the newest press in the window, `e2` the press before it
     (`FUN_004f13d0`, 2.5). No `e1`: next row.
   - When there are two presses: `e1 = A` and `e2 = B`, or `e2 = A` and
     `e1 = B`, matches. The time is B's press time.
   - When only `e1` is in the window: the stick **now** (`FUN_004f1100`)
     must be A. Then `e1 = B` matches, with B's press time. So a direction
     held from before the window still counts, as long as it is held.
   - Else, for a row with flags bit 1 only: B is the hold key `T+0x1c8` and
     still held (`FUN_004f1370`): matches with time = the clock.
   - Unless flags `0x10` or `0x02` is set, the matched presses are consumed
     (`FUN_004f1450`, key byte := 0): A then B.
7. **Every other row** (two buttons, two directions, or three keys):
   - `e1` = the newest press in the window. **No `e1` ends the whole search**
     (`0x4f19c0` jumps to the return, not to the next row).
   - `e2` = the press before it. Needs `e2 = A` and `e1 = B` (this order
     only). Time = `e1`'s.
   - Three keys: the press before `e2` must be C.
   - Unless flags `0x10`/`0x02`: consume A, then B; for a three-key row,
     then the key byte at `[esp + 0x48 + 4 id]` (`0x4f1a99..0x4f1a9d`).
     That is the saved-key array indexed by the **row id**, not by 0: a game
     bug. For id 0 it is C; for any other id it is a stale stack byte, so C
     is normally left in the ring (*inference* for which byte it is).
8. A match calls `FUN_004f14a0(R, B, time)` and **returns**: at most one row
   per frame.

### 2.3 Queueing: `FUN_004f14a0`

- Refused when the queue holds 10, or when flags `0x10` is set and the id
  equals `T+0x1cc`.
- Otherwise `T+0x1d4 := 1`, then:
  - flags bit 1: `0x1924 := id`, `0x1928 := clip`, `0x192c := clip2`,
    `T+0x1c4 := time`, `T+0x1c8 := B`; no queue entry;
  - flags bit 2 with zone `0xdb4 == 9` and state `!= 0x4f`:
    `FUN_004da580(id, clip, clip2)` (the tube; not traced), `T+0x1c4`,
    `T+0x1c8`; no queue entry;
  - any other nonzero flags: slot `(head + count) % 10` := (row, B, time,
    clock); count += 1; `T+0x1cc := id`.
- Because `FUN_004f1c30` sets `T+0x1cc := -1` at the end of every frame that
  accepted a row, the "not twice" guard of flags `0x10` holds within one
  frame only. **A flag-`0x10` row that stays in its window is queued again
  every frame**: the first recorded press of `trick_cup` queued the same
  row on 5 frames in a row (records 14..18).

### 2.4 Taking one trick: `FUN_004f1b40` and `FUN_004c8e40`

`FUN_004f1b40` (`0x4f1b40..0x4f1c2c`):

1. When the count is nonzero and `trick_flag20` `0x15d8` is clear:
   - when `clock - queued_at < 3.0` (`0x62e2fc`):
     - `T+0x1c8 := key`, `T+0x1c4 := time` (the hold);
     - every event that is a press with a key other than the hold key is
       cleared (key and down := 0);
     - when the row's flags have `0x20`: `0x15d8 := 1` (`0x4f1bec`);
     - `FUN_004c8e40(id)`;
   - head `:= (head + 1) % 10`, count -= 1 (also for a stale entry).
2. While `0x15d8` is set the queue is not drained.

`FUN_004c8e40(id)` (`0x4c8e40`): when `id != trick_current 0x1814`:
`0x181c := id`, `0x1827 := 1`, `0x1825 := (row flags >> 4) & 1` (the loop
flag). A request for the trick already running is dropped.

### 2.5 Helpers

- `FUN_004f13d0(start, skip, W, stop, 0)`: walk the ring backwards from
  `start - skip`. For each event whose key byte is nonzero: when
  `W < clock - time` return -1; when it is a press return its slot. Stop
  with -1 on coming back to `stop`. Cleared (consumed) events are invisible,
  and so cannot end the walk.
- `FUN_004f1450(key, 1)`: the newest press of `key` (slots `index-1` down to
  `index+1`) loses its key byte.
- `FUN_004f1370()`: with a hold key, true when no release event of that key
  is newer than the hold time; false with no hold key (`0x4f1379`). The
  flush zeroes the hold key, so after a flush it returns false; the
  release exit (6 step 3) also needs a nonzero hold key, so it cannot fire
  until a dequeue sets the hold again.

## 3. The trick table

- 95 rows at `0x66c8e0`, stride `0x58` (`FUN_00502a50` loops to
  `0x66e9d8`). From the exe: `+0` id (= the row index), `+4` clip, `+8`
  clip2, `+0xc` flags, `+0x10`, `+0x14`, `+0x18` type.
- **The keys and the window are install data.** `FUN_00502a50` (called from
  `FUN_0050b730`) reads `trickdata.dat` (`0x679054`) through the archive
  reader `FUN_004a5640`; it is `TRICKDATA.DAT` in `SYSTEM.ST2`, 95 lines.
  Each line is parsed with `"%[^,], %[^,], %[^,], %d, %d, "` (`0x679034`)
  into three 16-byte strings at `+0x1f`, `+0x2f`, `+0x3f` and two ints at
  `+0x50` (the window, in frames of the scale) and `+0x54` (*inference*:
  the score). `FUN_00502680` then maps each string to its key code
  (2.0) at `+0x1c`, `+0x1d`, `+0x1e`; a string it does not know leaves the
  byte as the exe has it, 0. In the exe image these columns are all 0.
  `trick_model.table()` reads the file at run time; no value of it is in
  this repository.
- **Flags** (from the code that reads them): `0x80` meter and unlock (2.2
  step 1); `0x400` never matched; `0x02` hold row, no queue; `0x04` tube
  row in zone 9; `0x10` not consumed, not queued twice in one frame, and
  the loop flag `0x1825`; `0x20` sets `0x15d8` when taken (a landing in
  the trick crashes, LANDING.md 3 step 3; and the queue stalls).
- **Type** (2.2 step 3): 0 and 9 in the air, 8/4/5 on the face (4 in the
  tube), 6 held in the air with `0x462`, 1 in `0xd`/`0xe` or the air.
  State 1 tests type 6 (section 6).
- The exe columns state 1 uses: clip `+4`, clip2 `+8`, flags (loop), type.

## 4. Other writers: the flush and the request clears

### 4.1 The flush `FUN_004f10a0`

It zeroes the event key bytes (not the down bytes or the times), the queue
(row, key, time, queued-at), the hold key and time, the count, the head, the
event slot, `T+0x1d4` and `T+0x1d5`. It keeps the key states `T+0x1a0..`,
the clock, `T+0x1cc` and the scale. A key held through a flush therefore
writes no new press until it is released and pressed again. Call sites:

| site | when | also |
|---|---|---|
| `0x4cf5e3` | mode-2 arm, first pass: `P+0x38 != P+0x34` (`0x4cf5c2..0x4cf5ca`) and base `P+0x30 != 0x11` (`0x4cf5d7`) | `0x15d8 := 0`, `0x1827 := 0` |
| `0x4cfa94` | mode-2 arm, the F-release jump sets `0xe` with `0xd14 != 2` | `0x1924 := -1`; `FUN_004cd4a0` at `0x4cfa89` (below) |
| `0x4d0011` | mode-2 state 2, clip ended, not to `0x56` | then `0x4a` |
| `0x4d4ede` | `0x12` first pass, after the launch `FUN_004af8d0` | `FUN_004c8f10` at `0x4d4f58` (every path joins at `0x4d4f41`) |
| `0x4d52db` | `0x25` first pass | `FUN_004c8f10` |
| `0x4d5644` | `0x11` arm, the landing path through control `0xcf` (`0x4d55d5..0x4d5628`) | `0x1878`, `0x184c := 0`, `0x1924 := -1`, `FUN_004c8f10` (`0x4d564b`), base `:= 0x11`, `FUN_004cd4a0` (`0x4d5681`) |
| `0x4d5906`, `0x4d5a1d` | `0x5e` arm, its exits to `0x4a` mode 2 | `FUN_004c8f10` at `0x4d590d`, `0x4d5a24` |
| `0x4cc1c8` | tail of `FUN_004cbf80` (the respawn and session reset; callers `FUN_004ae080`, `FUN_004ca590`, `FUN_004b2480`, `FUN_00514420`) | `FUN_004c8f10` |

The `0x11` arm's other exit, the face-trick landing at `0x4d5513` (when
`0x1827` is set and `FUN_004cf440` is true: `0x1827 := 1`, state `0x4a`,
mode 2, base `0x11`), jumps to `0x4d5b17` past the flush, and the mode-2
first pass then skips it too because base is `0x11`.

`FUN_004cd4a0` (the landing into `0xe`; callers `0x4cfa89` and `0x4d5681`)
stores, whatever its branches: `0x1814 := 0x40` (`0x4cd6c6`), state `0xe`,
`0x1827 := 0` (`0x4cd832`), `0x15d8 := 0` (`0x4cd838`). With `0x1814 =
0x40`, `FUN_004c8e40` drops a request for id `0x40` until something writes
`0x1814` again (in the recordings, mode 2's `FUN_004c8f00` calls; out of
scope, 4.2).

`FUN_004cf440`:
requests 3, 4, 6, 7, 8 return true (and `0x1913 := 1`) only when the zone
`0xdb4` is one of 3, 5, 6, 9, 0xa, 0xb, 0xc, 0xd, 0xe and the float at
`*(P+0x374)+0x28` exceeds the one at `FUN_005c2470(0x2b)+8`; otherwise
they clear `0x1827` and `0x15d8` and return false; requests 9..0x10 clear
`0x1827` and return true; request 5 and the rest return false untouched.
None of this was recorded.

As rules on the frame N -> N+1 (`check_trick.py`, `flush_sites`):

| rule | from record N | from N+1 (ORACLE-FED) | site |
|---|---|---|---|
| R1a | mode 6, state `0x12`/`0x25`, base `!=` state (a first pass not yet run: the `0x57` arm sets state `0x12`, mode 6, and the `0x12` arm first runs next frame) | | `0x4d4ede`/`0x4d52db` |
| R1b | state `!= 0x57` | state `0x12`/`0x25`, `!=` N's | same, chained in the frame (from mode 5's `0x1d`/`0x23`/`0x2f`/`0x3e`, from `0x4a`) |
| R2 | mode 2, `mode_copy != 2`, base `!= 0x11` | | `0x4cf5e3` |
| R3 | state `0x11` | state `!= 0x11`, except: `0x4a` with `0x1827 = 1` and base `0x11` (the `0x4d5513` path); and `0x54` (a crash in the board update) flushes only with base `!= 0x11`. `0x4a` with base `0x4a` is the clip-end exit; every other target is the landing path | `0x4d5644`, or the clip-end exit `0x4d56f5` (state and base `0x4a`, mode 2) and then `0x4cf5e3` |
| R4 | mode 2, state `!= 0xe`, `0xd14 != 2` | state `0xe` | `0x4cfa94` |
| R5 | mode 2, state 2 | state `0x4a` | `0x4d0011` |
| R6 | state `0x5e` | state `0x4a` | `0x4d5906`/`0x4d5a1d` |
| R7 | mode 3 | mode 4 | `0x4cc1c8` |

No flush: the mode-6 chains `0x59`/`0xb` -> `0x11` -> `0x57` in one frame
(the `0x11` arm sets base `0x11` at `0x4d551e`, its zone-0/7 exit at
`0x4d56ac` sets `0x57`, mode 2, and the mode-2 first pass skips the flush
for base `0x11`). The `0x11` exits that flush are the landing path at
`0x4d5644` and the clip-end exit at `0x4d56f5` (base `0x4a`, so the mode-2
first pass flushes); a crash from `0x11` with base still `0x11` took
neither. **`0x11` -> `0x57` is not decided by the record.** The zone-0/7
exit `0x4d56ac` sets `0x57` with no flush and no store; the landing path
`0x4d5644` flushes, runs `FUN_004c8f10` and `FUN_004cd4a0` (state `0xe`),
and a mode-2 arm can then reach `0x57` through `FUN_004cdc80` in the same
frame (*inference*). No recorded word tells them apart (base, `0x1814`,
`0x1844`, `0x1878`, `0x1924` are the same at N+1 for both). The checker
treats `0x11` at record N -> `0x57` as the landing path (one frame,
flushed) and the in-frame chains `0x59`/`0xb` -> `0x11` -> `0x57` as the
zone exit (17 frames: 12 from `0x59`, 5 from `0xb`; no flush, no store):
a rule chosen on 18 frames (`check_trick.py`, flush-rule), ORACLE-FED. The port must not use it; it ports the `0x11` arm. R3's
`0x54` split by base is ORACLE-FED and chosen on the recordings
(`check_trick.py`, flush-rule: 84 frames with base `0x11` kept the
matcher, 2 with base `0x4a` flushed it), with the paths above as the
explanation.

Measured (`check_trick.py`, groups matcher and flush-rule, 128
recordings): the matcher object is bit-equal on all 453270 pairs; 2683
pairs pass a flush site (R1a 524, R1b 694, R2 475, R3 426, R4 77, R5 260,
R6 8, R7 220; a pair can pass two). R1a and R2 read record N only; the
others read N+1's state, mode or base (ORACLE-FED, section 9).

### 4.2 Stores of the request words outside the matcher

The stores below are every store of the five request words (`0x1814`,
`0x1818`, `0x181c`, `0x1827`, `0x15d8`) in modes 5 and 6, at the mode-2
sites of 4.1, and at the transitions between modes. Inside mode 2 and
mode 7 other writers exist and are **out of scope** here: 16 calls of
`FUN_004c8f00` in the mode-2 arm `FUN_004cf580`, `FUN_004c8e80` from mode-2
states (`0x1818`), `FUN_004d61a0`, `FUN_004cdd00`, `FUN_004da5f0`,
`FUN_004ed3e0`.

- `FUN_004c8f10`: `0x15d8`, `0x1827 := 0`; `0x181c`, `0x1814`, `0x1818 :=
  -1`. Called by the `0x12` first pass (`0x4d4f58`), the `0x25` first pass,
  both `0x5e` exits (`0x4d590d`, `0x4d5a24`), the `0x11` site above, the crashes
  `FUN_004b0520` and `FUN_004b0c10`, `FUN_004cbf80` (so the respawn
  `0x54` -> `0x4`, mode 3 -> 4, clears them), `FUN_004c91b0`.
- `FUN_004c8f00`: `0x1814`, `0x1818 := -1`. Called by state 1's exits to
  `0xb`, `FUN_004cdc80` (`0x57`), and the `0x58` entry.
- `FUN_004cd4a0` (4.1): `0x1814 := 0x40`, `0x1827`, `0x15d8 := 0`; at the
  F-release jump (`0x4cfa89`) and the `0x11` landing path (`0x4d5681`).
- `FUN_004cdc80` (sets `0x57`; `0x1827`, `0x15d8 := 0`, `FUN_004c8f00`) is
  called only by the mode-2 arm (`0x4cfd39`) and the mode-5 arm
  (`0x4ce93f`). The `0x11` arm's zone-0/7 exit sets `0x57` itself
  (`0x4d56b8`) with none of these stores.
- `0x1827 := 0` (with `0x15d8 := 0` unless noted): the mode-2 prologue's
  first pass (`0x4cf5ef`); `FUN_004cdc80`, the `0x57` set (`0x4cdce0`); the
  `0x58` entry (`0x4cfdb7`, FLIP.md 2); the `0x1a04` exit to `0x24`
  (`0x4cfdf5`); the duck dive `0x47` taking request `0x15` (`0x4cfb36`,
  `0x15d8` not touched; then `0x48`); `FUN_004cf440` (4.1: requests 9..0x10
  always, 3, 4, 6, 7, 8 always, with `0x15d8` too when it returns false),
  called by the `0x11` arm at `0x4d5525` (which then sets `0x1827` back to 1
  when it returned true) and by mode 2; mode 5's first pass (`0x4ce90e`,
  with `0x460`, `0x45f`, `0x461`); the mode-6 prologue for trick `0x27`
  (FLIP.md 1, `0x19c8`); state 1 when it starts a clip.
- `0x15d8 := 0` alone: the `0xb`/`0xc` landing exit (`0x4d65cb`), the
  `0x59` exit to `0x11` when airborne is clear (`0x4d4e3e`), and state 1's
  exits to `0x11` and to `0xb` (`0x4d6a68`).
- The driver `FUN_004d6f30` clears `0x1824`, `0x1828` (and done) at the start
  of every frame (`0x4d6f5d`, `0x4d6f64`).

Mode 2 also reads `0x181c` in several arms (ground tricks, `0x4d1ccf`,
`0x4d1d73`, `0x4d1ed3`, `0x4d44b3..0x4d4510`); they are not part of this
account.

## 5. The entry into state 1

Only `FUN_004d6380`, the `0xb`/`0xc` arm, sets state 1 (`0x4d65b4`; FLIP.md
1). After its clip, steering and spin inputs (FLIP.md 3.3 steps 1-5), and
only while airborne:

- when `0x1827` is set and `0x461` is clear (`0x4d659e..0x4d65bb`):
  `0x19b4 := 0`, state 1, `0x1f0 := 1`, done := 0. The state-1 arm runs in
  the same frame.

So a request made in `0x12` or `0x25` waits:

- **from `0x25`**: until the `0x25` clip ends; the arm goes to `0xc`, and
  `0xc` takes the request in the same frame (`trick_cup`: the button and
  stick press at record 14, state 1 at record 37, the frame the `0x25`
  clip ended);
- **from `0x12`**: until `FUN_004cd150` says the `0x12` clip's blend is
  done (0.1 s); the arm goes to `0xb`, which takes it (`trick12_gdown`:
  the press at record 14, state 1 at record 19);
- in `0xb`/`0xc`: at once.

The auto-yaw (`0x1878`, type 4) does not block it: in `trick12_gdown` every
trial entered state 1 with `0x1878 = 1` (records 19..47 of the first trial).

The request survives the wait because nothing in `0x12`/`0x25` clears it
after their first pass (the `0x25` first pass's `FUN_004c8f10` runs before
the press can arrive in these recordings). The mode-6 prologue clears it
only for trick `0x27`.

## 6. State 1: `FUN_004d6620(h)` (`0x4d6620..0x4d6ad7`)

1. done `:= 1`; base `:= state` (1); `0x1828 := 1`; `0x19b4 += h`. When
   `0x19c8` is set: `0x1960 := 0`, `0x462 := 1`.
2. **Start the trick clip** when `0x1827` is set and one of: `0x1f0` set,
   `0x1e8 > 0.5` (`0x669ff4`), `0x1e8 < 0.07` (`0x669ffc`)
   (`0x4d6667..0x4d66a5`; with `0x1e8` in `[0.07, 0.5]` a new request
   waits):
   - `0x1f0 := 0`;
   - clip `= R+4`, clip2 `= R+8` of row `0x181c`; with the stance byte
     `0x1dc` set, clip `0xb7 <-> 0xb8` and clip2 `9 <-> 0x1e`;
   - `FUN_004ccc70(clip, 0.2, 0x1825, 0, 0)`, `FUN_004ccdf0(clip2, 0.2,
     0x1825, 0)`;
   - `0x1826 := 0x1825`; `0x1820 := 0x181c`; `0x1814 := 0x181c`
     (`FUN_004c8ef0`); `0x1827 := 0`; `0x1e8 := 0`.
3. **The release exit** (`0x4d6767..0x4d67b9`): when `0x1826` is set, the
   hold key `P+0xff4` (= `T+0x1c8`) is nonzero, `FUN_004f1370` is false (the
   button was released), `FUN_004cd150` is true (the clip's blend is done)
   and `0x19b4 >= 0.5`: state `0xb`, `FUN_004c8f00`, done `:= 0`. **The
   pass goes on** (no jump to the end, `0x4d67b9` falls to `0x4d67c0`):
   steps 4-6 still run, with state `0xb` and `0x1814 = 0x1818 = -1`.
   Since `0x1826` stays set, step 5's last block runs when `0x1e8 > 0.07`:
   `FUN_004c8e80` does nothing (`0x1818 == 0x1814`), and `FUN_004f4570(3,
   h, 0)` is called with `0x1814 == 0x1818 == -1` (`0x4d6a34..0x4d6a53`).
4. When airborne is clear: state `0x11`, done `:= 0`, `0x15d8 := 0`; go to
   step 6.
5. Otherwise (`0x4d67ce..0x4d6a58`):
   - `held = (row 0x1814).type == 6`. After the release exit `0x1814` is
     -1, so the dword read is `0x66c8a0`, before the table (0x3f800000 in
     the image: not 6).
   - With `held`: `0x1878 := 0`, `0x184c := 0`, and **no** spin inputs
     and **no** steering this pass.
   - Without `held`: when `stick_x != 0` and `0x1858 == 4`, the same
     cancel; then the `0xbf`/`0xbc` spin inputs as in FLIP.md 3.3 (an
     `0xbc` start skips the steering); then `FUN_004cdb30(h)` when
     `0x1878` is clear.
   - When `0x1826` is clear (a trick that ends with its clip):
     - when `FUN_004cd070` (the clip ended): `held` loops the clip: clip
       `R+4 + 2`, clip2 `R+8 + 2`, blend 0.3, looped, when the current clip
       `0x210` is `R+4 + 1` and the trick is `0x29`, `0x2c` or `0x2f`;
       else clip `R+4 + 1`, clip2 `R+8 + 1`, blend 0.3, looped unless the
       trick is `0x29`/`0x2c`/`0x2f`. Not `held`: state `0xb`,
       `FUN_004c8f00`, done `:= 0`, `0x15d8 := 0`.
     - else, when `FUN_004cd020() > 0.1` (`0x62e344`; time / end):
       `FUN_004c8e80`, `FUN_004c8ef0`.
   - When `0x1826` is set and `0x1e8 > 0.07`: `FUN_004c8e80`, and
     `FUN_004f4570(3, h, 0)` on `P+0x1008` (the score) when `0x1814 ==
     0x1818`.
6. Every pass: `0x1e4 += h`, `0x1e8 += h`; then, when the float at
   `0x669fe8` (1.0 in the image) is nonzero (`0x4d6a99..0x4d6aaa`) and
   `0x45e` is clear or `0x462` is set, `FUN_004d5bc0(0x462, h, 1)` (the
   flight orientation, AIR.md).

`FUN_004c8e80`: when `0x1818 != 0x1814`: `FUN_004f3fc0(0x1814)` (the score's
trick event), `0x1824 := 1`, `0x1818 := 0x1814`.

**`FUN_004cd150` is "the blend is done"**: it returns 0 only while track 0's
flag `0x800` is set and blend `+0x58` > elapsed `+0x5c`
(`0x4cd150..0x4cd179`). In the recordings the trick clip's blend (0.2)
ends 12 frames after the clip starts.

## 7. Exits

| from | condition (record N, the step's inputs) | to | same frame |
|---|---|---|---|
| `0xb`, `0xc` | airborne, `0x1827` set, `0x461` clear | 1 | the state-1 arm |
| 1 | `0x1826`, released, blend done, `0x19b4 >= 0.5` | `0xb` | rest of the state-1 pass, then the `0xb` arm (its first pass: clip `0x10e`/`0x10f`, FLIP.md 3.3) |
| 1 | airborne clear | `0x11` | the `0x11` arm (AIR.md) |
| 1 | `0x1826` clear, clip ended, not type 6 | `0xb` | the `0xb` arm |
| 1 | type 6, clip ended | 1 | the clip loops |
| 1 | the board update's landing test (LANDING.md 3, 4) | crash `0x54`, mode 3 | record N+1 |

The landing: the board update runs after the state machine. `0x1828 = 1`
whenever the state-1 arm ran this frame, so a touchdown in a frame where
the arm ran always takes the trick branch, also on the frame of the release
exit (the state is already `0xb`, but `0x1828` is 1; two such frames in
`plan6_air_*`, both crashed) of `FUN_004b19e0` (LANDING.md 3 step 3) or
`FUN_004b11f0` (LANDING.md 4 step 2): with `DAT_006ecfdc` 0 it writes the
crash code (`FUN_004b1520`) and returns 1, and the caller crashes
(`FUN_004b0520(code, 0)` with `0x462` clear). Measured: all 12 recorded
touchdowns in state 1 went to `0x54` (`check_trick.py`, group state1).
A flag-`0x20` trick sets `0x15d8` when taken (2.4); `0x15d8` is cleared by
every exit from state 1 and by the `0xb`/`0xc` landing exit, so a trick
that ends before the touchdown leaves a clean landing test. No recorded row
had flag `0x20`.

## 8. Fields read and written

| piece | reads | writes |
|---|---|---|
| `FUN_004f1c30` | mode `0x34`; inputs: actions `0xb8..0xbb`, `0xc2`, `0xc3`; `T+*` | `T+*` |
| `FUN_004f15c0` | `0x454`, `0x462`, mode, state, `0xd78`, `0x1574`, `0x1594`, `0xdb4`; the table; the surfer list | `T`; via `FUN_004f14a0`: `0x1924..0x192c` |
| `FUN_004f1b40` | `0x15d8`, `T+*` | `T+*`, `0x15d8` |
| `FUN_004c8e40` | `0x1814` | `0x181c`, `0x1827`, `0x1825` |
| `0xb`/`0xc` trick exit | `0x1827`, `0x461`, airborne | `0x19b4`, `0x2c`, `0x1f0`, `0x1844` |
| state 1 | `0x19c8`, `0x1827`, `0x1f0`, `0x1e8`, `0x181c`, `0x1dc`, `0x1825`, `0x1826`, `T+0x1c8` and the ring, track 0, `0x19b4`, airborne, `0x1814`, `0x1818`, stick_x, `0x1858`, `0x1878`, clip `0x210`, `0x45e`, `0x462` | `0x1844`, `0x30`, `0x1828`, `0x19b4`, `0x1960`, `0x462`, `0x1f0`, clip `0x210`/`0x216`, `0x1826`, `0x1820`, `0x1814`, `0x1827`, `0x1e8`, `0x1e4`, `0x2c`, `0x1818`, `0x1824`, `0x15d8`, `0x1878`, `0x184c`; steering and orientation as FLIP.md 3.3 |

Names for the new fields are in `field_map.d/trick.json`.

## 9. Reads outside the snapshot (ORACLE-FED) and play-time rules

The matcher and the arms read nothing from record N+1 except the step's own
inputs (stick, buttons, h). The checks take these from other families:

| read | where | checker input | play-time rule |
|---|---|---|---|
| which flush site the frame passes (R1b, R3-R7; R1a and R2 need only record N) | section 4.1 | N+1's state, mode, base, `0x1827` | the ported arms call `FUN_004f10a0` at the eight sites of 4.1, inside the arm that takes the transition |
| the stores of 4.2 (`0x12`/`0x25` first pass, `0x5e` exits, `FUN_004cd4a0`, the `0x59` exit, `0x57` via `FUN_004cdc80`, `0x58`, `0x24`, mode-5 first pass, crash, respawn) | section 4.2 | N+1's state, mode and base | the ported arms do the stores where the binary does |
| `0x12`/`0x25` handing over to `0xb`/`0xc` | entry | N+1's state | AIR.md's ported arms (clip end of `0x113`, blend of `0x10e`) |
| the touchdown | state 1 | N+1's mode (3) | the board update's contact test and LANDING.md's tests |
| `FUN_004cd150`, `FUN_004cd070`, `FUN_004cd020` | state 1 | record N's track 0 (timers region) | the ported animation controller (TAKEOFF.md 3.4) with the clip lengths from the install |
| the surfer list index `s` | matcher | `P+0x1598` | `P+0x1598` (*inference*, section 2.2) |
| the cheat byte `*(0x71bea8)+0x5d`, `FUN_00561e60` | matcher | 0 / true | 0; the unlock table is not traced (only reached with `0x1574` set) |

**The free-run** (`check_trick.py`, group freerun) carries the matcher
object and the trick words from each trial's first record, with the
recorded inputs only. It reads these from each record, because other
families write them: mode and `mode_copy`, base, airborne, `0x45d`,
`0x460..0x462`, `0xd6c`, `0xd78`, zone, stance, `0x1574`, `0x1598`,
`0x19c8`, `0x1e4`; the state outside `0xb`/`0xc`/1; the clip ids outside
state 1; which transition the frame takes (flush and clear sites, the
`0x12`/`0x25` hand-over, the touchdown). So the frame state 1 is
entered on comes from the record's hand-over, not from the model
(section 10, Results). It does not run the steering,
the spin controller, `FUN_004d5bc0` or the body, so it does not reproduce
`0xdd8`, `0xdbc`, the rows, position or momentum in state 1 (FLIP.md 3.3
and AIR.md have those). The state-1 clip's blend is modelled (time =
elapsed = the sum of h since the clip was set, blend 0.2); a trick whose
clip ends (`0x1826` clear) needs the clip length, which no recorded trick
did.

## 10. Verification and worked examples

### The recordings and the script

`python tools/compare/checks/trick/check_trick.py` (all recordings under
`captures/compare/` and `captures/compare/snap/`; at most 40 lines; detail
in `.superpowers/lane/trick_detail.txt`). State 1 is in
`plan6_land_seb_trick_cup` (a button with a stick direction, pressed in
`0x25`, 11 trials), `plan6_land_seb_trick12_gdown` (the same kind of press
in `0x12`, 6 trials),
`plan6_air_tre_1`, `plan6_air_ind_1/2`, `plan6_air_seb_1`,
`plan6_jturn_tre_1`, `plan6_lip_seb_1` (air.py's trick keys);
`plan6_land_seb_trick_g` (a button with no direction, 12 trials) has none. `fm_demo`,
`fm_demo2`, `fm_demo3` hold state 1 only in demo-flagged records (the
attract demo), which every group skips. No other recording has state 1.

### Results

`python tools/compare/checks/trick/check_trick.py` (128 recordings):

| group | result |
|---|---|
| matcher | 453270 / 453270 pairs bit-equal (floats included); 2683 pass a flush site (4.1) |
| reqwords | the five request words (`0x1814`, `0x1818`, `0x181c`, `0x1827`, `0x15d8`) at N+1 on every pair: 249475 / 249475 where no mode-2 or mode-7 arm runs in the frame; 363 misses in 203795 pairs where one does (their own writers, out of scope, 4.2). With `--ablate-stores` (the five stores added in review left out) 68 in-scope pairs miss, all at a `0x12` first pass (its `FUN_004c8f10`). The others show only in pairs where a mode-2 arm also runs: `FUN_004cd4a0`'s `0x1814 = 0x40` is in the records of state `0xe` (and `0x1818 = 0x40` after `FUN_004c8e80`); leaving out the `0x5e` and `0x59` stores changes no in-scope pair |
| press | 4683 frames append a key-down event; the row queued agrees with the record on all 4683 (41 queue a row, 4642 queue none); all 41 queued rows are requested (`0x181c`/`0x1827` at N+1), 8 distinct ids |
| entry | 52150 pairs in `0xb`/`0xc` (or `0x12`/`0x25` handing over): the state-1 arm ran at N+1 (`0x1828`) exactly when predicted, 38 times; the trick words agree on all 52150 |
| state1 | 904 pairs in state 1: next state right on all (866 stay, 14 to `0xb`, 24 crash `0x54`); the words of section 6 agree on all; no record in state 1 has `0x1827` set |
| freerun | the 29 trials of the three `plan6_land_seb_trick_*` files, 3450 frames from each trial's first record: every trial clean (matcher object, trick words, state 1/`0xb`/`0xc`); state 1 entered on the recorded frame in the 17 trials that enter, none in the 12 `trick_g` trials. Of the 17 entries, 7 happen on a `0x12`/`0x25` hand-over read from N+1 and 10 in a `0xb`/`0xc` state read from record N |

Mutation check (scratch, not committed): a window one frame shorter, or
the `0x19b4` release bound 0.45 instead of 0.5, each makes the matcher or
state1 group miss.

**What the free-run proves.** Carried from the trial's first record with
recorded stick, buttons and h: the matcher object every frame, the
request id and the frame it is made, the state-1 words and their timing
(`0x19b4`, `0x1e8`, `0x1f0`, `0x1814`..`0x1828`, the clip ids), the
release-exit frame, and the 12 `trick_g` non-entries. **It does not prove
any transition into state 1**: in every one of the 17 entries the frame is
set by the hand-over to `0xb`/`0xc`, which it reads from the record (N+1's
state in the 7 in-frame chains, record N's state in the other 10); the
model only adds that a pending request is taken on that frame. It also
reads every flush and store site from the transition (section 9).

What the free-run does not reproduce: it is not a body or steering model.
It takes the words other families own from each record (section 9 list),
so it does not reproduce `0xdd8`, `0xdbc`, the rows, position, momentum,
the spin controller, `FUN_004d5bc0`, or which transition the frame takes
outside states 1/`0xb`/`0xc` (the flush and clear sites read it), the
`0x12`/`0x25` hand-over or the touchdown. No recorded trick ended its clip
(all had the loop flag), so the clip-length path is not exercised.

### Worked examples (`check_trick.py --examples`; `h` = 1/60)

- `trick_cup` records 36 -> 37 (state `0x25` -> 1): the `0x25` clip
  ended (AIR.md, ORACLE-FED hand-over), the arm chained to `0xc`, which
  saw `0x1827` set (the request from the press at record 14, waiting since)
  and `0x461` clear: state 1, and the state-1 arm in the same frame
  started the row's clip with blend 0.2 and loop 1, `0x1814 := 0x181c`,
  `0x1827 := 0`, `0x1e8 := 0`, then `0x1e8 += h`.
- `trick12_gdown` records 18 -> 19 (state `0x12` -> 1): the `0x12` blend
  (0.1 s) was done, the arm chained to `0xb` and then to 1; at 19 `0x19b4 =
  0x1e8 = h` (0.016666668), `0x1818 = -1`.
- `trick12_gdown` records 23 -> 24: `0x1e8` passed 0.07 with `0x1826` set:
  `FUN_004c8e80` set `0x1818 := 0x1814` and the score event; `0x19b4 =
  0x1e8 = 0.1`.
- `trick12_gdown` records 47 -> 48 (1 -> `0xb`): the button was released,
  the blend done, `0x19b4 = 0.50000018 >= 0.5`: state `0xb`, `0x1814 =
  0x1818 = -1`, and the pass went on, reading the type of row -1
  (`0x66c8a0`, not 6).

## 11. For the port

- One family file (`engine/trick.rs`): the matcher as a struct mirroring
  `T` byte for byte (the snapshot seeds it), called where `FUN_004f1c30`
  is in the frame order, skipped in modes 1, 3, 4, 8, before the state
  machine. Keep float32 for the clock (`clock = f32(h + clock)`) and the
  window (`f32(int * scale)`); compare `W < clock - t` in f64 from the two
  f32 values (exact).
- Load `TRICKDATA.DAT` from `SYSTEM.ST2` at run time (like BEACHDATA.DAT),
  map the strings as `FUN_00502680` does; take the exe columns and the
  surfer lists from the image constants (or from the binary at run time).
  Nothing of the install file goes into tracked code or tests.
- Order matters: the matcher's surfer list order, the early return of 2.2
  step 7 when no press is in the window, one row per frame, one dequeue per
  frame, the dequeue's clearing of other presses, the -1 of `T+0x1cc` at
  the end of a matching frame.
- The flush at every site of 4.1 and the clears of 4.2: without the flush
  at the `0x12`/`0x25` first pass, a J press would sit in the ring. The
  mode-2 first pass keys on base `0x30`, so the `0x11` exits must set base
  as the binary does: `0x4d5644` flushes itself; the clip-end exit
  `0x4d56f5` sets base `0x4a`, so the mode-2 first pass flushes; the
  zone-0/7 exit `0x4d56ac` and the face-trick exit `0x4d5513` keep base
  `0x11` and nothing flushes. A crash from `0x11` flushes nothing of its
  own (`FUN_004b0520` calls `FUN_004c8f10` only).
- State 1 as section 6, with the release exit falling through, the row -1
  read after it (not type 6), and the type-6 pass skipping the steering.
- Session tests: `trick_in_air_enters_state_1` from each
  `plan6_land_seb_trick_*` trial start (state 1 on the recorded frame, the
  trick id, the exit frame; no entry in the `trick_g` trials), and a
  touchdown in state 1 crashes. **The free-run here does not prove the
  entry frame** (section 10, Results): the Session test must take, with no record read
  after the trial's first:
  - mode, base, `mode_copy`, airborne `0x454`, zone `0xdb4`, `0x45d`..`0x462`,
    `0xd6c`, `0xd78`, `0x19c8`, `0x1e4` from its own families (AIR.md,
    TAKEOFF.md, LANDING.md, FLIP.md);
  - the `0x12`/`0x25` -> `0xb`/`0xc` hand-over from AIR.md's ported arms,
    with the clip lengths read from the install at run time;
  - the flushes and the stores of 4.1/4.2 from the arms' own sites;
  - the touchdown from the ported board update (LANDING.md).

## 12. Not settled

- The surfer-list index `s` (`*(0x71bff4)+0x294+4 P[0x1594]`) equals
  `P+0x1598`: *inference*.
- `FUN_00561e60` (unlock) and the meter rows (flags `0x80`): not traced;
  `0x1574` was 0 at every recorded match.
- The three-key rows' third consume reads a stack byte (2.2 step 7): which
  byte for each id was not traced.
- Flags `0x02` and `0x04` rows (hold rows, tube rows, `FUN_004da580`): no
  row with them was taken in the recordings.
- Type-6 (held) tricks, the clip-ended exit and the `+1`/`+2` loops:
  binary only; no recorded trick had type 6 or a clip that ends.
- A second request while in state 1 restarts the clip only outside
  `0x1e8 in [0.07, 0.5]`: binary only; no record in state 1 has `0x1827` set
  in any `plan6_*` recording (`check_trick.py`, group state1: no "second request" count).
- `+0x54` of a row (the second int of TRICKDATA.DAT) is not read here
  (*inference*: the score).

## 13. Constants

| address | value | use |
|---|---|---|
| `0x637500`, `0x62f8e8` | -0.4, 0.4 | stick thresholds, `FUN_004f1100` |
| `0x66c7a0` | 16 dwords | stick bits -> direction key |
| `0x3c888889` | 1/60 | window scale `T+0x1d0` (`FUN_004f1000`) |
| `0x62e2fc` | 3.0 | a queued trick goes stale after 3 s |
| `0x66c8e0`, `0x58`, 95 | | trick table |
| `0x66a34c`, `0x28c`, 70 | | surfer trick lists |
| `0x669ff4` | 0.5 | `0x1e8` restart bound; `0x19b4` release bound |
| `0x669ffc` | 0.07 | `0x1e8` restart bound; `FUN_004c8e80` delay |
| `0x62e344` | 0.1 | `FUN_004cd020` bound |
| `0x3e4ccccd`, `0x3e99999a` | 0.2, 0.3 | blends of the trick clip and its loops |
| `0x669f48` | dword 1 | `FUN_004d5bc0`'s third argument |

## 14. Headline figures: what comes from where

One line per figure: inputs from record N; inputs from record N+1; the
script.

- matcher 453270/453270: N's matcher object and words (state, base, mode,
  copy, airborne, `0x462`, `0xd78`, zone, `0x1574`, `0x1598`, `0x15d8`,
  `0x1814`); N+1's stick, buttons, h, and for the flush sites R1b, R3-R7
  N+1's state/mode/base (ORACLE-FED); `check_trick.py` group matcher.
- flush sites 2683 (per rule): N's state, base, mode, copy, `0xd14`; N+1's
  state, mode, base (R1b, R3-R7); `check_trick.py` group flush-rule.
- reqwords 249475/249475 in scope: N's request words and the matcher;
  N+1's inputs, and N+1's state/mode/base to pick the store sites
  (ORACLE-FED); `check_trick.py` group reqwords (`--ablate-stores` for the
  control).
- press 4683 agree, 41 queued and requested: N's matcher object and words;
  N+1's stick, buttons, h (the request is compared with N+1's
  `0x181c`/`0x1827`/`0x1814`); `check_trick.py` group press.
- entry 52150/52150, 38 to state 1: N's state, `0x1827`, `0x461`,
  airborne, the trick words, track 0; N+1's state for the `0x12`/`0x25`
  hand-over (ORACLE-FED) and stick/buttons/h; scored on N+1's `0x1828`;
  `check_trick.py` group entry.
- state1 904/904 next state and words: N's state-1 words, track 0
  (`FUN_004cd150`/`FUN_004cd070`/`FUN_004cd020` from the timers region),
  hold key and ring; N+1's stick/buttons/h and mode 3 for the touchdown
  (ORACLE-FED); `check_trick.py` group state1.
- free-run 29/29 clean, 17/17 entries on the recorded frame (the entry
  frame is the hand-over: 7 from N+1's state, 10 from record N's state,
  so it is not a prediction of the transition), 12/12 non-entries: the trial's
  first record (matcher object, trick words); per frame the other
  families' words from record k (section 9) and N+1's stick, buttons, h,
  state/mode for the flush and clear sites, the hand-over and the
  touchdown (ORACLE-FED); the state-1 clip's time from the model, not the
  record; `check_trick.py` group freerun.
- FITTED values: none. The `0x54` split of R3 is a rule chosen on the
  recordings (4.1), not a fitted constant.
