# SCORE.md: score, combos and the special meter

Plan 9, lane B, task B1. Static reading of `kspsOLD.exe` and the frame-oracle
recordings. Checker: `tools/compare/checks/score/check_score.py` (model in
`score_model.py` beside it). Every claim is marked **[verified]** (reproduced
by the checker on recordings) or **[asm-only]** (read in the binary, not
exercised by any recording). Figures without a mark are inference and say so.

## 0. The answer

- The score lives in one object at `P+0x1008` (we call it **S**) and the
  special meter in another at `P+0x1568` (**M**). Both are inside the
  `player` snapshot region already; only the combo's entries (heap lists) are
  not recorded.
- A **combo** is a list of **chains**; a chain is a list of **entries**. An
  entry is a trick row (kind 0) or a scoring event (kind 1). Gameplay code
  adds entries through five S methods; every method recomputes the combo's
  **meter value**, and the meter rises by the increase (never falls by it).
- Points: each entry's points are its base (trick row's points from the trick
  table, or the event table in the image) times factors (mouth band, lip
  band, spins, hold time, repetition, wave letter); a chain multiplies by its
  landing class, spins and two series flags; the combo multiplies by the
  number of entries (1 each, then 0.5 each past a knee). **[verified]** for
  the meter fills of every trick row, timed row and event the recordings hold.
- The meter: fills by `points / divisor` (a smaller divisor for face tricks),
  drains at a tuned rate per second, is **full** only when it reaches exactly
  1.0, and the full flag (`P+0x1574`, `stat_bonus_on`) clears when the value
  drops below 0.5. **[verified]** bit-exact on every pair with no fill.
- **Nearly every constant is tuned at start-up from an install file** (the
  scoring table in `SYSTEM.ST2`, section 3). The image's defaults differ
  from the tuned values (the wave letters and the drain among them). The port
  must read the file; the image values alone are wrong. **[verified]** (the image drain
  fails every pair; the tuned one passes).
- **Flag-0x80 rows and state `0x5f` need the meter full** (and the unlock test).
  The meter is full in a few plan-6/7 recordings (section 8 lists them), but
  no live record requests a flag-0x80 row and none is in state `0x5f`
  **[verified]**. Writing `P+0x1574 := 1` alone (FACETRICK.md 10) is seen by
  the matcher on that frame and then undone by the same frame's update (the
  full flag clears below 0.5) **[asm-only]**; the unlock test (section 8) is
  a save-game lookup, not a constant, and is the likelier block.
- **The 13 early `0x57 -> 0x12` launches are not score-related** (section 9).

## 1. Where it runs (frame order)

Within the player update `FUN_004cc400` (PRIMER frame order):

1. The trick-input matcher reads the meter's full byte (section 8).
2. The state machine `FUN_004d6f30` runs the state handlers. **All score
   entries are added here**, by the gameplay code (section 5). Each add or
   change raises the meter at once (section 6.1). Crashes set the meter to 0.
   If the float `0x6ecf20` is nonzero, the state machine sets the meter to 1
   first (`0x4d6f86..0x4d6fa4`, a debug/cheat switch) **[asm-only]**.
3. The board update `FUN_004d78b0` writes the **mouth band** `S+0x1e4` at its
   start (`0x4d78b0..0x4d79c4`, section 4.5).
4. `0x4cc531..0x4cc55b`: the **meter update** `FUN_004f6ae0(h, P+0xfc, id,
   count)` on M (drain, window, busy; section 6.2).
5. `0x4cc561..0x4cc567`: the **score update** `FUN_004f3ca0(h)` on S (bank on
   window expiry, cash-in; section 7).

Consequences for a step N -> N+1: events read record N's mouth band; the
meter update reads the frame's own end-of-frame surface (`P+0xfc`) and running
trick; the snapshot's meter words are after both updates. A fill that takes
the value to 1 sets the full flag before the update, so that frame's update
already runs the full branch (time full += h, the full drain).
**[verified]** (identity, window and clocks rows, section 11).

## 2. The objects

### 2.1 The score object S (`P+0x1008`, constructor `FUN_004f3600`, vtable `0x637510`)

| S+ | P+ | what |
|---|---|---|
| `+4` | `0x100c` | total score (`score_total`) |
| `+8` | `0x1010` | the player pointer (`FUN_004f3ab0`) |
| `+0xc` | `0x1014` | player index (`P+0x1594`), the events' player argument |
| `+0x10` | `0x1018` | pointer to M |
| `+0x14 + 4r` | `0x101c + 4r` | 95 ints: session count of trick row `r` (`score_trick_counts`) |
| `+0x190` | `0x1198` | a second combo container: the best combo's copy (`FUN_004f5400`) |
| `+0x1a4` | `0x11ac` | best combo points |
| `+0x1a8` | `0x11b0` | best summed hold time of `0x3000` rows (f32) |
| `+0x1ac` | `0x11b4` | best hold of a row with flag 2 (f32) |
| `+0x1b4` | `0x11bc` | **the live combo container C**: `+0` pointer to `S+0x14`, `+4` float added to the multiplier (always 0: `FUN_004f53f0(0)`), `+0xc` chain list head (heap, `P+0x11c8`), `+0x10` chain count (`P+0x11cc`) |
| `+0x1c8..0x1d0` | `0x11d0..` | per-kind sub-totals of the last bank (`FUN_004f5100`) |
| `+0x1d4`, `+0x1d8` | `0x11dc`, `0x11e0` | landings with at least 2 / 3 half-turns |
| `+0x1dc` | `0x11e4` | the surface kind at the last score update |
| `+0x1e4` | `0x11ec` | the mouth band (0, 0.5, 1) |
| `+0x1e8` | `0x11f0` | 1 after banking a flag-0x80 row, 2 after a bail of a flag-0x20 row; cleared next update |
| `+0x1ec..0x1fc` | `0x11f4..` | last bank: points, sub-totals, entry count |
| `+0x200` | `0x1208` | 1 when the last combo held rows of all four kinds (flags 1, 2, 4, 8) |

