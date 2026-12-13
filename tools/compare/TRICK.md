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
     is normally left in the ring. The byte is the low byte of the dword
     at `E - 0x28 + 4 id` (`E` = the entry ESP; 12.2, `stack_slots.py`).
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
  tube), 6 in the air with air assist `0x462` (12.1: no key is held; it
  lasts to the touchdown), 1 in `0xd`/`0xe` or the air. State 1 tests type
  6 (section 6).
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
   - `t6 = (row 0x1814).type == 6` (the air-assist type, 12.1; not a held
     key). After the release exit `0x1814` is
     -1, so the dword read is `0x66c8a0`, before the table (0x3f800000 in
     the image: not 6).
   - With `t6`: `0x1878 := 0`, `0x184c := 0`, and **no** spin inputs
     and **no** steering this pass.
   - Without `t6`: when `stick_x != 0` and `0x1858 == 4`, the same
     cancel; then the `0xbf`/`0xbc` spin inputs as in FLIP.md 3.3 (an
     `0xbc` start skips the steering); then `FUN_004cdb30(h)` when
     `0x1878` is clear.
   - When `0x1826` is clear (a trick that ends with its clip):
     - when `FUN_004cd070` (the clip ended): `t6` loops the clip: clip
       `R+4 + 2`, clip2 `R+8 + 2`, blend 0.3, looped, when the current clip
       `0x210` is `R+4 + 1` and the trick is `0x29`, `0x2c` or `0x2f`;
       else clip `R+4 + 1`, clip2 `R+8 + 1`, blend 0.3, looped unless the
       trick is `0x29`/`0x2c`/`0x2f`. Not `t6`: state `0xb`,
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
| 1 | type 6, clip ended | 1 | the clip loops; a type-6 row has loop flag 0 (flags `0x228`, `0x4c8e61..0x4c8e6e`), so the release exit never fires and the trick leaves state 1 only at the touchdown (12.1) |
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

`python tools/compare/checks/trick/check_trick.py` (128 recordings when
this table was written; the 140-recording figures of plan 10 are in
section 15: matcher 485126, flush 2752, reqwords 251657 in scope, press
5393 agree with 192 queued (154 seen at N+1), entry 52890, state1 and
freerun unchanged):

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

## 12. Plan 10: the leftovers of the trick input

Sources added for this section: the mode-6 arm `FUN_004d48d0` (its
prologue `0x4d48fe..0x4d4952`, the `0x12` case `0x4d4e4f..0x4d4e9e`, the
state switch `0x4d5b34`/`0x4d5b5c`), the launch `FUN_004af8d0`, the respawn
`FUN_004b0110`, `FUN_004f1c30`, `FUN_004f1210`, `FUN_004f1450`, the player
update `FUN_004cc3d0` (with its tail `FUN_004cc400`), the world update
`FUN_005279f0` up to its call at `0x52832e`, `FUN_004f6e00` and its ten
callers, `FUN_004cd070`, `FUN_004cd020`, the crashes `FUN_004b0520` and
`FUN_004b0c10`. Checks: `check_trick.py` (new groups `rows`, `third`,
`s1crash`, `need-L1`) and `stack_slots.py` (the stack read of 12.2, from the
Ghidra export). Statements are measured unless marked *inference*. Row ids
here are exe row indices; which rows have three keys and how long their
windows are is install data, which the checks read at run time and print
only as counts and ids.

### 12.1 Type 6: the air-assist tricks (no key is held)

Type 6 is not a "held key" trick. It is the trick type that the
air-assist switch opens, and it lasts until the touchdown whatever the keys
do.

1. **The gate** (2.2 step 3, `0x4f16fb..0x4f1720`): a type-6 row is tried
   only with airborne `0x454` and `0x462` (`air_assist`) both set.
2. **Who writes `0x462`.** Every byte store to `P+0x462` (or `M+0xf6`,
   `M = P+0x36c`) in the export: `:= 1` at `0x4d4e91` (the `0x12` arm),
   `0x4d63a2` (the `0xb`/`0xc` arm) and `0x4d6660` (state 1), each only
   when `0x19c8` is set; `:= 0` at the launch `FUN_004af8d0` (`0x4af8e4`,
   its first store) and the respawn `FUN_004b0110` (`0x4b0478`). Nothing
   else clears it, the landing included: once set, it holds until the next
   launch or respawn.
