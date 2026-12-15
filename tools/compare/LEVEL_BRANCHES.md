# Level branches: every read of the level word

The level word is `[*0x71bff4 + 0x268]`, the `BEACHDATA.DAT` row of the beach
being ridden (REAL_TAP.md, "Beach"). This account lists every instruction that
reads it, says what each one decides, and whether the port does the same. Rows
are named by number only.

Plan 11 task 25 (B2-audit). Static reading of `kspsOLD.exe`; no live session.

## 0. The answer

- **147 reads and 2 writes** of the level word (measured: `reconcile.py`, below).
- **96 reads are gameplay-visible** (physics, take-off, scoring, camera,
  graphics). 51 are not: HUD and menus 16, tutorial-only 15, loaders 8,
  career 7, audio 4, one dead store.
- Of the 96, **13 branch on a row constant**. The other 83 index per-row data:
  55 read column 7 (the break direction), 25 read other `BEACHDATA` columns,
  and 3 form score-event ids from the row.
- Of the 13 constant branches, 3 are ported and 10 are not. Two of the 10 can
  never fire in a free-surf session (row 13's end-of-heat state needs a timed
  session; the row-24 flag is on a row the map does not offer).
- **Rows on the beach map:** 0-16, 18, 19, 21, 22, 23 (22 rows). Rows 17, 20
  and 24 are not on the map (section 2). The port's beach menu lists every row
  that has a stash, so it also offers these three.
- **The unported branches, by player impact:**
  1. Row 9: the pier-piece score events `0xab` and `0xaa` (`0x4abc48`).
     Ported (section 6).
  2. Row 6: the duck-dive camera branch (`0x4e1902`).
  3. Row 22: the wake's material blend (`0x5ae2c2`).
  4. Row 0: a sky node's colour animation (`0x5b2d2a`).
  5. Rows 0-13: which of two background-surfer models is used (`0x4ba5f7`,
     `0x4ba702`). Background surfers are not ported at all.

  Section 3.2 has the full ranking.

### 0.1 How the reads were found

The level word is reached three ways:

- through `*0x71bff4`;
- through `*(*0x71b80c + 0x10)`, the same object (`FUN_00573dd0` stores one
  pointer in both places, `0x574166` and `0x574169`);
- as `this` in methods of that object.

Three passes cover these:

- `checks/level_branches/scan.py` walks the Ghidra export. For each function
  it tracks which registers and stack slots hold either pointer, merging the
  state at forward jump targets. It follows methods that are called with ECX
  holding the object.
- `checks/level_branches/sweep.py` sweeps all of `.text` with capstone and
  classifies each `[reg+0x268]` by walking back to the base register's load.
  **The export has holes.** It has no `.asm` for `0x4e1620..0x4e2730` (the
  BEACH_CAM update, CAMERA.md), nor for several camera and entity functions.
  32 reads exist only in the sweep.
- `checks/level_branches/reconcile.py` merges the two passes. It adds 7
  accesses that it traces by hand; each one is argued in the script's
  docstring. `0x483fa7` is reached through a jump merge. `0x50effd`,
  `0x50f0aa`, `0x50f5fa` and `0x50f617` are in `FUN_0050e2b0`, whose `this`
  is the session object: it hands its `ESI` to `FUN_00510800` (`0x50e5df`),
  which sets the pause bit `+0xf6` that REAL_TAP.md reads at
  `*(0x71bff4)+0xf6`. `0x50dfe0` (`FUN_0050dfc0`) and the write `0x50dd0e`
  (`FUN_0050dd00`) receive the same `this` from their callers.

Other `+0x268` accesses belong to other objects (36 in the export pass, 43 in
the sweep; the two lists overlap). Examples: entity copies (`0x4b8b98`, `0x492ff3`), widgets
(`0x461dd3`), and the `FUN_00493dbe` counter. They are listed as `other` in
the scan output and are not counted.

### 0.2 Which session the port is

Two session words decide whether a branch can fire at all:

- **The mode `[*0x71bff4 + 0xa0]`.** It is 1 in free surf (TUBE.md 13; SCORE.md
  7).
- **The infinite-time byte `0x71c084`.** TAKEOFF.md 3.5 read it as 1 live.

`FUN_0050e2b0` (`0x50eb5d`) and `FUN_00514420` (`0x5145cb`) call
`FUN_00577800(0)` for mode 1, so free surf has no session limit. Mode 0 at row
12 does the same.

The 15 row-12 tests marked "tutorial" also require mode 0, so free surf never
takes them. The row-13 test lives in mode 8 (states `0x5a..0x5d`), which only
`FUN_004cc1d0` enters, and both of its clock-out paths are skipped while
`0x71c084` is set (`0x4cc245`, `0x4cc333`).

## 1. Gameplay-visible branches on a row constant