**Chain** (heap node of 0x24 bytes, payload K at node+8; defaults from
`FUN_004f5540`): `K+0` pointer to `S+0x14`; `K+8` entry list head; `K+0xc`
entry count (at most 0x40: `0x4f3fdf`); `K+0x10` **half-turns n** (spins);
`K+0x14` **landing class** (0 perfect, 1 regular (default), 2 sloppy,
3 junk); `K+0x18` **chain flags** (1 series from a floater, 2 landed fakie,
4 an air with no trick).

**Entry** (heap node of 0x28 bytes, payload E at node+8; defaults from
`FUN_004f5990`): `E+0` kind (0 trick, 1 event); `E+4` id; `E+8` entry flags
(1 facing the mouth, 2 over the repetition cap); `E+0xc` **hold** f32;
`E+0x10` **n** (the entry's own half-turns); `E+0x14` **mouth band** (copied
from `S+0x1e4` when added); `E+0x18` **lip** f32 (0.5 when added);
`E+0x1c` **prior session count** of the row.

### 2.2 The meter M (`P+0x1568`, constructor `FUN_004f6a60`, vtable `0x637524`)

| M+ | P+ | field-map name | what |
|---|---|---|---|
| `+4` | `0x156c` | `meter_player` | player index |
| `+8` | `0x1570` | `meter_value` | value in [0, 1] |
| `+0xc` | `0x1574` | `stat_bonus_on` | full |
| `+0x10` | `0x1578` | `meter_full_clock` | drain clock while full |
| `+0x14` | `0x157c` | `meter_surface` | copy of `P+0xfc` |
| `+0x18` | `0x1580` | `meter_busy` | surface 1/2 or a trick running |
| `+0x1c` | `0x1584` | `meter_event_count` | events in the current window |
| `+0x20` | `0x1588` | `meter_event_window` | seconds left to link the next event |
| `+0x24` | `0x158c` | `meter_time_full` | seconds full |
| `+0x28` | `0x1590` | `meter_perfect_count` | consecutive perfect landings |

Reset at the respawn by `FUN_004f6ac0` (`0x4cc0d4`, all of `+8..+0x28` to 0).

### 2.3 Events (the listener list `0x7495c8`)

`FUN_0059b810(code, player, arg)` calls slot `+4` of every registered
listener (`0x59b824..0x59b83e`); S and M register in their constructors
(`FUN_0059b850`). Codes and who sends them **[asm-only]** unless marked:

| code | sent by | S (`0x4f3d80`) | M (`0x4f6c50`) |
|---|---|---|---|
| 0 landing grade | the `0x11` arm, `0x4d54e9` (arg = `0xd9c`) | landing class and flags of the tail chain; meter penalties (7.2) | perfect count (6.3) |
| 1 wipe-out | the crashes `FUN_004b0520` `0x4b0723`, `FUN_004b0c10` `0x4b0db9` | **bail** `FUN_004f4990(0)` | - |
| 2 | the late take-off penalty (EXTRA.md) | - | - |
| 3 surface change | `FUN_004d6110` `0x4d6140` | meter full: **new chain**; else **bank** `FUN_004f4990(1)` | - |
| 4 combo event | `FUN_004f4300` (each new event), `FUN_004f3fc0` (rows with flag 1) | - | window (6.3) |
| 5 | same places as 4 | - | - |
| 6, 7 | `FUN_004f4990` (bank: 6 then 7, arg landed) and S on a new chain (6) | - | 7 zeroes the perfect count |

## 3. The tuning file

`FUN_004f5f00` (called at start-up from `FUN_0050b730`) reads the install's
scoring table (`SYSTEM.ST2`; a text file of `key value` lines with `//`
comments) and stores each value over an image global. The pairing below is
the string pushed before each store (`0x4f601c..0x4f6a10`) **[asm-only]**;
the checker parses the file at run time, never stores its values, and every
key is found (40 of 40) **[verified]**. Kinds: f float, i read with `%f`
then truncated.