3. **Who writes `0x19c8`**: only the mode-6 prologue. Every mode-6 frame
   `0x19c8 := 0` (`0x4d490f`); then, when `0x1827` is set and `0x181c ==
   0x27` (`0x4d4917`): `0x19c8 := 1` when `0xd6c` (air clock) `< 0.4`
   (`0x669fec`, strict: `TEST AH,5; JP`), `0x461` clear, `0x45d` set and
   `0x460` clear (`0x4d4920..0x4d494b`); and **`0x1827 := 0` in every case**
   (all four failed tests jump to `0x4d4952`). So request `0x27` never
   becomes a state-1 trick in mode 6; it is the air-assist switch. The
   prologue runs before the state switch in the same function, so the
   frame's own arm sees `0x19c8`: per the switch table only `0x12`, `0xb`,
   `0xc` and 1 set `0x462` from it. In `0x25`, `0x59`, `0x11`, `0x58` and
   `0x5e` the request is dropped with no effect (`0x19c8` is cleared the next
   frame).
4. **The rows.** In the recorded surfer's list (exe `.data`) row `0x27` is a
   type-0 row with flags `0x08` (queued, consumed; needs the air). The
   type-6 rows of that list are `0x26` (never: flag `0x400`) and
   `0x28..0x2f`, all with flags `0x228` (exe): `0x20` set, `0x10`, `0x02` and
   `0x80` clear. So a type-6 row is queued and consumed; taking it sets
   `0x15d8` (2.4); its request has the loop flag `0x1825 = (flags >> 4) & 1
   = 0` (`0x4c8e61..0x4c8e6e`).