| read | function | test | rows | what it does | port |
| --- | --- | --- | --- | --- | --- |
| `0x4b525c` | `FUN_004b50e0` | `== 6` | 6 | uses range list 0 instead of 2, and the flag's start value (TAKEOFF.md 5.4) | **ported**: `engine/takeoff.rs:1264` (this base), `:1273` on lane/web-b |
| `0x4cdc33` | `FUN_004cdc10` | `== 6` | 6 | doubles the take-off ratio's `v` (`FMUL [0x669f90]` = 2.0) | **ported on lane/web-b** (`635cdbe`): `engine/takeoff.rs:828`. Not on `aa98287` |
| `0x51419d` | `FUN_00514160` | `== 0x18`, or the split-screen byte `[0x71bea8]+0x5c` | 24 | field of view 0.62 (`0x3f1eb852`), else 0.8 (`0x3f4ccccd`) | **ported** for every row on the map: `ksps-viewer/src/main.rs:1379` (0.8) |
| `0x4e1723` (test at `0x4e1902`) | `FUN_004e1620` (export hole) | `!= 6` | 6 | lets the BEACH_CAM duck-dive branch run (states `0x47`/`0x48` with `P+0x1848 > 0.75`; CAMERA.md 11) | **not ported**: `crates/ksps-game/src/ride.rs:628` says the test is not applied, so the port takes the branch on row 6 too (LOOK_COLUMNS.md 1) |
| `0x4e5c7d` | function near `0x4e5c10` (export hole) | `== 6` | 6 | in the duck-dive states, clears that camera's duck flag `[esp+0x22]` | **not ported**; *inference*: it is one of the toggle cameras (`+0x1a20..+0x1a48`, CAMERA.md 1), none of which is ported |
| `0x4abc42` (test at `0x4abc48`) | `FUN_004abc10` | `== 9` | 9 | per frame: a sphere-and-box test of the board against the pier pieces awards score event `0xab`; the second list `P+0x19e0..0x19ec` awards `0xaa` (OBJECTS.md 8, LANDING.md 6, SCORE.md 260) | **ported** (section 6): `Sim::prop_over` fills list A, and `Play::pier_frame` fills list B and raises `0xab`/`0xaa` |
| `0x5ae2ba` (test at `0x5ae2c2`) | `FUN_005ae1f0` | `!= 0x16` | 22 | the wake's material field `+0x38` (the struct at `esp+0xd4`, passed to `FUN_005c68f0`) is 2 on row 22, else 3: the blend mode, 2 = SRCALPHA/INVSRCALPHA, 3 = SRCALPHA/ONE (LOOK_COLUMNS.md 5) | **not ported**: `crates/ksps-game/src/look/spray.rs:215` draws the wake additive on every row |
| `0x5b2d2a` | `FUN_005b2790` | `== EBP` (`EBP` = 0 from `0x5b2801`) | 0 | finds the scene node named at `0x684a0c` and animates its colour `+0x1cc` and active bit: timer `0x950ec4`, state `0x683fd8` (initial 1), phase lengths `0x683fd0` = 25 s and `0x683fd4` = 35 s (constants), 1 s fades (`0x5b2d36..0x5b2f4d`; LOOK_COLUMNS.md 6) | **not ported**: nothing in `crates/` reads `0x683fd8` or `0x950ec4` |
| `0x4ba5f1`, `0x4ba6fc` | `FUN_004ba520` | switch `0..0xd` (`0x4bb290`, `0x4bb2c8`) | 0-13 | picks the model variant of the two background-surfer entities: rows 3, 4, 8-12 use base 0, rows 0-2, 5-7, 13 use base 1, plus a random pick. Rows above 13 skip the choice | **not ported**: no background-surfer entity in the port |
| `0x4e4df8` | `FUN_004e4df0` | switch `0..0x18` (`0x4e509c`) | 0-24 | picks the level's flyby animation file (the intro cinematic, FLYBY_CAM) | **not ported** (no flyby). Cinematic, not ride |
| `0x4d9dcf` | `FUN_004d9d80` | `== 0x18`, or the byte `[0x71bea8]+0x5c` | 24 | after the flyby: clears bit `0x10` of `0x6edb40` and calls `FUN_00458de0(0)` on the HUD | not needed: row 24 is not on the map |
| `0x4d61c8` | `FUN_004d61a0` (mode 8) | `== 0xd` | 13 | at the end of a timed session, forces the state to `0x5c` unless it is `0x5d` | not needed: free surf never enters mode 8 (section 0.2) |

## 2. Which rows the beach map offers

The map object is built by `FUN_00465d90` and driven by `FUN_0046a410`
(left/right) and `FUN_0046bc50` (first selectable).

- **Each row's map location is `BEACHDATA` column 43.** The column sits at
  record `+0x90`, read as `[0x6e99a0 + 0x214 r]` at `0x465f7b`. The loop runs
  over all 25 rows (`0x465f60..0x46600a`). It stores the location in the row's
  slot `+0x2dc` (`0x465f7f`).
  - A location of 0 places nothing (`0x465f82`).
  - Otherwise the first row with that location becomes the location's primary
    (`+0x53c`). Up to two more rows become its variants (`+0x540`, `+0x544`).
    Each variant is linked from the primary's slot (`+0x2e4`, `+0x2e8`) and
    links back to it through its own `+0x2e0`.
- **Navigation skips rows with location 0.** `0x46a520` (`cmp [slot+0x2dc], 0;
  sete al`) sends the cursor on to the next slot. It also skips:
  - variants, in the mode where they are chosen at their location
    (`+0x2e0 != -1`, `0x46a507`);
  - locked locations (byte `+0x54a`), unless the cheat bytes `[0x71bea8]+0x68`
    or `+0x6a` are set (`FUN_0046c4f0`);
  - row 24, by an explicit test at `0x46a4e7`.
- **Career events cannot reach these rows either.** The 32 career events
  (`0x668358`, stride `0xdc`) are attached to their row's location
  (`0x466010..0x466077`), so an event on a location-0 row would also be
  skipped. No event's row is 17, 20 or 24 (read from the image).

Column 43 is 0 on rows 17, 20 and 24, and only on those
(`checks/level_branches/rows.py 43`). So:

- **On the map:** rows 0-16, 18, 19, 21, 22, 23.
- **Sharing a location** (the later rows are variants of the first): 1 and 15;
  3 and 16; 7 and 21; 10, 22 and 23; 18 and 19. Every other row on the map has
  a location to itself.
- **Not on the map:** 17, 20, 24. The owner's live observation of row 24 agrees.
  Rows 17 and 20 are a static finding (LIVE_REQUEST in the report).

The port's menu (`ksps-viewer/src/beach_switch/menu.rs:21`, `entries`) lists
every row whose stash exists, in table order. To match the game it should
drop rows whose column 43 is 0.

## 3. What the port lacks

### 3.1 Data-driven reads (the row indexes a column)

The port reads these columns (each has a read in the appendix):

| column | what | port |
| --- | --- | --- |
| 7 | break direction | `beachdata.rs` `breaks_right`; `engine/ride.rs:341`; `rider.rs:203`; `engine/air/flip.rs:249` |
| 10-12, 14, 15 | the `0x4add40..0x4add85` handling copy | `ride.rs:341` |
| 13 | gravity (`0x4b2829`) | `ride.rs:341` |
| 35 | wave mesh | ported |
| 40 | tube word | `engine/ride.rs:1176` |
| 41 | the veto word | `engine/ride.rs:1870` |
| 46-48 | lights | `ksps-viewer/src/main.rs:3324` |
| 83, 84, 86 | ambient and light scale | `ksps-viewer/src/level.rs:265-266` |
| 87 | tube | `engine/tube.rs:531` |

The 55 column-7 reads sit in functions the port implements in part. The column
is available to every one of them, but this audit did not check each function.

Columns read through the level word that no port file reads:

| column | reads | what (from the accounts) | impact |
| --- | --- | --- | --- |
| 20-34 | `0x5c2d4d` (`FUN_005c2d20`), `0x5b4a87` (cols 27, 29) | the Dark/Underwater/High/Core/Trans/Sun tweak values; copied to globals that the PC renderer never reads (27, 29 only by the lightning flash, 32-34 only into an unread normalised vector; LOOK_COLUMNS.md 2) | none on PC |
| 36-38 | `0x50effd`, `0x53d285` | the lens-flare node's world position, plus the line-of-sight test (LOOK_COLUMNS.md 3) | rows that have a flare |
| 42 | `0x50e763`, `0x521e56`, `0x523bf5` | the rider's outfit, not the shadow: 0 hides sections with material ids `0x5c`, `0x5d`, 1 hides `0x63`, `0x5f`, `0x5e` (`0x521e85..0x521fb0`), and the value becomes the IFL frame `R+0x90` when the surfer field allows; the shadow load before it is unconditional (LOOK_COLUMNS.md 4) | every row (outfit) |
| 39 | `0x4ab4ce`, `0x5777a1` | the session limit when mode is not 0 | none in free surf (section 0.2) |

### 3.2 Unported branches ranked by player impact (map rows only)