| key | global | used for |
|---|---|---|
| `spin_180` .. `spin_1440` (f) | `0x66c81c + 4(k-1)`, k = 1..8 | the count table `T[k]` (`T[0]` = 1 and `T[9..16]` stay the image's) |
| `rep_1`, `rep_2`, `rep_3`, `rep_n` (f) | `0x66c878..0x66c884` | repetition factor for prior count 1, 2, 3, 4+ (prior 0: 1) |
| `wave_a`, `wave_b`, `wave_c` (f) | `0x66c89c..0x66c8a4` | the wave letter factor |
| `mouth_near`, `mouth_far` (f) | `0x66c7f4`, `0x66c7f8` | the mouth band distances (4.5) |
| `mouth_high`, `mouth_med`, `mouth_low` (f) | `0x66c808..0x66c810` | factor by mouth band |
| `face_lip_high`, `_med`, `_low` (f) | `0x66c7fc..0x66c804` | factor by lip band, flag-1 rows |
| `land_perfect`, `_regular`, `_sloppy`, `_junk` (f) | `0x66c85c..0x66c868` | chain factor by landing class |
| `meter_fill_rate` (i) | `0x66c8a8` | divisor, other rows and events |
| `meter_fill_rate_face` (i) | `0x66c8ac` | divisor, flag-1 rows |
| `meter_drop_rate` (f) | `0x66c8d0` | drain per second, not full |
| `meter_drop_rate_special` (f) | `0x66c8c8` | drain factor while full (times the clock) |
| `meter_drop_rate_special_face` (f) | `0x66c8cc` | drain per second while a flag-0x80 row runs |
| `meter_penalty_sloppy`, `_junk` (f) | `0x66c8b0`, `0x66c8b4` | meter loss on a sloppy / junk landing |
| `meter_perfect_bonus` (f) | `0x66c8d4` | seconds of grace per perfect landing |
| `flag_series_from_floater` (f) | `0x66c86c` | chain flag 1 factor |
| `flag_series_to_fakey` (f) | `0x66c870` | chain flag 2 factor |
| `face_at_mouth` (f) | `0x66c8b8` | entry flag 1 factor on flag-1 rows |
| `cap_link` (i) | `0x66c8c0` | the multiplier knee |
| `cap_cool` (i) | `0x66c8bc` | the repetition cap within a combo |

Not tuned (image only): the flag-1 repetition table `0x66c888..0x66c898`
(prior 0..4+), `T[0]` and `T[9..16]` (`0x66c818`, `0x66c83c..`), the band
edges 1/3 (`0x62f0fc`) and 2/3 (`0x63751c`), row 3's flat meter share 0.5
(`0x62e3b4`), the window table (immediates in `FUN_004f6c50`: 1, 0.75, 0.5,
0.25, 0.1, 0.05, then 0.01), and the event table `0x633300` (173 ints: ids
0..0x31 alternate 200/300, 0x32..0x3c 1000, 0x3d..0x43 500, 0x44 1000,
0x45 500, 0x46..0x77 750, 0x78..0x90 500, 0x91..0xa9 750, 0xaa, 0xab 1000,
0xac 0).

The image defaults (before the file): wave letters A 1.2, B 1.0, C 0.8; drain
0.01; the face divisor 3500 and the other 7500; knee 7; cap 4. **The tuned
values differ** (the port reads them from the install, never from this
list); the checker fails with the image values and passes with the file's
**[verified]**.

## 4. Values

All **[asm-only]** as formulas, **[verified]** through the meter fills and
the banks' points (section 11) for every row and event kind the recordings
hold. **Every operation rounds to float32**: each multiply, add and divide
below is an f32 operation in the order given. **[verified]**: on long holds
the f64 product lands just below an integer and `ftol` drops a point, while
the f32 product lands on the integer; the recorded fills step by a whole
number of points a frame, which only the f32 chain reproduces. *Inference*
(WAVE_QUERY.md's): the cause is the x87 control word the game sets (24-bit
precision).

### 4.1 Entry points `FUN_004f59c0` (`0x4f59c0..0x4f5be1`)

- Entry flag 2: 0.
- Event (kind 1): the event table, `ftol(ev[id])`.
- Trick (kind 0), with the row's flags `F` and points `B` (TRICKDATA's fifth
  column, the row's `+0x54`):

  `points = ftol(((((L x Fm) x R) x N) x Hd) x Mo) x B)` (`0x4f5ba6..0x4f5bbc`,
  f32 at each step; `ftol` = `0x607c74`, truncation), where

  - `Mo` (mouth) = 1 if `F & 4`, else by `E+0x14`: `< 1/3` high, `<= 2/3`
    med, else low;
  - `Hd` = `E+0xc` (hold) if `F & 0x12`, else 1;
  - `N` = 1 if `E+0x10 < 1`, else `T[min(E+0x10, 16)]`;
  - `R` = 1 when `[*0x71bff4 + 0xa0] == 1` (`0x4f5ab1`), else the repetition
    factor of `E+0x1c` (flag-1 rows: the image's second table);
  - `Fm` = `face_at_mouth` when entry flag 1 and `F & 1`, else 1;
  - `L` (lip) = 1 unless `F & 1`; then by `E+0x18`: `< 1/3` high, `<= 2/3`
    med, else low.

### 4.2 Entry meter share `FUN_004f5bf0`

Row 3: 0.5. Trick with `F & 1`: `points / meter_fill_rate_face`. Other
tricks and events: `points / meter_fill_rate`.

### 4.3 Chain multiplier `FUN_004f5930`

`((land[K+0x14] x T[min(K+0x10, 16)]) x (K+0x18 & 2 ? fakie : 1)) x
(K+0x18 & 1 ? floater : 1)` (`0x4f5970..0x4f5980`).

### 4.4 Combo values

- **Meter value** `FUN_004f51b0` (C): `wave x sum over chains of (chain
  multiplier x sum of shares)`, the chain's term doubled when its landing
  class is 0 (perfect) (`FUN_004f55f0`, `0x4f5636`).
- **Points** `FUN_004f50c0`: `ftol(X x float(ftol(wave x sum over chains of
  ftol(chain multiplier x sum of entry points)))`, where `X` (`FUN_004f52b0`)
  counts entries of kind 0 whose row lacks flag `0x20000` and whose entry
  flag 2 is clear, plus event `0x40` entries: each adds 1 while the running
  sum is below `cap_link`, 0.5 after; `X` is at least 1; plus `C+4` (0).
- **Wave letter** `FUN_004f5510`: the current wave's letter (byte
  `0x90e420 + 20 rw_wave`, filled by `FUN_005bda70` from the beach file's
  wave rows, column 2): A, B, C -> `wave_a/b/c`, other -> `wave_b`.
  **[verified]**: the letters from the install's beach rows, indexed by the
  recorded `rw_wave`, give every fill.

### 4.5 The mouth band (`FUN_004d78b0`, `0x4d78b0..0x4d79c4`) **[asm-only]**

`x` = the board node's x (`[P+0x374]+0x20`). The beach's break segments
(`0x90ce2c + 0x18 i`, start `+0`, end `+0xc`, count `[0x90ce5c]`) give the
distance `d`: 0 inside a segment; before the first, `|x - start0|`; between
two, the nearer edge; past the last, `x - end_last`; no segments:
`|x - [0x90cd38]|`. `S+0x1e4 := 0` if `d <= mouth_near`, 0.5 if
`d <= mouth_far`, else 1 (`FUN_004f4960`). The checker reads it from the
recording (record N); the port computes it.

## 5. Adding to the combo: the methods and their callers

**[asm-only]** except where a fill row of section 11 exercises it.

| method | does | callers (address: argument) |
|---|---|---|
| `FUN_004f3fc0(row)` trick | builds E (kind 0, mouth band, prior count; entry flag 2 when the row is already `cap_cool` times in the combo and `F & 0x3000 == 0`); appends to the tail chain; session count += 1 (`0x4f4117`); events 4, 5 when `F & 1`; bonus event `0x40` when `F & 0x200` and an earlier entry has flag 8 without `0x200`; then the sequence patterns (`0x66f930`, 5 records of 0x2c: five values, five types, an event) add their event on a match | `FUN_004c8ec0` (face trick entry, `q != P+0x1814`), `FUN_004c8e80` (air trick: `P+0x1814 != P+0x1818`), `FUN_004cd2a0` (rows `0x54..0x57`, the carve family), `FUN_004da400` (tube, row `0x13`), `FUN_004f20c0` (rows `0x5a`/`0x5d`, `0x5e + k`), `FUN_004f4790` (rows `0x11`/`0x12`) |
| `FUN_004f4300(id)` event | id outside 0..0xac -> 0; dropped if the tail chain's last entry is the same event; else appends E (kind 1); events 4, 5 | `FUN_004cf580` `0x4cfc5f` (`0x91 + k`), `0x4cfc85` (`0x78 + k`), `0x4d0ba9` (`0x5f + beach`), face-trick exits `0x4d2336`.. `0x4d4583` (`0x3f`, when leaving zone 9); `FUN_004d48d0` `0x4d4987` (`0x3d`); tube `FUN_004da5f0` `0x4da863`/`0x4da8a1`, `FUN_004d9790` `0x4d98b3`/`0x4d98fa` (`2k`, `2k+1`); `FUN_004b2480` `0x4b2bb5` (`0x46 + k`, with `P+0x1a04 := 1`); level objects `FUN_004abc10` (`0xaa`, `0xab`), `FUN_004ac8c0`, `FUN_004aca90`, `FUN_004acda0` |
| `FUN_004f4570(case, v, mask)` entry words | on the last entry of the newest non-empty chain, if kind 0 and its row has all of `mask`: case 0 `E+0x18 := v` (lip), 1 `E+0x14 := v`, 2 `E+0xc := v`, 3 `E+0xc += v` (hold) | case 3, mask 0: `0x4d054a`, `0x4d0d75` (`FUN_004cf580`), `0x4d6a53` (`FUN_004d6620`); case 3, mask `0x1000`: tube `0x4dad6b`, `0x4daed0`, `0x4db0bb`; case 0 (lip), right after the same function's trick add: `FUN_004cd2a0` `0x4cd392`/`0x4cd3bc`/`0x4cd3f4` (v = 1.0 when its byte argument is set, else `FUN_004cdc10() x` `0x669f84` or `0x669f80`, chosen by the word `0x6e9994 + 0x214 x [*0x71bff4+0x268]` (a per-level table)), `FUN_004f20c0` `0x4f22c0` (v = 1.0 for the tracked mode 5, `0xb`, `0xc`; 0.5 for 3; 0 for 6) |
| `FUN_004f46a0(case, v, mask)` | newest entry of kind 0 whose row has all of `mask`, newest chain first: 9 `E+0x10 += v`, 10 `E+0x10 := v` | F-turn awards `0x4d13f2`, `0x4d15a6`, `0x4d17f2`: case 10, mask 0, `v = ftol(A / pi)` **[verified]** (fills where `E+0x10` 2 doubles a face row; a chain half-turn instead would double later rows too, which the next add refutes) |
| `FUN_004f4790(case, v)` tail chain | 9 `K+0x10 += v`, 10 `:= v` (a chain with no entry and n > 0 gets row `0x11`, or `0x12` with chain flag 4, through `FUN_004f3fc0`); 11 `K+0x14 := v`; 12 `K+0x18 |= v`. **The auto row fills the meter twice**: `FUN_004f3fc0` adds its own change, and `FUN_004f4790` then adds its after - before (taken around the whole case, `0x4f47aa` / `0x4f486d..0x4f487f`), which holds the same change **[verified]**: every air chain's first half-turn fills twice its row's share, and the bank scores it once | `FUN_004aeed0` (one half-turn per pi of yaw, the remainder kept; on the landing, one more if within a tolerance of pi); S's own landing handler (11, 12) |
| `FUN_004f48a0(case, on)` tail chain flags | 4 bit 2, 5 bit 1, 6 bit 4 | `0x4d5342` (6), `0x4d54d0` and `0x4d5887` (5, when `P+0x460`) |
| `FUN_004f4960(v)` | `S+0x1e4 := v` | the board update (4.5) |
| `FUN_004f4990(landed)` bank | section 7 | `FUN_004f3ca0`, S's handler (codes 1, 3), `FUN_004cc1d0` (session clock out), `FUN_004d8c20` `0x4d8c44` (1) |

Each of the first six ends with `FUN_004f6d20(value after - value before)`
on M (section 6.1). Rows `0x11`/`0x12` have no other caller: they always
come with a half-turn.

## 6. The meter

### 6.1 Value

- `FUN_004f6d80(v)` set: value := v; if `v < 0.5` (`0x66c8c4`, image only):
  full := 0 and `+0x10` := 0; clamp to [0, 1]; if the value is exactly 1:
  full := 1 (sound `0x68` on the rising edge). **[verified]** (clamp at 0
  and 1, the flag set at 1 and cleared below 0.5).
- `FUN_004f6d20(d)`: set(value + d) when `d > 0`; `FUN_004f6d50(d)`:
  set(value - d) when `d > 0`.
- Crashes: `FUN_004b0520` and `FUN_004b0c10` set 0 (`0x4b05a6`, `0x4b0c6f`),
  then send code 1 (the bail). Crash entries (mode 3, state `0x54`) and
  respawns are skipped; a value that drops to exactly 0 in one frame with no
  add is counted as such a crash (recognised by the value: ORACLE-FED).

### 6.2 The update `FUN_004f6ae0(h, s, id, c)` (every frame, `0x4cc55b`)

`s = P+0xfc`; `id` = the running trick (`FUN_004d6170`: mode 7 -> `0x14` in
state `0x4e`, else `P+0x1974`, or `P+0x1990` when that is -1; otherwise
`P+0x1814`); `c` = how often `id` is in the live combo.

1. `M+0x14 := s`; busy := `s` is 1 or 2, or `id != -1`.
2. time full := full ? time full + h : 0.
3. Not full: drain `meter_drop_rate x h`, except none in the tube (`s == 2`).
4. Full: none in the air or tube; else if `id` is a flag-0x80 row:
   `meter_drop_rate_special_face x h`; else if busy and `c < 4` (an
   immediate): none; else clock `M+0x10` += h; with the grace
   `g = M+0x28 x meter_perfect_bonus`, `x` = clock if clock < g, else
   clock - g; drain `meter_drop_rate_special x x x h`. The drain grows with
   the time spent full.
5. set(value - drain) when drain > 0.
6. On the face (`s == 0`) and not busy, the window falls by h; below 0 it
   and the event count are zeroed.

**[verified]** for every step on every pair, step 4 on the full records
(section 14); the flag-0x80 branch of step 4 and a grace `g > 0` are
**[asm-only]** (no flag-0x80 row runs, the perfect count is always 0).

### 6.3 The listener `FUN_004f6c50`

- Code 4: window := (1, 0.75, 0.5, 0.25, 0.1, 0.05)[count], 0.01 past 5;
  count += 1. **[verified]**
- Code 0: perfect count += 1 when the grade has bit 1, else := 0. Code 7:
  := 0. **[asm-only]** (always 0 in the recordings).

## 7. Banking

`FUN_004f4990(landed)` ends the combo:

- `landed`: points (4.4) and sub-totals; best combo updated (`0x4f4a91`, and
  the combo copied to `S+0x190`); the total `S+4` **:= points** when
  `[*0x71bff4 + 0xa0] == 1`, else `+=` (`0x4f4d57` / `0x4f4d95`); last combo
  `S+0x1ec` (`0x4f4dcb`); entry count `S+0x1fc`; the four-kinds byte
  `S+0x200`; flag-0x80 rows -> `S+0x1e8 := 1`. In single-player career mode
  (`0xa0 == 0`) a random voice line on big combos.
- Not landed (bail): each trick entry's session count -= 1 (flag-0x20 rows
  -> `S+0x1e8 := 2`); with `0xa0 == 1` the total and sub-totals := 0
  (`0x4f4e5b`).