5. **State 1 with a type-6 trick** (section 6, `0x4d6620..0x4d6ad7`):
   - step 2 starts clip `R+4` / clip2 `R+8`, blend 0.2, **not looped**;
     `0x1826 := 0`;
   - the release exit (step 3) needs `0x1826`, so it can never fire:
     **releasing the keys does nothing**;
   - every pass: `0x1878 := 0`, `0x184c := 0`, no spin inputs, no steering
     (`FUN_004cdb30` is not called);
   - until the clip ends: when `FUN_004cd020` (time / end, capped at 1)
     passes 0.1: `FUN_004c8e80` (the score's trick event, once) and
     `FUN_004c8ef0`;
   - at the clip end (`FUN_004cd070`): for tricks `0x29`, `0x2c`, `0x2f`:
     clip `R+4+1` / clip2 `R+8+1`, blend 0.3, not looped, and at its end
     (the current clip `0x210` is `R+4+1`) clip `R+4+2` / `R+8+2`, blend 0.3,
     looped; for the other type-6 tricks clip `R+4+1` / `R+8+1`, blend 0.3,
     looped (`0x4d68ec..0x4d6996`, `local_10`). The pass then skips the rest
     (jump to `0x4d6a6f`). A looped clip never ends (`FUN_004cd070` is 0
     for a looped track with loops -1 or above 0), so the trick holds in its
     loop clip.
6. **While it runs `0x15d8` is set**, so `FUN_004f1b40` takes nothing off
   the queue (2.4): every press that matches a row is queued (at most 10)
   and is dropped at its turn if it was queued 3 s or more before. No second
   trick can start (12.4).
7. **The only exit is the touchdown.** Airborne clear sends state 1 to
   `0x11` (step 4). The board update's landing test runs in the frame of the
   touchdown with `0x1828 = 1` (LANDING.md 3, step 3): it writes the crash
   code (`FUN_004b1520`), skips the hint because `0x462` is set, and returns
   1; with `0x460` clear and `0x462` set the caller takes `FUN_004b0c10(0x140,
   0x141)` (`0x4b2f8c`, LANDING.md 6.2), not `FUN_004b0520`. With `0x462` set
   a landing with no trick also returns 1 (LANDING.md 3 step 4), so the
   type-6 trick does not change how the flight ends; the air assist does
   (*inference* from LANDING.md: every air-assisted flight ends in
   `FUN_004b0c10`).
8. **The engine** already has every piece: the prologue's `0x19c8`
   (`air/flight.rs`, which also drops the `0x27` request in every case), the
   `0x462` stores (`air/flip.rs`, `air/flight.rs`), the type gate
   (`trick.rs`), the type-6 pass and its loop clips (`air/flip.rs`,
   `trick_loop_clip`), the `0x462` landing (`air/landing.rs`). The checker's
   model had the prologue wrong (it dropped `0x27` only when the gate
   passed); fixed (`trick_model.prologue6`), with no change on the
   recordings (no `0x27` request is recorded).
9. **Recorded** (plan 10 L1, LIVE_NOTES): the L1 recordings `seb_c` and
   `seb_d` hold the type-6 runs and the `0x27`-in-`0x12` requests; the
   engine free-runs them in `engine/trick/tests/l1.rs`
   (`held_trick_follows_recording`, `air_assist_crashes_at_touchdown`). No
   type-6 trick has been recorded landing (each ends in the touchdown
   crash). Before L1 the corpus had none: `need-L1` counts no live record
   with `0x462` set, none with `0x19c8` set in a frame that ran the mode-6
   prologue, and no state-1 pass with a type-6 trick. Outside mode 6 the byte `0x19c8`
   holds other values (65, 101, 159, 230 in live mode-2/3/4 records; their
   writer is not traced). They survive into the first mode-6 record after
   `0x57` -> `0x12` (265 records, all that hand-over: the `0x12` arm first
   runs the next frame, 4.1 R1a), and the next frame's prologue zeroes the
   byte before any reader (`0x4d490f`), so they never reach `0x462`.

### 12.2 The three-key rows' third consume

`0x4f1a99..0x4f1a9d`: `MOV EBP,[ESP+0x1c]` (the row id), `MOV BL,[ESP +
EBP*4 + 0x48]`, then `FUN_004f1450(BL, 1)` once (`local_3c` = 1 for three
keys). Only `[ESP+0x48]` (index 0) is written (`0x4f1a53`: the third key C,
`k1`). `stack_slots.py` tracks the stack depth through the call chain
`FUN_005279f0` (`0x52832e`, vtable `0x633880` slot 1) -> `FUN_004cc3d0`
(`0x4cc4de`) -> `FUN_004f1c30` (`0x4f1c41`, `0x4f1c48`) -> `FUN_004f1210` /
`FUN_004f15c0`, with no merge conflict. With `E` = the entry ESP of
`FUN_004f15c0` (the return address at `[E]`): ESP at the read is `E-0x70`,
so the byte is the low byte of the dword at **`E - 0x28 + 4 id`**.
`FUN_004f1210` is entered with the same `E`. `E` is `FUN_004cc3d0`'s entry
`- 0x1c` and `FUN_005279f0`'s entry `- 0x344`.

| id | dword | what it holds |
|---|---|---|
| 0 | `E-0x28` | the saved C (`0x4f1a53`) |
| 1..7 | `E-0x24..E-0xc` | left by `FUN_004f1210`'s callees (not traced) |
| 8 | `E-8` | `h` (`FUN_004f1210`'s `PUSH EDI`, `0x4f1211`; EDI = `h` from `0x4cc4c0`) |
| 9 | `E-4` | `T = P+0xe2c` (`FUN_004f1210`'s `PUSH ESI`, `0x4f1210`) |
| 10 | `E` | return address `0x4f1c4d`: byte `0x4d` |
| 11 | `E+4` | `P` (`FUN_004f1c30`'s `PUSH ESI`, `0x4f1c30`) |
| 12 | `E+8` | return address `0x4cc4e3`: byte `0xe3` |
| 13 | `E+0xc` | `h` (`PUSH EDI`, `0x4cc4d7`) |
| 14 | `E+0x10` | `FUN_005279f0`'s player counter EDI, 2 for the first player (`0x528312`; pushed at `0x4cc400`) |
| 15 | `E+0x14` | `FUN_005279f0`'s EBX (pushed at `0x4cc3ff`; not traced) |
| 16 | `E+0x18` | `world+0x140` (`FUN_005279f0`'s ESI, `0x52830c`; pushed at `0x4cc3d0`) |
| 17 | `E+0x1c` | return address `0x528331`: byte `0x31` |
| 18 | `E+0x20` | `h` (`PUSH EAX`, `0x52832d`) |
| 19..94 | `FUN_005279f0`'s local at its entry `- (0x36c - 4 id)` | written before the call only for ids 23 (`0x527efc`, an object pointer of the second object loop), 24 (`0x527a49`, the world pointer EBP), 25 (`0x527e3c`, an object pointer; the switch at `0x528024` writes its low byte 0 or 1 at `0x52809e`/`0x5280b4`), 26 (0, four stores), 28 (`0x527e1a`, a list end pointer), 44 (`0x527ed8`); every other id: not written by `FUN_005279f0` before the call, so it holds what an earlier call at that depth left |

The meaning of the values in ids 23..44 ("object pointer", "list end") is
*inference* from the code around the stores.

**What the byte does.** `FUN_004f1450(key, 1)` walks the whole ring from
the newest event back (not limited by the window) and clears the key byte
of the newest event with that key and down = 1. Only bytes 1..`0xc` can
meet a press (`0xd..0x10` are never pressed, 2.1; a byte 0 meets only
presses already consumed, whose key byte is 0). Any other byte consumes
nothing and leaves C in the ring.

**The recorded surfer** (`check_trick.py`, group `rows`): the list has 24
three-key rows that can match, and 23 of them consume (one has flag
`0x10`). Their third byte: ids 9 and 11 from `P` (2 rows), id 10 the fixed
byte `0x4d` (1), and a local of `FUN_005279f0` for the other 20 (ids 22..43
and 78..80; none is 26 or 44). Measured (group `third`, 128 distinct `P`
values (`T+0x1d8`) over the live records of 140 recordings): every `P` is
a multiple of 16. So id 11's byte (`P & 0xff`) is never a pressable key, and
id 9's byte (`(P + 0x2c) & 0xff`, low nibble `0xc`) is the key `0xc`
(SQUARE) only when `P & 0xff = 0xe0`. One of the 128 values has that
(`fm_demo2`): in that session a match of row 9 would also clear the newest
SQUARE press still in the ring, after B's.

**What is left in the ring** (*inference* from 2.2 step 7): with C not
consumed, the row's own C press stays visible; a repeat of the same row
within its window then needs only A and B (the old C is the press before
the new A).

**For the port (play-time rule).** Consume C for id 0. For ids 10, 12, 17
(fixed non-key bytes) consume nothing; for id 14 consume key 2; for ids 8,
13, 18 the low byte of `h`'s float32 bits. Ids 9 and 11 depend on the
address of the player object, which the engine does not have: consume
nothing (what 127 of the 128 recorded `P` give). Every other id reads a run-time
value of the world update: consume nothing. This is a play-time rule, not
a reading of the binary, and how often it is wrong is not known:

- **Row 25** (a three-key flag-`0x80` air row of the recorded surfer) reads
  the local at `-0x308`. The first object loop stores a pointer there
  (`0x527e3c`); the switch of the second loop (`0x528024`) then overwrites
  its low byte with BL, 0 or 1 (`0x52809e`, `0x5280b4`). So row 25's byte is
  0, 1 or a pointer's low byte, depending on which store ran last
  (*inference*: the last object the loops process). A 1 is a pressable key:
  then the third consume clears the newest press of key 1 (`PAD_U`).
- **Pointer slots** (rows 23, 24, 28): a pointer's low byte is aligned, so a
  4-aligned pointer gives 4, 8 or `0xc` with probability 3 in 64. Row 24's
  byte is the world pointer's (`this` of `FUN_005279f0`), which is fixed for
  a session and can be measured once, as `P` is.
- **Unwritten slots** (the other 16 rows): what earlier calls at that depth
  left. If that low byte were uniform, 12 of 256 values (about 5 %) would be
  pressable (*inference*; nothing shows it is uniform).

In every case the byte consumes only if that key has a press in the ring.
`LIVE_REQUEST` 1 (12.7) measures the byte.
`trick_model.third_key` is this rule (`None` = consume nothing).

### 12.3 The full meter and the unlock: how a flag-`0x80` row is gated

`FUN_004f15c0`, the surfer's list path (cheat byte `*(0x71bea8)+0x5d` clear):

1. `0x4f1670`: flags byte `R+0xc` not negative: go to the keys (`0x4f16d0`).
2. `0x4f167b..0x4f1688`: `FUN_004f6e00` on `ECX = P+0x1568` (the meter M):
   `MOV AL,[ECX+0xc]; RET` = the byte `P+0x1574`. Zero: next row.
3. `0x4f168e..0x4f169b`: the flags byte again (still negative).
4. `0x4f169d..0x4f16c6`: `FUN_00561e60(s, id, 0)` with `ECX = 0x7100bc`, `s =
   *(*(0x71bff4) + 0x294 + 4 P[0x1594])` (SCORE.md 8 traces it). Zero:
   next row.

With the cheat byte set (all 95 rows in table order), only step 2 is asked
(`0x4f1626..0x4f1637`).

**The play switch** (owner's choice, plan 10): skip step 2 only; keep step 4
(the engine's `points::specials_unlocked`). Nothing else reads the meter to
decide whether a special starts or runs: `FUN_004f6e00`'s other callers are
the HUD (`FUN_0043ddc0`, `FUN_0043f150`, `FUN_0044c170`), a stat bonus
(`FUN_004c8d20`, called by the launch and the rotation driver), the score
(`FUN_004f3ca0`), the meter update (`FUN_004f6ae0`), `FUN_004cc1d0`,
`FUN_004db550` and `FUN_00504bc0`; none is in the matcher, state 1, `0x5f`
or the face arms. The switch must not make those see a full meter. With the
meter not full a running flag-`0x80` row gets the normal drain (SCORE.md 6.2
step 3); the special drain of step 4 needs the full byte.

### 12.4 A second request while in state 1

From 2.3, 2.4 and section 6, in frame order:

1. The matcher queues at most one row per frame. `FUN_004f1b40` takes at
   most one entry per frame and only while `0x15d8` is clear; an entry
   queued 3 s or more before its turn is dropped.
2. `FUN_004c8e40` drops a request for the running trick (`id == 0x1814`);
   otherwise it overwrites `0x181c`, `0x1827` and `0x1825`. So **at most one
   request waits, the newest**; an older pending one is replaced.
3. State 1, step 2: a pending request starts at once when `0x1f0` is set or
   `0x1e8 > 0.5` or `0x1e8 < 0.07`; its clips replace track 0 and clip2
   (`FUN_004ccc70`, `FUN_004ccdf0`: one clip per track, **never two at
   once**), `0x1814 := 0x181c`, `0x1826 :=` the new loop flag, `0x1e8 := 0`.
   With `0x1e8` in `[0.07, 0.5]` it waits with `0x1827` set and is tested
   again every pass.
4. Behind a flag-`0x20` trick (`0x15d8` set: the recorded surfer's flag-`0x80`
   air rows, flags `0xa8`, and the type-6 rows, `0x228`) nothing is taken off
   the queue: a second press is **queued**. After the trick ends by its
   clip (`0xa8` rows: `0x1826 = 0`, 12.5), `0x15d8` is clear, the next
   frame's matcher takes the oldest entry still under 3 s, and the `0xb`
   arm turns it into state 1 at once (section 5). Behind a type-6 trick the
   stall lasts to the touchdown; the crash's `FUN_004c8f10` clears `0x15d8`,
   mode 3 skips the matcher, and the respawn flush (4.1 R7) empties the
   queue, so those presses are lost.
5. Rows without `0x20` (the recorded `0x18` loop rows) are taken the frame
   they are queued: rule 3 applies at once.

The release exit with a request pending: the `0xb` arm runs in the same
frame and takes it (section 7). Recorded: the L1 recording `seb_c` holds
the second-request trials (12.7 item 3); `engine/trick/tests/l1.rs`
`second_request_in_state_1` free-runs them, `0x1827` and `0x1e8` included.
The pre-L1 corpus had no state-1 record with `0x1827` set (`need-L1`,
"second request in 1": 0).

### 12.5 The exit on the clip's end, and clip2 at a state-1 crash

**The exit** (section 6 step 5, `0x4d68ec..0x4d6a68`): with `0x1826` clear
(a row without flag `0x10`) and the trick not type 6, when `FUN_004cd070`
is true: state `0xb`, `FUN_004c8f00` (`0x1814 = 0x1818 = -1`), done `:= 0`,
then `0x4d6a61`: `0x1844 := 0`, `0x15d8 := 0`; then step 6. `FUN_004cd070`
(`0x4cd070`): 1 with no track; 0 for a looped track with loops -1 or above
0; 0 while time < end (forward) or time > 0 (reverse, flag 2); 0 while the
blend runs (flag `0x800`, elapsed < blend); else 1. The clip length is the
install's (TAKEOFF.md 3.4; the engine's `clip_finished`). Before the end,
at `FUN_004cd020() > 0.1`: `FUN_004c8e80`, `FUN_004c8ef0`. In the recorded
surfer's list the rows that end this way are the flag-`0x80` air rows and
the type-0 rows with flags `0x28` (exe flags); its one `0x08` row is `0x27`,
which never reaches state 1 (12.1). Recorded: the L1 recording `seb_c`
holds `0x31` and `0x19` played to their clip end in the air;
`engine/trick/tests/l1.rs` `state1_ends_on_clip_length` free-runs them. The
pre-L1 corpus had none (`need-L1`, "clip-end exit": 0; every recorded trick
had the loop flag).

**clip2 at a state-1 crash.** The touchdown crash is raised in the board
update after the state machine. Neither `FUN_004b0520` nor `FUN_004b0c10`
calls `FUN_004ccdf0` (their callee lists), so at record N+1 clip2 (`0x216`)
is what the frame's last arm set: the trick's clip2 (or its loop clip2)
when the state-1 arm ran last; the `0xb` first pass's `0x69` (FLIP.md 3.3)
when the release exit fired in the touchdown frame (base `0xb` at N+1).
The crash arm sets its own on its first pass, at N+2 (LIMITS.md 3).
Measured (`check_trick.py`, group `s1crash`): of the 24 state-1 -> `0x54`
pairs, 22 keep the trick's clip2 at N+1 and 2 have the `0xb` first pass's
`0x69` with base `0xb` at N+1 (the two release-exit touchdowns of section
7); none other. The engine sets no
clip2 at a crash; that agrees.

### 12.6 Face row 5 is never requested (recorded surfer)

In the recorded surfer's list row 3 comes before row 5 (positions 6 and 8;
the matcher's order). Both are type 8 with flags `0x20021` (exe), and with
the shipped install they have the same keys and the same window
(`check_trick.py`, group `rows`, `trick_model.shadowed`). The matcher tries
row 3 first and returns on the first match (2.2 step 8), whether or not
`FUN_004f14a0` then refuses it; when row 3 does not match, row 5 cannot
(same keys, same window, same gates; for a two-button row, no newest press
in the window ends the search at row 3, `0x4f19c0`). With the cheat byte
set the rows are tried in table order, 3 before 5. `FUN_004c8e40` (called
only by `FUN_004f1b40`) is the only writer of a real id to `0x181c` (the
others store -1: `FUN_004c8f10`, `FUN_004c91b0` at `0x4ca23a`). So request 5
never exists for this surfer and `FUN_004cf440`'s request-5 branch is dead
for it. Nothing to port. `shadowed` finds no other shadowed row in the
list.

### 12.7 Live requests

1. **The third byte.** A code hook at `0x4f1aa1` (after `MOV BL,[ESP +
   EBP*4 + 0x48]`) logging per hit: frame, EBP (row id), BL, ESP; plus once
   per session, at `0x52832e`, the 0x320 bytes at ESP. Trials: the face
   three-key rows 9, 10, 11 with the meter full, the flag-`0x80` air rows
   (**row 25** among them, several times: its byte can be 0, 1 or a
   pointer's, 12.2), and the type-6 three-key rows after the air-assist
   switch. Output: a CSV `frame,id,bl,esp` and the dump. Without a hook,
   row 24's byte alone can be read once per session as the low byte of
   `FUN_005279f0`'s `this` (*inference*: the world object that
   `*(0x6ee5d0)` points to; `FUN_0043f150` reads the players at
   `*(0x6ee5d0)+0x140`).
2. **Type 6.** After a face launch, request row `0x27` within 0.4 s of the
   launch, then a type-6 row (direction and button, and the three-key form);
   in some trials hold the keys to the touchdown, in others release them at
   once. The snapshot must hold `0x462`, `0x19c8`, the trick words, the
   matcher, track 0 and clip/clip2. Also one `0x27` request in `0x25`
   (expected: no `0x462`).
3. **A second request in state 1.** With a loop-flag trick running, a
   second trick asked at `0x1e8 < 0.07`, inside `[0.07, 0.5]` and after
   0.5; the same trick asked again; and a second trick asked during a
   flag-`0x80` air trick (meter full) and during a type-6 trick.
4. **The clip-end exit.** A flag-`0x80` air row and a flags-`0x28` row
   played to their clip end in the air.

Plan 10's L1 trials (live lane) cover 2 to 4 if they include the cases
named; 1 needs a code hook (the lease and the owner's write permission).

## 13. Not settled

- The surfer-list index: the matcher reads `*(0x71bff4)+0x294+4 P[0x1594]`;
  that it equals `P+0x1598` (3 in every recording) is *inference*.
- `FUN_00561e60` (the unlock test) is traced in SCORE.md 8 (asm-only); no
  flag-`0x80` row was requested in a recording, so neither it nor the meter
  test has run on one.
- The third consume reads a run-time byte for most ids (12.2): the port's
  rule is a play-time rule until `LIVE_REQUEST` 1.
- Flags `0x02` and `0x04` rows (hold rows, tube rows, `FUN_004da580`): the
  H lane's (TUBE.md).
- Type 6, the second request, the clip-end exit and the `+1`/`+2` loop clips
  are binary only (12.1, 12.4, 12.5) until plan 10's L1 recordings.
- `+0x54` of a row (the second int of TRICKDATA.DAT) is not read here
  (*inference*: the score).

## 14. Constants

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
| `0x669fec` | 0.4 | the air-clock bound of the air-assist switch (12.1) |
| `0x4f1c4d`, `0x4cc4e3`, `0x528331` | | return addresses the third consume reads for ids 10, 12, 17 (12.2) |

## 15. Headline figures: what comes from where

One line per figure: inputs from record N; inputs from record N+1; the
script.

- matcher 485126/485126 (140 recordings): N's matcher object and words (state, base, mode,
  copy, airborne, `0x462`, `0xd78`, zone, `0x1574`, `0x1598`, `0x15d8`,
  `0x1814`); N+1's stick, buttons, h, and for the flush sites R1b, R3-R7
  N+1's state/mode/base (ORACLE-FED); `check_trick.py` group matcher.
- flush sites 2752 (per rule): N's state, base, mode, copy, `0xd14`; N+1's
  state, mode, base (R1b, R3-R7); `check_trick.py` group flush-rule.
- reqwords 251657/251657 in scope: N's request words and the matcher;
  N+1's inputs, and N+1's state/mode/base to pick the store sites
  (ORACLE-FED); `check_trick.py` group reqwords (`--ablate-stores` for the
  control).
- press 5393/5393 agree, 192 queued and requested (154 seen at N+1; the
  others are taken in the same frame by a mode-2 arm, *inference*): N's matcher object and words;
  N+1's stick, buttons, h (the request is compared with N+1's
  `0x181c`/`0x1827`/`0x1814`); `check_trick.py` group press.
- entry 52890/52890, 38 to state 1: N's state, `0x1827`, `0x461`,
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
- the third consume's stack slots (12.2): no recording; the Ghidra export's
  disassembly only; `stack_slots.py`.
- `P` 16-aligned in 128/128 values; row 11's byte never pressable, row 9's
  pressable for 1 value: record N's `T+0x1d8` (every live record); nothing
  from N+1; `check_trick.py` group third.
- s1crash 22 kept + 2 from the `0xb` first pass, of 24: N's state (1) and clip2; N+1's mode (3, the
  touchdown), clip2 and base, which classify the outcome (ORACLE-FED by
  construction: the figure is about N+1's clip2); `check_trick.py` group
  s1crash.
- face row 5 shadowed by row 3, no other shadowed row; the counts of
  three-key rows and their third-byte classes: the exe list and columns,
  the install's keys and windows at run time; no recording; `check_trick.py`
  group rows.
- need-L1 all 0 (no `0x462`, no `0x19c8` in a frame that ran the mode-6
  prologue, no type-6 pass, clip-end exit, second request, flag-`0x80` or
  three-key request in any live record; 265 records keep a stale
  `0x19c8` on the `0x57` -> `0x12` hand-over): record N's words (and N-1's
  mode), N+1's state for the clip-end exit; `check_trick.py` group need-L1.
- FITTED values: none. The `0x54` split of R3 is a rule chosen on the
  recordings (4.1), not a fitted constant. The third-consume rule of 12.2
  is a play-time rule, not fitted.