1. **Row 9, pier score events `0xab` and `0xaa`** (`0x4abc48`; 1000 points each
   in the table `0x633300`). Row 9 is the plan's default beach. **Ported**; section 6
   has the account. The original port task was: fill the hit lists as `FUN_004cc580` does
   (called from the board update at `0x4b2dd9`), then run `FUN_004abc10`'s
   test from the objects update when the level is 9.
2. **Row 6, BEACH_CAM duck-dive branch** (`0x4e1902`). On row 6 the game skips
   the duck-dive camera, so the eye is not pinned and `off.z` is not clamped
   to -0.25. The viewer applies the branch on every row. Every duck dive on
   row 6 is framed differently. Port task: pass the level into `CamInputs` and
   test `level != 6`.
3. **Row 22, wake blend 2 instead of 3** (`0x5ae2c2`). The wake looks different
   on one row: alpha-blended instead of additive (LOOK_COLUMNS.md 5).
4. **Row 0, the sky node animation** (`0x5b2d2a..0x5b2f4d`). A colour/alpha
   animation of one scene node. Purely visual, one row.
5. **Rows 0-13, background-surfer model variant** (`0x4ba5f7`, `0x4ba702`).
   This matters only once background surfers exist in the port.
6. **Row 6, the toggle camera's duck flag** (`0x4e5c7d`). This matters only
   once that camera is ported.
7. **Flyby per row** (`0x4e4df8`). The intro cinematic, not riding.

Higher than items 3-7, but not branches: columns 20-34 and 36-38
(section 3.1), which change how every row looks.

### 3.3 Per-row score-event ids (values do not depend on the row)

| read | event | value | port |
| --- | --- | --- | --- |
| `0x4d0b99` | `0x5f + L` (`0x4d0ba9`) | 750 for every row | `engine/points.rs:1253` (stands in with level 0) |
| `0x4d97b9` | `2L` and `2L + 1` (`0x4d98ef`, `0x4d98a8`) | 200 and 300 for every row | `engine/points.rs:1239` (stands in with level 0) |
| `0x4cf5a5` (slot `[esp+0x48]`, read back at `0x4cfc4e`, `0x4cfc77`) | `0x91 + L` and `0x78 + L` (`0x4cfc5f`, `0x4cfc85`) | 750 and 500 for every row | the events are not ported (`engine/points.rs:40`). That is not a row difference |

The id is compared only with the previous event's id. One session has one row,
so the stand-in changes nothing.

## 4. Not gameplay

| group | reads |
| --- | --- |
| tutorial (mode 0 and row 12) | `0x44e8f4`, `0x45531e`, `0x456be4`, `0x47ed67`, `0x483fa7`, `0x484117`, `0x4cc482`, `0x4da23c`, `0x4db671`, `0x4f3ffc`, `0x4f437c`, `0x4f4a1a`, `0x50e587`, `0x50eb5d`, `0x5145cb` |
| HUD and competition displays | `0x446506`, `0x44710f`, `0x44f8a9`, `0x453bb7`, `0x45644a`, `0x4567cc`, `0x45690c`, `0x4588b2`, `0x45a245`, `0x45a4c5`, `0x45a608`, `0x45a6b3`, `0x4695d2`, `0x481a8f`, `0x497623`, `0x4fe57d` |
| career and profile | `0x46f756`, `0x493fc3`, `0x494031`, `0x494064`, `0x494245`, `0x4949c2`, `0x516b5c` |
| loaders and names | `0x50df50`, `0x50dfe0`, `0x50f0aa`, `0x50f5fa`, `0x50f617`, `0x53cd15`, `0x5bbb1c`, `0x5bdc78` |
| audio | `0x4f6e3d`, `0x4ffe2d`, `0x4fff2c`, `0x515905` |
| dead store | `0x5bc3f0` |

Three notes on the tutorial group:

- `0x4cc482` resets the 180 s idle-pause timer when the mode is 1 **or** the
  row is 12. Free surf therefore resets it on every row.
- `0x4db671` swaps the tube constants (0.6 becomes 0.2; TUBE.md).
- `0x50eb5d` and `0x5145cb` make the session unlimited.

All of these are mode 0 only.

The row-6 HUD reads show a heat score as the mean of two values (`× 0.5`,
`0x62e3b4`) instead of three (`× 1/3`, `0x62fc24`), formatted with `%.1f`
(`0x6606c4`). This is competition display, not free surf.

## 5. Writes

- `0x50dcea` (`FUN_0050dcd0`): row := the career event's row
  (`[0x668358 + 0xdc i]`); `+0x264 := i`.
- `0x50dd0e` (`FUN_0050dd00`): row := the argument; `+0x264 := 0x1f`.
  `FUN_0050dd20` matches the row by name against column 1 (`0x6e9860`,
  25 rows to `0x6ecc54`).

## 6. Row 9: the pier score events (ported)

Two hit lists in the player, three object pointers and a count each:
list A `P+0x19d0..0x19d8` (count `0x19dc`) and list B `P+0x19e0..0x19e8`
(count `0x19ec`). The board update fills list A on every row. The manager
check reads both lists and raises the events on row 9 only. Event table
`0x633300`: `0xab` and `0xaa` are 1000 points each. Every address below is
checked by `tools/compare/checks/pier/pier_reads.py`.

**The pier is testable only about 4 s per load.** All three tests below
(6.1 query, 6.2 check, and the crash test OBJECTS.md 4) skip an object
whose scene bit 9 ("active") is clear (6.0). Live, the eleven pier pieces
spawn once per load, when the session clock passes 25 s (in free surf
usually by the +10 at a wipe-out), are active until the next break change
(the next respawn), and never spawn again until a reload (6.6).

### 6.0 The scene object's active bit (bit 9 of `obj+0x70`)

- Getter `vtbl+0xa8` (vtable `0x62e6c8`) = `0x41b020`: `[ecx+0x70] >> 9 & 1`.
  The three gates call it: `0x4abdfa` (`FUN_004abc10`, 6.2), `0x4ac1f5`
  (`FUN_004ac180`, 6.1) and `0x4ab8df` (`FUN_004ab790`, the crash test).
- Setter `vtbl+0xac` = `0x425360(on)`. Nothing when the bit already equals
  `on`. With `on` = 1 it sets the bit (`or ah,2` at `0x425388`, stored at
  `0x42538d`) **only if bit 18 of `obj+0x18c` is clear**
  (`0x42537a..0x425386`); with bit 18 set it leaves the bit clear. With
  `on` = 0 it clears the bit (`and ah,0xfd` at `0x425399`) whatever bit 18
  is.
- Calls with 1: the static spawn (`0x4b89e3` in `FUN_004b8900`; entry
  vtables `0x633700` and `0x633770`) and `0x4b7b7d`. Calls with 0: the
  spawn parser (`0x4b8264`), the despawn (`0x4b8b16`) and `0x4b7c9a`. No
  level-file flag reaches it.