- Both: events 6 and 7; the chains are freed and one empty chain is made.

When it runs:

| cause | where | recordings |
|---|---|---|
| the window has run out on the face, the meter is not full, and the combo is not empty | `FUN_004f3ca0` (`0x4f3cc0..0x4f3cf4`, `0x4f3d5d`) | **[verified]** cause of 369 banks; points 176 of 176 outside write-loop artifacts (section 14) |
| a surface change (event 3) with the meter not full | S's listener `0x4f3f9c` | **[verified]** cause of 1367 banks; points 134 of 135 with a combo, 325 empty combos bank 0 (section 14) |
| cash-in: action `0xc1` reads 1.0, not in `P+0x1828`, `P+0x15d8`, the air, and the meter full: meter - 1, bank | `FUN_004f3ca0` `0x4f3cf6..0x4f3d5d` | **[asm-only]**: action `0xc1` is control 9 on device 1 (`0x5138b7..0x5138c2`), the Start.exe slot "Cash In Combo" (SESSION_START.md 4), which the recordings' `buttons` do not carry |
| a wipe-out (event 1): bail | `0x4f3e97` | **[verified]**: the total := 0 at every crash entry, and each trick of the combo comes off its session count |
| the session clock out (`FUN_004cc1d0`, not while airborne, full or in a face trick) | `0x4cc3bb` | not reached |
| `FUN_004d8c20` | `0x4d8c44` | **[asm-only]** |

