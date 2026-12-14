# Level objects: the list, their drift, and the collision crash (`0xc`)

Lane D of plan 9 (Task 8, D1). Static reading of `kspsOLD.exe` (the Ghidra
export in `captures/re/`, capstone for the methods it did not split out) and
two checkers on the recordings (`tools/compare/checks/objects/`). Claims are
marked **measured** (a named script on named recordings), **read** (seen in
the code at the address given), or *inference*.

## 0. The answer

- **What collides.** The level-object manager (`*0x6e8d60`, "mgr") keeps one
  linked list (`mgr+0x29c`) built from the beach script (`<beach>.BEACH`) and
  each wave's break script (`<name>.BREAK`). Static entities, surfing entities
  and billboards carry a scene object; events carry none. On the three
  recorded beaches only one kind can crash the rider: the **static entities of
  the beach script** (on Sebastian, the pier pieces). Trestles' and the Wave
  House's scripts hold only events and *smashable* surfing entities, which are
  triggers, not crashes (section 2.3). **read**
- **Shape and data.** Two stages (`FUN_004ab790`): a bounding-sphere test
  (board sphere against the object's sphere), then a mesh test
  `FUN_0052afb0(board, object, 0, 0)` between the two models' *collide* meshes
  (the `.ENT`'s `collide` sub-chunk names a text mesh). **read**; the inside of
  the mesh test is not read: all of `FUN_0052afb0` (3112 bytes, its own
  `vtbl+0xd8` loops over both models' collide data, and its core
  `FUN_00552510`) is unread, so any port of it is **FITTED** (7.1 item 4).
- **The objects move.** A spawned static entity drifts every frame by
  `(-rate, 0, -c) * dt` (`FUN_004b99d0`, `0x4b9a1d`): rate `0x948cc8` and the
  across-wave speed `c` `0x948cac`, about (5.5, 0, 5.0) per second on
  Sebastian. The wave grid is the fixed frame; the world scrolls through it.
  Live on row 9 the pier spawns once per load and is despawned by the next
  break change (the next respawn), so it drifts for only about 4 s
  (LEVEL_BRANCHES.md 6.6).
  An object appears at its scripted position when the **session clock**
  `0x71c07c` passes its scripted time, and disappears when it has drifted
  `48.75` past the grid's far z edge. **read**
- **Response.** A hit calls the object's `on_hit`, raises the wipe-out with a
  direction code 0..3, negates the body momentum, and the caller then sets the
  crash code to `0xc` (section 4). A trigger (`smashable`) only records the
  object (`mgr+0x2a8`) and does not crash. **read**
- **On the recordings.** 58 pairs enter the wipe-out with code `0xc`; 55 are
  are attributed to the other raises of `0xc` (37 of them only by the
  engine's agreement, not by this census); **at least 3 are left to the
  object test**, all on Sebastian (`plan7_slide_seb_0xf` 6798 and 7056,
  `query_sebastian_long_1` 6424). **measured** (`crash0c.py`). For each of the
  three, a drifting pier piece can be under the board for some time since
  spawn (10.6 to 15.7 s); but **no single spawn explains both plan-7
  crashes**. **measured** (`sweep.py`); the cause is open (section 6).
- **What a port can and cannot predict.** The object positions depend on the
  spawn moment, i.e. on the session clock and on list resets, none of which a
  recording carries. A step from record N therefore cannot know where the pier
  is. Play can (section 7.1). The step check needs either a recorded object
  region (LIVE_REQUEST 1) or an ORACLE-FED rule (section 7.2).

AIRFIX.md (c) closed this as "nothing in Sebastian's list can be hit"; that
read was taken while the pier was not spawned (errata).

## 1. Where the code is

| address | role |
| --- | --- |
| `FUN_004aa730` | builds the list from `<beach>.BEACH` (`0x4aa730`), at level load (`FUN_0050e2b0` `0x50eca4`) |
| `FUN_004ab0f0` | adds one wave's `<name>.BREAK` (one call per `wave` line; the entries get the wave's index as their break) |
| `FUN_004b7ff0` | parses one `spawn` line; picks the class by the second word |
| `FUN_004b7640`, `FUN_004b7290` | billboard and event entries |
| `FUN_004b8570` | the shared parameter parser of static and surfing entities |
| `FUN_004aa6e0` | push front onto `mgr+0x29c` |
| `FUN_004ab5e0` | the manager's per-frame update (callers `FUN_004ed3e0` `0x4edf61`, `FUN_005279f0` `0x528349`) |
| `FUN_004aa5f0` | reset: despawn all, spawn counts to 0, recompute the break gate |
| `FUN_004ab480` | break change (`FUN_005bdd80`): despawn, recompute the break gate |
| `FUN_004b8900` / `FUN_004b8b00` | static entity spawn / despawn |
| `FUN_004b99d0`, `FUN_004b8810` | static entity per-frame update (drift) and fade |
| `FUN_004ab790` | **the collision test** (callers `FUN_004b0dd0`, the call at `0x4b114b`, `FUN_004b50e0` `0x4b5878`) |
| `FUN_0052afb0` | the mesh test (also used by `FUN_004ae2d0`, the rail search) |
| `FUN_004ae810` | the rail grind (board update, `M+0xa10`); not a crash (section 8) |
| `FUN_004abc10` | a scoring check against the pier on one level (section 8) |

## 2. The list

### 2.1 Building it (`FUN_004aa730`, `FUN_004ab0f0`)

The beach script is read line by line. Its first word selects:

- `spawn`: only when `[*0x71bff4 + 0xdc] == 1` (else the line is skipped);
  `FUN_004b7ff0(line, -1)`; pushed. The second word is the class:
  `static_entity` (`FUN_004b9690`, 0x2b0 bytes), `surfing_entity`
  (`FUN_004ba520`, 0x324), `floating_entity` (`FUN_004b8c40`, 0x2d0).
- `billboard`: `FUN_004b7640(line, -1)`; pushed.
- `event`: `FUN_004b7290(line, -1)`; pushed (no scene object).
- `wave`: registers the wave and calls `FUN_004ab0f0` for its break script,
  whose `spawn` and `event` lines are pushed with **break index** = the
  wave's ordinal (`mgr+0x2a4`, counted per break file).
- `stationary_camera`, `flyby_camera_point`, `break`, `aisurfer`: not list
  entries.

In a break script, a surfing entity named like the photographer is deleted
instead of pushed when `FUN_0050def0()` is true (`0x4ab29c..`); that is how
AIRFIX's live list held none (23 entries: the beach script's 11 static pieces
and 1 billboard, and 11 events from the three break scripts). **read**; the
count is AIRFIX's live read.

### 2.2 An entry (base `FUN_004b6d60`, entity base `FUN_004b7ea0`)

| offset | meaning | set by |
| --- | --- | --- |
| `+0x4` | next | `FUN_004aa6e0` |
| `+0x8` | spawn time (`time`) | `FUN_004b6e60` |
| `+0xc` | break index (-1: beach script) | constructor arg |
| `+0x10` | times spawned | spawn `+1`; reset 0 (`FUN_004aa5f0`) |
| `+0x14` | spawned | spawn 1, despawn 0 |
| `+0x15` | trigger (`smashable`) | `FUN_004b6e60` |
| `+0x16` | live in this break: `+0xc == mgr+0x2a0 or +0xc == -1` | `FUN_004aa5f0`, `FUN_004ab480`; cleared on despawn by the update |
| `+0x17` | `never_despawn` | `FUN_004b6e60` |
| `+0x18` | collidable | 1 in `FUN_004b7ea0` (entities); clear on the one live entry with bit 9 set, which is the billboard (*inference*: it is the only entry spawned at time 0) |
| `+0x19` | was hit | `on_hit` (`0x4b74d0`: `mov byte [ecx+0x19],1`) |
| `+0x1c` | the scene object | constructor |
| `+0x20` | `spawn_count` (default -1: unlimited) | `FUN_004b6e60` |
| `+0x284..+0x28c` | `position` | `FUN_004b8570` |
| `+0x294` | `grindable` | `FUN_004b8570` |
| `+0x298` | `fade_distance` (default 0) | `FUN_004b8570` |
| `+0x29c` | placed by `marker`/`magnitude` instead of `position` | `FUN_004b8570` |
| `+0x2ac` | `dont_move` (static entities) | `FUN_004b9810` |

`mgr+0x2a0` is the current break (`FUN_005c2560`: `0x952a2c`, the `wave`
region's word 8). `mgr+0x2a8` is the last trigger hit.

### 2.3 The scene object's "active" bit

`vtbl+0xa8` of the scene object (`0x41b020`) returns bit 9 of `obj+0x70`;
`vtbl+0xac(on)` (`0x425360`) sets or clears it. The spawn parser creates every
entity **inactive** (`0x4b8264`, `vtbl+0xac(0)`), the spawn asks to activate
it (`0x4b89e3`, `vtbl+0xac(1)`), the despawn clears it again (`0x4b8b16`).
**read**

The setter sets the bit **only when bit 18 of `obj+0x18c` is clear**
(`0x42537a..0x425386`); clearing ignores bit 18. So bit 9 means "spawned
and not kept off". Bit 18 is set as a named bit by the debug
object-visibility menu (`FUN_00576010`, `0x576050`/`0x576057`), but it is
not shown to be debug-only: whole-word writers of `obj+0x18c` and the
`vtbl+0x58` mask setters (`0x41ae30`, `0x570c30`) could also write it, though
no caller has been shown to pass `0x40000` (LEVEL_BRANCHES.md 6.0).
**read**.
Live on row 9 bit 18 is 0 on every pier piece and the menu's table is
never filled, so the spawn activates them; they are active from their one
spawn per load to the next break change, about 4 s (LEVEL_BRANCHES.md
6.6). **measured**

## 3. Per frame: spawn, drift, fade, reset

`FUN_004ab5e0` (the world update) walks the list. For an entry with `+0x16`:

1. **Not spawned** (`+0x14 == 0`): spawn (`vtbl+4`) when
   - beach-script entry (`+0xc == -1`): `time < 0x71c07c` (the session clock,
     `0x4ab659`) **and** `+0x10 == 0`;
   - break entry: `time < FUN_005c25a0()` = `0x949840 - 0x952a34` (time in
     the wave).
2. **Spawned**: `vtbl+0xc(dt)`; if it returns 0: `+0x16 := 0`, despawn
   (`0x4ab700`, then `vtbl+8` at `0x4ab703`).

A beach-script entry therefore spawns once per reset: its count stays 1 after
a despawn until `FUN_004aa5f0` zeroes it. **read**

**The static spawn** (`FUN_004b8900`, when `+0x10 != +0x20`): alpha `+0x30 :=
1`; for a marker-placed entity the position is rebuilt from the marker
(`FUN_005c2470(marker)`) and the wave's axis scaled by `magnitude`; activate;
the object's rotation rows from `+0x254..`; its translation `obj+0x3c :=
+0x284` (`0x4b8a62..0x4b8a6f`); `+0x14 := 1`, `+0x10 += 1`. **read**

**The static update** (`FUN_004b99d0`, `vtbl+0xc`): unless `dont_move`,
`obj+0x3c..0x44 += (-[0x948cc8], 0, -[0x948cac]) * dt` (`0x4b9a1d..0x4b9a6f`),
then the world matrix is rebuilt from the parent. Then `FUN_004b8810`, the
fade: with `fade_distance >= 0` and the object's z beyond `zhi +
fade_distance` (`zhi` = `[0x6840c0]`, the grid box's fourth word, `grid_box`
in wave2), alpha := `min(alpha, 1 - (z - zhi - fade_distance) * 0.02)`
(`0x4b8873..0x4b8887`); below `0.025` it returns 0 (despawn). With the
default 0 an object leaves `48.75` past `zhi`. **read**

**Resets.** `FUN_004aa5f0` (despawn every spawned entry, `+0x10 := 0`,
recompute `+0x16`, `mgr+0x290 := 0x6e9768`) is called at level load
(`0x50ecaf`), session start (`FUN_00514420`, `0x514604`), replay start
(`FUN_004ecd30`, `0x4ecd9b`) and by the mode-1 handler when a ride is
started (`FUN_004d9e40` `0x4da109`). `FUN_004ab480` (break change) despawns
spawned entries that are not `never_despawn`, without zeroing the count.
**read**. The wipe-out's respawn does not reset the list (*inference*: none
of `FUN_004cbf80`'s callees reaches `FUN_004aa5f0`).

The session clock `0x71c07c` advances by the step except in mode 3 and state
7, jumps +10 at a single-player crash and +5 at a duck-dive entry
(CARRIED.md, "the session clock"). It is not in the snapshot.

## 4. The test `FUN_004ab790(P, skip)`

`ECX = mgr`, `P = *(M+0x9c0)`, `skip = M+0xa0c`. **read** at `0x4ab790..0x4abc0c`.

1. The board sphere: `FUN_0056f750` finds the `BOARD` node of the rider's
   model `*(P+0xe1c)`; centre = its world matrix translation (`node+0x4c`,
   `+0x30..0x38`), radius `vtbl+0x68`. Radius < 0.01 (`[0x62e2cc]`): the
   collide mesh's `+0x18`; still < 0.01: `vtbl+0x138` gives an offset
   (`+0x30..0x38`, added) and a radius (`+0x40`).
2. For each entry with `+0x16`, `+0x18`, `entry != skip` and the object
   active (bit 9): the object's sphere the same way; reject when
   `|c_b - c_o|^2 > (r_b + r_o)^2` (`0x4ab96f..0x4ab9b4`); reject when the
   object has no collide mesh (`vtbl+0xd8` null); reject unless
   `FUN_0052afb0(board, obj, 0, 0)` (`0x4ab9d0`).
3. On a hit: `d := normalise(c_o - c_b)` (when `|.|^2 > 1e-5^2`); the
   entry's `on_hit(board, -d)` (`vtbl+0x18`).
   - Trigger (`+0x15`): `on_hit` again with a second vector, `mgr+0x2a8 :=
     obj`, return 0. No crash.
   - Else `s := -(d . R0)` with `R0` the board's world row 0: `s > 0.7071`
     -> 0; `s < -0.7071` -> 1; else 2 if `d . R2 > 0`, 3 if not
     (`0x4abab8..0x4abb2a`). `FUN_004b0520(code, 0)` on `P+0x36c`
     (`0x4abb36`): the wipe-out starts with that code. The body's momentum
     `*(P+0x374)+0x6c..0x74 *= -1`. Return `obj`.
   - No entry hits: `mgr+0x2a8 := 0`, return 0.
4. The callers store the result at `*(P+0x1a30)+0x314` (`+0x318 := 0`),
   notify `FUN_00500ee0` for `mgr+0x2a8` and for the hit, and on a hit
   - `FUN_004b0dd0` sets `M+0xa34 := 0xc` and returns 1 (`0x4b11a6`); the
     board update then calls `FUN_004b0520(0xc, 0)` (`0x4b2d10`);
   - `FUN_004b50e0` (state `0xe`) calls `FUN_004b0520(0xc, 0)` (`0x4b58d4`).

   So the recorded code is `0xc`; the direction code is overwritten the same
   frame (the clip and table effects of the first call are not separated
   here).

**When it runs.** In `FUN_004b0dd0` after the zone switch and the
marker-`0x2f` test, or at once when airborne (`M+0xe8`, `0x4b0df6`); not at
all in mode 1 or with `[0x6ecfdc] != 0`. The board update calls
`FUN_004b0dd0` only while `M+0xa08 == 0`, the state is not 7 and
`FUN_004b1ed0` is false (`0x4b2cb0..0x4b2cff`). In state `0xe` (steer mode 2)
`FUN_004b50e0` calls it at the end of its update, unconditionally.

## 5. The census of code `0xc` (`crash0c.py`)

`0xc` has seven raising sites in the image (all writes of `0xa34` and all pushes
before `CALL 0x4b0520`, from the full disassembly): `FUN_004b0dd0` zone 0
(`0x4b0f35`), behind marker `0x2f` (`0x4b10a9`), the object hit (`0x4b11a6`);
the mode-2 prologue's wave-life test (`0x4cfe29`, life `< 2.5`); state `0x56`
(`0x4d00ac`); mode 6's clip-end raise (`0x4d59da`); and `FUN_004b50e0`'s
object hit (`0x4b58d4`). **read**

**measured** (`crash0c.py`, every `.snap` under `captures/compare` and
`captures/compare/snap`, 140 files): 58 pairs `N -> N+1` with N+1 in mode 3,
N not, and N+1's code `0xc`.

| explained by | pairs |
| --- | --- |
| **not tested** by the census (no `wave2`, so no marker side: 21 Sebastian, 14 Wave House, 2 Trestles). The engine's crash test with the setup's marker `0x2f` makes all 37 (the three-file stepcheck and PROBES.md's chain table miss none of them), but that is agreement, not an explanation by this script | 37 |
| state `0x56` | 8 |
| marker `0x2f` (N or N+1) | 6 |
| zone 0 (zone from N+1) | 2 |
| mode 6 | 2 |
| **left to the object test** | **3** |

So "3 left" is a **lower bound**: any of the 37 untested pairs could also be
an object hit that the marker test happens to match (*inference* that they
are the marker test: they sit at the static marker's x, about 52 on
Sebastian, 87 Trestles, 91 Wave House, in zones 9 and `0xa`).

None of the 58 is airborne (AIRFIX's 0 airborne `0xc` still holds). The three
left are the three the engine misses (PROBES.md plan-7 chains;
`.superpowers/lane/objects_stepcheck.md` on the three files: `0xf` 99.5 %,
`0xe` 99.9 %, `0x1c` 99.96 %, every other row 100 %). The zone must be N+1's:
with N's, the two Trestles `0x2 -> 0x54` pairs look unexplained.

## 6. Can a pier piece be there? (`sweep.py`)

For a crash record, `sweep.py` reads the beach script's static entities and
their collide meshes from the game data, takes each mesh's axis-aligned box,
and solves for the time since spawn `tau` at which the box, drifting at
N+1's `(-rate, 0, -c)`, contains the body position grown by 0.5 on every
side for the unrecorded board radius (the 0.5 is **FITTED**: a guess, not
read). The box is taken in the entity's local frame and placed at the
scripted position with no rotation or scale (*inference*: the recorded
beaches' static lines carry no `rotate_*`/`scale`, and the spawn copies the
identity rotation rows `+0x254..` set by `FUN_004b8570`; the parent node's
transform is taken as identity, not read). **measured** under those
assumptions:

| crash | piece | tau (s) |
| --- | --- | --- |
| `plan7_slide_seb_0xf` 6798 (`0xf`) | middle piece #4 | 14.99..15.68 |
| `plan7_slide_seb_0xf` 7056 (`0xe`) | middle pieces #3, #4 | 13.59..14.28 |
| `query_sebastian_long_1` 6424 (`0x1c`) | middle pieces #2, #3 | 10.63..11.32 |

Each crash alone admits a pier hit. The two plan-7 crashes are 4.30 s apart,
so one spawn would put 7056 at tau 19.3..20.0: **no piece fits both**.
Readings that would reconcile them, none checked: a list reset between them
(the slide tool writes states back; it does not drive mode 1), a drift that
stops on some frames, or a different object. Note also that 7056 is the
first step after a write-back (record 7055 is WRITTEN) and the rider model's
node, which the board sphere is read from, is **not** written back: the
`node` region reads (41.16, 0.37, -3.72) at 7057, the previous trial's place
(**measured**, records 7046..7058). With that stale point the fit is piece #5
at tau 16.2..16.8, still not 19.3. *Inference*: the object test at 7056 may
have used the stale board.

`query_sebastian_long_1` is a plain free surf: its wave starts at the first
record (wave life 1000.0, G_CLOCK 8.95) and nothing crashes or ducks before
6424 (G_CLOCK 30.00). A spawn at tau 10.6..11.3 means the session clock
crossed the spawn time at G_CLOCK about 18.7..19.4, i.e. it ran about 6 s
ahead of G_CLOCK: one +10 crash penalty less about 4 s frozen in the
wipe-out before the recording. *Inference*; the session clock is not
recorded.

## 7. What the port must do

### 7.1 Play (`Session`)

1. A list per level from the beach script and the break scripts, with the
   entry fields of 2.2 (static and surfing entities; events carry nothing to
   test; billboards have `+0x18` clear).
2. The session clock `0x71c07c` (advance with the step except mode 3 / state
   7; +10 at a crash; +5 at a duck entry; 0 at session start). The engine has
   none today (`timeline.rs`, CARRIED.md).
3. Each frame, before the rider update (*inference*: `FUN_004ab5e0` runs in
   the world update; its order against the player update is not traced):
   spawn, drift, fade as in 3; reset on a ride start (mode 1 start) and at
   session start; despawn on a break change.
4. In the crash test and at the end of `0xe`'s board update: the sphere test,
   then the mesh test. `FUN_0052afb0` is unread as a whole (its setup,
   its loops over both collide meshes, and `FUN_00552510`), so whatever
   replaces it (board sphere against the collide mesh's triangles or box)
   is **FITTED** and must carry `// FITTED:` with the margin used.
4a. Every test (this one, and the pier tests of LEVEL_BRANCHES.md 6) keeps
   only **active** entries (2.3): active is set at the spawn unless bit 18
   of `obj+0x18c` is set (never in play, LEVEL_BRANCHES.md 6.6), and
   cleared by the parser and the despawn. The break change's despawn runs
   on the frame the session changes wave slot (`Play::change_break`).
5. On a hit: the direction code, `momentum *= -1`, then code `0xc` through the
   existing wipe-out entry; a trigger sets `+0x19` and no crash.
6. Surfing entities (Trestles' windsurfers) are triggers; their motion is a
   separate controller (`FUN_004ba520` class) and is out of scope until a
   non-trigger surfing entity appears on a beach the rebuild plays.

### 7.2 The step check (record N to N+1)

The object positions are not in the snapshot, so a step from record N cannot
place them. Options, in order:

1. **Recorded** (preferred): LIVE_REQUEST 1 adds a `levelobj` region; the
   step reads object state from record N and predicts the hit.
2. **ORACLE-FED** (fallback, counted): hit iff N+1's code is `0xc`, N+1 is in
   mode 3, and none of the other raises (section 5) fires. The inputs are
   split as `crash0c.py` splits them: from N the state, mode and airborne
   flag and axis A; from N+1 the zone (the step's own query writes it), the
   wave life (the wave ticks before the rider), the mode and the code; the
   marker side from N or N+1 (either negative counts). With this rule the
   gate `plan7_slide_seb_0xf_collides` passes, but as a fed read, not a
   prediction.

   Each fed read and its play-time behaviour:

   | fed read (from N+1) | play-time behaviour |
   | --- | --- |
   | "an object was hit" (N+1 code `0xc`, no other raise) | 7.1: the list, spawn on the session clock, drift, fade, reset; sphere then the FITTED mesh stand-in |
   | the object's position at the hit | 7.1 item 3 (spawn position + integrated drift) |
   | the direction code 0..3 (overwritten by `0xc` the same frame) | 4 item 3 from the board's rows `R0`, `R2` and `d` |
   | the momentum flip | 4 item 3: `momentum *= -1` on the hit frame |

   Pinned by a synthetic session test (spec for D2,
   `objects_pier_hit_synthetic`): build a `Session` on Sebastian's setup
   with a one-entry list holding a box-shaped static entity (test data built
   in the test, not read from the game) placed ahead of the board along the
   drift so that it reaches the board within 2 s; set the session clock past
   its spawn time; tick with no input. Expect, on the first tick where the
   board sphere meets the box: mode 3, state `0x54`, code `0xc`; the
   direction code passed to the first wipe-out call equals 4 item 3's rule
   for that `d` and the board rows; the body momentum after the hit equals
   minus the momentum before it. And the negative cases: the same with
   `smashable` set gives no crash and `+0x19` set; with the session clock
   below the spawn time, no hit; with `dont_move`, the box does not move.
3. The 39522 + 1253 frames now noted `unported:FUN_004ab790` /
   `unported:0xe collision test FUN_004ab790` keep their outcome under rule 2
   (every one of them except the three has no `0xc`), so no row can get
   worse; under rule 1 only recordings with the region change.

## 8. Related code that is not the crash

- `FUN_004ae810` (board update, `M+0xa10`): the **rail grind**. While input
  `0xcf` is held and no rail is held, `FUN_004aebb0` searches the list
  (through `FUN_004ae2d0` and the mesh test) for a `grindable` entity; while
  one is held it walks the rail's vertices (`+0xa28` index, `+0xa14`
  fraction, `+0xa24` direction), places the body on it and zeroes the
  momentum. No recorded beach has a `grindable` entity (beach scripts read
  for Sebastian, Trestles, Wave House). Not a crash; not needed for the gate.
- `FUN_004abc10` (manager update, only when `[*0x71bff4 + 0x268] == 9`): a
  sphere-and-box test of the board against the pier pieces that awards a
  scoring event (`FUN_004f4300(0xab)`). Score lane B, not collision.
- `FUN_00402f00`: the same direction classification and `FUN_004b0520`
  calls, no caller in the export (a vtable method, *inference*). Not read.

## 9. What the loader must expose (read-only additions)

1. The beach script's and each break script's `spawn`, `billboard` and
   `event` lines as records: class, entity name, `position` or
   `marker`+`magnitude`, `time`, `spawn_count`, flags (`never_despawn`,
   `smashable`, `dont_move`, `grindable`), `fade_distance`, `rotate_x/y/z`,
   `scale`, and the break index. Today `.BEACH` is read only for its `wave`
   rows (examples' `waves()` helpers).
2. Per entity file: the `collide` sub-chunk's mesh name. `chunk::nodes`
   keeps one `meshfile` per node and does not separate the collide one.
3. A reader for the collide meshes (the text-mesh format: `noverts`, `vert`,
   `nofaces`, `face_p`, `wedge`): vertices and triangles, or at least a box.
4. The board's sphere (the `BOARD` node's radius or its collide mesh) from
   the surfer's model.
5. The grid box's `zhi` (already in `wave2`; the engine's setup has it).

## 10. Verification

Checkers (`tools/compare/checks/objects/`, at most 40 lines each, detail in
`.superpowers/lane/`):

```
python tools/compare/checks/objects/crash0c.py      # section 5
python tools/compare/checks/objects/sweep.py        # section 6
```

Headline figures:

- 58 `0xc` pairs, 3 left to the object test: inputs from N (state, mode,
  airborne, axis A, body position, marker `0x2f` in wave2), from N+1 (mode,
  code, zone, body position, marker, wave life); `crash0c.py`. A census, not
  a prediction.
- tau windows 14.99..15.68, 13.59..14.28, 10.63..11.32 s and "no piece fits
  both" for plan 7: inputs from N+1 only (body position, `0x948cc8`, wave2
  word 0) plus the game's scripts and meshes; `sweep.py`. A feasibility test.
- Stale model node at 7057: records 7046..7058 of `plan7_slide_seb_0xf`
  (`node` region); read directly.

## 11. Not settled

- Which object the three crashes hit, and why one spawn does not fit both
  plan-7 crashes (6). LIVE_REQUEST 1.
- `FUN_00552510` (the mesh-mesh core) and the board's collide mesh.
- The order of `FUN_004ab5e0` against the player update (one frame of drift,
  about 0.09 units).
- The effect of the first `FUN_004b0520(dir)` call before the `0xc` one (two
  wipe-out entries in one frame: clip, `0x15f4` copy, session clock +10
  twice?). *Inference* that the second overwrites the first. The +10 may be
  applied twice, but that is not proven: **the port must apply it once**
  until a live read (LIVE_REQUEST 1 carries `0x71c07c`) shows two.

### LIVE_REQUEST 1

Sebastian free surf, `timers` and the usual regions, plus a new region read
every frame: the session clock `0x71c07c`; `mgr = *0x6e8d60`: `+0x2a0`,
`+0x2a8`; for each list entry from `mgr+0x29c` (23 on Sebastian), in list
order: `+0x8`, `+0xc`, `+0x10`, bytes `+0x14..+0x19`, `+0x1c`, and when
`+0x1c` is not null `obj+0x70` and `obj+0x3c..+0x44`, the world translation
`*(obj+0x4c)+0x30..0x38`, the sphere radius (`vtbl+0x68` result is not
readable; read `obj`'s cached bound if one is found, else skip); and
`*(P+0x1a30)+0x314`. Shape: a fixed 32 x 48-byte block per record (entries
beyond 32 dropped). Trials: (a) start a ride, let the session clock pass 25 s
and ride toward -x along the wave until hit; (b) stand prone and let the pier
sweep past; (c) replay `plan7_slide_seb_0xf` trials S1 `d6_noJ_Up` and S2
`d0_noJ` with the region on.

## Errata for other docs

- **AIRFIX.md (c), "Port: closed. Return no hit."** Wrong in play. The pier
  pieces' bit 9 is clear because they had not spawned: entities are created
  inactive (`0x4b8264`, `vtbl+0xac(0)`) and activated only at spawn
  (`0x4b89e3`), which waits for the session clock to pass the scripted time
  (`0x4ab659`). The "0 airborne `0xc`" count still holds (section 5).
  *Correction (plan 11 B6)*: this erratum went on "after that the pieces
  collide and drift through the grid (`0x4b9a1d`)". Live that holds only
  for a short window: the pier spawns once per load (the spawn count
  `+0x10` is zeroed only by a reset), and the next break change, the next
  respawn in free surf, despawns it without zeroing the count. So the
  pieces are active and drifting for about 4 s per load and inactive after
  (LEVEL_BRANCHES.md 6.6). The activation also needs bit 18 of `obj+0x18c`
  clear (2.3); it is clear live.
- **AIRFIX.md (c), "`FUN_004aa5f0` sets `+0x16`".** Also `FUN_004ab480`
  (`0x4ab480`), and the manager update clears it on a despawn (`0x4ab700`).
- **LEFTOVER.md 13, "Inference, not checked against the objects".** The
  elimination is now checked over every raise of `0xc` (`crash0c.py`); the
  object is still not identified.
- **PROBES.md, `query_sebastian_long_1` 6424 "(*inference*: the same
  collision test)".** Confirmed by elimination (`crash0c.py`).
- **ride.rs `crash_test` comment and gaps note item 4.** "On the three
  recorded beaches this rarely fires": on Sebastian the pier sweeps the
  whole grid once per spawn (about 20 s to cross at 5.5/s), so any ride long
  enough after the session clock passes its time meets it (*inference*
  from the drift rate and the grid's x span; not run in play).
  *Withdrawn (plan 11 B6)*: the pier sweeps the grid only in its one
  window per load (about 4 s live, until the next break change), so the
  comment's "rarely" stands on Sebastian.