- Bit 18 of `obj+0x18c` is set, as a named bit, by the debug
  object-visibility menu: `FUN_00576010` (reached only through the menu
  vtable at `0x63a880`) walks the table `0x71b708` (filled by the menu page
  builder at `0x575c98` from the scene's object list) and, for each object
  whose checkbox (`0x71beb0`) differs from its active bit, sets bit 18
  (`or eax,0x40000`, `0x576050`) when it switches an active object off,
  clears it (`and eax,0xfffbffff`, `0x576057`) when it switches one on, then
  calls the setter, so a later spawn does not undo the menu. The menu is
  **not** the only possible writer: the 0x18c word is also stored whole at
  about 30 sites (`0x40962f`..`0x4255b2`), and the mask setters
  `vtbl+0x58` OR in or clear a caller's mask (`0x41ae30` on the scene
  object vtable `0x62e6c8`; `0x570c30` on vtable `0x63a4c8`, which also
  passes the mask to each child at `+0x1f0..+0x1f4`). `0x41ae30` reads its
  mask from the stack (`[esp+4]`, `0x41ae38`); the callers push register
  values there, not immediates, so which masks reach it is not audited and
  no caller has been shown to pass `0x40000`. `FUN_004206b0` (callers `0x41eb66`,
  `0x56eaf9`) copies `+0x18c` from a source object except the bits
  `0xc0f00` (`and edx,0xfff3f0ff` `0x4206e2`, `or eax,0xc0f00` `0x4206f8`),
  so it keeps its own bit 18; but it copies bits `0x20080300` of `+0x70`
  (`0x4206bb`), bit 9 included, from the source, a way to the active bit
  that skips the setter's bit-18 test. Its tail: if bit 20 of the new
  `+0x18c` is set it tail-calls `vtbl+0x9c(1)` (`shr eax,0x14` / `test al,1`
  `0x420706..0x42070b`, `jmp [eax+0x9c]` with 1 stored as the argument
  `0x42070d..0x420717`). **read**. **Measured** (6.6): on the
  pier pieces bit 18 is 0 before, during and after the spawn (the word
  reads `0x400` or 0), and the menu's table is never filled; the port
  keeps bit 18 clear.

### 6.1 The board update: what the rider is over (list A)

`0x4b2d95..0x4b2dd9`, in the board update (`M = P+0x36c`), on every row:

1. Skip when wiped (byte `M+0xa08` = `P+0xd74`) or grounded (byte
   `M+0xe8` = `P+0x454`).
2. The point is the world translation (`node+0x4c` then `+0x30`) of the
   model `[M+0x9bc]` = `P+0xd28`. The radius is 1.0 (`PUSH` at `0x4b2daf`).
   The query is `FUN_004ac180(x, y, z, r)` on the object manager
   `*0x6e8d60`. **Measured** (6.5): `P+0xd28 == P+0xe1c` on every live
   record, and its world translation is the recorded `node2` (board node)
   translation, not the `P+8` node (the recorded `node`, the rider's
   position): it sits `0.6192` below it along the `P+8` node's row 1.
3. `FUN_004ac180` walks the entries in list order. It keeps entries that are
   live (`+0x16`), collidable (`+0x18`) and active (scene bit 9, 6.0). It tests the
   point against the object's circle in x and z:
   `(pz-oz)² + (px-ox)² <= (r_o + r)²`, where `o` is the object's translation
   and `r_o` is `vtbl+0x68` (with the fallback under **The radius** below).
   Each entry that passes is then judged by name (`obj+0x7c`):
   - no `"sebastian_pier"` (`0x670744`) in the name: returned at once;
   - `"sebastian_pier"` but no `"sebastian_pier_"` (`0x670734`): never
     returned;
   - a pier piece: returned when the point is over its box. The test is
     `maxY <= py` and `minX <= px <= maxX` and `minZ <= pz <= maxZ`, all
     inclusive.
4. `FUN_004cc580(P, obj)`. If the object is not list A's last pointer (or
   the list is empty), it finds the object's entry (`FUN_004ab770`) and
   calls `entry vtbl+0x1c` (`0x4b74e0`: sets `+0x19`, was-hit). Then, if the
   count is below 3 (`0x4cc5df`), it appends the object unless it is
   already listed. If the name holds `"sebastian_pier"`, it starts sound
   `0x34` (`FUN_0058b230(0x34, obj, 0)`).

So list A records the objects the airborne rider passed over, up to three.
It is emptied only by the existing zeroing sites (`limits.rs` `P19D0`): the
crash, `FUN_004b14e0`, and the trick request.

**Names.** The spawn parser stores the spawn line's entity name at
`obj+0x7c` (`0x4b827c`) and lower-cases it in place (`0x4b8291` calls
`0x59f100`). The test `FUN_0059efd0` is a case-sensitive find; `-1`
(`0x682608`) means not found.

**The box.** It is built from the collide object's (`obj+0x13c`,
`vtbl+0xd8`) records, each moved by the object's world translation
(`obj+0x4c`, `+0x30`). The records are 0x24 bytes each, starting at the
pointer `collide+0x10` (`0x4ac3bc`). Their count comes from the other
vector: `(collide+0x24 - collide+0x20) / 0x24` (`0x4ac393..0x4ac3b2`). A
record's position is its first three floats. The minima start at
`FLT_MAX`. All three maxima, y included, start at `FLT_MIN` (`0x00800000`,
at `0x4ac355` and `0x4abf54`), not at `-FLT_MAX`. A piece wholly below 0
on an axis (x, y or z) therefore gets a box whose maximum on that axis is
about 0.

**The radius** `vtbl+0x68` is `0x41aee0`, `FLD [ECX+0x88]`. `obj+0x88` is
set at `0x41cffc` from the drawn mesh (`obj+0x11c`) `vtbl+0x20`, which is
mesh `+0x90`. `0x5506c0` computes that value as the distance from the
drawn mesh's box centre to its farthest vertex.

The radius has two fallbacks, in both functions and for both the object
and the board (`0x4ac20e`, `0x4abd4a`, `0x4abe71`):
1. If the radius is below 0.01 (`0x62e2cc`) and a collide object exists,
   the radius is the collide object's `vtbl+0x18` (`0x4ac237`).
2. If the radius is still below 0.01 and `vtbl+0x138` is not null
   (`0x4ac253`), that object's `+0x30` and `+0x38` are added to the
   centre's x and z, and its `+0x40` becomes the radius.

### 6.2 The manager check: the events

The world update runs the player loop (`0x52832e`, `CALL [EDX+4]` on each
player) and then the object manager's update `FUN_004ab5e0` (`0x528349`).
`FUN_004abc10(P)` therefore sees the rider the player update just left.

Inside the manager update, two things come first: the drift sums
(`+0x290..0x298`) and `FUN_004ace80` (`0x4ab690`, only when
`[*0x71bff4+0xa0]` is 0). Then the call to `FUN_004abc10` (`0x4ab6b0`),
then the list's spawn, drift and fade loop. `FUN_004abc10` returns unless
the level word `[*0x71bff4+0x268]` is 9 (`0x4abc48`). The score object is
`S = P+0x1008`.