**Order within a frame [verified]**: the surface change's bank runs inside
the new surface's handler (its prologue calls `FUN_004d6110`: `0x4cf5bd`
face, `0x4d48f9` air, `0x4da4b9`/`0x4da7f5` tube); what the old surface's
handler added earlier in the same frame (a face event on the launch frame)
is banked with it, and what the new handler adds after its prologue (the air
entry's event `0x3d`) starts the next combo. A crash entry sets the meter to
0 and bails first; an event the crash frame adds after that (the wipe-out
events) starts the next combo and is banked at the next window expiry.

With the meter **full**, a surface change instead appends a new chain
(`0x4f3ea7..0x4f3f30`, at most 0x20 chains): air, face and tube sections
link into one combo, and the multiplier `X` keeps counting across them.

**The total.** In every gameplay recording `S+4` equals `S+0x1ec` after
each change **[verified]**: the recordings run with `[*0x71bff4+0xa0] == 1`,
the mode that assigns the total and takes `R = 1` (the checker's fills pass
only with `R = 1`).

### 7.2 Landing (S's listener, code 0)

Sent when the rider enters state `0x11` (the landing arm, `0x4d54e9`), with
the grade `P+0xd9c` as argument; the fills there match the class and fakie
factors below **[verified]** (fill rows "landing class"), and the sloppy
penalty too (row "landing penalty": a sloppy landing of an air chain takes
the meter to 0 when it holds less than the penalty); junk is
**[asm-only]**. On the tail chain: a chain with `n >= 2` counts `S+0x1d4`, `n >= 3`
`S+0x1d8`. The landing class from the grade `0xd9c` (LANDING.md 7): 1, then
bit 1 -> 0 (perfect), bit 2 -> 2 (sloppy), bit 4 -> 3 (junk), later bits
win; `FUN_004f4790(11, class)`. Grade bit `0x10` -> chain flag 2 (fakie).
Class 2 with a non-empty combo: meter - `meter_penalty_sloppy`; class 3:
meter - `meter_penalty_junk`. With LANDING.md's bands: under 12 degrees
(grade 1) perfect; 12..30 (0) regular; 30..60 (2) sloppy; past 120 degrees
the grade has bit `0x10` (fakie) and class perfect (`0x11`), regular
(`0x10`) or sloppy (`0x12`). The recordings hold perfect, sloppy and fakie
landings on a chain with points (12 perfect, 11 sloppy, 22 with the fakie
bit; section 14); no recorded grade has bit 4, so junk is never given by a
landing.

## 8. The gate: flag-0x80 rows, the unlock test, state `0x5f`

The matcher `FUN_004f15c0` tries a row with flag `0x80` only when M's full
byte is set (`0x4f162c`, `0x4f167b`) and `FUN_00561e60(surfer, row, 0)` is
true (`0x4f16bf`; surfer = `[*0x71bff4 + 0x294 + 4 P+0x1594]`) **[asm-only]**:

- the mode word (`[*0x71bff4 + 0xa0]` when byte `0x6be139` is set, else
  `[0x6be130]`) picks the source; the bytes `0x6e28d3` or `0x6e28cf` make it
  true;
- mode 0: `FUN_004fec40` on the career save `[0x6ed270]`; other modes:
  `FUN_00561a40` on `0x7119e0`;
- both: false if the row is not in the surfer's 70-row list (`0x66a34c +
  0x28c s`); true if it is not one of the surfer's 16 special rows
  (`0x66a464 + 0x28c s`); else the unlock byte of that special slot `k`
  (`0x7119e0 + 0x3e + 0x24 s + k`, or the save's `+0x2c + k`, the career path
  also allowing the current goal's row).

The rows with flag `0x80` (trick table: the three-key face rows 9..`0x10`
that start state `0x5f`, the big air rows and two tube rows) therefore need
a full meter **and** an unlocked slot. While such a row runs the full meter
drains at the special-face rate (6.2).

What the recordings say **[verified]**: the full byte is set on live
records of a few plan-6/7 recordings only (section 14 names them); no live
record requests a flag-0x80 row (request `P+0x181c` with the request byte
`P+0x1827`) and no record is in state `0x5f`.

The plan-7 writes of `0x1574` alone (FACETRICK.md 10, LIVE_NOTES): the
matcher (`0x4cc4de`) runs before the meter update (`0x4cc55b`), so on the
written frame it did see the byte set; the update then cleared it (on the
face and not busy the full branch drains `meter_drop_rate_special x x x h
> 0`, and `set` clears the byte below 0.5), which is why every following
record reads 0 **[asm-only]**. What blocked the request on the written
frame is therefore not the byte: the unlock test (a save-game lookup) or the
input **[asm-only]**, as LIVE_NOTES already infers. To hold the meter full in
a live trial: write the value `P+0x1570 := 1.0` with the byte, or set the
float `0x6ecf20` nonzero (section 1); either way the unlock test must pass.

## 9. The 13 early `0x57 -> 0x12` launches

Not score-related. The launch test (`0x4d0ca5`, AIR.md) reads the surface
normal and the zone. The `0x57` arm's only score call is
`FUN_004f4570(3, h, 0)` at `0x4d0d75`, which writes the combo's heap entry
and nothing the rider reads **[asm-only]**. The stat bonus (`P+0x1574` in
`FUN_004c8d20`) is the meter's full byte; it is 0 on every live record of
`plan7_slide_seb_0xf`, `plan7_spinkeys_seb_bj2` and `_bl2` (the gate row of
the checker over all recordings) and the engine never sets it, so game and
engine agree on it **[verified]**. The cause is outside this lane (PROBES.md
note: one-step chains agree; the free run carries something else).

## 10. What the live lane (L2) must add

The player region already holds S's fixed part and M. Add a `score` region
per record (pointer walk, read-only), in this order:

1. Globals: `[*0x71bff4 + 0xa0]` (u32 mode), `[*0x71bff4 + 0x294 + 4 i]`
   for i = 0, 1 (surfer per player), bytes `0x6be139`, `0x6e28cf`, `0x6e28d3`,
   u32 `0x6be130`, f32 `0x6ecf20`, the 60 bytes `0x90e420..0x90e45b` (three
   wave slots: letter byte, life, slot, record), and the action value of
   `0xc1` (or add control 9 as a `buttons` bit).
2. The live combo: from `P+0x11c8` (head) follow `+0` (next) up to 4 chains
   starting from the **tail** (`head+4`, prev): per chain the payload
   `node+8..node+0x24` (0x1c bytes), then its entry list from `node+0x10`:
   up to 24 entries, each `entry+8..entry+0x28` (0x20 bytes). Pad with
   0xff; prefix the region with the chain count `P+0x11cc` and each chain
   with its entry count `node+0x14`.
3. The unlock bytes for the current surfer: `0x7119e0 + 0x3e + 0x24 s`, 16
   bytes, and `[0x6ed270] + 0x2c`, 16 bytes.

Size: 4 + 0x40 + 4 x (4 + 0x1c + 24 x 0x20) + 0x20 = about 3.3 KB.

The region also settles section 13's stale banks: on the first records after
a write, the walk shows whether the restored head `P+0x11c8` still leads to
the combo the game banks (the write restores the head and the count but not
the heap nodes).

Trials (Task 7): free surf, Sebastian and Trestles, gameplay only. A full
meter needs about one meter-value unit: air tricks with spins landed
perfectly (perfect doubles the chain twice on the meter), or many face
tricks inside the window. Record: tricks landed and failed; one wipe-out
holding a combo (bail); one cash-in (control 9, pressed only with the meter
full); one perfect landing while full (grace); one flag-0x80 request with
the meter full (and its unlock byte), or `0x6ecf20 := 1.0` for a trial that
needs the meter full.

## 11. Verification

`python tools/compare/checks/score/check_score.py` (default: the gameplay
recordings of the snap directory, no demos, plus `plan5..7_*` beside it;
`--trace A-B` writes every allowed fill to the detail file). Pairs
`N -> N+1`: consecutive, both live, neither written. Respawn exits are
scored from a zeroed meter (`FUN_004f6ac0`), crash entries from a zeroed
meter after the bail.

The combo is not recorded, so the checker tracks it: it starts empty at a
bank, a bail or a surface change, and is unknown after a write until then.
A write that lowers the meter value adds nothing (6.1), so some choices (the
lip band, a lip write that lowers the points) are invisible to the meter:
the checker keeps every combo the fills allow (with the fewest hold and
half-turn ops), and a bank's points pick among them.

After a write, a bank that misses is counted apart ("stale after a write")
until a bank matches the tracked combo or a crash empties it. An earlier
version ended that state at the first bank after the write, matched or not,
so the 15 misses in `plan7_slide_ind_0xf` (each right after a stale bank)
were counted as plain misses; they are now tagged stale.

| row | inputs from N | from the step | from N+1 | label |
|---|---|---|---|---|
| identity fc / busy / `S+0x1dc` | - | - | surface, mode, state, running trick | - |
| window | count, window | h | the number of code-4 events (from the count) | **ORACLE-FED** |
| clocks/flags | `0x1578`, `0x158c`, full, busy | h | surface, running trick; whether a fill reached 1 (the full byte) | **ORACLE-FED** (the last) |
| drain (no fill), drain while full | value, clock, perfect count | h | surface, running trick | - |
| fill: trick row added | value, mouth band, session counts, the tracked combo | h | which row (the counts); the lip band | **ORACLE-FED** |
| fill: hold / half-turn | value, the tracked combo | h | which op (hold, half-turn, F-turn) is chosen by the value | **ORACLE-FED** |
| fill: event(s) | value, the tracked combo | h | the event count; the points are inferred | **ORACLE-FED** |
| fill: landing class | value, the tracked combo | h | the grade `0xd9c` | - (the grade is the frame's own) |
| bank points (window / surface change) | the tracked combo, wave letter | - | the bank is seen as a change of `S+4`/`S+0x1ec` | **ORACLE-FED** (when) |
| bail | the tracked combo, session counts | - | the counts' drop, total 0 | **ORACLE-FED** (when) |

The figures are in section 14.

## 12. For the port (B2)

- `engine/points.rs`: S (chains, entries), M, the listener codes as calls,
  section 4's values, the tuning file read from the install (a `formats`
  reader of `key value` text; never embed its values), the event table and
  the image-only constants of section 3. Retire `scoring.rs`'s buffer
  policy: the game matches combos in the trick matcher (TRICK.md), and
  `scoring.rs`'s longest-first buffer has no counterpart.
- The five call sites named in plan 9 Task 6 map to section 5's methods:
  `face.rs` (`FUN_004c8ec0` -> trick; the zone-9 exit event `0x3f`),
  `air/flip.rs` (`0x4d497f` event `0x3d`; `FUN_004c8e80` -> trick; the F-turn
  `FUN_004f46a0`), `air/landing.rs` (`FUN_004aeed0` half-turns; the landing
  event 0 with the grade; `FUN_004f4990(1)` in `FUN_004d8c20`),
  `air/flight.rs` (chain flags `FUN_004f48a0`; the air prologue's surface
  change), `trick.rs:544` (the unlock test: no save in a clean-room port;
  play-time rule: treat specials as unlocked or locked by a port option, and
  always require the full byte).
- The meter update and the score update run after the board update; the
  mouth band is the board update's first step.
- Do every score and meter operation in f32, in the game's order (section
  4); an f64 port loses a point on long holds.
- Keep the game's quirks: the auto row of an air chain fills the meter twice
  (section 5); a write that lowers the value never lowers the meter; a fill
  that reaches 1 sets the full flag before that frame's update.
- The surface change banks from inside the new surface's handler: adds of
  the old handler earlier in the frame belong to the banked combo (7).
- ORACLE-FED reads the port must replace with play-time rules: none for the
  meter itself; the events are the gameplay code's.

## 13. Not settled

- The setter of entry flag 1 (facing the mouth): not found (`FUN_004f5990`
  clears it; none of the five methods sets it).
- The sequence-pattern table `0x66f930` (types 1..4) is read only in
  outline.
- The event ids of each call site's `k` (zone, beach, section index): the
  checker infers the points, not the id.
- The cash-in, landing class 3 (junk), chain linking with a full meter (the chain count `P+0x11cc` is 1 on every record), the unlock
  test, the flag-0x80 drain and the perfect-landing grace: no recording.
- Mode words other than 1 (`[*0x71bff4 + 0xa0]` 0, 8, 9) are not recorded.
- The lip band of an entry: a write that lowers the meter value adds
  nothing to the meter (6.1), so a lip write that lowers the entry's points
  is invisible until the bank; the checker keeps every combo the fills allow
  and the bank picks one. The value `FUN_004cdc10()` gives (section 5) is
  not modelled.
- Banks right after a write. A write restores the player region, which holds
  the combo's list head `P+0x11c8` and chain count `P+0x11cc` but not the
  heap nodes they lead to. In the plan-7 write loops the first bank after a
  write scores a combo the records never showed: in one loop every landing
  banks the session's old last combo plus the new air chain (old + 200), in
  others the landing leaves `S+0x1ec` at the old value. *Inference*: the
  restored head leads to the heap list of the session the snapshot came
  from. The checker counts the misses apart ("stale after a write") until a
  bank matches; L2's combo walk (section 10) settles it. One loop
  (`plan7_slide_ind_0xf`) also banks a combo of 160 the checker tracked as
  empty, after its writes; its 15 later misses each follow a stale bank and
  are tagged stale too.
- Open single cases: one event fill while full (`takeoff_sebastian_1`, the
  value rises by less than any event); one surface bank of 0 where the
  tracked combo held an event (`plan6_jturn_tre_1`, the only untagged bank
  miss); four bails whose lowered counts differ from the tracked combo, all
  after writes: three in `plan7_land_seb_12scan` lower counts the tracked
  (empty) combo lacks, and one in `plan7_face_tre_away` (record 5535) lowers
  fewer than the tracked combo holds (the combo has an extra trick).
- `plan7_face_tre_away` record 5526: a surface bank 18 records after a write
  scores a value between the tracked candidates (2 combos give 240 and 252,
  the record has 244). It is tagged stale; the bail at 5535 above follows it.
  Neither the lip band nor a write explains 244 yet.

## 14. Headline figures: what comes from where

One run of `check_score.py` with no arguments: 125 recordings (gameplay
snaps, no demos, plus `plan5..7_*`), 481354 live pairs, tuning keys 40/40.
"N" = record N, "N+1" = record N+1, "step" = h (body+0x80 of N+1).

| figure | inputs from N | inputs from N+1 | result |
|---|---|---|---|
| identity fc, busy, `S+0x1dc` | - | surface, mode, state, running trick | 481354 / 481354 each |
| window (count, window) | count, window | code-4 count (ORACLE-FED) | 481142 / 481142 |
| clocks/flags | clocks, full, busy | surface, trick; full byte when a fill reaches 1 (ORACLE-FED) | 481142 / 481142 |
| drain, no fill | value | surface, trick | 471619 / 471619 |
| drain while full (6.2 step 4) | value, clock, perfect count | surface, trick | 5530 / 5530 |
| fill: trick row added | value, mouth band, counts, combo | which row (ORACLE-FED) | 350 / 350 |
| fill: hold / half-turn / F-turn | value, combo | which op (ORACLE-FED) | 1607 / 1607 |
| fill: landing class | value, combo | grade | 1030 / 1030; only 23 of them change the class on a chain with points (12 perfect, 11 sloppy), 22 carry the fakie bit; the rest test class 1 |
| fill: event(s) | value, combo | event count (ORACLE-FED) | 446 / 447; a fill passes on any `k x` table value (`k <= 3`), so the event id is never predicted |
| landing penalty (sloppy) | value, combo | grade | 11 / 11 |
| bank: total == last combo | - | `S+4`, `S+0x1ec` | 2078 / 2078 |
| bank points, window expiry | combo, wave letter | the bank (ORACLE-FED) | 176 / 176; 130 of them picked the recorded value from 2-4 candidate combos, 46 had one candidate |
| bank points, surface change, combo not empty | combo, wave letter | the bank (ORACLE-FED) | 134 / 135 |
| bank points, surface change, empty combo | combo | the bank (ORACLE-FED) | 325 / 325, each banks 0 (a weak test) |
| bank misses after a write, until a bank matches | combo | the bank | 103 surface and 7 window misses, tagged and not scored (section 13) |
| bail: total := 0 | - | crash, total | 342 / 342 |
| bail: counts lowered by the combo's tricks | combo, counts | counts | 33 / 37 (4 after writes) |
| full records | - | full byte | 5739, in `plan6_air_tre_1`, `plan6_lip_seb_2`, `plan6_spin_tre_1`, `plan7_land_seb_sm2`, `plan7_slide_ind_1`, `plan7_slide_seb_1`, `plan7_slide_seb_curlj`, `plan7_slide_tre_1`, `takeoff_sebastian_1` |
| flag-0x80 requests, state `0x5f` | - | request, state | 0, 0 |

No figure is FITTED: every constant is read from the image or the install's
tuning file at run time.