1. **Over (`0xab`).** When grounded (byte `P+0x454` = 0): for each list-A
   object whose name holds `"sebastian_pier"`,
   `if !FUN_004f4550(0xab) FUN_004f4300(0xab)` (`0x4abcbc..0x4abcd7`).
   List A is not cleared here. The add repeats every grounded frame, and the
   tail-chain test stops the repeats.
2. **Under: the board against the pieces.** It takes the `"BOARD"` node of
   the model `*(P+0xe1c)` (`FUN_0056f750`): its world translation `b` and
   its radius `r_b` (`vtbl+0x68`). **Measured** (6.5): `b` equals the
   model's translation (6.1) within 0.001 in the riding states `4a`, `1c`,
   `32`, `3d`, `24`; in `2`, `4`, `5` and `6` the clip poses it up to 0.665
   away. It then tests each live, collidable,
   active entry whose name holds `"sebastian_pier_"`:
   - a 3D sphere test, `|b - o|² <= (r_o + r_b)²`;
   - the same box (`0x4abf4e..`), with strict bounds: `by < maxY` and
     `minX < bx < maxX` and `minZ < bz < maxZ`. There is no test against
     `minY`.

   A pass appends the object to list B (`FUN_004cc680`: max 3, no repeat)
   and sets this frame's hit flag.
3. **Leaving.** If wiped (byte `P+0xd74`), list B := 0. Otherwise, if no
   piece was met this frame and list B's count is above 0: list B := 0, and
   `0xaa` is added with the same tail-chain test (`0x4ac139..0x4ac168`).

`FUN_004f4550(id)` asks whether the tail chain holds an event entry (kind 1)
with that id: `[S+0x1c0]` is the chain list; its `+4` is the last chain,
whose `+8` is passed to `FUN_004f57c0`. `FUN_004f4300` is the ordinary event
add (SCORE.md).

What this means for play on row 9:
- `0xab`: land after flying over a pier piece's deck. It is scored once per
  chain.
- `0xaa`: ride with the board under a pier piece's deck, then come out the
  other side without wiping out.

The goal text "JUMP THE PIER" belongs to `0xab`.

### 6.3 The port

| game | port | label |
| --- | --- | --- |
| `0x4b2d95..0x4b2dd9`, `FUN_004cc580` | `Sim::prop_over` (`engine/limits.rs`), called by `board_update` (`engine/ride.rs`) before lift and landing | rule exact |
| `FUN_004ac180` | `Level::over` (`engine/objects.rs`) | rule exact |
| `FUN_004abc10` | `Play::pier_frame` (`engine/objects.rs`) and `points::pier_frame` (`engine/points.rs`), called by `Session::pier_check` after the rider's step (also on the unported-state path) | rule exact |
| the box | `objects::pier_box`, over `Shape::verts` | *inference*: the records are the collide mesh's vertices. The loader `FUN_00552b10` writes the same record into both vectors |
| `r_o` (`vtbl+0x68`) | `Shape::radius`, the collide mesh's centred bound | FITTED: the game reads the drawn mesh, which the port does not load. The two fallbacks below 0.01 are not modelled |
| the active bit (6.0) | `Entry::active`, set by `Entry::set_active` (`0x425360`) at the spawn unless `Entry::kept_off` (bit 18), cleared by the parser, the despawn, the reset and the break change; `Level::over`, `Level::under` and `Level::test` check it | rule exact |
| bit 18 of `obj+0x18c` | `Entry::kept_off`, false at load and never set (the debug menu and unaudited mask setters can write it, 6.0) | measured 0 on the pier (6.6) |
| the break change's despawn (`FUN_005bdd80` -> `FUN_004ab480`) | `Play::change_break`, called by `Session::next_wave` on the frame the session moves to the next wave slot; `Play::tick` catches other changes a frame later | rule exact; same frame as live (6.6) |
| the model's translation (6.1) | `ride::model_t(now_node, now_rot)`: record N's rider node less `RIDER_NODE_UP` along its row 1 (the inverse of the rule that builds the rider node from the board node) | FITTED offset 0.61922 (`RIDER_NODE_UP`); 6.5 refits 0.61921 on the live log, and on 60 recordings the rule gives the recorded `node2` translation exactly on every airborne, not wiped record |
| the `"BOARD"` node and `r_b` (6.2) | the board node the node mirror leaves for the stepped body (`ride::board_node_t`, the rule `ride_step_timers` starts from), and the radius of the level's board shape | measured equal to the recorded `node2` translation on every not-wiped record of 60 recordings; the BOARD node's clip pose in states 2, 4, 5, 6 (up to 0.665, 6.5) is not modelled. FITTED (radius) |
| list entries (pointers) | entry index + 1 | representation |
| sound `0x34` | note `unmodelled:pier sound 0x34` | not modelled |
| `+0x19` was-hit | `Entry::was_hit` | rule exact |

**Order.** The player loop (`0x52832e`) runs before the manager update
(`0x528349`). The port therefore runs the check after the rider's step, on
the stepped rider, at the end of `Session::tick`. `0xab` is added on the
touchdown frame, and `0xaa` on the frame the board leaves the box.

Where `Play::tick` (the list's spawn, drift and fade) sits relative to the
step is OBJECTS.md 7.1's question, and it is not traced here. The port
keeps that frame before the step, so the check sees this frame's drift.

**The mesh test.** The port's object collision (`Level::test`, OBJECTS.md)
uses the collide triangles as a FITTED stand-in for the game's test. A
middle piece's collide mesh has posts every 2 units along z, so a board
inside the box in the port nearly always touches a post and crashes. In the
port, `0xaa` is therefore rarely reachable at a middle piece. The test
`row_9_pier_scores` removes the piece's triangles to check the rule. Live (6.5), with bit 9 forced on, the rider wiped at piece
10 on the path that passes through it with bit 9 clear.

**Row 9 free surf in the port** (`row_9_free_surf_pier_once`, no input,
80 s): the pieces spawn on tick 837, the wipe-out entry of the second life
(break 1) where the clock goes 19.967 -> 29.967; they despawn on tick 1075,
the respawn into break 2; piece 0 is left at (-28.18, 0, -230.17); nothing
spawns again. Live (6.6): the same life, clock 19.41..19.79 -> 30.03..30.08,
despawn at the break 1 -> 2 respawn, piece 0 at (-28.13, 0, -230.12). Port
and game agree on the trigger; no port change to the spawn rule was needed.

**The record step** has no lent list, so `prop_over` does nothing there,
and the pier check runs in play only.

### 6.4 LIVE_REQUEST (answered: 6.5)

Row 9, free surf, after the clock passes 25 s (the pieces spawn then).
The frame order is settled statically (6.3). Two trials:
- jump over the pier and land past it;
- ride under the pier and out the other side.

Log every frame:
- `P+0x19d0..0x19ec`;
- bytes `P+0x454` and `P+0xd74`;
- `P+8` and `P+0xe1c` (equal or not);
- the world translations of `*(P+0xe1c)`'s node `+0x4c` and of its
  `"BOARD"` node;
- the score object's tail-chain event ids (or the running score).

The trials answer:
- (a) whether `0xaa` can be earned at a middle piece;
- (c) whether the two nodes match the port's stand-ins.

### 6.5 The live answer (`captures/compare/b4-pier-live.md`)

Row 9 free surf, clock `0x71c07c` 300..950 s, logs
`captures/compare/live/b4-pier/*.csv` (12 700 records) and the recordings
`plan11_b4_pier_{a1,p1,f1}.snap`.
- The eleven list entries named `sebastian_pier*`: `+0x16` = 1, `+0x18` =
  1, `obj+0x70` = `0x20010103` (bit 9 clear) throughout. Their world
  translation never changed. No record had list A or list B non-empty; no
  `0xab`/`0xaa` was scored. The rider rode through piece 10's footprint (x
  -31.2, z ~8.5) without a hit. With bit 9 written on (trial f1) the same
  path wiped out at piece 10 (`+0x19` set on that frame).
- The world translation of piece 0 read (-28.13, 0, -230.12); its script
  position is (-50, 0, -250). The difference (21.87, 0, 19.88) is about 4 s
  of drift at (5.5, 0, 5.0)/s: the pieces had spawned and drifted, then
  despawned, before these trials began (6.6).
- (a) `0xaa` at a middle piece: not reachable in these trials (pieces
  despawned, bit 9 clear).
- (c) the nodes: `P+0xe1c == P+0xd28` on every record; `P+8` is another
  node. In body terms the model's translation is the body position plus
  (0, 0.1, 0.2) along the body rows (the port's `body_node_t`) on every
  not-wiped record; against the `P+8` node it is `-0.61921` (mean; every
  record within 0.0007, the CSV prints 3 decimals) along the `P+8` node's
  row 1, the port's `RIDER_NODE_UP` (0.61922). The BOARD node equals it in
  the riding states and is posed away by the clip in states 2, 4, 5, 6 (row
  1 offsets -0.745, -1.088, -0.720, -0.720 against the `P+8` node).
- Offline (`tools/compare/checks/pier/node_fit.py`, which also refits the
  offset above; 60 recordings with a `node2` region): the
  recorded `node2` translation equals `board_node_t` (body rule) on every
  not-wiped record (max 0.0000), and equals the `P+8` node less 0.61922
  along its row 1 on every airborne record.

### 6.6 The spawn, live (`captures/compare/b6-pier-bit18.md`)

Row 9 free surf from the load, three loads, no input (the rider lies prone,
wipes out about 15 s after each respawn); logs
`captures/compare/live/b6-pier/load{1,2,3}.csv`.
- Bit 18 of `obj+0x18c` is 0 on all eleven pieces in every row (the word
  reads `0x400` on pieces 0, 1, 3..7 and 0 on 2, 8, 9, 10). The debug table
  `0x71b708` is never filled (its count reads -2).
- The spawn runs once per load: on the frame the rider enters `0x54` in
  break 1 (the break index `mgr+0x2a0` goes 0 -> 1 -> 2 -> 0 at each
  respawn), when the clock jumps from about 19 to 30 (the +10 at the
  wipe-out). `+0x10` and `+0x14` go 0 -> 1 and bit 9 is set on all eleven
  on that frame (`obj+0x70` `0x20010103` -> `0x20014303`).
- The despawn comes 95..102 frames later, on the frame the break index goes
  1 -> 2: `+0x14` -> 0, bit 9 -> 0, `+0x10` stays 1. A later life in break
  1 does not spawn them again (`+0x10` is the spawn count and the beach
  script's spawn needs it 0). A reload resets `+0x10` and the clock to 0.
- The port's rule (OBJECTS.md 3: beach-script spawn on `time < clock` with
  count 0; the break change's despawn keeping the count) gives the same
  frames (6.3, "Row 9 free surf in the port").

## Appendix: every access

Group key:

- **B**: branch on a row constant (section 1)
- **C7**: reads column 7
- **DAT**: reads another column
- **EV**: per-row score event
- **HEAT**: the row-13 end-of-heat branch
- **TUT**: tutorial
- **UI**: HUD or menus
- **CAR**: career and profile
- **LD**: loaders and names
- **AUD**: audio
- **DEAD**: dead store
- **W**: write

"hole" marks code with no `.asm` in the export (found by the sweep).
`FUN_004e1620`, `FUN_004e2770` and `FUN_004e0f60` are named in CAMERA.md.

| address | function | group | note |
| --- | --- | --- | --- |
| `0x402181` | FUN_00401fc0 | C7 | col 7 stored into an object (+0x8) |
| `0x40360c` | hole ~0x4035xx | C7 | col 7 with the break-effect list 0x90cd20 |
| `0x4037c8` | hole ~0x4037xx | C7 | col 7 with the break-effect list 0x90cd20 |
| `0x446506` | FUN_00445e30 | UI | col 40 != 0 or row 6: HUD counters zeroed |
| `0x44710f` | FUN_00447100 | UI | rows 0, 6, 9, 11 (or tip 0/1): in-ride tip shown |
| `0x44e8f4` | FUN_0044e050 | TUT | mode 0 and row 12: tutorial HUD object created |
| `0x44f8a9` | FUN_0044e050 | UI | name col 3 formatted for HUD |
| `0x453bb7` | FUN_00453670 | UI | col 7 to a HUD widget |
| `0x45531e` | FUN_004551d0 | TUT | mode 0 and row 12: tutorial call |
| `0x45644a` | FUN_004562b0 | UI | row 6: heat score shown as mean of 2, else of 3 |
| `0x4567cc` | FUN_004562b0 | UI | row 6 -> label set 0, row 8 -> 1, else 2 |
| `0x45690c` | FUN_004562b0 | UI | name col 3 |
| `0x456be4` | FUN_004562b0 | TUT | mode 0 and row 12: tutorial call |
| `0x4588b2` | hole ~0x4588xx | UI | row 6: two score widgets not drawn |
| `0x45a245` | FUN_0045a1b0 | UI | row 6: mean of 2 vs 3 (score text) |
| `0x45a4c5` | FUN_0045a4c0 | UI | row 6: mean of 2 vs 3 (score text) |
| `0x45a608` | FUN_0045a590 | UI | row 6: mean of 2 vs 3 (score text) |
| `0x45a6b3` | FUN_0045a670 | UI | row 6: mean of 2 vs 3 (score text) |
| `0x4695d2` | hole ~0x4695xx | UI | map: cursor slot == current row starts the ride |
| `0x46f756` | FUN_0046f720 | CAR | career goal thresholds (FUN_00561bb0(level, 9, ..)) |
| `0x47ed67` | hole ~0x47edxx | TUT | row 12 and mode 0: tutorial text |
| `0x481a8f` | FUN_00481a10 | UI | name col 3 |
| `0x483fa7` | hole ~0x483fxx | TUT | row 12 and mode 0: tutorial HUD state |
| `0x484117` | FUN_004840c0 | TUT | row 12 and mode 0: tutorial HUD state |
| `0x493fc3` | FUN_00493f40 | CAR | per-row widget value |
| `0x494031` | FUN_00494020 | CAR | career goal thresholds |
| `0x494064` | FUN_00494020 | CAR | career goal thresholds |
| `0x494245` | hole ~0x4942xx | CAR | per-row widget value |
| `0x4949c2` | FUN_00494960 | CAR | career goal thresholds (mode 3) |
| `0x497623` | FUN_004973a0 | UI | name col 3 |
| `0x4ab4ce` | FUN_004ab480 | DAT | col 39 (session limit) when mode != 0; objects break gate |
| `0x4abc42` | FUN_004abc10 | B | row 9: pier tests, events 0xab and 0xaa (section 6) |
| `0x4ac78e` | FUN_004ac4e0 | C7 | col 7 |
| `0x4add2d` | FUN_004add10 | DAT | cols 10, 11, 12, 14, 15 to the handling globals |
| `0x4ae178` | FUN_004ae080 | C7 | col 7: the camera axis hand (CAMERA.md) |
| `0x4aefe6` | FUN_004aefb0 | C7 | col 7: steering sign |
| `0x4b0121` | FUN_004b0110 | C7 | col 7: body x +-1 |
| `0x4b18d1` | FUN_004b1830 | C7 | col 7 (landing) |
| `0x4b1b37` | FUN_004b19e0 | C7 | col 7 (landing) |
| `0x4b24eb` | FUN_004b2480 | DAT | col 13 (gravity) at 0x4b2829, via a stack copy |
| `0x4b2a9e` | FUN_004b2480 | DAT | col 41 (board update) |
| `0x4b3eaa` | FUN_004b2480 | C7 | col 7 (board update, tube) |
| `0x4b525c` | FUN_004b50e0 | B | row 6: range list 0, else 2 |
| `0x4b893c` | FUN_004b8900 | C7 | col 7 (static entity spawn) |
| `0x4ba5f1` | FUN_004ba520 | B | rows 0..13: background-surfer variant A |
| `0x4ba6fc` | FUN_004ba520 | B | rows 0..13: background-surfer variant B |
| `0x4bb69e` | hole ~0x4bb6xx | C7 | col 7 (entity script) |
| `0x4bca5d` | hole ~0x4bcaxx | C7 | col 7 (entity script) |
| `0x4bd22c` | hole ~0x4bd2xx | C7 | col 7 (entity script) |
| `0x4bd3c5` | hole ~0x4bd3xx | C7 | col 7 (entity script) |
| `0x4bd5d6` | hole ~0x4bd5xx | C7 | col 7 (entity script) |
| `0x4bdd25` | hole ~0x4bddxx | C7 | col 7 (entity script) |
| `0x4be189` | hole ~0x4be1xx | C7 | col 7 (entity script) |
| `0x4bfbdf` | hole ~0x4bfbxx | C7 | col 7 (entity script) |
| `0x4c02e8` | hole ~0x4c02xx | C7 | col 7 (entity script) |
| `0x4c048f` | hole ~0x4c04xx | C7 | col 7 (entity script) |
| `0x4c0965` | hole ~0x4c09xx | C7 | col 7 (entity script) |
| `0x4c1121` | hole ~0x4c11xx | C7 | col 7 (entity script) |
| `0x4c12a5` | hole ~0x4c12xx | C7 | col 7 (entity script) |
| `0x4cc482` | FUN_004cc400 | TUT | mode 1 or row 12: 180 s idle-pause timer reset |
| `0x4cd2a8` | FUN_004cd2a0 | C7 | col 7 (carve family) |
| `0x4cd35c` | FUN_004cd2a0 | DAT | col 40 to FUN_004f4570 (score) |
| `0x4cdc33` | FUN_004cdc10 | B | row 6: take-off ratio v x 2.0 |
| `0x4cf5a5` | FUN_004cf580 | EV | events 0x91+L (0x4cfc58), 0x78+L (0x4cfc81) |
| `0x4d0199` | FUN_004cf580 | DAT | col 40 and col 7 |
| `0x4d0b99` | FUN_004cf580 | EV | event 0x5f+L (0x4d0ba9) |
| `0x4d0de0` | FUN_004cf580 | C7 | col 7 |
| `0x4d0e30` | FUN_004cf580 | C7 | col 7 |
| `0x4d19fd` | FUN_004cf580 | DAT | col 40 |
| `0x4d1b5c` | FUN_004cf580 | DAT | col 40 |
| `0x4d4aae` | FUN_004d48d0 | C7 | col 7 (air) |
| `0x4d61c8` | FUN_004d61a0 | HEAT | row 13: mode-8 state forced to 0x5c |
| `0x4d628c` | FUN_004d61a0 | C7 | col 7 (mode 8) |
| `0x4d8b75` | FUN_004d8b20 | C7 | col 7 (duck dive) |
| `0x4d97b9` | FUN_004d9790 | EV | events 2L (0x4d98ef), 2L+1 (0x4d98a8) |
| `0x4d9996` | FUN_004d9940 | C7 | col 7 |
| `0x4d9adc` | FUN_004d9ad0 | C7 | col 7 (range list) |
| `0x4d9dcf` | FUN_004d9d80 | B | row 24: post-flyby HUD flag |
| `0x4da23c` | FUN_004d9e40 | TUT | mode 0 and row 12: FUN_00570f00 skipped |
| `0x4da40c` | FUN_004da400 | DAT | col 40 (tube) |
| `0x4da64e` | FUN_004da5f0 | C7 | col 7 (tube) |
| `0x4db39a` | FUN_004db360 | DAT | col 40 and col 7 |
| `0x4db517` | FUN_004db4e0 | C7 | col 7 |
| `0x4db671` | FUN_004db640 | TUT | mode 0 and row 12: tube constants 0.2 (else 0.6) |
| `0x4db744` | FUN_004db640 | DAT | col 87 (tube) |
| `0x4dc26f` | hole ~0x4dc2xx | C7 | col 7 |
| `0x4dc6ff` | FUN_004dc520 | C7 | col 7 |
| `0x4de5ff` | hole ~0x4de5xx | C7 | col 7 |
| `0x4df7be` | hole ~0x4df7xx | C7 | col 7 (duck-dive states) |
| `0x4e091a` | FUN_004e08f0 | C7 | col 7 (camera) |
| `0x4e0f89` | FUN_004e0f60 (hole) | C7 | col 7: BEACH_CAM reset |
| `0x4e10eb` | hole ~0x4e10xx | C7 | col 7 |
| `0x4e1723` | FUN_004e1620 (hole) | B | row 6: duck-dive camera branch skipped (0x4e1902); col 7 (0x4e1979, 0x4e1cd3) |
| `0x4e27d7` | FUN_004e2770 (hole) | C7 | col 7: BEACH_CAM offset (0x4e280d) |
| `0x4e3612` | FUN_004e35e0 | C7 | col 7 (camera) |
| `0x4e37b6` | hole ~0x4e37xx | C7 | col 7 (camera) |
| `0x4e45b6` | FUN_004e4140 | C7 | col 7 (wipe-out camera) |
| `0x4e4df8` | FUN_004e4df0 | B | rows 0..24: flyby animation file per row |
| `0x4e524e` | hole ~0x4e51xx | C7 | alternative camera: col 7 (0x4e5788) |
| `0x4e5c21` | hole ~0x4e5cxx | C7 | alternative camera: col 7 (0x4e5e50, 0x4e6291) |
| `0x4e5c7d` | hole ~0x4e5cxx | B | row 6: alternative camera duck-dive flag cleared |
| `0x4e68ce` | hole ~0x4e68xx | C7 | alternative camera: col 7 (0x4e6d16) |
| `0x4e7792` | hole ~0x4e77xx | C7 | alternative camera: col 7 (0x4e7afa) |
| `0x4ed166` | FUN_004ed150 | C7 | col 7 |
| `0x4f3ffc` | FUN_004f3fc0 | TUT | mode 0 and row 12: tutorial score hook |
| `0x4f437c` | FUN_004f4300 | TUT | mode 0 and row 12: tutorial score hook |
| `0x4f4a1a` | FUN_004f4990 | TUT | mode 0 and row 12: tutorial score hook |
| `0x4f6e3d` | FUN_004f6e30 | AUD | ambient track by col 43 group |
| `0x4fb4ca` | FUN_004faa60 | C7 | col 7 |
| `0x4fe57d` | FUN_004fe520 | UI | row 6: mean of 2 vs 3 (score) |
| `0x4ffe2d` | FUN_004ffbd0 | AUD | row 22: an extra ambient sound |
| `0x4fff2c` | FUN_004ffbd0 | AUD | rows 12, 13: no bird ambients |
| `0x50dcea` | FUN_0050dcd0 | W | write: career event row |
| `0x50dd0e` | FUN_0050dd00 | W | write: chosen row |
| `0x50df50` | FUN_0050df30 | LD | name col 1 |
| `0x50dfe0` | FUN_0050dfc0 | LD | name col 2 |
| `0x50e587` | FUN_0050e2b0 | TUT | mode 0 and row 12: skips FUN_004fd860 |
| `0x50e763` | FUN_0050e2b0 | DAT | col 42 |
| `0x50eb5d` | FUN_0050e2b0 | TUT | mode 0 and row 12: unlimited session |
| `0x50effd` | FUN_0050e2b0 | DAT | cols 36..38 (lens flare) |
| `0x50f0aa` | FUN_0050e2b0 | LD | name col 1: level path |
| `0x50f5fa` | FUN_0050e2b0 | LD | row kept as the previous level |
| `0x50f617` | FUN_0050e2b0 | LD | row kept as the previous level |
| `0x51419d` | FUN_00514160 | B | row 24: field of view 0.62 (else 0.8) |
| `0x5145cb` | FUN_00514420 | TUT | mode 0 and row 12: unlimited session |
| `0x5157f9` | FUN_005157f0 | C7 | col 7 |
| `0x515905` | FUN_00515900 | AUD | col 43 group lookup |
| `0x516b5c` | FUN_00516b00 | CAR | col 43 group to the profile |
| `0x51d771` | FUN_0051cda0 | DAT | col 86 (light scale) |
| `0x521e56` | FUN_00520bf0 | DAT | col 42 (rider setup; shadow mesh) |
| `0x523bf5` | FUN_005228f0 | DAT | col 42 |
| `0x53cd15` | FUN_0053ca80 | LD | name col 1 |
| `0x53d285` | FUN_0053d220 | DAT | cols 36..38 (lens flare) |
| `0x5454ea` | FUN_005454c0 | DAT | col 83 (underwater ambient) |
| `0x55ccdf` | FUN_0055cc20 | DAT | col 84 (region ambient) |
| `0x5777a1` | FUN_00577760 | DAT | col 39 (session limit) when mode != 0 |
| `0x5ae2ba` | FUN_005ae1f0 | B | row 22: wake material blend 2 (else 3) |
| `0x5b0664` | FUN_005b0640 | C7 | col 7 (effects init) |
| `0x5b2d2a` | FUN_005b2790 | B | row 0: a sky node colour animation |
| `0x5b44d5` | FUN_005b4460 | C7 | col 7 (effect lists) |
| `0x5b4a87` | FUN_005b46b0 | DAT | cols 27, 29 |
| `0x5b4f9a` | FUN_005b4f70 | DAT | col 83 (lip spray tint) and col 7 |
| `0x5bafda` | FUN_005bafd0 | C7 | col 7: the wave mirror flag |
| `0x5bbb1c` | FUN_005bb870 | LD | names cols 5, 6 (FUN_005b58c0) |
| `0x5bbf92` | FUN_005bbf80 | DAT | col 35 (wave mesh) |
| `0x5bc3f0` | FUN_005bc3e0 | DEAD | stored, no use found |
| `0x5bdc78` | FUN_005bdbc0 | LD | name col 0 (WAVEDATA lookup) |
| `0x5c2d4d` | FUN_005c2d20 | DAT | cols 20..34 (wave and underwater colours) |
| `0x5c4db5` | FUN_005c4b10 | DAT | cols 46..48+ (lights, environment) |

## Verification

| figure | from record N | from record N+1 | reproduced by |
| --- | --- | --- | --- |
| 147 reads, 2 writes | none (static) | none | `scan.py`, `sweep.py`, `reconcile.py` in `tools/compare/checks/level_branches/` |
| 96 gameplay-visible / 51 not; 13 constant branches, 3 ported | none | none | the appendix groups, from `reconcile.py`'s union and the reads cited above |
| rows on the map: 0-16, 18, 19, 21, 22, 23 | none | none | `rows.py 43` (column 43 nonzero) and the code at `0x465f7b`, `0x46a520` |
| career-event rows exclude 17, 20, 24 | none | none | `pe.py u32` on `0x668358 + 0xdc i`, i < 32 |
| constants 2.0, 0.5, 1/3, 0.62, 0.8, -1 | none | none | `pe.py f32 0x669f90 0x62e3b4 0x62fc24 0x62e2a0`, and immediates in the code |

| section 6: the 27 addresses, constants and strings of the pier check | none (static) | none | `tools/compare/checks/pier/pier_reads.py` |
| section 6: 0xab once, on the touchdown frame after a flight over a piece; 0xaa once on leaving list B; none on row 0 or while wiped | none (the port, seeded from a recorded record N for the flight) | none | `cargo test -p ksps-formats --test pier_scores`, `pier_frame_gates` |

No figure here is fitted or ORACLE-FED. Sections 0-5 used no recording.
Section 6's FITTED parts are the port's radii (6.3).
